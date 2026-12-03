//! iced `shader` widget: draws the scene and turns mouse input into viewer messages
//! (drag = orbit, scroll = explode, Cmd/Ctrl+scroll = zoom, hover = highlight, click = select).

use std::sync::Arc;

use glam::{Vec2, Vec3};
use iced::mouse;
use iced::widget::shader::{self, Viewport};
use iced::{keyboard, wgpu, Event, Rectangle};
use mnemo_3d::{OrbitCamera, Scene};

use crate::renderer::{frame_parts, staging, Frame, PartDraw, SceneRenderer, Staging};

/// Pixels of drag before a press counts as an orbit instead of a click.
const CLICK_SLOP: f32 = 4.0;

#[derive(Debug, Clone)]
pub enum ViewerMessage {
    Orbit(Vec2),
    /// Change of explode amount (already scaled; positive pulls apart).
    ExplodeBy(f32),
    /// Zoom factor, > 1 zooms out.
    ZoomBy(f32),
    Hover(Option<usize>),
    Select(Option<usize>),
}

/// Everything the viewer needs for one frame. Cheap to build every `view()` call.
pub struct Viewer {
    pub scene: Arc<Scene>,
    pub scene_key: u64,
    pub camera: OrbitCamera,
    pub explode: f32,
    pub distance: f32,
    pub hovered: Option<usize>,
    pub selected: Option<usize>,
}

#[derive(Default)]
pub struct ViewerState {
    dragging: bool,
    last: Option<iced::Point>,
    travelled: f32,
    hovered: Option<usize>,
    zoom_modifier: bool,
}

impl Viewer {
    fn pick_at(&self, bounds: Rectangle, pos_in_bounds: iced::Point) -> Option<usize> {
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return None;
        }
        let ndc = Vec2::new(
            2.0 * pos_in_bounds.x / bounds.width - 1.0,
            1.0 - 2.0 * pos_in_bounds.y / bounds.height,
        );
        let ray = self.camera.ray_from_ndc(ndc, bounds.width / bounds.height);
        self.scene
            .pick(&ray, self.explode, self.distance)
            .map(|h| h.index)
    }
}

impl shader::Program<ViewerMessage> for Viewer {
    type State = ViewerState;
    type Primitive = ScenePrimitive;

    fn update(
        &self,
        state: &mut ViewerState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<ViewerMessage>> {
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.zoom_modifier = m.command() || m.control();
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging {
                    let last = state.last.replace(*position).unwrap_or(*position);
                    let delta = Vec2::new(position.x - last.x, position.y - last.y);
                    state.travelled += delta.length();
                    return Some(
                        shader::Action::publish(ViewerMessage::Orbit(delta)).and_capture(),
                    );
                }
                let hovered = cursor
                    .position_in(bounds)
                    .and_then(|p| self.pick_at(bounds, p));
                if hovered != state.hovered {
                    state.hovered = hovered;
                    return Some(shader::Action::publish(ViewerMessage::Hover(hovered)));
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                cursor.position_in(bounds)?;
                state.dragging = true;
                state.travelled = 0.0;
                state.last = cursor.position();
                Some(shader::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                state.last = None;
                if state.travelled < CLICK_SLOP {
                    let hit = cursor
                        .position_in(bounds)
                        .and_then(|p| self.pick_at(bounds, p));
                    return Some(shader::Action::publish(ViewerMessage::Select(hit)).and_capture());
                }
                Some(shader::Action::capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                cursor.position_in(bounds)?;
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y * 0.06,
                    mouse::ScrollDelta::Pixels { y, .. } => *y * 0.002,
                };
                let msg = if state.zoom_modifier {
                    ViewerMessage::ZoomBy((1.0 - dy * 4.0).clamp(0.5, 2.0))
                } else {
                    ViewerMessage::ExplodeBy(dy)
                };
                Some(shader::Action::publish(msg).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &ViewerState,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> ScenePrimitive {
        let parts = frame_parts(
            &self.scene,
            self.explode,
            self.distance,
            self.hovered,
            self.selected,
        );
        let staging = staging(&self.scene, self.explode, self.distance);
        ScenePrimitive {
            scene: self.scene.clone(),
            scene_key: self.scene_key,
            camera: self.camera,
            parts,
            staging,
        }
    }

    fn mouse_interaction(
        &self,
        state: &ViewerState,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if state.hovered.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Grab
        }
    }
}

#[derive(Debug)]
pub struct ScenePrimitive {
    scene: Arc<Scene>,
    scene_key: u64,
    camera: OrbitCamera,
    parts: Vec<PartDraw>,
    staging: Staging,
}

pub struct ViewerPipeline {
    renderer: SceneRenderer,
    /// (x, y, w, h) of the widget in physical pixels, set in `prepare`, used in `render`.
    viewport: (f32, f32, f32, f32),
}

impl shader::Pipeline for ViewerPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: SceneRenderer::new(device, format),
            viewport: (0.0, 0.0, 0.0, 0.0),
        }
    }
}

impl shader::Primitive for ScenePrimitive {
    type Pipeline = ViewerPipeline;

    fn prepare(
        &self,
        pipeline: &mut ViewerPipeline,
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
        };
        pipeline.renderer.update(device, queue, &frame);
    }

    fn render(
        &self,
        pipeline: &ViewerPipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        pipeline.renderer.render(
            encoder,
            target,
            pipeline.viewport,
            (
                clip_bounds.x,
                clip_bounds.y,
                clip_bounds.width,
                clip_bounds.height,
            ),
            None,
        );
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn is<T: Send + Sync>() {}
    is::<ViewerPipeline>();
    let _ = Vec3::ZERO;
}
