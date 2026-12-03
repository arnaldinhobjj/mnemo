//! The memory palace in the 3D workspace: one odd house per topic, one strange object per
//! idea. Hovering an object shows its title next to the pointer; clicking it opens the
//! lesson it stands for. Lessons arrive from chat replies (a ```` ```palace ```` block) and
//! are kept in `~/Mnemo/Palace/palace.json`.
//!
//! **Walk and recall**: a walk goes through one house stop by stop, in room order, with the
//! roof off and the titles hidden. At each object the learner says (or types) what it stands
//! for, reveals the answer and the lesson, and marks whether they remembered it. Results are
//! kept per item; the missed ones can be walked again straight away.

use std::path::PathBuf;
use std::sync::Arc;

use iced::font::Weight;
use iced::widget::{
    button, column, container, markdown, mouse_area, row, scrollable, shader, slider, text,
    text_input, Space, Stack,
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
    /// Walk through house `h` and recall what each object stands for.
    StartWalk(usize),
    /// Walk again through the stops missed in the walk just finished.
    WalkMissed,
    WalkInput(String),
    /// Show the answer at the current stop.
    WalkReveal,
    /// The learner remembered (true) or missed (false) the current stop; go on.
    WalkGrade(bool),
    /// Stop walking (from the card's close button or Done).
    EndWalk,
    /// End the walk and open one item's lesson.
    WalkOpen(usize, usize),
}

/// Widget id of the answer box on a walk, so each stop can focus it.
pub const WALK_INPUT: &str = "palace-walk-answer";

/// A walk through one house.
pub struct Walk {
    house: usize,
    /// Item indices in walking order.
    order: Vec<usize>,
    step: usize,
    answer: String,
    /// The lesson, once the answer is shown at this stop.
    revealed: Option<Box<markdown::Content>>,
    /// (item, remembered) for each stop answered so far.
    results: Vec<(usize, bool)>,
}

impl Walk {
    fn current(&self) -> Option<usize> {
        self.order.get(self.step).copied()
    }

    fn finished(&self) -> bool {
        self.step >= self.order.len()
    }

    fn missed(&self) -> Vec<usize> {
        self.results
            .iter()
            .filter(|(_, ok)| !ok)
            .map(|(i, _)| *i)
            .collect()
    }
}

/// How a finished walk went, for the Activity panel.
pub struct WalkReport {
    pub topic: String,
    pub remembered: usize,
    pub total: usize,
    pub missed: Vec<String>,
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
    pub walk: Option<Walk>,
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
            recall: Default::default(),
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
            walk: None,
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
                // On a walk the roof comes off so every room can be seen into.
                let (spec, picks) = templates::palace_with_roofs(&all[h..=h], self.walk.is_none());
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

    /// Starts a walk through `house` over the items in `order`.
    fn start_walk(&mut self, house: usize, order: Vec<usize>) {
        let Some(h) = self.palace.houses.get(house) else {
            return;
        };
        let order: Vec<usize> = order.into_iter().filter(|&i| i < h.items.len()).collect();
        if order.is_empty() {
            return;
        }
        self.open = None;
        self.over_card = false;
        self.explode = 0.0;
        self.walk = Some(Walk {
            house,
            order,
            step: 0,
            answer: String::new(),
            revealed: None,
            results: Vec::new(),
        });
        // Rebuild even if this house was already shown: the roof comes off.
        self.focus = Some(house);
        self.rebuild();
        self.aim();
    }

    /// Points the camera at the current stop, from a side the rooms are open on.
    fn aim(&mut self) {
        let Some(item) = self.walk.as_ref().and_then(Walk::current) else {
            return;
        };
        let facing = templates::item_facing(item);
        // Objects against the left wall face +X and are seen from the right; the rest are
        // seen from the open front, a little to the right.
        self.yaw = if facing > 0.5 { facing - 0.4 } else { 0.45 };
        self.pitch = 0.4;
        self.zoom = 2.4;
    }

    fn end_walk(&mut self) {
        if self.walk.take().is_some() {
            self.yaw = YAW;
            self.pitch = PITCH;
            self.zoom = 1.0;
            // Put the roof back.
            self.rebuild();
        }
    }

    /// The part the walk is stopped at.
    fn walk_part(&self) -> Option<usize> {
        let w = self.walk.as_ref()?;
        self.part_of(w.house, w.current()?)
    }

    pub fn update(&mut self, msg: PalaceMsg) -> Option<WalkReport> {
        if self.walk.is_some() {
            match &msg {
                // On a walk the objects keep their titles to themselves and the house stays
                // together; turning and zooming still work.
                PalaceMsg::Viewer(ViewerMessage::Select(_))
                | PalaceMsg::Viewer(ViewerMessage::ExplodeBy(_))
                | PalaceMsg::SetExplode(_) => return None,
                PalaceMsg::Viewer(ViewerMessage::Hover(_) | ViewerMessage::HoverAt(..)) => {
                    self.hovered = None;
                    return None;
                }
                _ => {}
            }
        }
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
            PalaceMsg::StartWalk(h) => {
                let n = self.palace.houses.get(h).map_or(0, |h| h.items.len());
                self.start_walk(h, (0..n).collect());
            }
            PalaceMsg::WalkMissed => {
                if let Some(w) = self.walk.take() {
                    self.start_walk(w.house, w.missed());
                }
            }
            PalaceMsg::WalkInput(t) => {
                if let Some(w) = &mut self.walk {
                    w.answer = t;
                }
            }
            PalaceMsg::WalkReveal => {
                let w = self.walk.as_ref()?;
                let i = self.palace.houses.get(w.house)?.items.get(w.current()?)?;
                let body = if i.content.trim().is_empty() {
                    "*No lesson was stored with this object.*".to_string()
                } else {
                    i.content.clone()
                };
                if let Some(w) = &mut self.walk {
                    w.revealed = Some(Box::new(markdown::Content::parse(&body)));
                }
            }
            PalaceMsg::WalkGrade(ok) => {
                let w = self.walk.as_mut()?;
                let item = w.current()?;
                w.revealed.as_ref()?;
                w.results.push((item, ok));
                w.step += 1;
                w.answer.clear();
                w.revealed = None;
                let (house, finished) = (w.house, w.finished());
                self.palace.record_recall(house, item, ok);
                self.save();
                if finished {
                    return self.report();
                }
                self.aim();
            }
            PalaceMsg::EndWalk => self.end_walk(),
            PalaceMsg::WalkOpen(h, i) => {
                self.end_walk();
                self.open_item(h, i);
            }
        }
        None
    }

    fn report(&self) -> Option<WalkReport> {
        let w = self.walk.as_ref()?;
        let house = self.palace.houses.get(w.house)?;
        Some(WalkReport {
            topic: house.topic.clone(),
            remembered: w.results.iter().filter(|(_, ok)| *ok).count(),
            total: w.results.len(),
            missed: w
                .missed()
                .into_iter()
                .filter_map(|i| house.items.get(i).map(|i| i.title.clone()))
                .collect(),
        })
    }

    fn tooltip(&self) -> Option<Element<'_, Message>> {
        if self.walk.is_some() || (self.over_card && self.open.is_some()) {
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
        if let Some(w) = &self.walk {
            return self.walk_card(w);
        }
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
                    let r = item.recall;
                    let mut title =
                        row![text(&item.title).size(13).color(TEXT).width(Length::Fill)].spacing(6);
                    if !r.is_new() {
                        title = title.push(
                            text(format!("{}/{} recalled", r.remembered, r.tries))
                                .size(11)
                                .color(if r.last_ok { ui::OK } else { ui::BAD }),
                        );
                    }
                    list = list.push(
                        button(column![title, text(&item.image).size(12).color(MUTED)].spacing(1))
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
                    walk_button(*h),
                    ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER),
                    scrollable(list).height(Length::Shrink),
                ]
                .spacing(8)
                .into()
            }
        };
        Some(side_card(body))
    }

    /// The walk's card: the question at a stop, the answer once shown, and the result at
    /// the end.
    fn walk_card<'a>(&'a self, w: &'a Walk) -> Option<Element<'a, Message>> {
        let house = self.palace.houses.get(w.house)?;
        let semibold = Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        };
        let close = button(icon(&ui::CLOSE, 14.0, MUTED))
            .padding(4)
            .style(ui::icon_button)
            .on_press(Message::Palace(PalaceMsg::EndWalk));
        let header = row![
            text(format!("Walking the {} house", house.topic))
                .size(13)
                .color(MUTED)
                .width(Length::Fill),
            close
        ]
        .align_y(Alignment::Center);
        let primary = |label: &'a str, msg: PalaceMsg| {
            button(text(label).size(14).color(iced::Color::WHITE))
                .padding([7, 16])
                .style(ui::round(ui::ACCENT, true))
                .on_press(Message::Palace(msg))
        };
        let secondary = |label: &'a str, msg: PalaceMsg| {
            button(text(label).size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(Message::Palace(msg))
        };

        let Some(item) = w.current() else {
            // Finished.
            let remembered = w.results.iter().filter(|(_, ok)| *ok).count();
            let missed = w.missed();
            let mut col = column![
                header,
                text("Walk finished").size(16).font(semibold),
                text(format!(
                    "You remembered {remembered} of {} object{}.",
                    w.results.len(),
                    if w.results.len() == 1 { "" } else { "s" }
                ))
                .size(14),
            ]
            .spacing(8);
            if missed.is_empty() {
                col = col.push(
                    text("Every one. Walk it again in a few days to keep it.")
                        .size(13)
                        .color(MUTED),
                );
            } else {
                col = col.push(text("Missed:").size(13).color(MUTED));
                let mut list = column![].spacing(2);
                for i in &missed {
                    let Some(it) = house.items.get(*i) else {
                        continue;
                    };
                    list = list.push(
                        button(
                            column![
                                text(&it.title).size(13).color(TEXT),
                                text(&it.image).size(12).color(MUTED)
                            ]
                            .spacing(1),
                        )
                        .width(Length::Fill)
                        .padding([5, 8])
                        .style(ui::row_button(false))
                        .on_press(Message::Palace(PalaceMsg::WalkOpen(w.house, *i))),
                    );
                }
                col = col.push(scrollable(list).height(Length::Shrink));
            }
            let mut buttons = row![].spacing(8).align_y(Alignment::Center);
            if !missed.is_empty() {
                buttons = buttons.push(primary("Walk the missed ones", PalaceMsg::WalkMissed));
            }
            buttons = buttons.push(secondary("Done", PalaceMsg::EndWalk));
            return Some(side_card(col.push(buttons).into()));
        };

        let it = house.items.get(item)?;
        let progress = text(format!(
            "Stop {} of {} · room {}",
            w.step + 1,
            w.order.len(),
            item / 4 + 1
        ))
        .size(12)
        .color(FAINT);
        let mut col = column![header, progress].spacing(8);
        match &w.revealed {
            None => {
                col = col.push(
                    text("What does this object stand for?")
                        .size(16)
                        .font(semibold),
                );
                if !it.image.is_empty() {
                    col = col.push(text(&it.image).size(13).color(MUTED).font(Font {
                        style: iced::font::Style::Italic,
                        ..Font::DEFAULT
                    }));
                }
                col = col
                    .push(
                        text_input("Type your answer, or just think it", &w.answer)
                            .id(WALK_INPUT)
                            .on_input(|t| Message::Palace(PalaceMsg::WalkInput(t)))
                            .on_submit(Message::Palace(PalaceMsg::WalkReveal))
                            .padding([7, 10])
                            .size(14)
                            .style(ui::filter_input),
                    )
                    .push(primary("Show the answer", PalaceMsg::WalkReveal));
            }
            Some(content) => {
                col = col.push(text(&it.title).size(18).font(semibold));
                if !w.answer.trim().is_empty() {
                    col = col.push(
                        text(format!("You said: {}", w.answer.trim()))
                            .size(13)
                            .color(MUTED),
                    );
                }
                col = col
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
                            primary("I remembered it", PalaceMsg::WalkGrade(true)),
                            secondary("I missed it", PalaceMsg::WalkGrade(false)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
            }
        }
        Some(side_card(col.into()))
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

/// "Walk & recall" for house `h`.
fn walk_button<'a>(h: usize) -> Element<'a, Message> {
    button(
        row![
            icon(&ui::HOUSE, 14.0, iced::Color::WHITE),
            text("Walk & recall").size(13).color(iced::Color::WHITE)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .style(ui::round(ui::ACCENT, true))
    .on_press(Message::Palace(PalaceMsg::StartWalk(h)))
    .into()
}

/// A card on the right of the 3D view. Clicks on it stay on it instead of reaching the
/// palace below, and the tooltip hides while the pointer is on it.
fn side_card(body: Element<'_, Message>) -> Element<'_, Message> {
    container(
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
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let p = &app.palace;
    let walk_part = p.walk_part();
    let selected = match &p.open {
        _ if p.walk.is_some() => walk_part,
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
        frame_part: walk_part,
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
    if let Some(w) = &p.walk {
        // On a walk: where you are, and the way out.
        let topic = p
            .palace
            .houses
            .get(w.house)
            .map_or("", |h| h.topic.as_str());
        let status = text(format!(
            "Walking the {topic} house · {} of {} answered · drag to look around • \
             Cmd/Ctrl+scroll to zoom",
            w.results.len(),
            w.order.len()
        ))
        .size(13)
        .color(MUTED);
        let controls = row![
            Space::new().width(Length::Fill),
            button(text("End walk").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::Palace(PalaceMsg::EndWalk)),
        ]
        .align_y(Alignment::Center);
        return column![
            container(stack).width(Length::Fill).height(Length::Fill),
            status,
            controls
        ]
        .spacing(8)
        .into();
    }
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
    // One house on screen: offer the walk here too.
    let single = p
        .focus
        .or((p.palace.houses.len() == 1).then_some(0))
        .filter(|_| p.walk.is_none());
    if let Some(h) = single {
        controls = controls.push(walk_button(h));
    }
    if p.focus.is_some() && p.walk.is_none() {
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
