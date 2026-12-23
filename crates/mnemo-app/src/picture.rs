//! Showing a lesson's pictures in the window: a frame of an animation or a scene (a list of
//! [`Shape`]s, made by `mnemo-lesson`) drawn on an iced canvas, and what the pointer is on.

use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::{Pixels, Point, Rectangle, Renderer, Size, Theme};

use crate::animations::{self, Animation, Geom, Paint, Shape, DESIGN_SIZE};
use crate::scenes::Scene;

const W: f32 = DESIGN_SIZE.0;
const H: f32 = DESIGN_SIZE.1;

/// Canvas programs for a lesson's moving pictures.
pub trait Drawn {
    /// The program that draws this at `t` seconds.
    fn diagram(&self, t: f32) -> Diagram;
}

impl Drawn for Animation {
    fn diagram(&self, t: f32) -> Diagram {
        Diagram {
            shapes: animations::frame(*self, t),
        }
    }
}

impl Drawn for Scene {
    fn diagram(&self, t: f32) -> Diagram {
        Diagram {
            shapes: self.frame(t),
        }
    }
}

/// An animation on the finer grid, for showing it large. (Named animations loop freely:
/// they have no beats to hold.)
pub fn board_diagram(anim: Animation, t: f32) -> Diagram {
    Diagram {
        shapes: animations::frame_on(anim, t, crate::pixel::BOARD_COLS),
    }
}

/// A scene for the board: on the finer pixel grid, with a ring round the thing under the
/// pointer. A click on a thing publishes `on_ask` of its label.
pub fn board<'a, Message>(
    scene: &Scene,
    t: f32,
    on_ask: impl Fn(String) -> Message + 'a,
) -> AskDiagram<'a, Message> {
    AskDiagram {
        shapes: scene.board_frame(t),
        things: scene.things_at(t),
        on_ask: Box::new(on_ask),
    }
}

/// The canvas program for one frame of an animation or a scene: draws its shapes scaled to
/// fit and centred.
pub struct Diagram {
    pub shapes: Vec<Shape>,
}

impl<Message> canvas::Program<Message> for Diagram {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![paint(renderer, bounds.size(), &[&self.shapes])]
    }
}

/// How the 320 × 200 box sits in a widget of `size`: its scale, and its top left corner.
/// Everything that draws or reads a picture's coordinates goes through this.
fn placed(size: Size) -> (f32, (f32, f32)) {
    let s = (size.width / W).min(size.height / H);
    (s, ((size.width - W * s) / 2.0, (size.height - H * s) / 2.0))
}

/// Where `pointer` is in a picture's own 320 × 200 coordinates, when the picture is drawn
/// in a widget at `bounds` (both in window coordinates). `None` beside the picture.
pub fn design_point(bounds: Rectangle, pointer: Point) -> Option<(f32, f32)> {
    let (s, (ox, oy)) = placed(bounds.size());
    if !(s.is_finite() && s > 0.0) {
        return None;
    }
    let x = (pointer.x - bounds.x - ox) / s;
    let y = (pointer.y - bounds.y - oy) / s;
    ((0.0..=W).contains(&x) && (0.0..=H).contains(&y)).then_some((x, y))
}

/// Where a point of the picture is in the window: the opposite of [`design_point`].
pub fn window_point(bounds: Rectangle, (x, y): (f32, f32)) -> Point {
    let (s, (ox, oy)) = placed(bounds.size());
    Point::new(bounds.x + ox + x * s, bounds.y + oy + y * s)
}

/// Draws lists of shapes, one on top of the other, scaled to fit `size` and centred.
fn paint(renderer: &Renderer, size: Size, layers: &[&[Shape]]) -> Geometry {
    let mut frame = Frame::new(renderer, size);
    let (s, (ox, oy)) = placed(size);
    let pt = |(x, y): (f32, f32)| Point::new(ox + x * s, oy + y * s);
    for shape in layers.iter().flat_map(|l| l.iter()).cloned() {
        match shape {
            Shape::Path { geom, paint, color } => {
                let path = match geom {
                    Geom::Poly { pts, closed } => Path::new(|b| {
                        for (i, &p) in pts.iter().enumerate() {
                            if i == 0 {
                                b.move_to(pt(p));
                            } else {
                                b.line_to(pt(p));
                            }
                        }
                        if closed {
                            b.close();
                        }
                    }),
                    Geom::Circle { c, r } => Path::circle(pt(c), r * s),
                    Geom::Rect {
                        x,
                        y,
                        w,
                        h,
                        radius: 0.0,
                    } => {
                        // A pixel of the picture: its edges go to half points, so that
                        // neighbours meet exactly and look sharp.
                        let snap = |v: f32| (v * 2.0).round() / 2.0;
                        let (a, b) = (pt((x, y)), pt((x + w, y + h)));
                        let a = Point::new(snap(a.x), snap(a.y));
                        Path::rectangle(a, Size::new(snap(b.x) - a.x, snap(b.y) - a.y))
                    }
                    Geom::Rect { x, y, w, h, radius } => Path::rounded_rectangle(
                        pt((x, y)),
                        Size::new(w * s, h * s),
                        (radius * s).into(),
                    ),
                };
                match paint {
                    Paint::Fill => frame.fill(&path, color),
                    Paint::Stroke { width, dashed } => {
                        let mut st = Stroke::default()
                            .with_width((width * s).max(1.0))
                            .with_color(color)
                            .with_line_cap(canvas::LineCap::Round)
                            .with_line_join(canvas::LineJoin::Round);
                        if dashed {
                            st.line_dash = LineDash {
                                segments: &[4.0, 4.0],
                                offset: 0,
                            };
                        }
                        frame.stroke(&path, st);
                    }
                }
            }
            Shape::Text {
                at,
                text,
                size,
                color,
                centred,
            } => frame.fill_text(Text {
                content: text,
                position: pt(at),
                color,
                size: Pixels((size * s).max(9.0)),
                font: crate::LABELS,
                align_x: if centred {
                    iced::widget::text::Alignment::Center
                } else {
                    iced::widget::text::Alignment::Left
                },
                align_y: alignment::Vertical::Center,
                ..Text::default()
            }),
        }
    }
    frame.into_geometry()
}

/// A picture whose labelled things can be pointed at: the one under the pointer gets a soft
/// ring and a hand cursor, and a click publishes a message with its label. Clicks on
/// anything else are left for the widgets around it. Made by
/// [`board`].
pub struct AskDiagram<'a, Message> {
    pub shapes: Vec<Shape>,
    pub things: Vec<crate::scenes::Thing>,
    pub on_ask: Box<dyn Fn(String) -> Message + 'a>,
}

impl<Message> AskDiagram<'_, Message> {
    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<&crate::scenes::Thing> {
        let at = design_point(bounds, cursor.position_over(bounds)?)?;
        crate::scenes::pick(&self.things, at)
    }
}

impl<Message> canvas::Program<Message> for AskDiagram<'_, Message> {
    /// The label of the thing under the pointer, to redraw only when it changes.
    type State = Option<String>;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let thing = self.under(bounds, cursor)?;
                Some(canvas::Action::publish((self.on_ask)(thing.label.clone())).and_capture())
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let now = self.under(bounds, cursor).map(|t| t.label.clone());
                (now != *state).then(|| {
                    *state = now;
                    canvas::Action::request_redraw()
                })
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let ring = self
            .under(bounds, cursor)
            .map(crate::scenes::ring)
            .unwrap_or_default();
        vec![paint(renderer, bounds.size(), &[&self.shapes, &ring])]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.under(bounds, cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_maps_to_the_picture_it_is_over() {
        // The board: wider than 320:200, so the picture is centred with room at the sides.
        let board = Rectangle::new(Point::new(40.0, 20.0), Size::new(1000.0, 500.0));
        assert_eq!(
            design_point(board, Point::new(540.0, 270.0)),
            Some((160.0, 100.0))
        );
        assert_eq!(design_point(board, Point::new(60.0, 270.0)), None, "beside");
        assert_eq!(design_point(board, Point::new(540.0, 10.0)), None, "above");
        let p = window_point(board, (32.0, 150.0));
        let (x, y) = design_point(board, p).unwrap();
        assert!((x - 32.0).abs() < 0.01 && (y - 150.0).abs() < 0.01);
        let none = Rectangle::new(Point::ORIGIN, Size::ZERO);
        assert_eq!(design_point(none, Point::ORIGIN), None);
    }

    #[test]
    fn a_click_asks_about_the_thing_under_it() {
        use iced::widget::canvas::Program;
        let scene = crate::scenes::sample("photosynthesis").unwrap();
        let board = board(&scene, 0.5, |label| label);
        let bounds = Rectangle::new(Point::new(30.0, 10.0), Size::new(960.0, 600.0));
        let press = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let mut state = None;
        let mut click = |at| {
            let cursor = mouse::Cursor::Available(window_point(bounds, at));
            let hand = board.mouse_interaction(&state, bounds, cursor);
            let asked = board
                .update(&mut state, &press, bounds, cursor)
                .and_then(|a| a.into_inner().0);
            (asked, hand)
        };
        let (asked, hand) = click((165.0, 100.0));
        assert_eq!(asked.as_deref(), Some("Leaf"));
        assert_eq!(hand, mouse::Interaction::Pointer);
        let (asked, hand) = click((230.0, 30.0));
        assert_eq!(asked, None);
        assert_ne!(hand, mouse::Interaction::Pointer);
    }
}
