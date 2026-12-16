//! The keyboard shortcuts: the app-wide ones (⌘/ shows them all, ⌘⇧P runs a command by
//! name, ⌘N starts a chat, ⌘K searches everything) and the sheet that lists every
//! shortcut, grouped by where it works, and the search panel. Cmd is Ctrl off the Mac.

use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, text, text_input, Column,
};
use iced::{Alignment, Background, Color, Element, Length, Theme};

use crate::ui::{self, FAINT, MUTED, TEXT};
use crate::{App, Message};

/// An app-wide shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    /// ⌘/: show or hide the shortcut sheet.
    Sheet,
    /// ⌘⇧P: the slash-command menu, to run a command by name.
    Palette,
    /// ⌘N: a new chat.
    NewChat,
    /// ⌘K: search everything.
    Search,
    /// ⌘+ and ⌘−: bigger or smaller text; ⌘0: the usual size.
    Bigger,
    Smaller,
    UsualSize,
}

impl Global {
    /// The app-wide shortcut a key press stands for, if any.
    pub fn from_press(key: &Key, modifiers: Modifiers) -> Option<Global> {
        if !modifiers.command() || modifiers.alt() {
            return None;
        }
        match key.as_ref() {
            Key::Character("/") | Key::Character("?") => Some(Global::Sheet),
            Key::Character(c) if c.eq_ignore_ascii_case("p") && modifiers.shift() => {
                Some(Global::Palette)
            }
            Key::Character(c) if c.eq_ignore_ascii_case("n") && !modifiers.shift() => {
                Some(Global::NewChat)
            }
            Key::Character(c) if c.eq_ignore_ascii_case("k") && !modifiers.shift() => {
                Some(Global::Search)
            }
            Key::Character("+") | Key::Character("=") => Some(Global::Bigger),
            Key::Character("-") | Key::Character("_") => Some(Global::Smaller),
            Key::Character("0") => Some(Global::UsualSize),
            _ => None,
        }
    }

    pub fn message(self) -> Message {
        match self {
            Global::Sheet => Message::ShortcutsToggle,
            Global::Palette => Message::PaletteOpen,
            Global::NewChat => Message::ChatNew,
            Global::Search => Message::SearchOpen,
            Global::Bigger => Message::TextStep(true),
            Global::Smaller => Message::TextStep(false),
            Global::UsualSize => Message::TextSize(mnemo_core::display::TextSize::Usual),
        }
    }
}

/// Every shortcut, by where it works: (group, [(keys, what it does)]).
pub const SHEET: [(&str, &[(&str, &str)]); 5] = [
    (
        "Anywhere",
        &[
            ("⌘ /", "Show or hide this list"),
            ("⌘ ⇧ P", "Run a command by name"),
            ("⌘ N", "Start a new chat"),
            ("⌘ K", "Search chats, notes, cards, papers and the palace"),
            ("⌘ +, ⌘ −, ⌘ 0", "Bigger, smaller or usual text size"),
        ],
    ),
    (
        "Writing a message",
        &[
            ("Enter", "Send"),
            ("⇧ Enter", "New line"),
            ("/", "Commands: a hint, a quick check, wrap up, a review…"),
            ("↑ ↓, Enter, Esc", "Move through, run or close the commands"),
        ],
    ),
    (
        "Quick checks",
        &[
            (
                "1 – 5",
                "Pick an option (A – E too, outside the message box)",
            ),
            ("Enter", "Next question in a review"),
        ],
    ),
    (
        "Reviews and memory cards",
        &[
            ("Space or Enter", "Show the answer, then the next card"),
            ("1 2 3", "Remembered, half, missed"),
            ("Esc", "End the review"),
        ],
    ),
    (
        "Videos",
        &[
            ("Space", "Play or pause"),
            ("← →", "Back or forward 5 seconds"),
            ("F", "Full window"),
            ("Esc", "Leave full window"),
        ],
    ),
];

/// Whether `key` closes the sheet while it is open.
pub fn closes(key: &Key) -> bool {
    matches!(key, Key::Named(Named::Escape))
}

/// The sheet, over the rest of the window: a click outside it or Esc closes it.
pub fn sheet<'a>() -> Element<'a, Message> {
    let mut groups = column![row![
        text("Keyboard shortcuts")
            .size(16)
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..iced::Font::DEFAULT
            })
            .color(TEXT)
            .width(Length::Fill),
        button(text("Close").size(12))
            .padding([4, 10])
            .style(ui::chip)
            .on_press(Message::ShortcutsToggle),
    ]
    .align_y(Alignment::Center)]
    .spacing(14);
    for (group, keys) in SHEET {
        let mut col = column![text(group).size(12).color(MUTED)].spacing(6);
        for (k, what) in keys {
            col = col.push(
                row![
                    container(text(*k).size(12).color(TEXT))
                        .padding([2, 8])
                        .style(ui::editor_panel),
                    text(*what).size(13).color(TEXT),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        groups = groups.push(col);
    }
    groups = groups.push(text("Cmd is Ctrl outside the Mac.").size(11).color(FAINT));
    let card = container(groups)
        .padding(20)
        .max_width(460)
        .style(ui::editor_panel);
    let backdrop = mouse_area(
        container(opaque(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.35,
                    ..Color::BLACK
                })),
                ..container::Style::default()
            }),
    )
    .on_press(Message::ShortcutsToggle);
    backdrop.into()
}

/// The key-press listener for the app-wide shortcuts, and Esc while the sheet or the
/// search is open.
pub fn listen(sheet_open: bool) -> iced::Subscription<Message> {
    let global = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            Global::from_press(&key, modifiers).map(Global::message)
        }
        _ => None,
    });
    if !sheet_open {
        return global;
    }
    let close = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) if closes(&key) => {
            Some(Message::ShortcutsToggle)
        }
        _ => None,
    });
    iced::Subscription::batch([global, close])
}

/// The search box's widget id, to focus it.
pub const SEARCH_ALL: &str = "search-everything";

/// The search panel (⌘K): a box, then what was found, grouped by kind. Picking a hit
/// opens it; Esc or a click outside closes the panel.
pub fn search<'a>(app: &'a App) -> Element<'a, Message> {
    use mnemo_core::search::Hit;
    let query = app.search_all.as_deref().unwrap_or_default();
    let mut col = column![
        text_input("Search chats, notes, cards, papers and the palace", query)
            .id(SEARCH_ALL)
            .on_input(Message::SearchAll)
            .on_submit(Message::SearchPick(0))
            .size(15)
            .padding([10, 12])
            .style(ui::filter_input)
    ]
    .spacing(10);
    let hits = &app.search_hits;
    if !query.trim().is_empty() && hits.is_empty() {
        col = col.push(text("Nothing found.").size(13).color(MUTED));
    }
    let mut list = Column::new().spacing(4);
    let mut last = "";
    for (i, h) in hits.iter().enumerate() {
        if h.kind() != last {
            last = h.kind();
            list = list.push(
                container(text(last).size(12).color(MUTED)).padding(iced::Padding {
                    top: if i == 0 { 0.0 } else { 8.0 },
                    ..iced::Padding::ZERO
                }),
            );
        }
        let (main, sub): (String, Option<String>) = match h {
            Hit::Chat { title, snippet, .. } => (title.clone(), snippet.clone()),
            Hit::Note { name, line, .. } => (line.clone(), Some(name.clone())),
            Hit::Card {
                question, answer, ..
            } => (question.clone(), Some(answer.clone())),
            Hit::Paper { title, .. } => (title.clone(), None),
            Hit::Palace { title, topic } => (title.clone(), Some(format!("In the {topic} house"))),
        };
        let mut body = column![text(main).size(14).color(TEXT)].spacing(1);
        if let Some(sub) = sub.filter(|s| !s.is_empty()) {
            body = body.push(text(sub).size(12).color(MUTED));
        }
        list = list.push(
            button(body)
                .width(Length::Fill)
                .padding([5, 8])
                .style(if i == 0 { ui::chip } else { ui::icon_button })
                .on_press(Message::SearchPick(i)),
        );
    }
    col = col.push(scrollable(list).height(Length::Fixed(420.0)));
    col = col.push(
        text("Enter opens the first · Esc closes")
            .size(11)
            .color(FAINT),
    );
    let card = container(col)
        .padding(16)
        .max_width(620)
        .style(ui::editor_panel);
    mouse_area(
        container(opaque(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .padding(iced::Padding {
                top: 80.0,
                ..iced::Padding::ZERO
            })
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.35,
                    ..Color::BLACK
                })),
                ..container::Style::default()
            }),
    )
    .on_press(Message::SearchClose)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_keys_map_to_shortcuts() {
        let cmd = Modifiers::COMMAND;
        let ch = |c: &str| Key::Character(c.into());
        assert_eq!(Global::from_press(&ch("/"), cmd), Some(Global::Sheet));
        assert_eq!(
            Global::from_press(&ch("P"), cmd | Modifiers::SHIFT),
            Some(Global::Palette)
        );
        assert_eq!(
            Global::from_press(&ch("p"), cmd),
            None,
            "⌘P alone is not it"
        );
        assert_eq!(Global::from_press(&ch("n"), cmd), Some(Global::NewChat));
        assert_eq!(Global::from_press(&ch("k"), cmd), Some(Global::Search));
        assert_eq!(Global::from_press(&ch("="), cmd), Some(Global::Bigger));
        assert_eq!(Global::from_press(&ch("-"), cmd), Some(Global::Smaller));
        assert_eq!(Global::from_press(&ch("0"), cmd), Some(Global::UsualSize));
        assert_eq!(Global::from_press(&ch("/"), Modifiers::empty()), None);
        assert!(closes(&Key::Named(Named::Escape)));
    }

    #[test]
    fn the_sheet_lists_every_app_wide_shortcut() {
        let anywhere: Vec<&str> = SHEET[0].1.iter().map(|(k, _)| *k).collect();
        assert_eq!(anywhere, ["⌘ /", "⌘ ⇧ P", "⌘ N", "⌘ K", "⌘ +, ⌘ −, ⌘ 0"]);
    }
}
