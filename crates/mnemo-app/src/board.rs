//! The stage: most of the window, where one picture is shown at a time while Mnemo talks
//! about it. The sidebar at its left chooses what is on it (the lesson's pictures, the memory
//! cards, the palace, the 3D model, the mind map) or opens a drawer beside it (past
//! chats, files, what the learner knows). The conversation is never replaced by any of
//! them: it stays at the window's right.

use iced::font::Weight;
use iced::widget::{
    button, canvas, column, container, row, scrollable, text, tooltip, Column, Row, Space,
};
use iced::{border, Alignment, Background, Element, Font, Length, Theme};

use mnemo_app::sketch;
use mnemo_app::talk::Phase;
use mnemo_voice::speech::Pace;

use crate::chat::{self, AnimClock, ReplyBlock};
use crate::ui::{self, icon, MUTED, TEXT};
use crate::{App, Message, PlayerPlace, Playing, Tab, VoiceMsg};

/// Width over height of the scenes and animations.
pub const ASPECT: f32 = 1.6;

/// What a drawing sent on its own says.
pub const ABOUT_DRAWING: &str = "Look at what I drew on the picture.";

/// Width of the sidebar.
pub const RAIL: f32 = 212.0;

/// What the board is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The lesson's pictures (or, before a lesson, Mnemo's opening question).
    Lesson,
    /// The 3D model, the memory palace, the editor or an open file.
    Workspace,
    Cards,
    /// The picture card editor.
    Occlude,
    Map,
}

pub fn stage(app: &App) -> Stage {
    if app.occlude.is_some() {
        Stage::Occlude
    } else if app.cards_open {
        Stage::Cards
    } else if app.map_open {
        Stage::Map
    } else if app.workspace_open {
        Stage::Workspace
    } else {
        Stage::Lesson
    }
}

/// The lesson's video playing on the board, if one is. On any other page it plays in its
/// card in the conversation instead.
pub fn playing(app: &App) -> Option<&Playing> {
    app.player
        .as_ref()
        .filter(|p| matches!(p.place, PlayerPlace::Chat(_)) && stage(app) == Stage::Lesson)
}

// ---------------------------------------------------------------------------------------
// The sidebar

pub fn rail(app: &App) -> Element<'_, Message> {
    let on = stage(app);
    let palace = on == Stage::Workspace && app.palace_shown && app.active.is_none();
    let due = app.checks.due_count(mnemo_core::chat_store::now_secs());
    let drawer = |t: Tab| app.sidebar_open && !app.history_open && app.tab == t;
    let review = if due > 0 {
        Message::ReviewStart
    } else {
        Message::RailCards
    };
    let top = column![
        item(
            &ui::BOARD,
            "Learn",
            on == Stage::Lesson && app.review.is_none(),
            0,
            Message::RailLearn,
        ),
        item(
            &ui::RETRY,
            "Review",
            on == Stage::Lesson && app.review.is_some(),
            due,
            review,
        ),
        item(
            &ui::CARDS,
            "Cards",
            matches!(on, Stage::Cards | Stage::Occlude),
            0,
            Message::RailCards,
        ),
        item(
            &ui::HOUSE,
            "Memory palace",
            palace,
            app.palace.due_now(),
            Message::ShowPalace,
        ),
        item(
            &ui::CUBE,
            "3D models",
            on == Stage::Workspace && !palace,
            0,
            Message::ShowModel,
        ),
        item(&ui::MAP, "Mind map", on == Stage::Map, 0, Message::RailMap),
    ]
    .spacing(2);
    let bottom = column![
        item(
            &ui::HISTORY,
            "Lessons",
            app.history_open,
            0,
            Message::ToggleHistory,
        ),
        item(
            &ui::FOLDER,
            "Files",
            drawer(Tab::Files),
            0,
            Message::RailDrawer(Tab::Files),
        ),
        item(
            &ui::PERSON,
            "You",
            drawer(Tab::You),
            0,
            Message::RailDrawer(Tab::You),
        ),
    ]
    .spacing(2);
    let name = container(text("Mnemo").size(17).font(ui::DISPLAY)).padding([4, 10]);
    container(column![
        name,
        Space::new().height(14),
        top,
        Space::new().height(Length::Fill),
        bottom
    ])
    .padding([16, 10])
    .width(RAIL)
    .height(Length::Fill)
    .style(ui::stage)
    .into()
}

fn item<'a>(
    mark: &std::sync::LazyLock<iced::widget::svg::Handle>,
    label: &'a str,
    active: bool,
    count: usize,
    on_press: Message,
) -> Element<'a, Message> {
    let ink = if active { TEXT } else { MUTED };
    let mut face = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(icon(mark, 18.0, ink))
        .push(
            text(label)
                .size(14)
                .font(Font {
                    weight: Weight::Medium,
                    ..ui::BODY
                })
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
        );
    if count > 0 {
        face = face.push(ui::count_badge(count));
    }
    button(face.height(Length::Fill))
        .width(Length::Fill)
        .height(36)
        .padding([0, 10])
        .style(ui::nav_button(active))
        .on_press(on_press)
        .into()
}

/// The drawer beside the sidebar: past chats, or files, activity and what the learner knows.
pub fn drawer(app: &App) -> Option<Element<'_, Message>> {
    if app.history_open {
        return Some(
            container(column![
                container(text("Lessons").size(18).font(ui::DISPLAY)).padding([14, 18]),
                chat::history(app)
            ])
            .width(340)
            .height(Length::Fill)
            .style(ui::sidebar_panel)
            .into(),
        );
    }
    app.sidebar_open.then(|| crate::sidebar::view(app))
}

// ---------------------------------------------------------------------------------------
// The stage

pub fn view(app: &App) -> Element<'_, Message> {
    match stage(app) {
        Stage::Lesson => lesson(app),
        Stage::Workspace => app.workspace(),
        Stage::Cards => page("Memory cards", crate::cards::panel(app)),
        Stage::Occlude => match &app.occlude {
            Some(ed) => page("Picture cards", crate::occlude::panel(ed)),
            None => lesson(app),
        },
        Stage::Map => page("Mind map", crate::mind_map::panel(app)),
    }
}

/// A page of the app shown on the board (cards, the map), under its title.
fn page<'a>(title: &'static str, body: Element<'a, Message>) -> Element<'a, Message> {
    container(column![
        container(text(title).size(24).font(ui::DISPLAY)).padding([18, 16]),
        container(body).height(Length::Fill)
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(ui::page)
    .into()
}

/// Every picture of the open chat, in order: (message, block).
pub fn pictures(app: &App) -> Vec<(usize, usize)> {
    app.chat_blocks
        .iter()
        .enumerate()
        .flat_map(|(m, blocks)| {
            blocks.iter().enumerate().filter_map(move |(b, block)| {
                matches!(
                    block,
                    ReplyBlock::Animation(_)
                        | ReplyBlock::Predict(_)
                        | ReplyBlock::Scene(_)
                        | ReplyBlock::Model(_)
                        | ReplyBlock::Plot(_)
                )
                .then_some((m, b))
            })
        })
        .collect()
}

/// The picture on the board: the one the learner put back, or the latest.
pub fn current(app: &App) -> Option<(usize, usize)> {
    let all = pictures(app);
    app.board_pick
        .filter(|k| all.contains(k))
        .or(all.last().copied())
}

fn block(app: &App, (m, b): (usize, usize)) -> Option<&ReplyBlock> {
    app.chat_blocks.get(m)?.get(b)
}

fn title_of(block: &ReplyBlock) -> String {
    match block {
        ReplyBlock::Animation(a) | ReplyBlock::Predict(a) => a.title().to_string(),
        ReplyBlock::Scene(s) => s.heading().to_string(),
        ReplyBlock::Model(m) => m.title.clone(),
        ReplyBlock::Plot(p) if p.title.is_empty() => "Graph".to_string(),
        ReplyBlock::Plot(p) => p.title.clone(),
        _ => String::new(),
    }
}

/// The scene or animation on the board as it stands now, to lay a drawing over.
pub fn shapes(app: &App) -> Option<Vec<mnemo_app::animations::Shape>> {
    let k = current(app)?;
    let t = clock(app, k).t;
    match block(app, k)? {
        ReplyBlock::Animation(a) | ReplyBlock::Predict(a) => {
            Some(mnemo_app::animations::draw(*a, t))
        }
        ReplyBlock::Scene(s) => Some(s.frame(t)),
        _ => None,
    }
}

fn clock(app: &App, key: (usize, usize)) -> AnimClock {
    app.anim_clocks.get(&key).copied().unwrap_or(AnimClock {
        t: 0.0,
        paused: app.reduce_motion(),
    })
}

/// In the conversation, the line a picture leaves behind: its title, and whether it is on
/// the board now. Pressing it puts it back.
pub fn shelf_line<'a>(app: &App, msg: usize, b: usize, block: &ReplyBlock) -> Element<'a, Message> {
    let here = stage(app) == Stage::Lesson && current(app) == Some((msg, b));
    button(
        row![
            icon(&ui::BOARD, 17.0, ui::ACCENT_INK),
            text(title_of(block))
                .size(14)
                .width(Length::Fill)
                .font(Font {
                    weight: Weight::Medium,
                    ..ui::BODY
                }),
            text(if here { "Showing" } else { "Show" })
                .size(12)
                .color(ui::MUTED),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 12])
    .style(ui::choice(here))
    .on_press(Message::BoardShow(msg, b))
    .into()
}

/// The lesson: the picture, what is being said under it, and the pictures so
/// far along the bottom.
fn lesson(app: &App) -> Element<'_, Message> {
    let key = current(app);
    // A video has the board to itself while it is open.
    let video = playing(app);
    let shown = key
        .filter(|_| video.is_none())
        .and_then(|k| block(app, k).map(|b| (k, b)));

    let mut head = Row::new().spacing(8).align_y(Alignment::Center).push(
        text(shown.map(|(_, b)| title_of(b)).unwrap_or_default())
            .size(24)
            .font(ui::DISPLAY)
            .color(TEXT)
            .width(Length::Fill),
    );
    let covered =
        matches!(shown, Some(((m, b), ReplyBlock::Predict(_))) if chat::predicting(app, m, b));
    if let Some(((m, b), kind)) = shown {
        let moves = matches!(
            kind,
            ReplyBlock::Animation(_) | ReplyBlock::Predict(_) | ReplyBlock::Scene(_)
        );
        if moves && !covered {
            let paused = clock(app, (m, b)).paused;
            head = head
                .push(tool(
                    if paused { &ui::PLAY } else { &ui::PAUSE },
                    if paused { "Play" } else { "Pause" },
                    false,
                    Message::AnimToggle(m, b),
                ))
                .push(tool(
                    &ui::RETRY,
                    "From the start",
                    false,
                    Message::AnimRestart(m, b),
                ))
                .push(tool(
                    &ui::PENCIL,
                    "Draw on it to ask",
                    app.sketch.is_drawing(),
                    Message::Sketch(if app.sketch.is_drawing() {
                        sketch::Msg::Close
                    } else {
                        sketch::Msg::Open
                    }),
                ));
        }
    }
    head = head.push(if app.chat_open {
        tool(&ui::EXPAND, "Bigger picture", false, Message::ToggleChat)
    } else {
        tool(
            &ui::CHAT,
            "Show the conversation",
            false,
            Message::ToggleChat,
        )
    });

    let picture: Element<'_, Message> = match shown {
        Some(((m, b), kind)) => match kind {
            ReplyBlock::Predict(a) if covered => covered_picture(a.title(), m, b),
            ReplyBlock::Animation(a) | ReplyBlock::Predict(a) => {
                canvas(a.diagram(clock(app, (m, b)).t))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            ReplyBlock::Scene(s) => canvas(s.board(clock(app, (m, b)).t, Message::PointAt))
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            ReplyBlock::Model(_) => match app.models.get(&(m, b)) {
                Some(view) => view.view(Message::Model),
                None => Space::new().into(),
            },
            ReplyBlock::Plot(p) => container(crate::graph::card(p, app.plots.get(&(m, b)), m, b))
                .style(ui::page)
                .into(),
            _ => Space::new().into(),
        },
        None => match video {
            Some(p) => container(chat::player_view(p, true))
                .padding(12)
                .style(ui::editor_panel)
                .into(),
            None => Space::new().into(),
        },
    };

    // The learner's drawing lies over a scene or animation, and the tools under it.
    let drawable = shown
        .is_some_and(|(_, k)| !matches!(k, ReplyBlock::Plot(_) | ReplyBlock::Model(_)))
        && !covered;
    let picture: Element<'_, Message> = if drawable {
        iced::widget::stack![picture, sketch::layer(&app.sketch, Message::Sketch)].into()
    } else {
        picture
    };
    let tools = (drawable && app.sketch.is_drawing())
        .then(|| container(sketch::toolbar(&app.sketch, Message::Sketch)).center_x(Length::Fill));

    let mut col = column![
        head,
        container(picture).width(Length::Fill).height(Length::Fill),
    ]
    .spacing(12)
    .push(tools)
    .push(speech(app, shown));
    if let Some(strip) = strip(app, key) {
        col = col.push(strip);
    }
    container(col.padding([20, 28]))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(ui::stage)
        .into()
}

fn tool<'a>(
    mark: &std::sync::LazyLock<iced::widget::svg::Handle>,
    hint: &'a str,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    tooltip(
        button(icon(mark, 18.0, TEXT))
            .padding(9)
            .style(ui::quiet_button(active))
            .on_press(on_press),
        container(text(hint).size(12)).padding([4, 8]),
        tooltip::Position::Bottom,
    )
    .style(ui::tooltip_box)
    .into()
}

/// A predict-first picture before the learner's guess.
fn covered_picture<'a>(title: &'a str, m: usize, b: usize) -> Element<'a, Message> {
    container(
        column![
            text("What do you think happens?")
                .size(32)
                .font(ui::DISPLAY)
                .color(TEXT),
            text(format!(
                "Say or type your guess about “{title}”. The picture plays as soon as you do, \
                 and a wrong guess helps it stick."
            ))
            .size(17)
            .color(MUTED)
            .align_x(Alignment::Center),
            button(text("Just show me").size(14))
                .padding([8, 16])
                .style(ui::quiet_button(false))
                .on_press(Message::AnimReveal(m, b)),
        ]
        .spacing(16)
        .max_width(520)
        .align_x(Alignment::Center),
    )
    .center(Length::Fill)
    .into()
}

/// What is being said: the sentence Mnemo is on while it talks, otherwise what the
/// picture shows at this moment; then the talking controls and the step it is on.
fn speech<'a>(
    app: &'a App,
    shown: Option<((usize, usize), &'a ReplyBlock)>,
) -> Element<'a, Message> {
    let mut col = Column::new().spacing(10).width(Length::Fill);
    let line = said(app)
        .or_else(|| drawing(app).map(str::to_string))
        .or_else(|| match shown? {
            // On a call these lines are what is being said, and that isn't about a picture
            // from an earlier answer.
            ((m, _), _) if app.talk.is_some() && m + 1 != app.chat_blocks.len() => None,
            (_, ReplyBlock::Predict(_)) => None,
            (k, ReplyBlock::Animation(a)) => Some(a.caption(clock(app, k).t)),
            (k, ReplyBlock::Scene(s)) => Some(s.caption(clock(app, k).t)),
            (_, ReplyBlock::Plot(_)) => {
                Some("Point at a curve to read it, or change it below.".to_string())
            }
            (_, ReplyBlock::Model(m)) => (!m.note.is_empty()).then(|| m.note.clone()),
            _ => None,
        });
    if let Some(line) = line {
        col = col.push(text(line).size(21).line_height(1.35).color(TEXT));
    }
    let steps = steps(app, shown);
    let controls = talk_controls(app);
    if steps.is_some() || controls.is_some() {
        col = col.push(
            row![container(Column::new().push(controls)).width(Length::Fill)]
                .push(steps)
                .spacing(16)
                .align_y(Alignment::Center),
        );
    }
    if let Some(thing) = &app.pointed_at {
        let ask = |label: &'static str, question: String| {
            button(text(label).size(14))
                .padding([7, 14])
                .style(ui::quiet_button(false))
                .on_press(Message::AskAbout(question))
        };
        col = col.push(
            row![
                text(thing.as_str()).size(17).font(ui::DISPLAY).color(TEXT),
                ask(
                    "What is this?",
                    format!("What is “{thing}” in this picture?")
                ),
                ask(
                    "What does it do here?",
                    format!(
                        "What does “{thing}” do in this picture, and what would happen without it?"
                    )
                ),
                button(text("Close").size(14))
                    .padding([7, 10])
                    .style(ui::quiet_button(false))
                    .on_press(Message::PointAt(String::new())),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

/// Which step of a scene is showing, in words and as a bar for each: press one to go to it.
fn steps<'a>(
    app: &App,
    shown: Option<((usize, usize), &ReplyBlock)>,
) -> Option<Element<'a, Message>> {
    let Some((k, ReplyBlock::Scene(s))) = shown else {
        return None;
    };
    let n = s.beats();
    if n < 2 {
        return None;
    }
    let at = s.beat_index(clock(app, k).t);
    let mut bars = Row::new().spacing(4);
    for i in 0..n {
        bars = bars.push(
            button(
                container(ui::swatch(
                    if i <= at { ui::ACCENT } else { ui::LINE },
                    Length::Fixed(if n > 6 { 26.0 } else { 44.0 }),
                    4.0,
                    2.0.into(),
                ))
                .center_y(20),
            )
            .padding(0)
            .style(|_: &Theme, _| button::Style::default())
            .on_press(Message::BoardBeat(k.0, k.1, i)),
        );
    }
    Some(
        row![
            text(format!("Step {} of {n}", at + 1))
                .size(14)
                .color(MUTED),
            bars
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into(),
    )
}

/// While a picture is still being written: what Mnemo is doing, so the wait has a reason.
fn drawing(app: &App) -> Option<&'static str> {
    let m = app.conversation.messages.last().filter(|m| m.streaming)?;
    unfinished_picture(&m.text)
}

/// The kind of picture `text` ends in the middle of, in Mnemo's words.
fn unfinished_picture(text: &str) -> Option<&'static str> {
    let (at, words) = [
        ("```scene", "I'm drawing this for you…"),
        ("```model", "I'm building this for you…"),
    ]
    .into_iter()
    .filter_map(|(fence, words)| text.rfind(fence).map(|at| (at + fence.len(), words)))
    .max_by_key(|(at, _)| *at)?;
    (!text[at..].contains("\n```")).then_some(words)
}

/// The sentence being said aloud, if any.
fn said(app: &App) -> Option<String> {
    // The learner's own words, as they say them.
    if let Some(words) = app.talk.as_ref()?.hearing_words() {
        return Some(words);
    }
    // A video says its own words.
    if playing(app).is_some_and(|p| p.player.is_playing()) {
        return None;
    }
    let (_, n) = app.narration.as_ref()?;
    n.caption().map(str::to_string)
}

/// During a spoken conversation, what the learner can do right now: hold Mnemo, hear the
/// line again, say they are done, or take a hint when a question has them stuck.
pub fn talk_controls(app: &App) -> Option<Element<'_, Message>> {
    let t = app.talk.as_ref()?;
    let key = |label: &'static str, m: Message| {
        button(text(label).size(14))
            .padding([7, 14])
            .style(ui::quiet_button(false))
            .on_press(m)
    };
    let mut r = Row::new().spacing(8).align_y(Alignment::Center);
    let said_something = app.narration.is_some();
    match t.phase() {
        _ if t.muted() && t.phase() == Phase::Listening && !t.paused() => {
            r = r.push(note("You're muted. I can't hear you."));
        }
        Phase::Starting => r = r.push(note("Getting my voice ready…")),
        Phase::Thinking => r = r.push(note("Thinking…")),
        Phase::WritingDown => r = r.push(note("Got it…")),
        Phase::Speaking => {
            r = r
                .push(key("Pause", Message::Voice(VoiceMsg::TalkPause)))
                .push(key("Say that again", Message::Voice(VoiceMsg::TalkAgain)))
                .push(pace(t.pace()))
                .push(note(if t.muted() {
                    "You're muted. I can't hear you."
                } else {
                    "Or just talk: I'll stop and listen."
                }));
        }
        Phase::Hearing => {
            r = r
                .push(level(t.level()))
                .push(key("I'm done", Message::Voice(VoiceMsg::TalkDone)))
                .push(note("Take your time."));
        }
        Phase::Listening if t.paused() => {
            r = r
                .push(key("Carry on", Message::Voice(VoiceMsg::TalkPause)))
                .push(note("Paused. Ask me anything."));
        }
        Phase::Listening => {
            r = r.push(level(t.level()));
            if app.offer_help {
                r = r
                    .push(key(
                        "Give me a hint",
                        Message::ChatSuggest("Give me a small hint, not the answer.".into()),
                    ))
                    .push(key(
                        "Ask it another way",
                        Message::ChatSuggest("Ask me that in a different way.".into()),
                    ));
            } else {
                r = r.push(note("Your turn. I'm listening."));
            }
            if said_something {
                r = r.push(key("Say that again", Message::Voice(VoiceMsg::TalkAgain)));
            }
        }
    }
    let secs = t.lasted().as_secs();
    let time = text(format!("{}:{:02}", secs / 60, secs % 60))
        .size(14)
        .color(MUTED);
    let ends = row![
        time,
        if t.muted() {
            button(text("Unmute").size(14).color(ui::ON_ACCENT))
                .padding([7, 14])
                .style(ui::round(ui::ACCENT, true))
                .on_press(Message::Voice(VoiceMsg::TalkMute))
        } else {
            key("Mute", Message::Voice(VoiceMsg::TalkMute))
        },
        key("End", Message::Voice(VoiceMsg::Talk)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    Some(
        row![container(r.wrap()).width(Length::Fill), ends]
            .spacing(16)
            .align_y(Alignment::Center)
            .into(),
    )
}

fn note<'a>(words: &'a str) -> Element<'a, Message> {
    text(words).size(15).color(MUTED).into()
}

/// How quickly Mnemo talks, as one key that goes to the next speed.
fn pace<'a>(now: Pace) -> Element<'a, Message> {
    let (label, next) = match now {
        Pace::Slower => ("Slower", Pace::Normal),
        Pace::Normal => ("Usual speed", Pace::Faster),
        Pace::Faster => ("Faster", Pace::Slower),
    };
    tooltip(
        button(text(label).size(14))
            .padding([7, 14])
            .style(ui::quiet_button(false))
            .on_press(Message::Voice(VoiceMsg::TalkPace(next))),
        container(text("How quickly I talk").size(12)).padding([4, 8]),
        tooltip::Position::Top,
    )
    .style(ui::tooltip_box)
    .into()
}

/// How loud the learner is, as bars that rise and fall.
fn level<'a>(now: f32) -> Element<'a, Message> {
    let mut bars = Row::new().spacing(3).height(22).align_y(Alignment::Center);
    for share in [0.45, 0.8, 1.0, 0.7, 0.4] {
        let h = 4.0 + 18.0 * (now * share * 1.4).clamp(0.0, 1.0);
        bars = bars.push(
            container(Space::new().width(4).height(h)).style(|_: &Theme| container::Style {
                background: Some(Background::Color(ui::BLUE)),
                border: border::rounded(2),
                ..container::Style::default()
            }),
        );
    }
    bars.into()
}

/// The chat's pictures so far, once there are two: press one to put it back.
fn strip(app: &App, on: Option<(usize, usize)>) -> Option<Element<'_, Message>> {
    let all = pictures(app);
    if all.len() < 2 {
        return None;
    }
    let mut r = Row::new().spacing(8);
    for k in all {
        let title = block(app, k).map(title_of).unwrap_or_default();
        r = r.push(
            button(text(title).size(13).wrapping(text::Wrapping::None))
                .padding([6, 12])
                .style(ui::quiet_button(on == Some(k)))
                .on_press(Message::BoardShow(k.0, k.1)),
        );
    }
    Some(
        scrollable(r)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .anchor_right()
            .width(Length::Fill)
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_being_written_says_so_until_it_is_whole() {
        assert_eq!(unfinished_picture("Your heart is"), None);
        assert!(unfinished_picture("```scene\nheart").is_some());
        assert!(unfinished_picture("```scene\nheart\n```\nSo").is_none());
        let second = "```scene\nheart\n```\nSo\n```model\ntitle: x";
        assert!(unfinished_picture(second).unwrap().contains("building"));
    }
}
