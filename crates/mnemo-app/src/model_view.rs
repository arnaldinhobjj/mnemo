//! A model the tutor made, on the board: turn it, zoom, pull it apart, click a part to read
//! what it does, run its physics, and move the learner's sliders while it runs.
//!
//! The model comes from [`mnemo_3d::Model::parse`] and the movement from [`mnemo_3d::Sim`];
//! this module only holds what the learner has done to it and draws it. It is a sub-view:
//! give [`ModelView::view`] a function that wraps its [`Msg`] in the app's own message, send
//! those back through [`ModelView::update`], and add [`ModelView::subscription`] so the
//! clock runs while the model does.
//!
//! One `ModelView` can be drawn at a time: they share one renderer.

use std::sync::Arc;

use iced::font::Weight;
use iced::mouse;
use iced::time::Instant;
use iced::widget::shader::{self, Viewport};
use iced::widget::{button, column, container, mouse_area, row, shader as shader_widget, slider};
use iced::widget::{text, Space, Stack};
use iced::{
    wgpu, Alignment, Background, Border, Color, Element, Event as IcedEvent, Font, Length, Padding,
    Rectangle, Shadow, Subscription, Theme, Vector,
};
use mnemo_3d::{Model, OrbitCamera, Pose, Scene, Sim};

use crate::renderer::{
    fitted_camera, frame_parts_moved, staging, Backdrop, Frame, PartDraw, SceneRenderer, Staging,
};
use crate::viewer::{next_scene_key, pointer, ViewerMessage, ViewerState, CUT_PLANE};

/// Radians per pixel of drag.
const TURN: f32 = 0.008;
/// Longest step the clock takes, so a stalled frame does not jump.
const MAX_FRAME: f32 = 0.1;
/// How much slower than life the slow button is.
const SLOW: f32 = 0.2;

#[derive(Debug, Clone)]
pub enum Msg {
    /// Dragging, zooming, hovering and clicking in the 3D view.
    Pointer(ViewerMessage),
    /// Run, or pause where it is.
    Toggle,
    /// Back to the start, sliders kept.
    Again,
    /// A fifth of real speed, for things too quick to follow.
    Slow,
    /// Pull apart, 0 to 1.
    Apart(f32),
    /// A slider by its place in the model's list.
    Slider(usize, f32),
    /// Close the parts that were drawn cut open, or open them again.
    Cut,
    /// Give the picked part a knock.
    Nudge,
    /// Close the card about the picked part.
    Close,
    /// Ask the tutor about the picked part.
    Ask,
    /// The clock, while running.
    Tick(Instant),
}

/// What the app may want to act on after an update.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The learner clicked a part.
    Picked { name: String, note: String },
    /// The learner wants to know more about a part.
    Ask { name: String, note: String },
}

/// One model and everything the learner has done to it.
pub struct ModelView {
    sim: Sim,
    scene: Arc<Scene>,
    scene_key: u64,
    running: bool,
    slow: bool,
    /// Cut parts are drawn open.
    cut: bool,
    last: Option<Instant>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    apart: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
    backdrop: Backdrop,
}

impl ModelView {
    pub fn new(model: &Model) -> Self {
        let (yaw, pitch) = model.view.unwrap_or((0.6, 0.34));
        Self {
            sim: Sim::new(model),
            scene: Arc::new(model.scene()),
            scene_key: next_scene_key(),
            running: false,
            slow: false,
            cut: true,
            last: None,
            yaw,
            pitch,
            zoom: 1.0,
            apart: 0.0,
            hovered: None,
            selected: None,
            backdrop: Backdrop::BOARD,
        }
    }

    /// Reads a ```model block and shows it. The error is a plain sentence.
    pub fn parse(block: &str) -> Result<Self, String> {
        Model::parse(block).map(|m| Self::new(&m))
    }

    /// Stands the model in front of something other than the board's night blue.
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    pub fn model(&self) -> &Model {
        self.sim.model()
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Starts or pauses it (nothing happens to a still model).
    pub fn run(&mut self, on: bool) {
        self.running = on && self.model().can_run();
        self.last = None;
    }

    /// Picks a part by its name, as when the voice mentions it. `None` picks nothing.
    pub fn select(&mut self, name: Option<&str>) {
        self.selected = name.and_then(|n| self.model().part(n));
    }

    /// The part that is picked: its name and what it does.
    pub fn selected(&self) -> Option<(&str, &str)> {
        let p = self.scene.parts.get(self.selected?)?;
        Some((&p.name, &p.description))
    }

    pub fn update(&mut self, msg: Msg) -> Option<Event> {
        match msg {
            Msg::Pointer(m) => return self.pointer(m),
            Msg::Toggle => self.run(!self.running),
            Msg::Again => {
                self.sim.reset();
                self.last = None;
            }
            Msg::Slow => self.slow = !self.slow,
            Msg::Apart(t) => self.apart = t.clamp(0.0, 1.0),
            Msg::Slider(i, v) => {
                let name = self.model().sliders.get(i)?.name.clone();
                if self.sim.set(&name, v) {
                    self.scene = Arc::new(self.sim.model().scene());
                    self.scene_key = next_scene_key();
                }
            }
            Msg::Cut => self.cut = !self.cut,
            Msg::Nudge => {
                let part = self.selected?;
                // Enough to move it at about its own size a second, away from the viewer.
                let mass = self.sim.mass(part)?;
                let speed = self.model().metres * mnemo_3d::maker::SCENE_RADIUS * 0.8;
                let away = glam::Vec3::new(-self.yaw.sin(), 0.12, -self.yaw.cos());
                self.sim.push(part, away * mass * speed);
                self.run(true);
            }
            Msg::Close => self.selected = None,
            Msg::Ask => {
                let (name, note) = self.selected()?;
                return Some(Event::Ask {
                    name: name.into(),
                    note: note.into(),
                });
            }
            Msg::Tick(now) => {
                if let (true, Some(last)) = (self.running, self.last) {
                    let dt = now.duration_since(last).as_secs_f32().min(MAX_FRAME);
                    self.sim.step(dt * if self.slow { SLOW } else { 1.0 });
                }
                self.last = self.running.then_some(now);
            }
        }
        None
    }

    fn pointer(&mut self, m: ViewerMessage) -> Option<Event> {
        match m {
            ViewerMessage::Orbit(d) => {
                self.yaw -= d.x * TURN;
                self.pitch = (self.pitch + d.y * TURN).clamp(-0.35, 1.5);
            }
            // The wheel zooms here: pulling apart has a slider of its own.
            ViewerMessage::ExplodeBy(d) => {
                self.zoom = (self.zoom * (1.0 - d * 1.6).clamp(0.5, 2.0)).clamp(0.2, 3.0)
            }
            ViewerMessage::ZoomBy(f) => self.zoom = (self.zoom * f).clamp(0.2, 3.0),
            ViewerMessage::Hover(p) | ViewerMessage::HoverAt(p, _) => self.hovered = p,
            ViewerMessage::Select(p) => {
                self.selected = p.filter(|p| self.selected != Some(*p));
                let (name, note) = self.selected()?;
                return Some(Event::Picked {
                    name: name.into(),
                    note: note.into(),
                });
            }
        }
        None
    }

    /// The clock, only while it is needed.
    pub fn subscription(&self) -> Subscription<Msg> {
        if self.running {
            iced::window::frames().map(Msg::Tick)
        } else {
            Subscription::none()
        }
    }

    /// The model with its controls. Fills the space it is given.
    pub fn view<'a, M: Clone + 'a>(&'a self, wrap: fn(Msg) -> M) -> Element<'a, M> {
        let stage = shader_widget(Stage {
            scene: self.scene.clone(),
            scene_key: self.scene_key,
            shot: Shot::of(&self.sim, &self.scene, self.apart),
            moved: Arc::new(self.sim.poses().to_vec()),
            angles: (self.yaw, self.pitch, self.zoom),
            hovered: self.hovered,
            selected: self.selected,
            cut: self.cut && self.model().is_cut(),
            backdrop: self.backdrop,
        })
        .width(Length::Fill)
        .height(Length::Fill);
        let stage = Element::from(stage).map(Msg::Pointer);

        let mut over = row![self.heading(), Space::new().width(Length::Fill)]
            .spacing(16)
            .padding(18);
        if let Some(card) = self.card() {
            over = over.push(card);
        }
        let all = column![
            Stack::with_children([stage, over.into()])
                .width(Length::Fill)
                .height(Length::Fill),
            self.controls(),
        ];
        Element::from(all).map(wrap)
    }

    fn heading(&self) -> Element<'_, Msg> {
        let m = self.model();
        let mut c = column![text(&m.title).size(26).font(TITLE).color(PAPER)]
            .spacing(4)
            .max_width(430);
        if !m.note.is_empty() {
            c = c.push(text(&m.note).size(14).font(BODY).color(SOFT));
        }
        c.into()
    }

    /// What the picked part is and does.
    fn card(&self) -> Option<Element<'_, Msg>> {
        let i = self.selected?;
        let p = self.scene.parts.get(i)?;
        let mut c = column![row![
            text(&p.name).size(18).font(BOLD).color(INK),
            Space::new().width(Length::Fill),
            button(text("Close").size(13).font(BODY))
                .padding([3, 8])
                .style(quiet_on_paper)
                .on_press(Msg::Close),
        ]
        .align_y(Alignment::Center)]
        .spacing(8);
        if !p.description.is_empty() {
            c = c.push(text(&p.description).size(15).font(BODY).color(INK));
        }
        let mut buttons = row![button(text("Ask about this").size(14).font(BOLD))
            .padding([6, 12])
            .style(on_paper)
            .on_press(Msg::Ask)]
        .spacing(8);
        if let Some(speed) = self.sim.speed(i) {
            let speed = if self.sim.time() > 0.0 { speed } else { 0.0 };
            c = c.push(
                text(format!("Moving at {}", speed_words(speed)))
                    .size(14)
                    .font(BODY)
                    .color(MUTED),
            );
            buttons = buttons.push(
                button(text("Push it").size(14).font(BOLD))
                    .padding([6, 12])
                    .style(on_paper)
                    .on_press(Msg::Nudge),
            );
        }
        let card = container(c.push(buttons))
            .width(290)
            .padding(14)
            .style(|_| container::Style {
                background: Some(Background::Color(PAPER)),
                border: Border {
                    radius: 14.0.into(),
                    ..Border::default()
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.05, 0.45),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 20.0,
                },
                ..container::Style::default()
            });
        // Presses on the card stay on the card.
        Some(
            mouse_area(card)
                .on_press(Msg::Pointer(ViewerMessage::Hover(None)))
                .into(),
        )
    }

    fn controls(&self) -> Element<'_, Msg> {
        let m = self.model();
        let mut buttons = row![].spacing(8).align_y(Alignment::Center);
        if m.can_run() {
            buttons = buttons
                .push(
                    button(
                        text(if self.running { "Pause" } else { "Run" })
                            .size(16)
                            .font(BOLD)
                            .align_x(Alignment::Center)
                            .width(56),
                    )
                    .padding([8, 14])
                    .style(gold)
                    .on_press(Msg::Toggle),
                )
                .push(chip("Start again", false, Msg::Again))
                .push(chip("Slow motion", self.slow, Msg::Slow));
        }
        if m.is_cut() {
            buttons = buttons.push(chip("Cut open", self.cut, Msg::Cut));
        }
        buttons = buttons
            .push(Space::new().width(Length::Fill))
            .push(text("Pull apart").size(14).font(BODY).color(SOFT))
            .push(
                slider(0.0..=1.0, self.apart, Msg::Apart)
                    .step(0.01_f32)
                    .width(170)
                    .style(rail),
            );
        let mut bar = column![buttons].spacing(12);
        if !m.sliders.is_empty() {
            let mut knobs = row![].spacing(22);
            for (i, s) in m.sliders.iter().enumerate() {
                let step = (s.max - s.min) / 200.0;
                knobs = knobs.push(
                    column![
                        row![
                            text(&s.label).size(14).font(BODY).color(SOFT),
                            Space::new().width(Length::Fill),
                            text(amount(s.value, s.max - s.min, &s.unit))
                                .size(14)
                                .font(BOLD)
                                .color(PAPER),
                        ],
                        slider(s.min..=s.max, s.value, move |v| Msg::Slider(i, v))
                            .step(step)
                            .style(rail),
                    ]
                    .spacing(6)
                    .width(Length::FillPortion(1)),
                );
            }
            bar = bar.push(knobs);
        }
        container(bar)
            .width(Length::Fill)
            .padding(Padding::from([14, 18]))
            .style(|_| container::Style {
                background: Some(Background::Color(NIGHT)),
                ..container::Style::default()
            })
            .into()
    }
}

/// A slider's value with as many decimals as its range needs.
fn amount(v: f32, range: f32, unit: &str) -> String {
    let digits = match range {
        r if r >= 50.0 => 0,
        r if r >= 5.0 => 1,
        r if r >= 0.5 => 2,
        _ => 3,
    };
    let v = if v.abs() < 1e-6 { 0.0 } else { v };
    match unit {
        "" => format!("{v:.digits$}"),
        "deg" => format!("{v:.digits$}°"),
        "%" => format!("{v:.digits$}%"),
        "m/s2" => format!("{v:.digits$} m/s²"),
        u => format!("{v:.digits$} {u}"),
    }
}

fn speed_words(v: f32) -> String {
    if v < 0.0005 {
        "0 m/s".into()
    } else if v < 0.1 {
        format!("{:.1} cm/s", v * 100.0)
    } else {
        format!("{v:.2} m/s")
    }
}

// ---------------------------------------------------------------------------------------------
// The 3D stage
// ---------------------------------------------------------------------------------------------

/// How a made model is framed and lit at one moment. The snapshot tool uses it too, so a
/// picture and the app agree.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    pub pose: Pose,
    pub staging: Staging,
    /// How far the camera has followed the model.
    pub follow: glam::Vec3,
    /// A little room for things that move.
    room: f32,
}

impl Shot {
    pub fn of(sim: &Sim, scene: &Scene, apart: f32) -> Shot {
        let model = sim.model();
        let distance = scene.default_explode_distance() * 0.75;
        let mut staging = staging(scene, apart, distance);
        let still = scene.bounds();
        // The floor is the ground the model stands on. A model with no ground gets one a
        // little below it. Pulled apart, the floor sinks out of the way.
        let floor = match model.ground {
            Some(y) if y <= still.min.y + still.radius() * 0.3 => y,
            _ => still.min.y - still.radius() * 0.02,
        };
        let sunk = scene.bounds_at(apart, distance).min.y - still.radius() * 0.02;
        staging.ground_y = floor.min(if apart > 0.0 { sunk } else { floor });

        // Follow a thing that walks or flies away. With something still beside it to compare
        // with, let it get some way off first.
        let gone = sim.travelled();
        let leash = if model.moves.iter().any(|m| m.fixed || is_scenery(model, m)) {
            still.radius() * 0.35
        } else {
            0.0
        };
        let far = gone.length();
        let follow = if far > leash {
            gone * ((far - leash) / far)
        } else {
            glam::Vec3::ZERO
        };
        staging.centre += follow;
        staging.radius *= if model.can_run() { 1.25 } else { 1.05 };
        Shot {
            pose: Pose {
                explode: apart,
                distance,
                crank_deg: 0.0,
                running: true,
                cut: None,
            },
            staging,
            follow,
            room: if model.can_run() { 1.1 } else { 1.0 },
        }
    }

    pub fn camera(
        &self,
        scene: &Scene,
        (yaw, pitch, zoom): (f32, f32, f32),
        aspect: f32,
    ) -> OrbitCamera {
        let (t, d) = (self.pose.explode, self.pose.distance);
        let mut cam = fitted_camera(scene, t, d, yaw, pitch, zoom * self.room, aspect);
        cam.target += self.follow;
        cam
    }
}

/// A part that never moves by itself or with another.
fn is_scenery(model: &Model, m: &mnemo_3d::maker::Move) -> bool {
    let mut m = m;
    loop {
        if m.is_body() || m.link.is_some() {
            return false;
        }
        match m.parent {
            Some(p) => m = &model.moves[p],
            None => return true,
        }
    }
}

struct Stage {
    scene: Arc<Scene>,
    scene_key: u64,
    shot: Shot,
    moved: Arc<Vec<glam::Mat4>>,
    /// (yaw, pitch, zoom)
    angles: (f32, f32, f32),
    hovered: Option<usize>,
    selected: Option<usize>,
    cut: bool,
    backdrop: Backdrop,
}

impl Stage {
    fn camera(&self, bounds: Rectangle) -> OrbitCamera {
        let aspect = bounds.width.max(1.0) / bounds.height.max(1.0);
        self.shot.camera(&self.scene, self.angles, aspect)
    }

    fn pose(&self) -> Pose {
        Pose {
            cut: self.cut.then_some(CUT_PLANE),
            ..self.shot.pose
        }
    }

    fn pick(&self, bounds: Rectangle, p: iced::Point) -> Option<usize> {
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return None;
        }
        let ndc = glam::Vec2::new(
            2.0 * p.x / bounds.width - 1.0,
            1.0 - 2.0 * p.y / bounds.height,
        );
        let ray = self
            .camera(bounds)
            .ray_from_ndc(ndc, bounds.width / bounds.height);
        self.scene
            .pick_moved(&ray, &self.pose(), &self.moved)
            .map(|h| h.index)
    }
}

impl shader::Program<ViewerMessage> for Stage {
    type State = ViewerState;
    type Primitive = ModelPrimitive;

    fn update(
        &self,
        state: &mut ViewerState,
        event: &IcedEvent,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<ViewerMessage>> {
        pointer(state, event, bounds, cursor, false, |p| {
            self.pick(bounds, p)
        })
    }

    fn draw(&self, _: &ViewerState, _: mouse::Cursor, bounds: Rectangle) -> ModelPrimitive {
        let pose = self.pose();
        ModelPrimitive {
            parts: frame_parts_moved(&self.scene, &pose, &self.moved, self.hovered, self.selected),
            scene: self.scene.clone(),
            scene_key: self.scene_key,
            camera: self.camera(bounds),
            staging: self.shot.staging,
            cut: pose.cut,
            backdrop: self.backdrop,
        }
    }

    fn mouse_interaction(
        &self,
        state: &ViewerState,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> mouse::Interaction {
        state.interaction()
    }
}

#[derive(Debug)]
pub struct ModelPrimitive {
    scene: Arc<Scene>,
    scene_key: u64,
    camera: OrbitCamera,
    parts: Vec<PartDraw>,
    staging: Staging,
    cut: Option<(glam::Vec3, f32)>,
    backdrop: Backdrop,
}

/// Its own pipeline type, so a made model never takes the engine's or the palace's renderer.
pub struct ModelPipeline {
    renderer: SceneRenderer,
    /// (x, y, w, h) in physical pixels.
    viewport: (f32, f32, f32, f32),
}

impl shader::Pipeline for ModelPipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: SceneRenderer::new(device, format),
            viewport: (0.0, 0.0, 0.0, 0.0),
        }
    }
}

impl shader::Primitive for ModelPrimitive {
    type Pipeline = ModelPipeline;

    fn prepare(
        &self,
        pipeline: &mut ModelPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        if pipeline.renderer.scene_key() != Some(self.scene_key) {
            pipeline
                .renderer
                .set_scene(device, &self.scene, self.scene_key);
        }
        let scale = viewport.scale_factor();
        let (w, h) = (bounds.width * scale, bounds.height * scale);
        pipeline.viewport = (bounds.x * scale, bounds.y * scale, w, h);
        let frame = Frame {
            view: self.camera.view(),
            proj: self.camera.projection(w.max(1.0) / h.max(1.0)),
            eye: self.camera.eye(),
            parts: &self.parts,
            viewport_size: (w.round() as u32, h.round() as u32),
            scene_centre: self.staging.centre,
            scene_radius: self.staging.radius,
            ground_y: self.staging.ground_y,
            cut: self.cut,
            backdrop: self.backdrop,
        };
        pipeline.renderer.update(device, queue, &frame);
    }

    fn render(
        &self,
        pipeline: &ModelPipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        pipeline.renderer.render(
            encoder,
            target,
            pipeline.viewport,
            (clip.x, clip.y, clip.width, clip.height),
            None,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Looks
// ---------------------------------------------------------------------------------------------

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}
const NIGHT: Color = rgb(0x14, 0x17, 0x3a);
const DUSK: Color = rgb(0x2d, 0x2a, 0x6b);
const GOLD: Color = rgb(0xff, 0xc8, 0x3d);
const CYAN: Color = rgb(0x7c, 0xf0, 0xff);
const PAPER: Color = rgb(0xf6, 0xf7, 0xfc);
const INK: Color = rgb(0x1b, 0x1d, 0x3a);
const MUTED: Color = rgb(0x5c, 0x60, 0x84);
/// Secondary text on the night.
const SOFT: Color = rgb(0xc4, 0xc8, 0xe6);

const TITLE: Font = Font {
    weight: Weight::Semibold,
    ..Font::with_name("Pixelify Sans")
};
const BODY: Font = Font::with_name("Atkinson Hyperlegible Next");
const BOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::with_name("Atkinson Hyperlegible Next")
};

fn filled(fill: Color, ink: Color) -> button::Style {
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            radius: 10.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

fn gold(_: &Theme, s: button::Status) -> button::Style {
    let fill = match s {
        button::Status::Hovered => mix(GOLD, PAPER, 0.25),
        button::Status::Pressed => mix(GOLD, INK, 0.12),
        _ => GOLD,
    };
    filled(fill, INK)
}

fn quiet_on_paper(_: &Theme, s: button::Status) -> button::Style {
    let on = matches!(s, button::Status::Hovered | button::Status::Pressed);
    filled(if on { mix(PAPER, INK, 0.1) } else { PAPER }, MUTED)
}

fn on_paper(_: &Theme, s: button::Status) -> button::Style {
    let on = matches!(s, button::Status::Hovered | button::Status::Pressed);
    filled(mix(PAPER, INK, if on { 0.2 } else { 0.1 }), INK)
}

fn chip<'a>(label: &'a str, active: bool, msg: Msg) -> Element<'a, Msg> {
    button(
        text(label)
            .size(14)
            .font(BODY)
            .wrapping(text::Wrapping::None),
    )
    .padding([8, 12])
    .style(move |_: &Theme, s| {
        let on = matches!(s, button::Status::Hovered | button::Status::Pressed);
        if active {
            filled(if on { mix(CYAN, PAPER, 0.3) } else { CYAN }, INK)
        } else {
            filled(if on { mix(DUSK, PAPER, 0.15) } else { DUSK }, PAPER)
        }
    })
    .on_press(msg)
    .into()
}

fn rail(_: &Theme, s: slider::Status) -> slider::Style {
    let active = !matches!(s, slider::Status::Active);
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(CYAN),
                Background::Color(mix(DUSK, PAPER, 0.15)),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: if active { 9.0 } else { 8.0 },
            },
            background: Background::Color(PAPER),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemo_3d::maker::samples;

    fn view(text: &str) -> ModelView {
        ModelView::parse(text).unwrap()
    }

    #[test]
    fn runs_pauses_and_starts_again() {
        let mut v = view(samples::PENDULUM);
        let t = Instant::now();
        v.update(Msg::Tick(t));
        assert!(!v.is_running() && v.sim.time() == 0.0);
        v.update(Msg::Toggle);
        for i in 0..30 {
            v.update(Msg::Tick(t + iced::time::Duration::from_millis(i * 16)));
        }
        let gone = v.sim.time();
        assert!((gone - 0.464).abs() < 0.02, "{gone}");
        // Coming back after a pause does not jump.
        v.update(Msg::Toggle);
        v.update(Msg::Toggle);
        v.update(Msg::Tick(t + iced::time::Duration::from_secs(90)));
        assert_eq!(v.sim.time(), gone);
        v.update(Msg::Again);
        assert_eq!(v.sim.time(), 0.0);
    }

    #[test]
    fn a_slider_that_changes_the_shape_rebuilds_the_picture() {
        let mut v = view(samples::PENDULUM);
        let key = v.scene_key;
        v.update(Msg::Slider(1, 3.0));
        assert_eq!(v.scene_key, key, "gravity changes nothing you can see");
        v.update(Msg::Slider(0, 1.6));
        assert_ne!(v.scene_key, key);
        assert_eq!(v.model().sliders[0].value, 1.6);
        v.update(Msg::Slider(9, 1.0));
    }

    #[test]
    fn still_models_cannot_run_and_parts_can_be_asked_about() {
        let mut v = view(samples::CELL);
        v.update(Msg::Toggle);
        assert!(!v.is_running());
        assert_eq!(v.update(Msg::Ask), None);
        let i = v.model().part("Nucleus").unwrap();
        let e = v.update(Msg::Pointer(ViewerMessage::Select(Some(i))));
        assert!(matches!(e, Some(Event::Picked { name, .. }) if name == "Nucleus"));
        assert!(
            matches!(v.update(Msg::Ask), Some(Event::Ask { note, .. }) if note.contains("DNA"))
        );
        v.update(Msg::Nudge);
        assert!(!v.is_running());
    }

    #[test]
    fn picking_hits_parts_where_the_simulation_moved_them() {
        let mut v = view(samples::PENDULUM);
        for _ in 0..60 {
            v.sim.step(1.0 / 60.0);
        }
        let i = v.model().part("Weight").unwrap();
        let shot = Shot::of(&v.sim, &v.scene, 0.0);
        let at = v.sim.pose(i).w_axis.truncate();
        let ray = mnemo_3d::Ray {
            origin: at + glam::Vec3::Z * 50.0,
            dir: -glam::Vec3::Z,
        };
        let hit = v.scene.pick_moved(&ray, &shot.pose, v.sim.poses()).unwrap();
        assert_eq!(hit.index, i);
        // Where it was drawn there is nothing of it now.
        let rest = v.scene.parts[i].rest.w_axis.truncate();
        assert!(rest.distance(at) > 1.0);
    }

    #[test]
    fn values_read_well() {
        assert_eq!(amount(9.81, 24.0, "m/s2"), "9.8 m/s²");
        assert_eq!(amount(-0.0, 40.0, "deg"), "0.0°");
        assert_eq!(speed_words(0.034), "3.4 cm/s");
    }
}
