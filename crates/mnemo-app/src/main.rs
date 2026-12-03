//! Mnemo desktop app (Milestone 0 spike + project workspace).
//!
//! Layout, like a claude.ai project: the main work area on the left (the 3D explorer, or a
//! file opened from the project) and a sidebar on the right with three tabs:
//! - Files: the project's folder tree; click a file to open it.
//! - Activity: every step Mnemo takes (loading models, writing files, chat replies…).
//! - Part: the isolated side chat for the selected 3D part.
//!
//! Usage: mnemo-app [--project <folder>] [--projects-dir <folder>] [model.glb]

mod sidebar;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::widget::{
    button, column, container, image, row, rule, scrollable, shader, slider, text, Space,
};
use iced::{Element, Font, Length, Subscription, Theme};
use mnemo_3d::{gltf_load, templates, AssemblySpec, Scene};
use mnemo_app::renderer::fitted_camera;
use mnemo_app::viewer::{Viewer, ViewerMessage};
use mnemo_core::activity::{ActivityKind, ActivityLog};
use mnemo_core::project::{format_size, FileKind, FileNode, Project, ASSEMBLY_SUFFIX};

/// Largest text file shown in the viewer; bigger files are cut off with a note.
const MAX_TEXT_BYTES: usize = 1024 * 1024;

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title(App::title)
        .theme(|_: &App| Theme::Dark)
        .subscription(App::subscription)
        .window_size((1440.0, 860.0))
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Files,
    Activity,
    Part,
}

#[derive(Debug, Clone)]
pub enum Message {
    Viewer(ViewerMessage),
    SetExplode(f32),
    ResetView,
    ClearSelection,
    ChatInput(String),
    ChatSend,
    // Sidebar
    SetTab(Tab),
    ToggleSidebar,
    ProjectNameInput(String),
    CreateProject,
    RefreshFiles,
    ToggleDir(PathBuf),
    OpenFile(PathBuf),
    CloseFile,
    OpenExternally(PathBuf),
    ToggleActivity(u64),
    Tick,
}

pub struct ChatLine {
    pub from_user: bool,
    pub text: String,
}

/// What the main area shows when it is not the 3D explorer.
pub enum OpenedFile {
    Text {
        path: PathBuf,
        body: String,
        truncated: bool,
    },
    Image {
        path: PathBuf,
        handle: image::Handle,
    },
    /// Video, audio, PDF and unknown files: shown as a card with "Open in default app".
    Other {
        path: PathBuf,
        kind: FileKind,
        size: u64,
    },
}

impl OpenedFile {
    pub fn path(&self) -> &Path {
        match self {
            OpenedFile::Text { path, .. }
            | OpenedFile::Image { path, .. }
            | OpenedFile::Other { path, .. } => path,
        }
    }
}

pub struct App {
    // 3D explorer
    scene: Arc<Scene>,
    scene_key: u64,
    /// File the model came from, if it was opened from the project.
    model_path: Option<PathBuf>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    explode: f32,
    distance: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
    /// Side-chat threads keyed by part id. Deliberately a separate store from any
    /// main-chat history: nothing here is ever sent to or read from the main chat.
    part_chats: HashMap<String, Vec<ChatLine>>,
    draft: String,
    // Project + sidebar
    projects_dir: PathBuf,
    project: Option<Project>,
    tree: Vec<FileNode>,
    expanded: HashSet<PathBuf>,
    opened: Option<OpenedFile>,
    new_project_name: String,
    tab: Tab,
    sidebar_open: bool,
    activity: ActivityLog,
    expanded_activity: HashSet<u64>,
}

struct Args {
    project: Option<PathBuf>,
    projects_dir: Option<PathBuf>,
    model: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        project: None,
        projects_dir: None,
        model: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--project" => args.project = it.next().map(PathBuf::from),
            "--projects-dir" => args.projects_dir = it.next().map(PathBuf::from),
            _ => args.model = Some(PathBuf::from(a)),
        }
    }
    args
}

fn default_projects_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MNEMO_PROJECTS_DIR") {
        return dir.into();
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into());
    home.join("Mnemo").join("Projects")
}

/// Loads a model file: glTF/GLB, or Mnemo's own `*.assembly.json`.
fn load_model(path: &Path) -> Result<Scene, String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.ends_with(ASSEMBLY_SUFFIX) {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let spec: AssemblySpec =
            serde_json::from_slice(&bytes).map_err(|e| format!("not a valid assembly: {e}"))?;
        spec.validate()
            .map_err(|e| format!("invalid assembly: {e}"))?;
        Ok(Scene::from_spec(&spec))
    } else {
        gltf_load::load_glb_file(path).map_err(|e| e.to_string())
    }
}

impl App {
    fn new() -> Self {
        let args = parse_args();
        let mut activity = ActivityLog::default();

        let demo = || Scene::from_spec(&templates::engine_demo());
        let scene = match &args.model {
            Some(path) => {
                let id = activity.start(ActivityKind::Model, format!("Load {}", path.display()));
                match load_model(path) {
                    Ok(s) => {
                        activity.finish(id);
                        s
                    }
                    Err(e) => {
                        activity.fail(id, e);
                        demo()
                    }
                }
            }
            None => demo(),
        };
        activity.record(
            ActivityKind::Model,
            format!("Showing “{}”", scene.name),
            vec![format!(
                "{} parts, {} triangles",
                scene.parts.len(),
                scene.triangle_count()
            )],
        );

        let mut app = Self {
            distance: scene.default_explode_distance(),
            scene: Arc::new(scene),
            scene_key: 1,
            model_path: None,
            yaw: 0.7,
            pitch: 0.35,
            zoom: 1.0,
            explode: 0.0,
            hovered: None,
            selected: None,
            part_chats: HashMap::new(),
            draft: String::new(),
            projects_dir: args.projects_dir.unwrap_or_else(default_projects_dir),
            project: None,
            tree: Vec::new(),
            expanded: HashSet::new(),
            opened: None,
            new_project_name: String::new(),
            tab: Tab::Files,
            sidebar_open: true,
            activity,
            expanded_activity: HashSet::new(),
        };
        if let Some(dir) = args.project {
            match Project::open(&dir) {
                Ok(p) => {
                    app.activity.record(
                        ActivityKind::File,
                        format!("Open project “{}”", p.meta.name),
                        vec![format!("Folder: {}", p.root.display())],
                    );
                    app.set_project(p);
                }
                Err(e) => {
                    let id = app.activity.start(
                        ActivityKind::File,
                        format!("Open project {}", dir.display()),
                    );
                    app.activity.fail(id, e.to_string());
                }
            }
        }
        app
    }

    fn title(&self) -> String {
        match &self.project {
            Some(p) => format!("{} — Mnemo", p.meta.name),
            None => "Mnemo".into(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        // Keeps the file list in step with the disk and running timers ticking.
        if self.project.is_some() || self.activity.running() > 0 {
            iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick)
        } else {
            Subscription::none()
        }
    }

    fn set_project(&mut self, project: Project) {
        self.expanded.clear();
        for folder in ["notes", "models"] {
            self.expanded.insert(project.root.join(folder));
        }
        self.project = Some(project);
        self.refresh_tree();
        self.tab = Tab::Files;
        self.sidebar_open = true;
    }

    fn refresh_tree(&mut self) {
        self.tree = self.project.as_ref().map(Project::tree).unwrap_or_default();
    }

    fn set_scene(&mut self, scene: Scene, path: Option<PathBuf>) {
        self.distance = scene.default_explode_distance();
        self.scene = Arc::new(scene);
        self.scene_key += 1;
        self.model_path = path;
        self.hovered = None;
        self.selected = None;
        self.part_chats.clear();
        self.reset_view();
    }

    fn reset_view(&mut self) {
        self.yaw = 0.7;
        self.pitch = 0.35;
        self.zoom = 1.0;
        self.explode = 0.0;
    }

    fn fallback_tab(&self) -> Tab {
        if self.project.is_some() {
            Tab::Files
        } else {
            Tab::Activity
        }
    }

    fn create_project(&mut self) {
        let name = self.new_project_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let id = self
            .activity
            .start(ActivityKind::File, format!("Create project “{name}”"));
        match Project::create(&self.projects_dir, &name) {
            Ok(project) => {
                self.activity
                    .note(id, format!("Folder: {}", project.root.display()));
                // Save the model on screen into the project, as the AI would after building it.
                let file = format!("engine{ASSEMBLY_SUFFIX}");
                let spec_path = project.root.join("models").join(&file);
                let saved = serde_json::to_vec_pretty(&templates::engine_demo())
                    .map_err(|e| e.to_string())
                    .and_then(|json| std::fs::write(&spec_path, json).map_err(|e| e.to_string()));
                match saved {
                    Ok(()) => {
                        self.activity.note(id, format!("Saved models/{file}"));
                        self.model_path = Some(spec_path);
                    }
                    Err(e) => self
                        .activity
                        .note(id, format!("Could not save the model: {e}")),
                }
                self.activity.finish(id);
                self.new_project_name.clear();
                self.set_project(project);
            }
            Err(e) => self.activity.fail(id, e.to_string()),
        }
    }

    fn open_file(&mut self, path: PathBuf) {
        let Some(project) = &self.project else { return };
        // Only files inside the project can be opened from the sidebar.
        if !project.contains(&path) {
            return;
        }
        let rel = path
            .strip_prefix(&project.root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let id = self
            .activity
            .start(ActivityKind::File, format!("Open {rel}"));
        let kind = FileKind::from_path(&path);
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        match kind {
            FileKind::Model3d => match load_model(&path) {
                Ok(scene) => {
                    self.activity.note(
                        id,
                        format!(
                            "{} parts, {} triangles",
                            scene.parts.len(),
                            scene.triangle_count()
                        ),
                    );
                    self.set_scene(scene, Some(path));
                    self.opened = None;
                    self.activity.finish(id);
                }
                Err(e) => self.activity.fail(id, e),
            },
            FileKind::Text => match std::fs::read(&path) {
                Ok(bytes) => {
                    let truncated = bytes.len() > MAX_TEXT_BYTES;
                    let body = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_TEXT_BYTES)])
                        .into_owned();
                    self.opened = Some(OpenedFile::Text {
                        path,
                        body,
                        truncated,
                    });
                    self.activity.finish(id);
                }
                Err(e) => self.activity.fail(id, e.to_string()),
            },
            FileKind::Image => {
                self.opened = Some(OpenedFile::Image {
                    handle: image::Handle::from_path(&path),
                    path,
                });
                self.activity.finish(id);
            }
            _ => {
                self.opened = Some(OpenedFile::Other { path, kind, size });
                self.activity.finish(id);
            }
        }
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
                    if s.is_some() {
                        self.tab = Tab::Part;
                        self.sidebar_open = true;
                    } else if self.tab == Tab::Part {
                        self.tab = self.fallback_tab();
                    }
                }
            },
            Message::SetExplode(v) => self.explode = v.clamp(0.0, 1.0),
            Message::ResetView => self.reset_view(),
            Message::ClearSelection => {
                self.selected = None;
                if self.tab == Tab::Part {
                    self.tab = self.fallback_tab();
                }
            }
            Message::ChatInput(s) => self.draft = s,
            Message::ChatSend => self.send_part_chat(),
            Message::SetTab(t) => {
                self.tab = t;
                self.sidebar_open = true;
            }
            Message::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            Message::ProjectNameInput(s) => self.new_project_name = s,
            Message::CreateProject => self.create_project(),
            Message::RefreshFiles | Message::Tick => self.refresh_tree(),
            Message::ToggleDir(p) => {
                if !self.expanded.remove(&p) {
                    self.expanded.insert(p);
                }
            }
            Message::OpenFile(p) => self.open_file(p),
            Message::CloseFile => self.opened = None,
            Message::OpenExternally(p) => {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                let id = self.activity.start(
                    ActivityKind::File,
                    format!("Open {} in the default app", p.display()),
                );
                match std::process::Command::new(opener).arg(&p).spawn() {
                    Ok(_) => self.activity.finish(id),
                    Err(e) => self.activity.fail(id, e.to_string()),
                }
            }
            Message::ToggleActivity(id) => {
                if !self.expanded_activity.remove(&id) {
                    self.expanded_activity.insert(id);
                }
            }
        }
    }

    fn send_part_chat(&mut self) {
        let Some(i) = self.selected else { return };
        let draft = std::mem::take(&mut self.draft);
        if draft.trim().is_empty() {
            return;
        }
        let part = &self.scene.parts[i];
        let id = self.activity.start(
            ActivityKind::Thinking,
            format!("Answer about the {}", part.name.to_lowercase()),
        );
        self.activity.note(
            id,
            "Context: this part, its neighbours and its assembly step (not the main chat)",
        );
        self.activity
            .note(id, "No AI provider connected yet: placeholder reply");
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
        self.activity.finish(id);
    }

    fn view(&self) -> Element<'_, Message> {
        let main = column![self.top_bar(), self.main_area()]
            .spacing(8)
            .padding(12)
            .width(Length::Fill);
        if self.sidebar_open {
            row![main, rule::vertical(1), sidebar::view(self)].into()
        } else {
            main.into()
        }
    }

    fn top_bar(&self) -> Element<'_, Message> {
        let title = match &self.project {
            Some(p) => p.meta.name.clone(),
            None => "Mnemo".into(),
        };
        let model_tab = format!("◆ {}", self.scene.name);
        let mut bar = row![text(title).size(18), Space::new().width(16)]
            .spacing(6)
            .align_y(iced::Alignment::Center);
        // Open "tabs": the 3D model is always there; an opened file adds a second one.
        let model_style = if self.opened.is_none() {
            button::primary
        } else {
            button::secondary
        };
        bar = bar.push(
            button(text(model_tab).size(13))
                .style(model_style)
                .on_press(Message::CloseFile),
        );
        if let Some(f) = &self.opened {
            let name = f
                .path()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let icon = FileKind::from_path(f.path()).icon();
            bar = bar
                .push(
                    button(text(format!("{icon} {name}")).size(13))
                        .style(button::primary)
                        .on_press(Message::OpenFile(f.path().to_path_buf())),
                )
                .push(
                    button(text("✕").size(13))
                        .style(button::text)
                        .on_press(Message::CloseFile),
                );
        }
        let toggle_label = if self.sidebar_open {
            "Hide sidebar"
        } else {
            "Show sidebar"
        };
        bar.push(Space::new().width(Length::Fill))
            .push(
                button(text(toggle_label).size(13))
                    .style(button::secondary)
                    .on_press(Message::ToggleSidebar),
            )
            .into()
    }

    fn main_area(&self) -> Element<'_, Message> {
        match &self.opened {
            None => self.explorer(),
            Some(OpenedFile::Text {
                body, truncated, ..
            }) => {
                let mut col =
                    column![text(body.as_str()).font(Font::MONOSPACE).size(13)].spacing(8);
                if *truncated {
                    col = col.push(
                        text("(File is larger than 1 MB; only the start is shown.)").size(12),
                    );
                }
                container(scrollable(container(col).padding(16).width(Length::Fill)))
                    .style(container::bordered_box)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            Some(OpenedFile::Image { handle, .. }) => {
                container(image(handle.clone()).content_fit(iced::ContentFit::Contain))
                    .center(Length::Fill)
                    .style(container::bordered_box)
                    .into()
            }
            Some(OpenedFile::Other { path, kind, size }) => {
                let what = match kind {
                    FileKind::Video => "Video",
                    FileKind::Audio => "Audio",
                    FileKind::Pdf => "PDF",
                    _ => "File",
                };
                container(
                    column![
                        text(
                            path.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file")
                                .to_string()
                        )
                        .size(20),
                        text(format!("{what} · {}", format_size(*size))).size(14),
                        text("Mnemo can't preview this kind of file yet.").size(14),
                        button("Open in default app")
                            .on_press(Message::OpenExternally(path.clone())),
                    ]
                    .spacing(10)
                    .align_x(iced::Alignment::Center),
                )
                .center(Length::Fill)
                .style(container::bordered_box)
                .into()
            }
        }
    }

    fn explorer(&self) -> Element<'_, Message> {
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
        column![
            container(Element::from(viewer).map(Message::Viewer))
                .width(Length::Fill)
                .height(Length::Fill),
            text(hover_label).size(13),
            controls
        ]
        .spacing(8)
        .into()
    }
}
