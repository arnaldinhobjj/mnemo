//! Mnemo Milestone 0 spike: an iced window with a wgpu 3D viewer.
//! Drag = orbit, scroll = pull the model apart, Cmd/Ctrl+scroll = zoom,
//! hover = highlight, click = select a part (opens its own side chat thread).
//!
//! Usage: mnemo-app [model.glb]

use std::collections::HashMap;
use std::sync::Arc;

use iced::widget::{
    button, column, container, row, scrollable, shader, slider, text, text_input, Space,
};
use iced::{Element, Length, Theme};
use mnemo_3d::{gltf_load, templates, Scene};
use mnemo_app::renderer::fitted_camera;
use mnemo_app::viewer::{Viewer, ViewerMessage};

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("Mnemo — 3D explorer spike")
        .theme(|_: &App| Theme::Dark)
        .window_size((1280.0, 800.0))
        .run()
}

#[derive(Debug, Clone)]
enum Message {
    Viewer(ViewerMessage),
    SetExplode(f32),
    ResetView,
    ClearSelection,
    ChatInput(String),
    ChatSend,
}

struct ChatLine {
    from_user: bool,
    text: String,
}

struct App {
    scene: Arc<Scene>,
    scene_key: u64,
    yaw: f32,
    pitch: f32,
    /// User zoom relative to the auto-fitted distance.
    zoom: f32,
    explode: f32,
    distance: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
    /// Side-chat threads keyed by part id. Deliberately a separate store from any
    /// main-chat history: nothing here is ever sent to or read from the main chat.
    part_chats: HashMap<String, Vec<ChatLine>>,
    draft: String,
}

impl App {
    fn new() -> Self {
        let scene = match std::env::args().nth(1) {
            Some(path) => gltf_load::load_glb_file(&path).unwrap_or_else(|e| {
                eprintln!("could not load {path}: {e}; showing the demo engine instead");
                Scene::from_spec(&templates::engine_demo())
            }),
            None => Scene::from_spec(&templates::engine_demo()),
        };
        let distance = scene.default_explode_distance();
        Self {
            scene: Arc::new(scene),
            scene_key: 1,
            yaw: 0.7,
            pitch: 0.35,
            zoom: 1.0,
            explode: 0.0,
            distance,
            hovered: None,
            selected: None,
            part_chats: HashMap::new(),
            draft: String::new(),
        }
    }

    fn reset_view(&mut self) {
        self.yaw = 0.7;
        self.pitch = 0.35;
        self.zoom = 1.0;
        self.explode = 0.0;
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Viewer(m) => match m {
                ViewerMessage::Orbit(d) => {
                    self.yaw -= d.x * 0.008;
                    self.pitch = (self.pitch + d.y * 0.008).clamp(-1.4, 1.4);
                }
                ViewerMessage::ExplodeBy(d) => self.explode = (self.explode + d).clamp(0.0, 1.0),
                ViewerMessage::ZoomBy(f) => self.zoom = (self.zoom * f).clamp(0.15, 4.0),
                ViewerMessage::Hover(h) => self.hovered = h,
                ViewerMessage::Select(s) => {
                    self.selected = s;
                    self.draft.clear();
                }
            },
            Message::SetExplode(v) => self.explode = v.clamp(0.0, 1.0),
            Message::ResetView => self.reset_view(),
            Message::ClearSelection => self.selected = None,
            Message::ChatInput(s) => self.draft = s,
            Message::ChatSend => {
                let Some(i) = self.selected else { return };
                let draft = std::mem::take(&mut self.draft);
                if draft.trim().is_empty() {
                    return;
                }
                let part = &self.scene.parts[i];
                let thread = self.part_chats.entry(part.id.clone()).or_default();
                thread.push(ChatLine {
                    from_user: true,
                    text: draft,
                });
                thread.push(ChatLine {
                    from_user: false,
                    text: format!(
                        "(No AI connected in this spike.) In the real app, a fast model would answer here \
                         using only what is known about the {} and its neighbours.",
                        part.name
                    ),
                });
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let viewer = shader(Viewer {
            scene: self.scene.clone(),
            scene_key: self.scene_key,
            camera: fitted_camera(
                &self.scene,
                self.explode,
                self.distance,
                self.yaw,
                self.pitch,
                self.zoom,
            ),
            explode: self.explode,
            distance: self.distance,
            hovered: self.hovered,
            selected: self.selected,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let controls = row![
            text("Explode").width(70),
            slider(0.0..=1.0, self.explode, Message::SetExplode).step(0.001f32),
            text(format!("{:>3.0}%", self.explode * 100.0)).width(48),
            button("Reset view").on_press(Message::ResetView),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center);

        let hover_label = match self.hovered {
            Some(i) => format!("Hover: {}", self.scene.parts[i].name),
            None => "Drag to orbit • scroll to pull apart • Cmd/Ctrl+scroll to zoom • click a part"
                .into(),
        };

        let left = column![
            container(Element::from(viewer).map(Message::Viewer))
                .width(Length::Fill)
                .height(Length::Fill),
            text(hover_label).size(13),
            controls
        ]
        .spacing(8)
        .padding(12)
        .width(Length::FillPortion(3));

        row![left, self.side_panel()].into()
    }

    fn side_panel(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.selected {
            None => column![
                text("Part chat").size(20),
                text("Click a part to ask about it. Each part gets its own thread, separate from the main chat.")
                    .size(14),
            ]
            .spacing(8)
            .into(),
            Some(i) => {
                let part = &self.scene.parts[i];
                let header = row![
                    text(part.name.clone()).size(22),
                    Space::new().width(Length::Fill),
                    button("Close").on_press(Message::ClearSelection),
                ]
                .align_y(iced::Alignment::Center);

                let mut lines = column![].spacing(6);
                for line in self.part_chats.get(&part.id).into_iter().flatten() {
                    let who = if line.from_user { "You" } else { "Mnemo" };
                    lines = lines.push(text(format!("{who}: {}", line.text)).size(14));
                }
                column![
                    header,
                    text(if part.description.is_empty() { "No description yet.".to_string() } else { part.description.clone() })
                        .size(14),
                    text(format!("Context for this chat: this part, its neighbours, assembly step {}. Not the main chat.", part.stage + 1))
                        .size(12),
                    scrollable(lines).height(Length::Fill),
                    row![
                        text_input(&format!("Ask about the {}…", part.name.to_lowercase()), &self.draft)
                            .on_input(Message::ChatInput)
                            .on_submit(Message::ChatSend),
                        button("Send").on_press(Message::ChatSend),
                    ]
                    .spacing(8),
                ]
                .spacing(10)
                .height(Length::Fill)
                .into()
            }
        };
        container(content)
            .padding(16)
            .width(Length::FillPortion(1))
            .height(Length::Fill)
            .into()
    }
}
