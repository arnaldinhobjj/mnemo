//! Shared look of the app: the colour palette, fonts, small SVG icons and widget styles.
//!
//! The look is a night classroom. The board is a deep night-blue stage ([`NIGHT`]) where
//! one picture is shown at a time; everything the learner reads and presses sits on cool
//! paper ([`BG`]) beside it. Gold ([`ACCENT`]) is kept for the one main action on a
//! screen: a gold key that sinks when pressed. Mnemo's own blue ([`BLUE`]) marks what is
//! chosen or live. Titles are in the pixel face ([`DISPLAY`]), everything else in
//! Atkinson Hyperlegible ([`BODY`]), drawn for easy reading.

use std::path::Path;
use std::sync::LazyLock;

use iced::widget::{button, container, svg, text, text_input};
use iced::{border, Background, Border, Color, Element, Length, Theme};
use mnemo_core::activity::ActivityKind;
use mnemo_core::project::FileKind;

// ---------------------------------------------------------------------------------------
// Palette

/// Paper: the conversation, pages and cards sit on it.
pub const BG: Color = rgb(0xf6, 0xf7, 0xfc);
pub const SIDEBAR_BG: Color = rgb(0xec, 0xee, 0xf8);
pub const EDITOR_BG: Color = rgb(0xff, 0xff, 0xff);
pub const TEXT: Color = rgb(0x1b, 0x1d, 0x3a);
pub const MUTED: Color = rgb(0x5c, 0x60, 0x84);
pub const FAINT: Color = rgb(0x74, 0x78, 0x99);
/// Quiet dividers.
pub const BORDER: Color = rgb(0xdd, 0xe0, 0xf0);
/// The outline of controls: chips, inputs and the composer.
pub const LINE: Color = rgb(0xbf, 0xc4, 0xe0);
pub const GUIDE: Color = rgb(0xdd, 0xe0, 0xf0);
pub const HOVER: Color = Color::from_rgba(0.106, 0.114, 0.227, 0.07);
/// A selected row or a chosen toggle.
pub const SELECTED: Color = rgb(0xd8, 0xe8, 0xff);
/// Gold: the one main action on a screen, and counts of what is waiting. A fill only.
pub const ACCENT: Color = rgb(0xff, 0xc8, 0x3d);
/// The side of a gold key, seen under it until it is pressed.
const ACCENT_EDGE: Color = rgb(0xd1, 0x95, 0x12);
/// Text and icons on an [`ACCENT`] fill.
pub const ON_ACCENT: Color = rgb(0x1b, 0x1d, 0x3a);
/// Where an icon or a small link should stand out on paper: a readable step of Mnemo's blue.
pub const ACCENT_INK: Color = rgb(0x25, 0x5f, 0xb3);
/// Mnemo's blue.
pub const BLUE: Color = rgb(0x5a, 0xa9, 0xf5);
/// The visor's cyan: what is live on the board (the beat being told, listening).
pub const CYAN: Color = rgb(0x7c, 0xf0, 0xff);
/// Links in replies.
pub const LINK: Color = rgb(0x25, 0x5f, 0xb3);
pub const OK: Color = rgb(0x1a, 0x80, 0x4c);
/// An idea that has landed but is not proven yet: [`OK`] not yet filled in.
pub const LANDED: Color = rgb(0x86, 0xc9, 0x9e);
pub const BUSY: Color = rgb(0xa8, 0x68, 0x00);
pub const BAD: Color = rgb(0xc9, 0x31, 0x3a);

/// The board, from its darkest (the rail, the edges) to its lightest.
pub const NIGHT_DEEP: Color = rgb(0x0f, 0x11, 0x2e);
pub const NIGHT: Color = rgb(0x14, 0x17, 0x3a);
pub const NIGHT_RAISED: Color = rgb(0x22, 0x26, 0x5a);
pub const NIGHT_LINE: Color = rgb(0x3a, 0x3f, 0x7d);
/// Text on the board.
pub const ON_NIGHT: Color = rgb(0xf3, 0xf5, 0xff);
pub const ON_NIGHT_MUTED: Color = rgb(0xb1, 0xb7, 0xe0);

/// The reading face (Atkinson Hyperlegible Next, bundled; SIL OFL), the app's default.
pub const BODY: iced::Font = iced::Font::with_name("Atkinson Hyperlegible Next");

/// The pixel face for titles, 18 px and up (Pixelify Sans, bundled; SIL OFL).
pub const DISPLAY: iced::Font = iced::Font {
    family: iced::font::Family::Name("Pixelify Sans"),
    weight: iced::font::Weight::Semibold,
    ..iced::Font::DEFAULT
};

/// The bundled faces' files, loaded at start-up. One file per weight: a variable font
/// answers only for its default weight, and other weights would fall back to a system face.
pub const FONT_FILES: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/PixelifySans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Medium.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Bold.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Italic.ttf"),
];

/// The soft shadow under a card that floats over others (a menu, the composer).
pub fn soft_shadow(d: f32) -> iced::Shadow {
    iced::Shadow {
        color: Color {
            a: 0.13,
            ..NIGHT_DEEP
        },
        offset: iced::Vector::new(0.0, d),
        blur_radius: d * 3.0,
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

pub fn theme() -> Theme {
    Theme::custom(
        "Mnemo",
        iced::theme::Palette {
            background: BG,
            text: TEXT,
            primary: ACCENT,
            success: OK,
            warning: BUSY,
            danger: BAD,
        },
    )
}

/// Colour of each activity kind in the Activity panel's bar and legend.
pub fn kind_colour(kind: ActivityKind) -> Color {
    match kind {
        ActivityKind::File => rgb(0x2f, 0x7a, 0xe5),
        ActivityKind::Model => rgb(0x1b, 0x1d, 0x3a),
        ActivityKind::Thinking => rgb(0x19, 0xb3, 0x9b),
        ActivityKind::Tool => rgb(0xf0, 0xa5, 0x00),
        ActivityKind::Brain => rgb(0x9b, 0x7b, 0xe0),
        ActivityKind::Voice => rgb(0xd0, 0x6a, 0xa8),
    }
}

// ---------------------------------------------------------------------------------------
// Code: syntax colours in ink on white. Code is highlighted with iced's `Base16Ocean`
// theme (the one chat code blocks use) and each of its colours is mapped to one of these.

pub const CODE_KEYWORD: Color = rgb(0x6b, 0x2f, 0xd6);
pub const CODE_STRING: Color = LINK;
pub const CODE_NUMBER: Color = rgb(0xc2, 0x41, 0x0c);
pub const CODE_FUNCTION: Color = rgb(0x1d, 0x4e, 0xd8);
pub const CODE_TYPE: Color = rgb(0x0f, 0x76, 0x6e);
pub const CODE_VARIABLE: Color = rgb(0xc0, 0x26, 0x3a);

/// The ink colour for a `Base16Ocean` syntax colour; anything unknown reads as plain text.
pub fn code_colour(c: Color) -> Color {
    let [r, g, b, _] = c.into_rgba8();
    match (r, g, b) {
        (0x65, 0x73, 0x7e) | (0x4f, 0x5b, 0x66) => FAINT, // comments
        (0xb4, 0x8e, 0xad) => CODE_KEYWORD,
        (0xa3, 0xbe, 0x8c) => CODE_STRING,
        (0xd0, 0x87, 0x70) | (0xab, 0x79, 0x67) => CODE_NUMBER,
        (0x8f, 0xa1, 0xb3) => CODE_FUNCTION,
        (0xeb, 0xcb, 0x8b) | (0x96, 0xb5, 0xb4) => CODE_TYPE,
        (0xbf, 0x61, 0x6a) => CODE_VARIABLE,
        _ => TEXT,
    }
}

// ---------------------------------------------------------------------------------------
// Icons: 24×24 line drawings, tinted with the colour passed in.

macro_rules! icon_svg {
    ($name:ident, $body:expr) => {
        pub static $name: LazyLock<svg::Handle> = LazyLock::new(|| {
            svg::Handle::from_memory(
                concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" "#,
                    r#"stroke="black" stroke-width="1.8" stroke-linecap="round" "#,
                    r#"stroke-linejoin="round">"#,
                    $body,
                    "</svg>"
                )
                .as_bytes(),
            )
        });
    };
}

icon_svg!(CHEVRON_RIGHT, r#"<path d="M9.5 6l6 6-6 6"/>"#);
icon_svg!(CHEVRON_DOWN, r#"<path d="M6 9.5l6 6 6-6"/>"#);
icon_svg!(
    SEARCH,
    r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>"#
);
icon_svg!(
    COLLAPSE,
    r#"<path d="M8 3.5l4 4 4-4M8 20.5l4-4 4 4M4 12h16"/>"#
);
icon_svg!(
    HISTORY,
    r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1"/><path d="M3.5 4.5v4h4"/><path d="M12 7.5V12l3 2"/>"#
);
icon_svg!(
    TRASH,
    r#"<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5M10 10.5v6M14 10.5v6"/>"#
);
icon_svg!(CHECK, r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#);
icon_svg!(
    BULB,
    r#"<path d="M9 17.5h6M10 21h4"/><path d="M8.5 14.5a6 6 0 1 1 7 0c-.6.5-1 1.2-1 2v1h-5v-1c0-.8-.4-1.5-1-2z"/>"#
);
icon_svg!(
    RETRY,
    r#"<path d="M20 12a8 8 0 1 1-2.4-5.7"/><path d="M20 4.5v4h-4"/>"#
);
icon_svg!(
    PENCIL,
    r#"<path d="M4.5 19.5l1-4.5L15.5 5a2.1 2.1 0 0 1 3 3l-10 10z"/><path d="M13.5 7l3 3"/>"#
);
icon_svg!(
    LIST,
    r#"<path d="M10 6.5h10M10 12h10M10 17.5h10"/><path d="M4 5.5l1.5-1v4M3.8 14.2c.3-.9 2.4-.9 2.4.3 0 .9-2.4 1.6-2.4 2.5h2.6"/>"#
);
icon_svg!(
    FOLDER,
    r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h3.8l2 2h7.2a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>"#
);
icon_svg!(
    CUBE,
    r#"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>"#
);
icon_svg!(
    DOC,
    r#"<path d="M6.5 3h7.5l4.5 4.5V21h-12z"/><path d="M14 3v4.5h4.5M9 12.5h6.5M9 16.5h6.5"/>"#
);
icon_svg!(
    FILE,
    r#"<path d="M6.5 3h7.5l4.5 4.5V21h-12z"/><path d="M14 3v4.5h4.5"/>"#
);
icon_svg!(
    CODE,
    r#"<path d="M8.5 7.5L4 12l4.5 4.5M15.5 7.5L20 12l-4.5 4.5"/>"#
);
icon_svg!(
    BRACES,
    r#"<path d="M9 4.5H8a2 2 0 0 0-2 2v3a2.5 2.5 0 0 1-2 2.5 2.5 2.5 0 0 1 2 2.5v3a2 2 0 0 0 2 2h1M15 4.5h1a2 2 0 0 1 2 2v3a2.5 2.5 0 0 0 2 2.5 2.5 2.5 0 0 0-2 2.5v3a2 2 0 0 1-2 2h-1"/>"#
);
icon_svg!(
    IMAGE,
    r#"<rect x="3.5" y="5" width="17" height="14" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M20.5 15.5l-4.5-4.5-8.5 8"/>"#
);
icon_svg!(
    VIDEO,
    r#"<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M10.5 9.2l4.5 2.8-4.5 2.8z"/>"#
);
icon_svg!(
    AUDIO,
    r#"<path d="M9 17.5V6l10-2v11.5"/><circle cx="6.5" cy="17.5" r="2.5"/><circle cx="16.5" cy="15.5" r="2.5"/>"#
);
icon_svg!(ARROW_UP, r#"<path d="M12 19V5.5M6 11.5l6-6 6 6"/>"#);
icon_svg!(
    STOP,
    r#"<rect x="7" y="7" width="10" height="10" rx="2" fill="black"/>"#
);
icon_svg!(
    CHAT,
    r#"<path d="M4.5 6.5a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H10l-4.5 3.5v-3.5a1 1 0 0 1-1-1z"/>"#
);
icon_svg!(
    HOUSE,
    r#"<path d="M3.5 11L12 4l8.5 7"/><path d="M5.5 9.5V20h13V9.5"/><path d="M10 20v-5.5h4V20"/>"#
);
icon_svg!(
    MIC,
    r#"<rect x="9" y="3.5" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3"/>"#
);
icon_svg!(
    WAVE,
    r#"<path d="M4 10v4M8 6.5v11M12 4v16M16 8v8M20 10.5v3"/>"#
);
icon_svg!(
    CARDS,
    r#"<rect x="7.5" y="8.5" width="13" height="10" rx="2"/><path d="M4 14.5V7.5a2 2 0 0 1 2-2h10.5"/>"#
);
icon_svg!(
    TUNE,
    r#"<path d="M4 7.5h9M17.5 7.5H20M4 16.5h3M11.5 16.5H20"/><circle cx="15.2" cy="7.5" r="2.2"/><circle cx="9.2" cy="16.5" r="2.2"/>"#
);
icon_svg!(
    MAP,
    r#"<circle cx="6" cy="12" r="2.5"/><circle cx="18" cy="6" r="2.5"/><circle cx="18" cy="18" r="2.5"/><path d="M8.3 10.9l7.4-3.8M8.3 13.1l7.4 3.8"/>"#
);
icon_svg!(
    PERSON,
    r#"<circle cx="12" cy="8" r="3.8"/><path d="M4.5 20c.8-4 3.8-6 7.5-6s6.7 2 7.5 6"/>"#
);
icon_svg!(
    BOARD,
    r#"<rect x="3.5" y="4.5" width="17" height="11.5" rx="1.5"/><path d="M12 15.5v2M8 20.5l4-3 4 3"/>"#
);
icon_svg!(PLAY, r#"<path d="M8 5.5l10.5 6.5L8 18.5z" fill="black"/>"#);
icon_svg!(PAUSE, r#"<path d="M8.5 6v12M15.5 6v12" stroke-width="3"/>"#);
icon_svg!(CLOSE, r#"<path d="M7 7l10 10M17 7L7 17"/>"#);
icon_svg!(
    BELL,
    r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/>"#
);
icon_svg!(
    BELL_OFF,
    r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/><path d="M4 4l16 16"/>"#
);
icon_svg!(
    EXPAND,
    r#"<path d="M4.5 9.5v-5h5M19.5 9.5v-5h-5M4.5 14.5v5h5M19.5 14.5v5h-5"/>"#
);
icon_svg!(
    SHRINK,
    r#"<path d="M9.5 4.5v5h-5M14.5 4.5v5h5M9.5 19.5v-5h-5M14.5 19.5v-5h5"/>"#
);
icon_svg!(PLUS, r#"<path d="M12 5.5v13M5.5 12h13"/>"#);
icon_svg!(
    EXTERNAL,
    r#"<path d="M14 4.5h5.5V10M19.5 4.5L11 13M17.5 14v4.5a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V8.5A1.5 1.5 0 0 1 6 7h4.5"/>"#
);

/// An icon at `size` pixels, tinted `colour`.
pub fn icon<'a, M: 'a>(handle: &LazyLock<svg::Handle>, size: f32, colour: Color) -> Element<'a, M> {
    svg((**handle).clone())
        .width(size)
        .height(size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(colour),
        })
        .into()
}

/// The icon and colour for a file, chosen by its kind and extension.
pub fn file_icon(path: &Path) -> (&'static LazyLock<svg::Handle>, Color) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match FileKind::from_path(path) {
        FileKind::Model3d => (&CUBE, rgb(0x7c, 0x5c, 0xe0)),
        FileKind::Image => (&IMAGE, rgb(0x2e, 0x9e, 0x6b)),
        FileKind::Video => (&VIDEO, rgb(0xd9, 0x48, 0x5a)),
        FileKind::Audio => (&AUDIO, rgb(0x9b, 0x59, 0xd0)),
        FileKind::Pdf => (&DOC, rgb(0xd9, 0x3a, 0x35)),
        FileKind::Text => match ext.as_str() {
            "rs" | "py" | "js" | "ts" | "html" | "css" | "wgsl" => (&CODE, rgb(0xd9, 0x70, 0x1f)),
            "json" | "toml" | "yaml" | "yml" | "csv" => (&BRACES, rgb(0xb8, 0x8a, 0x12)),
            _ => (&DOC, rgb(0x3b, 0x7d, 0xd8)),
        },
        FileKind::Other => (&FILE, MUTED),
    }
}

// ---------------------------------------------------------------------------------------
// Widget styles

/// A flat row: no background until hovered; a soft rounded highlight when selected.
pub fn row_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match (selected, status) {
            (true, _) => Some(SELECTED),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(HOVER),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: TEXT,
            border: border::rounded(8),
            ..button::Style::default()
        }
    }
}

/// A small icon-only button, muted until hovered.
pub fn icon_button(theme: &Theme, status: button::Status) -> button::Style {
    row_button(false)(theme, status)
}

/// A pill tab: filled when active, plain muted text otherwise.
pub fn pill(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match (active, status) {
            (true, _) => Some(SELECTED),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(HOVER),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { TEXT } else { MUTED },
            border: border::rounded(10),
            ..button::Style::default()
        }
    }
}

/// A file tab above the main area: raised with a border when active.
pub fn file_tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_colour) = match (active, status) {
            (true, _) => (Some(EDITOR_BG), EDITOR_BG),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                (Some(HOVER), Color::TRANSPARENT)
            }
            _ => (None, Color::TRANSPARENT),
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { TEXT } else { ON_NIGHT_MUTED },
            border: Border {
                color: border_colour,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    }
}

pub fn filter_input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(EDITOR_BG),
        border: Border {
            color: if focused { BLUE } else { LINE },
            width: 1.0,
            radius: 10.0.into(),
        },
        icon: MUTED,
        placeholder: FAINT,
        value: TEXT,
        selection: SELECTED,
    }
}

pub fn sidebar_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR_BG)),
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

/// A memory card's hint: a pale blue note.
pub fn hint_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(USER_BUBBLE)),
        text_color: Some(TEXT),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

/// Code and its output: a quiet panel with a thin rule, so the program reads first.
pub fn code_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR_BG)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..container::Style::default()
    }
}

pub fn editor_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        text_color: Some(TEXT),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..container::Style::default()
    }
}

/// A solid block of colour, for the Activity bar segments and legend swatches.
pub fn swatch<'a, M: 'a>(
    colour: Color,
    width: Length,
    height: f32,
    radius: border::Radius,
) -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            border: Border {
                radius,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A one-pixel line in the given colour.
pub fn line<'a, M: 'a>(width: Length, height: Length, colour: Color) -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}

/// A small accent pill with a count, e.g. objects due for review on the Palace button.
/// Shows "99+" beyond 99.
pub fn count_badge<'a, M: 'a>(n: usize) -> Element<'a, M> {
    let label = if n > 99 {
        "99+".to_string()
    } else {
        n.to_string()
    };
    container(text(label).size(11).color(ON_ACCENT))
        .padding([0, 6])
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(ACCENT)),
            border: border::rounded(999),
            ..container::Style::default()
        })
        .into()
}

/// How wide `content` is, in logical pixels, on one line at `size` in `font`. Measured
/// with the same text engine that draws it, so it matches what is shown.
pub fn text_width(content: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::text::Paragraph as _;
    let paragraph =
        iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::text::Text {
            content,
            bounds: iced::Size::INFINITE,
            size: size.into(),
            line_height: text::LineHeight::default(),
            font,
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Auto,
            wrapping: text::Wrapping::None,
        });
    paragraph.min_width()
}

/// `content` shortened with "…" so that it is at most `max` wide by `width`, or unchanged
/// when it already fits. iced cannot end a line with an ellipsis itself, so one-line labels
/// that may not fit (the chat title) go through this instead of being clipped mid-letter.
/// It cuts at a word break when that keeps at least three quarters of what fits, and never
/// leaves a space or stray punctuation before the "…".
pub fn ellipsize(content: &str, max: f32, width: impl Fn(&str) -> f32) -> String {
    let content = content.trim();
    if width(content) <= max {
        return content.to_string();
    }
    let ends: Vec<usize> = content
        .char_indices()
        .map(|(i, c)| i + c.len_utf8())
        .collect();
    let shortened = |end: usize| {
        let kept = content[..end].trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.' | '-' | '–' | '—')
        });
        format!("{kept}…")
    };
    // The most characters that still fit with the "…" (fitting grows with length).
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&shortened(ends[mid - 1])) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return "…".to_string();
    }
    let end = ends[lo - 1];
    let cut_inside_word = content[end..]
        .chars()
        .next()
        .is_some_and(|c| !c.is_whitespace());
    if cut_inside_word {
        if let Some(space) = content[..end].rfind(char::is_whitespace) {
            if content[..space].chars().count() * 4 >= lo * 3 {
                return shortened(space);
            }
        }
    }
    shortened(end)
}

/// The box behind a hover tooltip.
pub fn tooltip_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(NIGHT_DEEP)),
        text_color: Some(ON_NIGHT),
        border: border::rounded(8),
        ..container::Style::default()
    }
}

/// A pale wash of Mnemo's blue behind the learner's own messages.
pub const USER_BUBBLE: Color = rgb(0xdd, 0xea, 0xff);

/// A bordered chip that stays pressed while `active` (the chat's 3D and Chats buttons).
pub fn toggle_chip(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = chip(theme, status);
        if active {
            style.background = Some(Background::Color(SELECTED));
            style.border.color = BLUE;
        }
        style
    }
}

/// An outlined chip, used for suggested questions.
pub fn chip(_: &Theme, status: button::Status) -> button::Style {
    let disabled = matches!(status, button::Status::Disabled);
    let bg = match status {
        button::Status::Hovered => rgb(0xeb, 0xf3, 0xff),
        button::Status::Pressed => SELECTED,
        _ => EDITOR_BG,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if disabled { FAINT } else { TEXT },
        border: Border {
            color: match status {
                button::Status::Hovered | button::Status::Pressed => BLUE,
                button::Status::Disabled => BORDER,
                button::Status::Active => LINE,
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        ..button::Style::default()
    }
}

/// One of a set of answers the learner can still change (the questions before a lesson):
/// a chip that stays filled while it is the chosen one.
pub fn choice(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = chip(theme, status);
        if chosen {
            style.background = Some(Background::Color(SELECTED));
            style.border.color = BLUE;
        }
        style
    }
}

/// A slider: a blue rail up to a white handle that grows when hovered or dragged.
pub fn slider(_: &Theme, status: iced::widget::slider::Status) -> iced::widget::slider::Style {
    use iced::widget::slider;
    let radius = match status {
        slider::Status::Active => 7.0,
        slider::Status::Hovered | slider::Status::Dragged => 8.5,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (Background::Color(BLUE), Background::Color(LINE)),
            width: 4.0,
            border: border::rounded(2),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: Background::Color(Color::WHITE),
            border_width: 2.0,
            border_color: BLUE,
        },
    }
}

/// The main button (send, Save, Start…): a key in `fill` whose side shows under it until
/// it is pressed, when it sinks. Text on it should be [`on`] of the fill.
pub fn round(fill: Color, enabled: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let mut c = fill;
        let edge = if fill == ACCENT {
            ACCENT_EDGE
        } else {
            Color {
                r: fill.r * 0.7,
                g: fill.g * 0.7,
                b: fill.b * 0.7,
                a: 1.0,
            }
        };
        let side = |d: f32| iced::Shadow {
            color: edge,
            offset: iced::Vector::new(0.0, d),
            blur_radius: 0.0,
        };
        let shadow = match status {
            _ if !enabled => {
                c.a = 0.4;
                iced::Shadow::default()
            }
            button::Status::Pressed => iced::Shadow::default(),
            button::Status::Hovered => side(4.0),
            _ => side(3.0),
        };
        button::Style {
            background: Some(Background::Color(c)),
            text_color: on(fill),
            border: border::rounded(12),
            shadow,
            ..button::Style::default()
        }
    }
}

/// A button on the board: raised night blue, lit while `active`.
pub fn night_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active || hot {
                NIGHT_LINE
            } else {
                NIGHT_RAISED
            })),
            text_color: if matches!(status, button::Status::Disabled) {
                ON_NIGHT_MUTED
            } else {
                ON_NIGHT
            },
            border: Border {
                color: if active { CYAN } else { NIGHT_LINE },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// An item of the rail at the window's left: lit when its place is open.
pub fn rail_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: match (active, hot) {
                (true, _) => Some(Background::Color(NIGHT_LINE)),
                (false, true) => Some(Background::Color(NIGHT_RAISED)),
                _ => None,
            },
            text_color: if active { ON_NIGHT } else { ON_NIGHT_MUTED },
            border: border::rounded(12),
            ..button::Style::default()
        }
    }
}

/// The board behind the pictures: night blue, a little lighter toward the floor.
pub fn board(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(
            iced::gradient::Linear::new(std::f32::consts::PI)
                .add_stop(0.0, NIGHT)
                .add_stop(1.0, rgb(0x2d, 0x2a, 0x6b))
                .into(),
        )),
        text_color: Some(ON_NIGHT),
        ..container::Style::default()
    }
}

/// A slim scrollbar beside its content, never over it.
pub fn slim_scroll() -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::new()
            .width(6)
            .scroller_width(6)
            .spacing(6),
    )
}

/// The rail at the window's left.
pub fn rail(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(NIGHT_DEEP)),
        text_color: Some(ON_NIGHT),
        ..container::Style::default()
    }
}

/// The conversation's side of the window, and pages shown on the board.
pub fn paper(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG)),
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

/// Ink or white, whichever reads on `fill`.
pub fn on(fill: Color) -> Color {
    let luma = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b;
    if luma > 0.55 {
        ON_ACCENT
    } else {
        Color::WHITE
    }
}

/// The composer box: white, a quiet outline and a soft shadow.
pub fn composer_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        text_color: Some(TEXT),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: soft_shadow(4.0),
        ..container::Style::default()
    }
}

/// A borderless picker (depth and model) inside the composer.
pub fn quiet_pick(
    _: &Theme,
    status: iced::widget::pick_list::Status,
) -> iced::widget::pick_list::Style {
    let hovered = !matches!(status, iced::widget::pick_list::Status::Active);
    iced::widget::pick_list::Style {
        text_color: MUTED,
        placeholder_color: FAINT,
        handle_color: FAINT,
        background: Background::Color(if hovered { HOVER } else { Color::TRANSPARENT }),
        border: border::rounded(8),
    }
}

/// The drop-down list of a [`quiet_pick`]: a white outlined card.
pub fn quiet_menu(_: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: Background::Color(Color::WHITE),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 12.0.into(),
        },
        text_color: TEXT,
        selected_text_color: TEXT,
        selected_background: Background::Color(SELECTED),
        shadow: soft_shadow(6.0),
    }
}

#[cfg(test)]
mod tests {
    use super::ellipsize;

    /// Every character is 10 px wide, so `max` reads as a character count times ten.
    fn width(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn short_titles_are_left_alone() {
        assert_eq!(ellipsize("Engines", 200.0, width), "Engines");
        assert_eq!(ellipsize("  Engines ", 70.0, width), "Engines");
    }

    #[test]
    fn long_titles_end_with_an_ellipsis_at_a_word_break() {
        let title = "why does the camshaft turn at half the speed";
        let short = ellipsize(title, 230.0, width);
        assert_eq!(short, "why does the camshaft…");
        assert!(width(&short) <= 230.0);
        // The last word break would drop over a quarter of what fits, so cut mid-word.
        assert_eq!(ellipsize(title, 200.0, width), "why does the camsha…");
        // Cutting mid-word only when a word break would throw away too much.
        assert_eq!(
            ellipsize("Turbochargerwastegatecontrol", 120.0, width),
            "Turbocharge…"
        );
        assert_eq!(
            ellipsize("a Turbochargerwastegate", 120.0, width),
            "a Turbochar…"
        );
    }

    #[test]
    fn no_space_or_punctuation_before_the_ellipsis() {
        assert_eq!(
            ellipsize("Valves, cams and springs", 100.0, width),
            "Valves…"
        );
        assert_eq!(ellipsize("Cams — how they work", 80.0, width), "Cams…");
    }

    #[test]
    fn too_narrow_for_any_text_leaves_just_the_ellipsis() {
        assert_eq!(ellipsize("Camshaft", 15.0, width), "…");
        assert_eq!(ellipsize("Camshaft", 0.0, width), "…");
    }

    #[test]
    fn handles_text_beyond_ascii() {
        let short = ellipsize("Über die Nockenwelle und ihre Drehzahl", 150.0, width);
        assert!(short.ends_with('…'));
        assert!(width(&short) <= 150.0);
    }
}
