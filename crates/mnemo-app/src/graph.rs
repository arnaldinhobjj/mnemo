//! A reply's graph (the `plot` block): curves drawn on a canvas with their names written on
//! them, sliders to move them, and a box to type a function of one's own (a small graphing
//! calculator). Pointing at the graph reads off x and y.

use iced::alignment;
use iced::font::Weight;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::widget::{button, canvas as canvas_widget, container, row, text, text_input};
use iced::widget::{Column, Space};
use iced::{Alignment, Color, Element, Font, Length, Pixels, Point, Rectangle, Renderer, Theme};
use mnemo_core::plot::Plot;

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::Message;

/// One graph's controls in the chat: the slider values and the function being typed.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub values: Vec<f64>,
    pub draft: String,
    pub error: Option<String>,
}

/// The id of a graph's function box, to keep the cursor in it after Plot.
pub fn input_id(msg: usize, block: usize) -> String {
    format!("graph-input-{msg}-{block}")
}

/// The colours of the curves, in order (the code colours: distinct on paper).
const CURVES: [Color; 4] = [
    ui::CODE_FUNCTION,
    ui::CODE_VARIABLE,
    ui::CODE_TYPE,
    ui::CODE_KEYWORD,
];

fn curve_colour(i: usize) -> Color {
    CURVES[i % CURVES.len()]
}

/// The graph card for block `block` of message `msg`.
pub fn card<'a>(
    plot: &'a Plot,
    state: Option<&'a State>,
    msg: usize,
    block: usize,
) -> Element<'a, Message> {
    let values: Vec<f64> = plot
        .sliders
        .iter()
        .enumerate()
        .map(|(k, s)| {
            state
                .and_then(|st| st.values.get(k).copied())
                .unwrap_or(s.value)
        })
        .collect();
    let mut col = Column::new().spacing(10);
    let title = if plot.title.is_empty() {
        "Graph"
    } else {
        plot.title.as_str()
    };
    col = col.push(text(title).size(14).font(Font {
        weight: Weight::Semibold,
        ..ui::BODY
    }));
    col = col.push(
        canvas_widget(Graph {
            plot: plot.clone(),
            values: values.clone(),
        })
        .width(Length::Fill)
        .height(Length::Fill),
    );
    // The curves, each removable.
    if !plot.curves.is_empty() {
        let mut chips = row![].spacing(6).align_y(Alignment::Center);
        for (k, c) in plot.curves.iter().enumerate() {
            chips = chips.push(
                container(
                    row![
                        container(Space::new().width(10).height(3)).style(move |_: &Theme| {
                            container::Style {
                                background: Some(curve_colour(k).into()),
                                ..container::Style::default()
                            }
                        }),
                        text(format!("y = {}", c.text)).size(12).color(TEXT),
                        button(icon(&ui::CLOSE, 10.0, MUTED))
                            .padding(2)
                            .style(ui::icon_button)
                            .on_press(Message::PlotRemove(msg, block, k)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([2, 8])
                .style(ui::editor_panel),
            );
        }
        col = col.push(row![chips].wrap());
    }
    for (k, s) in plot.sliders.iter().enumerate() {
        let v = values[k];
        col = col.push(
            row![
                text(format!("{} = {}", s.name, short(v)))
                    .size(13)
                    .width(Length::Fixed(80.0)),
                text(short(s.min)).size(11).color(FAINT),
                iced::widget::slider(s.min..=s.max, v, move |v| {
                    Message::PlotSlide(msg, block, k, v)
                })
                .step(step_for((s.max - s.min) * 8.0 / 60.0))
                .style(ui::slider),
                text(short(s.max)).size(11).color(FAINT),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let draft = state.map(|s| s.draft.as_str()).unwrap_or_default();
    let full = plot.curves.len() >= mnemo_core::plot::MAX_CURVES;
    col = col.push(
        row![
            text_input(
                if full {
                    "This graph is full: remove a curve first"
                } else {
                    "Add a function, such as y = x^2 - 3"
                },
                draft
            )
            .on_input_maybe((!full).then_some(move |s| Message::PlotDraft(msg, block, s)))
            .id(input_id(msg, block))
            .on_submit(Message::PlotAdd(msg, block))
            .padding([6, 10])
            .size(13)
            .style(ui::filter_input),
            button(text("Plot").size(12))
                .padding([4, 12])
                .style(ui::chip)
                .on_press_maybe(
                    (!draft.trim().is_empty() && !full).then_some(Message::PlotAdd(msg, block))
                ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    if let Some(e) = state.and_then(|s| s.error.as_ref()) {
        col = col.push(text(e.clone()).size(12).color(ui::BAD));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// A number short enough for a label: "2", "0.5", "-1.25".
fn short(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    let s = format!("{r:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

/// A tidy step for grid lines: 1, 2 or 5 times a power of ten, about `span / 8`.
fn step_for(span: f64) -> f64 {
    let raw = span / 8.0;
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    mag * if n < 1.5 {
        1.0
    } else if n < 3.5 {
        2.0
    } else if n < 7.5 {
        5.0
    } else {
        10.0
    }
}

struct Graph {
    plot: Plot,
    values: Vec<f64>,
}

impl<Message> canvas::Program<Message> for Graph {
    /// Whether the pointer was over the graph at the last move.
    type State = bool;

    /// Pointing moves the read-out, so a move over the graph (or off it) redraws it.
    fn update(
        &self,
        over: &mut bool,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let now = cursor.is_over(bounds);
        match event {
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)
                if now || *over =>
            {
                *over = now;
                Some(canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &bool,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (left, right, top, bottom) = (34.0f32, 10.0f32, 8.0f32, 20.0f32);
        let (w, h) = (bounds.width - left - right, bounds.height - top - bottom);
        if w < 20.0 || h < 20.0 {
            return vec![frame.into_geometry()];
        }
        let (x0, x1) = self.plot.x;
        let (y0, y1) = self.plot.y_range(&self.values);
        let px = |x: f64| left + ((x - x0) / (x1 - x0)) as f32 * w;
        let py = |y: f64| top + ((y1 - y) / (y1 - y0)) as f32 * h;
        let label = |frame: &mut Frame, at: Point, s: String, colour: Color, centred: bool| {
            frame.fill_text(Text {
                content: s,
                position: at,
                color: colour,
                size: Pixels(11.0),
                font: ui::BODY,
                align_x: if centred {
                    iced::widget::text::Alignment::Center
                } else {
                    iced::widget::text::Alignment::Left
                },
                align_y: alignment::Vertical::Center,
                ..Text::default()
            })
        };

        // Grid and the numbers along the edges.
        let grid = Stroke::default().with_width(1.0).with_color(ui::GUIDE);
        let sx = step_for(x1 - x0);
        let mut x = (x0 / sx).ceil() * sx;
        while x <= x1 + 1e-9 {
            let p = px(x);
            frame.stroke(
                &Path::line(Point::new(p, top), Point::new(p, top + h)),
                grid,
            );
            label(
                &mut frame,
                Point::new(p, top + h + 10.0),
                short(x),
                FAINT,
                true,
            );
            x += sx;
        }
        let sy = step_for(y1 - y0);
        let mut y = (y0 / sy).ceil() * sy;
        while y <= y1 + 1e-9 {
            let p = py(y);
            frame.stroke(
                &Path::line(Point::new(left, p), Point::new(left + w, p)),
                grid,
            );
            frame.fill_text(Text {
                font: crate::ui::BODY,
                content: short(y),
                position: Point::new(left - 4.0, p),
                color: FAINT,
                size: Pixels(11.0),
                align_x: iced::widget::text::Alignment::Right,
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
            y += sy;
        }
        // The axes, where they are in view.
        let axis = Stroke::default().with_width(1.5).with_color(MUTED);
        if (x0..=x1).contains(&0.0) {
            frame.stroke(
                &Path::line(Point::new(px(0.0), top), Point::new(px(0.0), top + h)),
                axis,
            );
        }
        if (y0..=y1).contains(&0.0) {
            frame.stroke(
                &Path::line(Point::new(left, py(0.0)), Point::new(left + w, py(0.0))),
                axis,
            );
        }

        // The curves: broken where they are undefined or leave the view.
        let vars = self.plot.vars(&self.values);
        let samples = (w as usize).clamp(60, 600);
        let span = y1 - y0;
        // Where each curve can be seen, to write its name on it afterwards.
        let mut seen: Vec<Vec<Point>> = Vec::new();
        for (k, c) in self.plot.curves.iter().enumerate() {
            let colour = curve_colour(k);
            let mut visible: Vec<Point> = Vec::new();
            let path = Path::new(|b| {
                let mut pen_down = false;
                let mut prev: Option<f64> = None;
                for i in 0..=samples {
                    let x = x0 + (x1 - x0) * i as f64 / samples as f64;
                    let y = c.expr.eval(x, &vars);
                    let ok = y.is_finite() && y > y0 - span && y < y1 + span;
                    // A jump across most of the view between two samples is a pole.
                    let jump = prev.is_some_and(|p| (p - y).abs() > span * 1.5);
                    if !ok || jump {
                        pen_down = false;
                        prev = ok.then_some(y);
                        if !ok {
                            continue;
                        }
                    }
                    let p = Point::new(px(x), py(y.clamp(y0 - span, y1 + span)));
                    if pen_down {
                        b.line_to(p);
                    } else {
                        b.move_to(p);
                        pen_down = true;
                    }
                    if (y0..=y1).contains(&y) {
                        visible.push(p);
                    }
                    prev = Some(y);
                }
            });
            frame.with_clip(
                Rectangle {
                    x: left,
                    y: top,
                    width: w,
                    height: h,
                },
                |f| {
                    f.stroke(
                        &path,
                        Stroke::default()
                            .with_width(2.5)
                            .with_color(colour)
                            .with_line_cap(canvas::LineCap::Round)
                            .with_line_join(canvas::LineJoin::Round),
                    )
                },
            );
            seen.push(visible);
        }

        // Each curve's name written beside it (words on the diagram, not in a legend), at
        // the first place along it that doesn't cover another name.
        let mut placed: Vec<Rectangle> = Vec::new();
        // Points first, with their labels (a marked vertex moves with its slider).
        for m in &self.plot.points {
            let (mx, my) = (m.x.at(&vars), m.y.at(&vars));
            if !(x0..=x1).contains(&mx) || !(y0..=y1).contains(&my) {
                continue;
            }
            let p = Point::new(px(mx), py(my));
            frame.fill(&Path::circle(p, 4.5), TEXT);
            if !m.label.is_empty() {
                let at = Point::new(p.x + 8.0, p.y - 9.0);
                placed.push(Rectangle {
                    x: at.x,
                    y: at.y - 7.5,
                    width: m.label.chars().count() as f32 * 6.2,
                    height: 15.0,
                });
                label(&mut frame, at, m.label.clone(), TEXT, false);
            }
        }
        for (k, (c, visible)) in self.plot.curves.iter().zip(&seen).enumerate() {
            if visible.is_empty() {
                continue;
            }
            let name = if c.label.is_empty() {
                format!("y = {}", c.text)
            } else {
                c.label.clone()
            };
            let tw = name.chars().count() as f32 * 6.6;
            let spot = |f: f32| {
                let p = visible[((visible.len() - 1) as f32 * f) as usize];
                let x = if p.x > left + w * 0.5 {
                    p.x - 8.0 - tw
                } else {
                    p.x + 8.0
                };
                Rectangle {
                    x: x.clamp(left + 2.0, (left + w - tw - 2.0).max(left + 2.0)),
                    y: (p.y - 22.0).clamp(top + 2.0, top + h - 16.0),
                    width: tw,
                    height: 15.0,
                }
            };
            let tries = [0.85, 0.7, 0.55, 0.4, 0.25, 0.1, 0.95];
            let rect = (0..tries.len())
                .map(|t| spot(tries[(t + k) % tries.len()]))
                .find(|r| !placed.iter().any(|o| o.intersects(r)))
                .unwrap_or_else(|| spot(tries[k % tries.len()]));
            placed.push(rect);
            frame.fill_text(Text {
                font: crate::ui::BODY,
                content: name,
                position: Point::new(rect.x, rect.y + rect.height / 2.0),
                color: curve_colour(k),
                size: Pixels(12.0),
                align_x: iced::widget::text::Alignment::Left,
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
        }

        // Pointing: x and y on the first curve under the pointer.
        if let Some(at) = cursor.position_in(bounds) {
            if at.x >= left && at.x <= left + w && at.y >= top && at.y <= top + h {
                let x = x0 + f64::from((at.x - left) / w) * (x1 - x0);
                frame.stroke(
                    &Path::line(Point::new(at.x, top), Point::new(at.x, top + h)),
                    Stroke::default().with_width(1.0).with_color(FAINT),
                );
                let mut line = format!("x = {}", short(x));
                if let Some((k, c)) = self.plot.curves.iter().enumerate().next() {
                    let y = c.expr.eval(x, &vars);
                    if y.is_finite() {
                        line.push_str(&format!(", y = {}", short(y)));
                        if (y0..=y1).contains(&y) {
                            frame
                                .fill(&Path::circle(Point::new(at.x, py(y)), 4.0), curve_colour(k));
                        }
                    }
                }
                let right_side = at.x < left + w * 0.6;
                frame.fill_text(Text {
                    font: crate::ui::BODY,
                    content: line,
                    position: Point::new(
                        if right_side { at.x + 8.0 } else { at.x - 8.0 },
                        top + 10.0,
                    ),
                    color: TEXT,
                    size: Pixels(12.0),
                    align_x: if right_side {
                        iced::widget::text::Alignment::Left
                    } else {
                        iced::widget::text::Alignment::Right
                    },
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &bool,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_steps_and_labels_are_tidy() {
        assert_eq!(step_for(20.0), 2.0);
        assert_eq!(step_for(8.0), 1.0);
        assert_eq!(step_for(100.0), 10.0);
        assert_eq!(step_for(1.0), 0.1);
        assert_eq!(short(2.0), "2");
        assert_eq!(short(0.5), "0.5");
        assert_eq!(short(-0.001), "0");
        assert_eq!(short(1.256), "1.26");
    }
}
