//! Memory cards (`mnemo_core::flash`): the panel where the learner writes, edits and
//! deletes their own, the card's two faces in a review with its palace **Hint**, and the
//! card a reply shows for the ones Claude made. The cards themselves live in the review
//! deck (`App::checks`), so due counts, reviews and reminders are the quick checks' own.

use iced::font::Weight;
use iced::widget::{
    button, column, container, pick_list, row, scrollable, text, text_input, Column, Space,
};
use iced::{Alignment, Element, Font, Length, Padding};
use mnemo_core::checks::{Card, Check};
use mnemo_core::flash::{Flash, Hint, Place, Set};
use mnemo_core::palace::Grade;

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::{App, Message, Review};

const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..ui::BODY
};

/// The marks on a turned card, in the order of their buttons and of the keys 1 to 3.
pub const GRADES: [Grade; 3] = [Grade::Remembered, Grade::Half, Grade::Missed];

/// The form in the cards panel: a new card, or the card at `editing` in the deck.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub front: String,
    pub back: String,
    pub hint: String,
    pub place: Option<Place>,
    /// The pack typed for the card; `None` until touched (a new card then goes in the
    /// pack the panel is showing).
    pub pack: Option<String>,
    pub editing: Option<usize>,
    /// The card waiting for a second press to be deleted.
    pub deleting: Option<usize>,
    pub error: Option<String>,
}

impl Form {
    pub fn editing(i: usize, card: &Flash) -> Form {
        Form {
            front: card.front.clone(),
            back: card.back.clone(),
            hint: card.hint.clone(),
            place: card.place.clone(),
            pack: Some(card.pack.clone()),
            editing: Some(i),
            ..Form::default()
        }
    }
}

/// The cards panel's two tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// Cards the learner wrote, or kept from the generated ones.
    #[default]
    Mine,
    /// Cards Mnemo made while teaching, or when asked for more like one of the learner's.
    Generated,
}

impl Tab {
    pub const ALL: [Tab; 2] = [Tab::Mine, Tab::Generated];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Mine => "Created by me",
            Tab::Generated => "Generated",
        }
    }

    /// The deck's memory cards on this tab, newest first.
    pub fn cards(self, app: &App) -> Vec<usize> {
        app.checks
            .flash_cards()
            .into_iter()
            .filter(|&i| app.checks.is_mine(i) == (self == Tab::Mine))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub enum FormMsg {
    Front(String),
    Back(String),
    Hint(String),
    Pack(String),
    Place(PlaceChoice),
    Save,
    Edit(usize),
    Cancel,
    /// Keeps a generated card as the learner's own (it moves to their tab).
    Keep(usize),
    Delete(usize),
    DeleteConfirm,
}

/// A row of the form's palace picker: one object, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceChoice(pub Option<Place>);

impl std::fmt::Display for PlaceChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            None => f.write_str("No palace object"),
            Some(p) => write!(f, "{} house · {}", p.topic, p.title),
        }
    }
}

fn msg(m: FormMsg) -> Message {
    Message::Card(m)
}

/// The memory cards panel, in place of the chat's messages.
pub fn panel(app: &App) -> Element<'_, Message> {
    let now = mnemo_core::chat_store::now_secs();
    if let Some(round) = &app.match_round {
        return match_board(app, round, now);
    }
    let mut col = Column::new().spacing(12).padding(Padding {
        top: 16.0,
        right: 22.0,
        bottom: 16.0,
        left: 16.0,
    });
    col = col.push(
        text(
            "A question on the front, the answer on the back. Your own, and the ones Mnemo \
             writes as it teaches. Each one comes back just before you would \
             forget it.",
        )
        .size(13)
        .color(MUTED),
    );
    col = col.push(crate::chat::review_invite(app, app.checks.due_count(now)));
    let tab = app.card_tab;
    let mut tabs = row![].spacing(6).align_y(Alignment::Center);
    for t in Tab::ALL {
        tabs = tabs.push(
            button(
                row![
                    text(t.label()).size(14).font(SEMIBOLD),
                    text(t.cards(app).len().to_string()).size(13).color(MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 14])
            .style(ui::toggle_chip(t == tab))
            .on_press(Message::CardTab(t)),
        );
    }
    col = col.push(tabs);
    // The form writes the learner's own cards; on the generated tab it shows only while
    // one of those is being edited.
    if tab == Tab::Mine || app.card_form.editing.is_some() {
        col = col.push(form(app));
    } else {
        col = col.push(
            text(
                "Mnemo writes these as it teaches. Keep one as your own to move it to \
                 Created by me, or press More like this on one of your own cards and the \
                 new ones arrive here, in the same pack.",
            )
            .size(13)
            .color(MUTED),
        );
    }
    let on_tab = tab.cards(app);
    let in_pack = |pack: &str| -> Vec<usize> {
        on_tab
            .iter()
            .copied()
            .filter(|&i| mnemo_core::flash::same_pack(app.checks.pack_of(i), pack))
            .collect()
    };
    // Packs are shared by the two tabs: the one picked stays picked across them.
    let packs = app.checks.packs();
    let shown = app.card_pack.as_deref();
    if !packs.is_empty() {
        let mut counts: Vec<(Option<String>, usize)> = vec![(None, on_tab.len())];
        counts.extend(packs.iter().map(|p| (Some(p.clone()), in_pack(p).len())));
        if !app.checks.in_pack("").is_empty() {
            counts.push((Some(String::new()), in_pack("").len()));
        }
        col = col.push(pack_pills(counts, shown));
    }
    let all = match shown {
        Some(pack) => in_pack(pack),
        None => on_tab.clone(),
    };
    let count = format!(
        "{} card{}",
        all.len(),
        if all.len() == 1 { "" } else { "s" }
    );
    let mut head = row![text(match shown {
        Some("") => format!("No pack · {count}"),
        Some(pack) => format!("{pack} · {count}"),
        None => count,
    })
    .size(13)
    .font(SEMIBOLD)
    .width(Length::Fill)]
    .align_y(Alignment::Center);
    // One pack at a time can be reviewed on its own, with its cards from both tabs.
    if let Some(pack) = shown {
        let due = app
            .checks
            .due_in_pack(pack, now, mnemo_core::checks::REVIEW_LIMIT)
            .len();
        if due > 0 {
            head = head.push(
                button(text(format!("Review {due} in this pack")).size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::ReviewPack(pack.to_string())),
            );
        }
    }
    // A quick match round with the shown cards, when there are enough of them.
    let pack = shown.map(str::to_string);
    if mnemo_core::matching::Round::new(&app.checks, pack.as_deref(), now, 1).is_some() {
        head = head.push(
            button(text("Quick match").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::MatchStart(pack)),
        );
    }
    if let Some(pack) = shown.filter(|p| !p.is_empty()) {
        head = head.push(
            button(text("Share pack").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::SharePack(pack.to_string())),
        );
        head = head.push(
            button(text("For Anki").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::AnkiExport(pack.to_string())),
        );
    }
    if !all.is_empty() || shown.is_some() {
        col = col.push(head.spacing(6));
    }
    if let Some(note) = &app.share_note {
        col = col.push(text(note.as_str()).size(12).color(MUTED));
    }
    if all.is_empty() {
        col = col.push(
            text(match (tab, shown) {
                (Tab::Mine, None) => "No cards of your own yet. Add your first one above.",
                (Tab::Mine, Some(_)) => {
                    "None of your own cards are in this pack. Add one above, or look under \
                     Generated."
                }
                (Tab::Generated, None) => {
                    "Nothing generated yet. Ask Mnemo to teach you something and it will \
                     write cards for the lesson."
                }
                (Tab::Generated, Some(_)) => {
                    "No generated cards in this pack. Press More like this on one of your \
                     own cards to have Mnemo write some."
                }
            })
            .size(13)
            .color(MUTED),
        );
    } else {
        for i in all {
            col = col.push(card_row(app, i, &app.checks.cards[i], now));
        }
    }
    scrollable(container(col).max_width(crate::chat::READING_WIDTH))
        .height(Length::Fill)
        .into()
}

/// The packs as pills: every card, each pack and the cards in none, each with how many
/// of the tab's cards it holds.
/// A quick match round: fronts on the left, backs shuffled on the right; pick one of
/// each that belong together.
fn match_board<'a>(
    _app: &'a App,
    round: &'a mnemo_core::matching::Round,
    now: u64,
) -> Element<'a, Message> {
    use mnemo_core::matching::{clock, Side};
    let title = match round.pack.as_deref() {
        Some("") => "Quick match · no pack".to_string(),
        Some(p) => format!("Quick match · {p}"),
        None => "Quick match".to_string(),
    };
    let status = match round.finished {
        Some(_) => round.result(),
        None => format!(
            "{} · {} left{}",
            clock(round.seconds(now)),
            round.left(),
            match round.misses {
                0 => String::new(),
                1 => " · 1 miss".to_string(),
                m => format!(" · {m} misses"),
            }
        ),
    };
    let head = row![
        icon(&ui::CARDS, 18.0, ui::ACCENT_INK),
        text(title).size(18).font(SEMIBOLD).width(Length::Fill),
        button(text("Close").size(13))
            .padding([5, 12])
            .style(ui::chip)
            .on_press(Message::MatchClose),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let tile = |label: &'a str, side: Side, pair: usize| -> Element<'a, Message> {
        let matched = round.matched[pair];
        let picked = round.picked == Some((side, pair));
        let missed = round.missed.is_some_and(|(f, b)| match side {
            Side::Front => f == pair,
            Side::Back => b == pair,
        });
        let b = button(
            text(label.to_string())
                .size(14)
                .color(if matched { FAINT } else { TEXT }),
        )
        .width(Length::Fill)
        .padding([10, 14])
        .style(move |t: &iced::Theme, st| {
            let mut s = ui::choice(picked)(t, st);
            s.border.radius = 10.0.into();
            if matched {
                s.background = None;
                s.shadow = iced::Shadow::default();
                s.border.color = ui::BORDER;
                s.text_color = FAINT;
            } else if missed {
                s.border.color = ui::BAD;
                s.border.width = 2.0;
            }
            s
        });
        if matched || round.finished.is_some() {
            b.into()
        } else {
            b.on_press(Message::MatchPick(side, pair)).into()
        }
    };
    let fronts = round
        .pairs
        .iter()
        .enumerate()
        .fold(column![].spacing(8), |c, (i, (f, _))| {
            c.push(tile(f, Side::Front, i))
        });
    let backs = round.backs.iter().fold(column![].spacing(8), |c, &p| {
        c.push(tile(&round.pairs[p].1, Side::Back, p))
    });
    let mut col = Column::new()
        .push(
            column![
        head,
        text(
            "Pick a question, then its answer. A warm-up: matching shows the answer, so your \
             cards' reviews still come from recalling them."
        )
        .size(13)
        .color(MUTED),
        text(status).size(14).font(SEMIBOLD),
        row![fronts.width(Length::Fill), backs.width(Length::Fill)].spacing(14),
    ]
            .spacing(12),
        )
        .spacing(12)
        .padding(Padding {
            top: 16.0,
            right: 22.0,
            bottom: 16.0,
            left: 16.0,
        });
    if round.finished.is_some() {
        col = col.push(
            row![
                button(text("Play again").size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::MatchStart(round.pack.clone())),
                button(text("Back to cards").size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::MatchClose),
            ]
            .spacing(8),
        );
    }
    scrollable(container(col).max_width(crate::chat::READING_WIDTH))
        .height(Length::Fill)
        .into()
}

fn pack_pills<'a>(
    counts: Vec<(Option<String>, usize)>,
    shown: Option<&str>,
) -> Element<'a, Message> {
    let mut pills = row![text("Packs").size(13).color(MUTED)]
        .spacing(6)
        .align_y(Alignment::Center);
    for (pack, n) in counts {
        let active = match (&pack, shown) {
            (None, None) => true,
            (Some(p), Some(s)) => mnemo_core::flash::same_pack(p, s),
            _ => false,
        };
        let name = match pack.as_deref() {
            None => "All",
            Some("") => "No pack",
            Some(p) => p,
        };
        pills = pills.push(
            button(
                text(format!("{name} {n}"))
                    .size(13)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 12])
            .style(ui::pill(active))
            .on_press(Message::CardPack(pack)),
        );
    }
    pills.wrap().into()
}

fn form(app: &App) -> Element<'_, Message> {
    let f = &app.card_form;
    let line = |placeholder: &'static str, value: &str, on: fn(String) -> FormMsg| {
        text_input(placeholder, value)
            .on_input(move |v| msg(on(v)))
            .on_submit(msg(FormMsg::Save))
            .size(14)
            .padding([8, 10])
            .style(ui::filter_input)
    };
    let mut places = vec![PlaceChoice(None)];
    for house in &app.palace.palace.houses {
        for item in &house.items {
            places.push(PlaceChoice(Some(Place {
                topic: house.topic.clone(),
                title: item.title.clone(),
            })));
        }
    }
    let has_objects = places.len() > 1;
    let mut col = column![
        text(if f.editing.is_some() {
            "Edit card"
        } else {
            "New card"
        })
        .size(13)
        .font(SEMIBOLD),
        line("Front: the question", &f.front, FormMsg::Front),
        line("Back: the answer", &f.back, FormMsg::Back),
    ]
    .spacing(8);
    // Cloze: a sentence with [bracketed] phrases and no back makes one card per phrase.
    let cloze = if f.editing.is_none() && f.back.trim().is_empty() {
        mnemo_core::flash::cloze(&f.front).len()
    } else {
        0
    };
    col = col.push(
        text(match cloze {
            0 => "Or write a sentence with [brackets] round the words to hide, and leave the \
back empty: one card per bracket."
                .to_string(),
            1 => "1 cloze card: the bracketed words are hidden on its front.".to_string(),
            n => format!("{n} cloze cards: each hides one bracketed phrase."),
        })
        .size(12)
        .color(ui::FAINT),
    );
    if has_objects {
        col = col.push(
            row![
                icon(&ui::HOUSE, 15.0, MUTED),
                text("Hint from your palace")
                    .size(13)
                    .color(MUTED)
                    .wrapping(text::Wrapping::None),
                pick_list(places, Some(PlaceChoice(f.place.clone())), |p| msg(
                    FormMsg::Place(p)
                ))
                .text_size(13)
                .padding([5, 8])
                .width(Length::Fill)
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    col = col.push(line(
        if has_objects {
            "Or a hint in your own words (optional)"
        } else {
            "A hint in your own words (optional)"
        },
        &f.hint,
        FormMsg::Hint,
    ));
    // The pack: typed, or picked from the ones there are.
    let pack = f
        .pack
        .clone()
        .or_else(|| app.card_pack.clone())
        .unwrap_or_default();
    let mut pack_row = row![
        icon(&ui::FOLDER, 15.0, MUTED),
        text_input("Pack (optional), for example Biology", &pack)
            .on_input(|v| msg(FormMsg::Pack(v)))
            .on_submit(msg(FormMsg::Save))
            .size(14)
            .padding([8, 10])
            .style(ui::filter_input),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    for p in app.checks.packs().into_iter().take(4) {
        if mnemo_core::flash::same_pack(&p, &pack) {
            continue;
        }
        pack_row = pack_row.push(
            button(text(p.clone()).size(12).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(msg(FormMsg::Pack(p))),
        );
    }
    col = col.push(pack_row);
    if let Some(e) = &f.error {
        col = col.push(text(e.clone()).size(12).color(ui::BAD));
    }
    let mut actions = row![button(
        text(match (f.editing.is_some(), cloze) {
            (true, _) => "Save".to_string(),
            (false, 0) => "Add card".to_string(),
            (false, 1) => "Add 1 cloze card".to_string(),
            (false, n) => format!("Add {n} cloze cards"),
        })
        .size(14)
        .color(ui::ON_ACCENT)
    )
    .padding([7, 16])
    .style(ui::round(ui::ACCENT, true))
    .on_press(msg(FormMsg::Save))]
    .spacing(8)
    .align_y(Alignment::Center);
    if f.editing.is_some() {
        actions = actions.push(
            button(text("Cancel").size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(msg(FormMsg::Cancel)),
        );
    }
    container(col.push(actions))
        .padding(14)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// One card in the panel's list: both sides, when it is due, where it came from and
/// where its hint comes from, with edit and delete.
fn card_row<'a>(app: &'a App, i: usize, card: &'a Card, now: u64) -> Element<'a, Message> {
    let Check::Flash(f) = &card.check else {
        return Space::new().height(0).into();
    };
    let mut notes = vec![crate::palace_view::due_label(
        card.recall.due,
        card.recall.is_new() && card.recall.is_due(now),
        now,
    )];
    if app.card_pack.is_none() && !f.pack.is_empty() {
        notes.push(format!("in {}", f.pack));
    }
    if !card.concept.is_empty() {
        notes.push(format!("from “{}”", card.concept));
    }
    if f.picture.is_some() {
        notes.push("picture card".to_string());
    }
    match f.hint(&app.palace.palace, card.chat.as_deref()) {
        Some(Hint::Palace { house, .. }) => notes.push(format!("hint in the {house} house")),
        Some(Hint::Words(_)) => notes.push("hint in words".to_string()),
        None => {}
    }
    let words = column![
        text(f.front.clone()).size(14).color(TEXT),
        text(f.back.clone()).size(13).color(MUTED),
        text(notes.join(" · ")).size(12).color(FAINT),
    ]
    .spacing(2)
    .width(Length::Fill);
    let mut line = row![words].spacing(6).align_y(Alignment::Center);
    if app.card_form.deleting == Some(i) {
        line = line
            .push(
                button(text("Delete").size(12).color(ui::on(ui::BAD)))
                    .padding([5, 10])
                    .style(ui::round(ui::BAD, true))
                    .on_press(msg(FormMsg::DeleteConfirm)),
            )
            .push(
                button(text("Keep").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(FormMsg::Cancel)),
            );
    } else {
        // What links the tabs: a generated card can be kept as the learner's own, and
        // one of their own can ask Mnemo for more like it (they arrive under Generated).
        line = line.push(if app.checks.is_mine(i) {
            button(
                text("More like this")
                    .size(12)
                    .wrapping(text::Wrapping::None),
            )
            .padding([4, 10])
            .style(ui::chip)
            .on_press_maybe((!app.conversation.is_streaming()).then_some(Message::CardMore(i)))
        } else {
            button(text("Keep as mine").size(12).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(msg(FormMsg::Keep(i)))
        });
        line = line
            .push(
                button(icon(&ui::PENCIL, 15.0, FAINT))
                    .padding(6)
                    .style(ui::icon_button)
                    .on_press(msg(FormMsg::Edit(i))),
            )
            .push(
                button(icon(&ui::TRASH, 15.0, FAINT))
                    .padding(6)
                    .style(ui::icon_button)
                    .on_press(msg(FormMsg::Delete(i))),
            );
    }
    column![
        ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER),
        container(line).padding([6, 2]),
    ]
    .into()
}

/// What the Hint button shows: the palace object to walk to, or the card's own words.
fn hint_box<'a>(hint: Hint) -> Element<'a, Message> {
    let body: Element<'a, Message> = match hint {
        Hint::Palace { house, image } => row![
            icon(&ui::HOUSE, 16.0, ui::ACCENT_INK),
            column![
                text(format!("In your {house} house"))
                    .size(12)
                    .font(SEMIBOLD),
                text(image).size(14).color(TEXT),
                text("Walk to it in your head. What does it stand for?")
                    .size(12)
                    .color(MUTED),
            ]
            .spacing(2),
        ]
        .spacing(8)
        .into(),
        Hint::Words(words) => row![
            icon(&ui::BULB, 16.0, ui::ACCENT_INK),
            text(words).size(14).color(TEXT),
        ]
        .spacing(8)
        .into(),
    };
    container(body)
        .padding([8, 10])
        .width(Length::Fill)
        .style(ui::hint_panel)
        .into()
}

/// A memory card in a review: its front with **Hint** and **Show answer**; once turned,
/// its back and the three marks. A missed card stays up with its answer.
pub fn face<'a>(app: &'a App, r: &'a Review, card: &'a Card, f: &'a Flash) -> Column<'a, Message> {
    let mut col = column![text(f.front.clone())
        .size(30)
        .line_height(1.2)
        .font(ui::DISPLAY)]
    .spacing(16);
    if let Some(p) = &f.picture {
        col = col.push(crate::occlude::picture(p, r.turned));
    }
    let hint = f.hint(&app.palace.palace, card.chat.as_deref());
    let hint_icon = match &hint {
        Some(Hint::Words(_)) => &ui::BULB,
        _ => &ui::HOUSE,
    };
    let has_hint = hint.is_some();
    if let (true, Some(h)) = (r.hinted, hint) {
        col = col.push(hint_box(h));
    }
    if !r.turned {
        let mut actions = row![button(text("Show answer").size(15).color(ui::ON_ACCENT))
            .padding([10, 18])
            .style(ui::round(ui::ACCENT, true))
            .on_press(Message::FlashShow)]
        .spacing(8)
        .align_y(Alignment::Center);
        if has_hint && !r.hinted {
            actions = actions.push(
                button(
                    row![icon(hint_icon, 14.0, MUTED), text("Hint").size(13)]
                        .spacing(6)
                        .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .style(ui::chip)
                .on_press(Message::FlashHint),
            );
        }
        return col.push(
            actions
                .push(Space::new().width(Length::Fill))
                .push(text("Space or Enter").size(11).color(FAINT)),
        );
    }
    col = col
        .push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER))
        .push(text(f.back.clone()).size(20).line_height(1.4).color(TEXT));
    if r.grade.is_some() {
        return col;
    }
    col = col.push(
        text(if r.hinted {
            "How well did you remember it? After the hint it comes back after the same wait."
        } else {
            "How well did you remember it?"
        })
        .size(12)
        .color(MUTED),
    );
    let now = mnemo_core::chat_store::now_secs();
    let mut marks = row![].spacing(8);
    for g in GRADES {
        let label = match g {
            Grade::Remembered => "I remembered it",
            Grade::Half => "Half",
            Grade::Missed => "I missed it",
        };
        // When it comes back if marked so. Another try in the same review leaves the
        // schedule as it is, so it says nothing.
        let back = match (g, r.card()) {
            (Grade::Missed, _) => "Again today".to_string(),
            (_, Some(i)) if !r.retry() => {
                let due = app.checks.back_after(i, g, r.hinted, now);
                sentence(&mnemo_core::stats::due_words(due, now))
            }
            _ => String::new(),
        };
        marks = marks.push(
            button(
                column![text(label).size(15).font(SEMIBOLD)]
                    .push((!back.is_empty()).then(|| text(back).size(13).color(MUTED)))
                    .spacing(3)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(ui::quiet_button(false))
            .on_press(Message::FlashGrade(g)),
        );
    }
    col.push(marks)
        .push(text("Keys 1 to 3").size(12).color(FAINT))
}

/// The words with a capital first letter.
fn sentence(words: &str) -> String {
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Under a reply that made cards: what was kept, and the way to the cards panel. The cards
/// of a reply that was `cut_off` aren't kept, and the card says so.
pub fn reply_card<'a>(app: &'a App, set: &'a Set, cut_off: bool) -> Element<'a, Message> {
    let n = set.cards.len();
    let lost = cut_off
        && !set
            .cards
            .iter()
            .any(|c| app.checks.find(&c.front).is_some());
    let mut col = column![row![
        icon(&ui::CARDS, 16.0, ui::ACCENT_INK),
        text(format!(
            "{n} memory card{} {}",
            if n == 1 { "" } else { "s" },
            if lost { "not saved" } else { "for later" }
        ))
        .size(13)
        .font(SEMIBOLD)
        .width(Length::Fill),
        button(text("Open cards").size(12))
            .padding([4, 10])
            .style(ui::chip)
            .on_press(Message::CardTab(Tab::Generated)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(4);
    for c in &set.cards {
        // Only the fronts: the backs are what the learner will be asked for.
        let kept = app.checks.find(&c.front).is_some();
        col = col.push(
            container(
                text(c.front.clone())
                    .size(13)
                    .color(if kept { TEXT } else { FAINT }),
            )
            .padding([2, 8]),
        );
    }
    let placed = set.cards.iter().any(|c| c.place.is_some());
    col = col.push(
        container(
            text(if lost {
                "The reply was cut off before they were saved."
            } else if placed {
                "They join your reviews in an hour, with a hint from your memory palace."
            } else {
                "They join your reviews in an hour."
            })
            .size(12)
            .color(MUTED),
        )
        .padding([2, 8]),
    );
    container(col)
        .padding([10, 12])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}
