//! The mind map panel: a subject's ideas laid out by what builds on what
//! (`mnemo_core::idea_map`), coloured by how well each is known. Scroll to zoom, drag to
//! move, click an idea to ask about it or open its page.

use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::widget::{button, canvas as canvas_widget, column, container, row, text};
use iced::{
    Alignment, Color, Element, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme,
    Vector,
};
use mnemo_core::idea_map::{self, Map};
use mnemo_core::mastery::Status;

use crate::ui::{self, BORDER, FAINT, MUTED, TEXT};
use crate::{App, Message};

const NODE_W: f32 = 168.0;
const NODE_H: f32 = 44.0;
const GAP_X: f32 = 64.0;
const GAP_Y: f32 = 18.0;

fn fill(s: Option<Status>) -> Color {
    match s {
        Some(Status::Mastered) => Color::from_rgb8(0x3a, 0x5c, 0x4c),
        Some(Status::Solid) => Color::from_rgb8(0x2d, 0x42, 0x39),
        Some(Status::Landed) => Color::from_rgb8(0x25, 0x2e, 0x2b),
        Some(Status::Shaky) => Color::from_rgb8(0x3a, 0x33, 0x26),
        Some(Status::Learning) => ui::CARD,
        None => ui::BG,
    }
}

fn edge(s: Option<Status>) -> Color {
    match s {
        Some(Status::Mastered) => ui::OK,
        Some(Status::Solid) | Some(Status::Landed) => ui::OK,
        Some(Status::Shaky) => ui::BUSY,
        Some(Status::Learning) => MUTED,
        None => FAINT,
    }
}

fn status_words(s: Option<Status>) -> &'static str {
    s.map_or("Not taught yet", Status::label)
}

/// The panel: subject chips, the map, and what to do with the idea picked.
pub fn panel(app: &App) -> Element<'_, Message> {
    let subjects = app.concepts.subjects();
    let mut chips = row![chip("All ideas", app.map_subject.is_none(), None)].spacing(6);
    for s in subjects.iter().take(8) {
        let on = app
            .map_subject
            .as_deref()
            .is_some_and(|m| m.eq_ignore_ascii_case(s));
        chips = chips.push(chip(s, on, Some(s.to_string())));
    }
    let map = idea_map::build(&app.concepts, app.map_subject.as_deref());
    let body: Element<'_, Message> = if map.nodes.is_empty() {
        container(
            text("Ideas show here once Mnemo has taught some. Each lesson names what it builds on, and the map links them.")
                .size(14)
                .color(MUTED),
        )
        .padding(24)
        .into()
    } else {
        canvas_widget(MapView {
            map,
            picked: app.map_pick.clone(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };
    let mut col = column![
        row![chips].wrap(),
        text("Foundations on the left, what builds on them to the right. Scroll to zoom, drag to move, click an idea.")
            .size(12)
            .color(FAINT),
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(ui::BG.into()),
                border: iced::Border {
                    color: BORDER,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..container::Style::default()
            }),
    ]
    .spacing(10);
    if let Some(name) = &app.map_pick {
        let status = app.concepts.get(name).map(|c| c.status());
        let mut bar = row![
            text(name.clone())
                .size(14)
                .font(Font {
                    weight: iced::font::Weight::Semibold,
                    ..ui::BODY
                })
                .width(Length::Fill),
            text(status_words(status)).size(12).color(MUTED),
            button(text("Ask about it").size(12))
                .padding([4, 12])
                .style(ui::chip)
                .on_press_maybe(
                    (!app.conversation.is_streaming()).then(|| Message::MapAsk(name.clone()))
                ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if status.is_some() {
            bar = bar.push(
                button(text("Its page").size(12))
                    .padding([4, 12])
                    .style(ui::chip)
                    .on_press(Message::IdeaPage(name.clone())),
            );
        }
        col = col.push(container(bar).padding([8, 12]).style(ui::editor_panel));
    }
    container(col).padding(16).into()
}

fn chip(label: &str, on: bool, subject: Option<String>) -> Element<'_, Message> {
    button(text(label.to_string()).size(12))
        .padding([3, 10])
        .style(move |t: &Theme, st| {
            if on {
                ui::pill(true)(t, st)
            } else {
                ui::chip(t, st)
            }
        })
        .on_press(Message::MapSubject(subject))
        .into()
}

struct MapView {
    map: Map,
    picked: Option<String>,
}

/// Zoom and pan, kept by the canvas between frames.
#[derive(Debug, Clone, Copy)]
pub struct View {
    zoom: f32,
    pan: Vector,
    drag: Option<(Point, Vector)>,
    moved: bool,
}

impl Default for View {
    fn default() -> Self {
        View {
            zoom: 1.0,
            pan: Vector::new(0.0, 0.0),
            drag: None,
            moved: false,
        }
    }
}

impl MapView {
    fn size(&self) -> Size {
        let layers = self.map.layers().max(1) as f32;
        let tall = self.map.tallest().max(1) as f32;
        Size::new(
            layers * NODE_W + (layers - 1.0) * GAP_X,
            tall * NODE_H + (tall - 1.0) * GAP_Y,
        )
    }

    /// Node `i`'s box in map space (columns centred vertically).
    fn rect(&self, i: usize) -> Rectangle {
        let n = &self.map.nodes[i];
        let in_layer = self.map.nodes.iter().filter(|m| m.layer == n.layer).count() as f32;
        let column_h = in_layer * NODE_H + (in_layer - 1.0).max(0.0) * GAP_Y;
        let top = (self.size().height - column_h) / 2.0;
        Rectangle::new(
            Point::new(
                n.layer as f32 * (NODE_W + GAP_X),
                top + n.row as f32 * (NODE_H + GAP_Y),
            ),
            Size::new(NODE_W, NODE_H),
        )
    }

    /// The scale and offset that fit the whole map in `bounds`, before the learner's zoom.
    fn fit(&self, bounds: Rectangle) -> (f32, Vector) {
        let s = self.size();
        let scale = ((bounds.width - 40.0) / s.width)
            .min((bounds.height - 40.0) / s.height)
            .clamp(0.3, 1.2);
        (
            scale,
            Vector::new(
                (bounds.width - s.width * scale) / 2.0,
                (bounds.height - s.height * scale) / 2.0,
            ),
        )
    }

    fn to_screen(&self, view: &View, bounds: Rectangle) -> (f32, Vector) {
        let (scale, offset) = self.fit(bounds);
        (scale * view.zoom, offset + view.pan)
    }

    fn hit(&self, view: &View, bounds: Rectangle, at: Point) -> Option<usize> {
        let (s, o) = self.to_screen(view, bounds);
        let p = Point::new((at.x - o.x) / s, (at.y - o.y) / s);
        (0..self.map.nodes.len()).find(|&i| self.rect(i).contains(p))
    }
}

impl canvas::Program<Message> for MapView {
    type State = View;

    fn update(
        &self,
        view: &mut View,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let at = cursor.position_in(bounds);
        match event {
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = at?;
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                let old = view.zoom;
                view.zoom = (view.zoom * (1.0 + dy * 0.12)).clamp(0.4, 3.0);
                // Zoom about the pointer: the idea under it stays under it.
                let k = view.zoom / old;
                let (_, fit) = self.fit(bounds);
                let base = Vector::new(at.x, at.y) - fit;
                view.pan = base - (base - view.pan) * k;
                Some(canvas::Action::request_redraw().and_capture())
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = at?;
                view.drag = Some((at, view.pan));
                view.moved = false;
                Some(canvas::Action::request_redraw().and_capture())
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (start, pan) = view.drag?;
                let at = cursor.position_in(bounds).unwrap_or(start);
                let d = at - start;
                if d.x.abs() + d.y.abs() > 4.0 {
                    view.moved = true;
                }
                view.pan = pan + d;
                Some(canvas::Action::request_redraw())
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                view.drag?;
                view.drag = None;
                if view.moved {
                    return Some(canvas::Action::request_redraw());
                }
                let picked = at.and_then(|p| self.hit(view, bounds, p));
                Some(canvas::Action::publish(Message::MapPick(
                    picked.map(|i| self.map.nodes[i].name.clone()),
                )))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        view: &View,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (s, o) = self.to_screen(view, bounds);
        let screen = |r: Rectangle| {
            Rectangle::new(
                Point::new(r.x * s + o.x, r.y * s + o.y),
                Size::new(r.width * s, r.height * s),
            )
        };
        let hover = cursor
            .position_in(bounds)
            .and_then(|p| self.hit(view, bounds, p));
        // Links: from the right edge of a foundation to the left edge of what builds on it.
        for &(p, c) in &self.map.edges {
            let (a, b) = (screen(self.rect(p)), screen(self.rect(c)));
            let from = Point::new(a.x + a.width, a.y + a.height / 2.0);
            let to = Point::new(b.x, b.y + b.height / 2.0);
            let mid = (from.x + to.x) / 2.0;
            let path = Path::new(|pb| {
                pb.move_to(from);
                pb.bezier_curve_to(Point::new(mid, from.y), Point::new(mid, to.y), to);
            });
            let lit = hover == Some(p) || hover == Some(c);
            frame.stroke(
                &path,
                Stroke::default()
                    .with_width(if lit { 2.0 } else { 1.2 })
                    .with_color(if lit { TEXT } else { FAINT }),
            );
            frame.fill(
                &Path::circle(to, 2.5 * s.max(0.6)),
                if lit { TEXT } else { FAINT },
            );
        }
        for (i, n) in self.map.nodes.iter().enumerate() {
            let r = screen(self.rect(i));
            let picked = self
                .picked
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(&n.name));
            let shape = Path::rounded_rectangle(r.position(), r.size(), (8.0 * s).into());
            frame.fill(&shape, fill(n.status));
            let mut st = Stroke::default()
                .with_width(if picked || hover == Some(i) { 2.5 } else { 1.2 })
                .with_color(if picked { TEXT } else { edge(n.status) });
            if n.status.is_none() {
                st.line_dash = canvas::LineDash {
                    segments: &[4.0, 3.0],
                    offset: 0,
                };
            }
            frame.stroke(&shape, st);
            let size = (12.5 * s).clamp(8.0, 18.0);
            // Two lines at most, cut to what fits.
            let per_line = ((NODE_W - 16.0) / 6.6) as usize;
            let mut lines: Vec<String> = Vec::new();
            let mut line = String::new();
            for w in n.name.split_whitespace() {
                if !line.is_empty() && line.chars().count() + 1 + w.chars().count() > per_line {
                    lines.push(std::mem::take(&mut line));
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(w);
            }
            lines.push(line);
            if lines.len() > 2 {
                lines.truncate(2);
                lines[1].push('…');
            }
            let lh = size * 1.25;
            let first = r.y + r.height / 2.0 - lh * (lines.len() as f32 - 1.0) / 2.0;
            for (k, l) in lines.into_iter().enumerate() {
                frame.fill_text(Text {
                    font: crate::ui::BODY,
                    content: l,
                    position: Point::new(r.x + r.width / 2.0, first + k as f32 * lh),
                    color: if n.status.is_none() { MUTED } else { TEXT },
                    size: Pixels(size),
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                });
            }
        }
        // The legend, in the corner.
        let mut x = 12.0;
        for (label, st) in [
            ("Not taught", None),
            ("Learning", Some(Status::Learning)),
            ("Shaky", Some(Status::Shaky)),
            ("Landed", Some(Status::Landed)),
            ("Solid", Some(Status::Solid)),
            ("Mastered", Some(Status::Mastered)),
        ] {
            let sq = Path::rounded_rectangle(
                Point::new(x, bounds.height - 22.0),
                Size::new(12.0, 12.0),
                3.0.into(),
            );
            frame.fill(&sq, fill(st));
            frame.stroke(&sq, Stroke::default().with_width(1.0).with_color(edge(st)));
            frame.fill_text(Text {
                font: crate::ui::BODY,
                content: label.to_string(),
                position: Point::new(x + 17.0, bounds.height - 16.0),
                color: MUTED,
                size: Pixels(11.0),
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
            x += 28.0 + label.len() as f32 * 6.4;
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        view: &View,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if view.drag.is_some() && view.moved {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(bounds) {
            Some(p) if self.hit(view, bounds, p).is_some() => mouse::Interaction::Pointer,
            Some(_) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }
}
