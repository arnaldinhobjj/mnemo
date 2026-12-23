//! Picture cards (Anki's image occlusion): the learner drags boxes over the labels of a
//! diagram or photo and types what each hides; every box becomes a memory card that shows
//! the picture with all boxes covered and one marked (`mnemo_core::flash::occlusion`).
//! The editor opens from the photo waiting in the composer; the review face is
//! [`picture`].

use std::path::PathBuf;

use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::widget::{
    button, canvas as canvas_widget, column, container, row, scrollable, text, text_input,
};
use iced::{Alignment, Color, Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};
use mnemo_core::flash::{Cover, Picture, SPAN};

use crate::ui::{self, BAD, BORDER, FAINT, MUTED, TEXT};
use crate::Message;

/// The picture being covered, and its boxes with what each hides.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    pub image: PathBuf,
    /// The picture's size in pixels, for its shape on screen.
    pub size: (u32, u32),
    pub title: String,
    pub boxes: Vec<(Cover, String)>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Opens the editor on the photo waiting in the composer.
    Open,
    Add(Cover),
    Label(usize, String),
    Remove(usize),
    Title(String),
    Save,
    Close,
}

/// The id of box `i`'s answer field, to type in it as soon as it is drawn.
pub fn label_id(i: usize) -> String {
    format!("occlude-label-{i}")
}

impl Editor {
    /// The editor on `image`; an error when it can't be read as a picture.
    pub fn open(image: PathBuf) -> Result<Editor, String> {
        let size = imagesize::size(&image)
            .map_err(|e| format!("Couldn't read the picture: {e}"))
            .and_then(|s| {
                (s.width > 0 && s.height > 0)
                    .then_some((s.width as u32, s.height as u32))
                    .ok_or_else(|| "The picture is empty.".to_string())
            })?;
        let title = image
            .file_stem()
            .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
            .unwrap_or_default();
        Ok(Editor {
            image,
            size,
            title,
            ..Editor::default()
        })
    }
}

fn msg(m: Msg) -> Message {
    Message::Occlude(m)
}

/// The editor panel: the picture to draw boxes on, an answer per box, and Keep.
pub fn panel<'a>(ed: &'a Editor) -> Element<'a, Message> {
    let labelled = ed
        .boxes
        .iter()
        .filter(|(_, l)| !l.trim().is_empty())
        .count();
    let mut list = column![].spacing(6);
    for (i, (_, label)) in ed.boxes.iter().enumerate() {
        list = list.push(
            row![
                text(format!("{}", i + 1))
                    .size(13)
                    .color(MUTED)
                    .width(Length::Fixed(22.0)),
                text_input("What this box hides", label)
                    .id(label_id(i))
                    .on_input(move |v| msg(Msg::Label(i, v)))
                    .size(13)
                    .padding([6, 8])
                    .style(ui::filter_input),
                button(text("Remove").size(12))
                    .padding([4, 10])
                    .style(ui::chip)
                    .on_press(msg(Msg::Remove(i))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let keep = format!(
        "Keep {labelled} picture card{}",
        if labelled == 1 { "" } else { "s" }
    );
    let mut col = column![
        text_input("What the picture shows, like Heart diagram", &ed.title)
            .on_input(|v| msg(Msg::Title(v)))
            .size(14)
            .padding([7, 10])
            .style(ui::filter_input),
        text(
            "Drag a box over each label to hide it, then type what it says. Each box becomes a \
card that shows the picture with every box covered and asks for one."
        )
        .size(13)
        .color(MUTED),
        container(layered(
            View {
                image: ed.image.to_string_lossy().into_owned(),
                size: ed.size,
                covers: ed.boxes.iter().map(|(c, _)| *c).collect(),
                ask: None,
                revealed: false,
                edit: true,
            },
            380.0
        ))
        .padding(2)
        .style(ui::editor_panel),
        list,
        row![
            button(text(keep).size(14).color(ui::ON_ACCENT))
                .padding([7, 16])
                .style(ui::round(ui::ACCENT, labelled > 0))
                .on_press_maybe((labelled > 0).then_some(msg(Msg::Save))),
            button(text("Cancel").size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(msg(Msg::Close)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .padding(20)
    .max_width(820);
    if let Some(e) = &ed.error {
        col = col.push(text(e.as_str()).size(12).color(BAD));
    }
    scrollable(container(col).center_x(Length::Fill))
        .height(Length::Fill)
        .into()
}

/// A picture card's picture in a review: every box covered, the asked one marked, and
/// that one opened once the card is turned.
pub fn picture<'a>(p: &Picture, revealed: bool) -> Element<'a, Message> {
    let size = imagesize::size(&p.image)
        .ok()
        .map(|s| (s.width as u32, s.height as u32));
    let Some(size) = size.filter(|s| s.0 > 0 && s.1 > 0) else {
        return text("The picture for this card is no longer on disk.")
            .size(12)
            .color(FAINT)
            .into();
    };
    layered(
        View {
            image: p.image.clone(),
            size,
            covers: p.covers.clone(),
            ask: Some(p.ask),
            revealed,
            edit: false,
        },
        300.0,
    )
}

/// The picture with the boxes over it. The picture is its own widget under the canvas:
/// a canvas draws its pictures above its shapes, which would hide the boxes. Both fit the
/// picture the same way (as large as fits, centred).
fn layered<'a>(view: View, height: f32) -> Element<'a, Message> {
    let picture = iced::widget::image(iced::widget::image::Handle::from_path(&view.image))
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .content_fit(iced::ContentFit::Contain);
    iced::widget::stack![
        picture,
        canvas_widget(view)
            .width(Length::Fill)
            .height(Length::Fixed(height)),
    ]
    .into()
}

struct View {
    image: String,
    size: (u32, u32),
    covers: Vec<Cover>,
    ask: Option<usize>,
    revealed: bool,
    /// The editor: boxes are drawn by dragging, and shown see-through.
    edit: bool,
}

impl View {
    /// Where the picture sits in `bounds`: as large as fits, centred.
    fn fit(&self, bounds: Rectangle) -> Rectangle {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let k = (bounds.width / w).min(bounds.height / h);
        let s = Size::new(w * k, h * k);
        Rectangle::new(
            Point::new(
                (bounds.width - s.width) / 2.0,
                (bounds.height - s.height) / 2.0,
            ),
            s,
        )
    }

    /// A point on the canvas as fractions of the picture.
    fn share(&self, bounds: Rectangle, p: Point) -> (f32, f32) {
        let r = self.fit(bounds);
        ((p.x - r.x) / r.width, (p.y - r.y) / r.height)
    }

    fn cover_rect(&self, bounds: Rectangle, c: &Cover) -> Rectangle {
        let r = self.fit(bounds);
        let f = |v: u16, span: f32| v as f32 / SPAN as f32 * span;
        Rectangle::new(
            Point::new(r.x + f(c.x, r.width), r.y + f(c.y, r.height)),
            Size::new(f(c.w, r.width), f(c.h, r.height)),
        )
    }
}

/// A box being dragged: where it started and where the pointer is.
#[derive(Default)]
pub struct Drag(Option<(Point, Point)>);

impl canvas::Program<Message> for View {
    type State = Drag;

    fn update(
        &self,
        drag: &mut Drag,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if !self.edit {
            return None;
        }
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                drag.0 = Some((at, at));
                Some(canvas::Action::request_redraw().and_capture())
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (start, _) = drag.0?;
                let at = cursor.position_in(bounds).unwrap_or(start);
                drag.0 = Some((start, at));
                Some(canvas::Action::request_redraw())
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let (start, end) = drag.0.take()?;
                let end = cursor.position_in(bounds).unwrap_or(end);
                match Cover::between(self.share(bounds, start), self.share(bounds, end)) {
                    Some(c) => Some(canvas::Action::publish(msg(Msg::Add(c)))),
                    None => Some(canvas::Action::request_redraw()),
                }
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        drag: &Drag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for (i, c) in self.covers.iter().enumerate() {
            let b = self.cover_rect(bounds, c);
            let asked = self.ask == Some(i);
            let path = Path::rectangle(b.position(), b.size());
            let (fill, edge, label) = if self.edit {
                (
                    Color {
                        a: 0.8,
                        ..ui::RAISED
                    },
                    TEXT,
                    format!("{}", i + 1),
                )
            } else if asked && self.revealed {
                (Color::TRANSPARENT, ui::OK, String::new())
            } else if asked {
                (ui::ACCENT, ui::ACCENT, "?".to_string())
            } else {
                (BORDER, FAINT, String::new())
            };
            frame.fill(&path, fill);
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(edge)
                    .with_width(if asked { 2.0 } else { 1.0 }),
            );
            if !label.is_empty() {
                frame.fill_text(Text {
                    font: crate::ui::BODY,
                    content: label,
                    position: b.center(),
                    color: if asked && !self.edit {
                        ui::ON_ACCENT
                    } else {
                        TEXT
                    },
                    size: Pixels((b.height * 0.6).clamp(10.0, 16.0)),
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                });
            }
        }
        if let Some((a, b)) = drag.0 {
            let top = Point::new(a.x.min(b.x), a.y.min(b.y));
            let path = Path::rectangle(top, Size::new((a.x - b.x).abs(), (a.y - b.y).abs()));
            frame.fill(
                &path,
                Color {
                    a: 0.35,
                    ..ui::BLUE
                },
            );
            frame.stroke(&path, Stroke::default().with_color(TEXT).with_width(1.5));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _drag: &Drag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.edit && cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}
