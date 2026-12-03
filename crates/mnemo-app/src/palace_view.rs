//! The memory palace in the 3D workspace: one odd house per topic, one strange object per
//! idea. Hovering an object shows its title next to the pointer; clicking it opens the
//! lesson it stands for. Lessons arrive from chat replies (a ```` ```palace ```` block) and
//! are kept in `~/Mnemo/Palace/palace.json`.

use std::path::PathBuf;
use std::sync::Arc;

use iced::font::Weight;
use iced::widget::{
    button, column, container, markdown, mouse_area, row, scrollable, shader, slider, text, Space,
    Stack,
};
use iced::{Alignment, Element, Font, Length, Padding, Point};
use mnemo_3d::templates::{self, PalaceHouse, PalaceObject, PalacePick};
use mnemo_3d::{Pose, Scene};
use mnemo_app::viewer::{next_scene_key, Viewer, ViewerMessage};
use mnemo_core::palace::{Item, Object, Palace, Placed};

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::{App, Message};

#[derive(Debug, Clone)]
pub enum PalaceMsg {
    Viewer(ViewerMessage),
    SetExplode(f32),
    ResetView,
    /// Open the lesson of item `item` in house `house`.
    OpenItem(usize, usize),
    Close,
    /// First press asks for confirmation; the second removes the open item.
    Remove,
    /// Put the example item (radio waves) in an empty palace.
    AddExample,
    /// Show every house again after looking at one.
    ShowAll,
    /// The pointer went over the lesson card or left it (hides the tooltip).
    OverCard(bool),
}

/// What the card beside the view shows.
pub enum Open {
    Item {
        house: usize,
        item: usize,
        content: Box<markdown::Content>,
    },
    House(usize),
}

pub struct PalaceView {
    pub dir: PathBuf,
    pub palace: Palace,
    pub scene: Arc<Scene>,
    picks: Vec<PalacePick>,
    key: u64,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    explode: f32,
    distance: f32,
    /// Part under the pointer, and where the pointer is in the view.
    hovered: Option<usize>,
    pointer: Point,
    pub open: Option<Open>,
    confirm_remove: bool,
    over_card: bool,
    /// Showing only this house, close up (after clicking it).
    focus: Option<usize>,
    pub error: Option<String>,
}

const YAW: f32 = 0.62;
const PITCH: f32 = 0.3;

/// What the 3D builder needs from the stored palace.
pub fn houses(palace: &Palace) -> Vec<PalaceHouse> {
    palace
        .houses
        .iter()
        .map(|h| PalaceHouse {
            topic: h.topic.clone(),
            style: h.style,
            objects: h
                .items
                .iter()
                .map(|i| PalaceObject {
                    title: i.title.clone(),
                    base: i.object.base.clone(),
                    covering: i.object.covering.clone(),
                    on_top: i.object.on_top.clone(),
                })
                .collect(),
        })
        .collect()
}

/// The user's own example: radio waves as a bed covered in chocolate with a radio on top.
pub fn example_item() -> (String, Item) {
    (
        "Physics".into(),
        Item {
            title: "Radio waves".into(),
            image: "A bed covered in chocolate with a radio on top of it".into(),
            object: Object {
                base: "bed".into(),
                covering: Some("chocolate".into()),
                on_top: Some("radio".into()),
            },
            content: "Radio waves are one of the kinds of **electromagnetic radiation**, like \
light, but with much longer wavelengths: from about a millimetre to many kilometres. They \
travel at the speed of light and pass through walls, clouds and the night sky.\n\n\
- A transmitter makes electrons rush back and forth in an aerial; the moving charges send \
out waves.\n\
- A receiver's aerial feels the waves push its own electrons, a tiny current the radio \
amplifies.\n\
- Sound or data rides on the wave by changing its strength (**AM**) or its frequency \
(**FM**).\n\n\
The radio on the bed sings the news; the chocolate melting under it is the long, slow \
wave: long wavelengths, low energy."
                .into(),
            created: 0,
            chat: None,
        },
    )
}

impl PalaceView {
    pub fn new(dir: PathBuf) -> Self {
        let (palace, error) = match Palace::load(&dir) {
            Ok(p) => (p, None),
            Err(e) => (
                Palace::default(),
                Some(format!("Couldn't read the palace: {e}")),
            ),
        };
        let mut v = Self {
            dir,
            palace,
            scene: Arc::new(Scene::from_spec(&templates::palace(&[]).0)),
            picks: vec![],
            key: 0,
            yaw: YAW,
            pitch: PITCH,
            zoom: 1.0,
            explode: 0.0,
            distance: 1.0,
            hovered: None,
            pointer: Point::ORIGIN,
            open: None,
            confirm_remove: false,
            over_card: false,
            focus: None,
            error,
        };
        v.rebuild();
        v
    }

    /// Rebuilds the 3D palace after the stored one changed.
    fn rebuild(&mut self) {
        let all = houses(&self.palace);
        self.focus = self.focus.filter(|&h| h < all.len());
        let (spec, picks) = match self.focus {
            Some(h) => {
                let (spec, picks) = templates::palace(&all[h..=h]);
                // Picks name house 0 of the one-house scene; point them at house h.
                let picks = picks
                    .into_iter()
                    .map(|p| match p {
                        PalacePick::Item { item, .. } => PalacePick::Item { house: h, item },
                        PalacePick::House(_) => PalacePick::House(h),
                    })
                    .collect();
                (spec, picks)
            }
            None => templates::palace(&all),
        };
        let scene = Scene::from_spec(&spec);
        self.distance = scene.default_explode_distance();
        self.scene = Arc::new(scene);
        self.picks = picks;
        self.key = next_scene_key();
        self.hovered = None;
    }

    fn save(&mut self) {
        self.error = self
            .palace
            .save(&self.dir)
            .err()
            .map(|e| format!("Couldn't save the palace: {e}"));
    }

    /// Stores items from a reply (or the example) and rebuilds the view. Returns where
    /// each one went.
    pub fn add(&mut self, topic: &str, items: Vec<Item>) -> Vec<Placed> {
        let placed = items
            .into_iter()
            .map(|i| self.palace.add(topic, i))
            .collect();
        self.save();
        self.rebuild();
        self.open = None;
        placed
    }

    /// Finds an item by topic and title (as written in a reply).
    pub fn find(&self, topic: &str, title: &str) -> Option<(usize, usize)> {
        let norm = |s: &str| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        self.palace
            .houses
            .iter()
            .enumerate()
            .find_map(|(h, house)| {
                (norm(&house.topic) == norm(topic) || topic.trim().is_empty())
                    .then(|| {
                        house
                            .items
                            .iter()
                            .position(|i| norm(&i.title) == norm(title))
                            .map(|i| (h, i))
                    })
                    .flatten()
            })
    }

    fn part_of(&self, house: usize, item: usize) -> Option<usize> {
        self.picks
            .iter()
            .position(|p| *p == PalacePick::Item { house, item })
    }

    /// Shows only house `h` (or every house), keeping the camera's angle.
    fn set_focus(&mut self, focus: Option<usize>) {
        if self.focus != focus {
            self.focus = focus;
            self.zoom = 1.0;
            self.rebuild();
        }
    }

    pub fn open_item(&mut self, house: usize, item: usize) {
        if self
            .palace
            .houses
            .get(house)
            .is_none_or(|h| item >= h.items.len())
        {
            return;
        }
        if self.focus.is_some() || self.palace.houses.len() > 1 {
            self.set_focus(Some(house));
        }
        let i = &self.palace.houses[house].items[item];
        let body = if i.content.trim().is_empty() {
            "*No lesson was stored with this object.*".to_string()
        } else {
            i.content.clone()
        };
        self.open = Some(Open::Item {
            house,
            item,
            content: Box::new(markdown::Content::parse(&body)),
        });
        self.confirm_remove = false;
    }

    pub fn update(&mut self, msg: PalaceMsg) {
        match msg {
            PalaceMsg::Viewer(m) => match m {
                ViewerMessage::Orbit(d) => {
                    self.yaw -= d.x * 0.008;
                    self.pitch = (self.pitch + d.y * 0.008).clamp(-0.2, 1.4);
                }
                ViewerMessage::ExplodeBy(d) => {
                    self.explode = (self.explode + d).clamp(0.0, 1.0);
                }
                ViewerMessage::ZoomBy(f) => self.zoom = (self.zoom * f).clamp(0.1, 3.0),
                ViewerMessage::Hover(h) => self.hovered = h,
                ViewerMessage::HoverAt(h, at) => {
                    self.hovered = h;
                    self.pointer = at;
                }
                ViewerMessage::Select(s) => match s.and_then(|i| self.picks.get(i)) {
                    Some(PalacePick::Item { house, item }) => self.open_item(*house, *item),
                    Some(PalacePick::House(h)) if *h < self.palace.houses.len() => {
                        let h = *h;
                        if self.focus.is_none() && self.palace.houses.len() > 1 {
                            // First click goes closer; the next one lists its ideas.
                            self.open = None;
                            self.set_focus(Some(h));
                        } else {
                            self.open = Some(Open::House(h));
                        }
                    }
                    _ => self.open = None,
                },
            },
            PalaceMsg::SetExplode(v) => self.explode = v.clamp(0.0, 1.0),
            PalaceMsg::ResetView => {
                self.yaw = YAW;
                self.pitch = PITCH;
                self.zoom = 1.0;
                self.explode = 0.0;
            }
            PalaceMsg::OpenItem(h, i) => self.open_item(h, i),
            PalaceMsg::Close => {
                self.open = None;
                self.over_card = false;
                self.confirm_remove = false;
            }
            PalaceMsg::Remove => {
                if let Some(Open::Item { house, item, .. }) = self.open {
                    if self.confirm_remove {
                        let houses = self.palace.houses.len();
                        self.palace.remove(house, item);
                        if self.palace.houses.len() < houses {
                            // The house went with its last object.
                            self.focus = None;
                        }
                        self.save();
                        self.rebuild();
                        self.open = None;
                        self.confirm_remove = false;
                    } else {
                        self.confirm_remove = true;
                    }
                }
            }
            PalaceMsg::OverCard(over) => self.over_card = over,
            PalaceMsg::ShowAll => {
                self.open = None;
                self.set_focus(None);
            }
            PalaceMsg::AddExample => {
                let (topic, item) = example_item();
                self.add(&topic, vec![item]);
            }
        }
    }

    fn tooltip(&self) -> Option<Element<'_, Message>> {
        if self.over_card && self.open.is_some() {
            return None;
        }
        let pick = self.picks.get(self.hovered?)?;
        let (title, sub) = match *pick {
            PalacePick::Item { house, item } => {
                let i = self.palace.houses.get(house)?.items.get(item)?;
                (i.title.clone(), "Click to open the lesson".to_string())
            }
            PalacePick::House(h) => {
                let house = self.palace.houses.get(h)?;
                let n = house.items.len();
                (
                    format!("{} house", house.topic),
                    format!(
                        "{n} idea{}{}",
                        if n == 1 { "" } else { "s" },
                        if self.focus.is_none() && self.palace.houses.len() > 1 {
                            " · click to go closer"
                        } else {
                            " · click for the list"
                        }
                    ),
                )
            }
        };
        let card = container(
            column![
                text(title).size(14).font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                }),
                text(sub).size(12).color(MUTED),
            ]
            .spacing(2),
        )
        .padding([6, 10])
        .style(ui::editor_panel);
        Some(
            container(card)
                .padding(Padding {
                    top: self.pointer.y + 18.0,
                    left: self.pointer.x + 14.0,
                    right: 0.0,
                    bottom: 0.0,
                })
                .into(),
        )
    }

    fn card(&self) -> Option<Element<'_, Message>> {
        let semibold = Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        };
        let close = button(icon(&ui::CLOSE, 14.0, MUTED))
            .padding(4)
            .style(ui::icon_button)
            .on_press(Message::Palace(PalaceMsg::Close));
        let body: Element<'_, Message> = match self.open.as_ref()? {
            Open::Item {
                house,
                item,
                content,
            } => {
                let h = self.palace.houses.get(*house)?;
                let i = h.items.get(*item)?;
                let mut col = column![row![
                    text(&i.title).size(16).font(semibold).width(Length::Fill),
                    close
                ]
                .align_y(Alignment::Center),]
                .spacing(8);
                if !i.image.is_empty() {
                    col = col.push(text(&i.image).size(13).color(MUTED).font(Font {
                        style: iced::font::Style::Italic,
                        ..Font::DEFAULT
                    }));
                }
                col = col
                    .push(
                        text(format!("{} house · room {}", h.topic, item / 4 + 1))
                            .size(12)
                            .color(FAINT),
                    )
                    .push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER))
                    .push(
                        scrollable(
                            container(
                                markdown::view(content.items(), crate::chat::markdown_settings())
                                    .map(Message::LinkClicked),
                            )
                            .padding(Padding {
                                right: 12.0,
                                ..Padding::ZERO
                            }),
                        )
                        .height(Length::Shrink),
                    )
                    .push(
                        row![
                            button(text("Quiz me on this").size(12))
                                .padding([4, 10])
                                .style(ui::chip)
                                .on_press(Message::ChatSuggest(format!(
                                    "Quiz me on {} (from my memory palace: {}).",
                                    i.title,
                                    if i.image.is_empty() {
                                        &i.title
                                    } else {
                                        &i.image
                                    }
                                ))),
                            Space::new().width(Length::Fill),
                            button(
                                text(if self.confirm_remove {
                                    "Remove it?"
                                } else {
                                    "Remove"
                                })
                                .size(12)
                                .color(if self.confirm_remove { ui::BAD } else { MUTED }),
                            )
                            .padding([4, 10])
                            .style(ui::chip)
                            .on_press(Message::Palace(PalaceMsg::Remove)),
                        ]
                        .align_y(Alignment::Center),
                    );
                col.into()
            }
            Open::House(h) => {
                let house = self.palace.houses.get(*h)?;
                let style = templates::STYLES[house.style % templates::STYLES.len()];
                let mut list = column![].spacing(2);
                for (i, item) in house.items.iter().enumerate() {
                    list = list.push(
                        button(
                            column![
                                text(&item.title).size(13).color(TEXT),
                                text(&item.image).size(12).color(MUTED),
                            ]
                            .spacing(1),
                        )
                        .width(Length::Fill)
                        .padding([5, 8])
                        .style(ui::row_button(false))
                        .on_press(Message::Palace(PalaceMsg::OpenItem(*h, i))),
                    );
                }
                column![
                    row![
                        text(format!("{} house", house.topic))
                            .size(16)
                            .font(semibold)
                            .width(Length::Fill),
                        close
                    ]
                    .align_y(Alignment::Center),
                    text(format!(
                        "A {style} · {} idea{} in {} room{}",
                        house.items.len(),
                        if house.items.len() == 1 { "" } else { "s" },
                        templates::rooms_for(house.items.len()),
                        if templates::rooms_for(house.items.len()) == 1 {
                            ""
                        } else {
                            "s"
                        },
                    ))
                    .size(12)
                    .color(FAINT),
                    ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER),
                    scrollable(list).height(Length::Shrink),
                ]
                .spacing(8)
                .into()
            }
        };
        Some(
            container(
                // Clicks on the card stay on the card instead of reaching the palace below.
                mouse_area(
                    container(body)
                        .width(340)
                        .max_height(560)
                        .padding(14)
                        .style(ui::editor_panel),
                )
                .on_press(Message::Palace(PalaceMsg::OverCard(true)))
                .on_enter(Message::Palace(PalaceMsg::OverCard(true)))
                .on_exit(Message::Palace(PalaceMsg::OverCard(false))),
            )
            .padding(12)
            .width(Length::Fill)
            .align_right(Length::Fill)
            .into(),
        )
    }

    fn empty_state(&self) -> Element<'_, Message> {
        container(
            container(
                column![
                    text("Your memory palace is empty").size(16).font(Font {
                        weight: Weight::Semibold,
                        ..Font::DEFAULT
                    }),
                    text(
                        "Ask Claude to teach you something. Each lesson adds strange, \
                         memorable objects to a house for its topic, and the houses grow \
                         as you learn. Hover an object for its title; click it for the lesson."
                    )
                    .size(13)
                    .color(MUTED),
                    button(text("Add an example").size(14).color(iced::Color::WHITE))
                        .padding([7, 16])
                        .style(ui::round(ui::ACCENT, true))
                        .on_press(Message::Palace(PalaceMsg::AddExample)),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .max_width(380)
            .padding(18)
            .style(ui::editor_panel),
        )
        .center(Length::Fill)
        .into()
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let p = &app.palace;
    let selected = match &p.open {
        Some(Open::Item { house, item, .. }) => p.part_of(*house, *item),
        _ => None,
    };
    // Only objects get the hover outline; walls and roofs just show the tooltip.
    let hovered = p
        .hovered
        .filter(|&i| matches!(p.picks.get(i), Some(PalacePick::Item { .. })));
    let viewer = shader(Viewer {
        scene: p.scene.clone(),
        scene_key: p.key,
        yaw: p.yaw,
        pitch: p.pitch,
        zoom: p.zoom,
        pose: Pose {
            explode: p.explode,
            distance: p.distance,
            crank_deg: 0.0,
            running: false,
            cut: None,
        },
        cutaway: false,
        hovered,
        selected,
        tints: vec![],
        track_pointer: true,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let mut stack = Stack::new()
        .push(Element::from(viewer).map(|m| Message::Palace(PalaceMsg::Viewer(m))))
        .width(Length::Fill)
        .height(Length::Fill);
    if p.palace.houses.is_empty() {
        stack = stack.push(p.empty_state());
    }
    if let Some(card) = p.card() {
        stack = stack.push(card);
    }
    if let Some(tip) = p.tooltip() {
        stack = stack.push(tip);
    }

    let n_items = p.palace.item_count();
    let summary = if let (None, Some(h)) = (&p.error, p.focus.and_then(|h| p.palace.houses.get(h)))
    {
        text(format!(
            "{} house · {} idea{} · drag to walk around • scroll to lift the roof • \
             Cmd/Ctrl+scroll to zoom",
            h.topic,
            h.items.len(),
            if h.items.len() == 1 { "" } else { "s" },
        ))
        .size(13)
        .color(MUTED)
    } else if let Some(e) = &p.error {
        text(e.clone()).size(13).color(ui::BAD)
    } else {
        text(format!(
            "{} house{} · {} idea{} · drag to walk around • scroll to lift the roofs • \
             Cmd/Ctrl+scroll to zoom",
            p.palace.houses.len(),
            if p.palace.houses.len() == 1 { "" } else { "s" },
            n_items,
            if n_items == 1 { "" } else { "s" },
        ))
        .size(13)
        .color(MUTED)
    };
    let mut controls = row![
        text("Lift roofs").size(13).width(70),
        slider(0.0..=1.0, p.explode, |v| Message::Palace(
            PalaceMsg::SetExplode(v)
        ))
        .step(0.001f32),
        button(text("Reset view").size(13))
            .padding([5, 12])
            .style(ui::chip)
            .on_press(Message::Palace(PalaceMsg::ResetView)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if p.focus.is_some() {
        controls = controls.push(
            button(text("All houses").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::Palace(PalaceMsg::ShowAll)),
        );
    }
    column![
        container(stack).width(Length::Fill).height(Length::Fill),
        summary,
        controls
    ]
    .spacing(8)
    .into()
}
