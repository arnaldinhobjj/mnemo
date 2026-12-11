//! Shared look of the app chrome: the colour palette, small SVG icons and widget styles.
//! The layout of the sidebar and file tabs follows the claude.ai file browser: flat rows,
//! chevrons, indent guides, rounded highlights and coloured file-type icons.

use std::path::Path;
use std::sync::LazyLock;

use iced::widget::{button, container, svg, text, text_input};
use iced::{border, Background, Border, Color, Element, Length, Theme};
use mnemo_core::activity::ActivityKind;
use mnemo_core::project::FileKind;

// ---------------------------------------------------------------------------------------
// Palette (claude.ai light: warm off-white chrome, white panels, near-black text)

pub const BG: Color = rgb(0xfa, 0xf9, 0xf5);
pub const SIDEBAR_BG: Color = rgb(0xff, 0xff, 0xff);
pub const EDITOR_BG: Color = rgb(0xff, 0xff, 0xff);
pub const TEXT: Color = rgb(0x1f, 0x1e, 0x1d);
pub const MUTED: Color = rgb(0x73, 0x72, 0x6c);
pub const FAINT: Color = rgb(0xa3, 0xa1, 0x9a);
pub const BORDER: Color = rgb(0xe5, 0xe3, 0xda);
pub const GUIDE: Color = rgb(0xe3, 0xe1, 0xd8);
pub const HOVER: Color = Color::from_rgba(0.12, 0.12, 0.11, 0.045);
pub const SELECTED: Color = Color::from_rgba(0.12, 0.12, 0.11, 0.085);
pub const ACCENT: Color = rgb(0xc9, 0x64, 0x42);
pub const OK: Color = rgb(0x3d, 0x9a, 0x5b);
pub const BUSY: Color = rgb(0xc9, 0x8a, 0x12);
pub const BAD: Color = rgb(0xc9, 0x47, 0x3d);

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
        ActivityKind::Model => rgb(0xe8, 0x6f, 0x3c),
        ActivityKind::Thinking => rgb(0x19, 0xb3, 0x9b),
        ActivityKind::Tool => rgb(0xf0, 0xa5, 0x00),
        ActivityKind::Brain => rgb(0x9b, 0x7b, 0xe0),
        ActivityKind::Voice => rgb(0xd0, 0x6a, 0xa8),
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
    PANEL,
    r#"<rect x="3" y="4.5" width="18" height="15" rx="3"/><path d="M15 4.5v15"/>"#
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
icon_svg!(CLOSE, r#"<path d="M7 7l10 10M17 7L7 17"/>"#);
icon_svg!(
    BELL,
    r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/>"#
);
icon_svg!(
    BELL_OFF,
    r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/><path d="M4 4l16 16"/>"#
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
            border: border::rounded(6),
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
            (true, _) => Some(BORDER),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(HOVER),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { TEXT } else { MUTED },
            border: border::rounded(7),
            ..button::Style::default()
        }
    }
}

/// A file tab above the main area: raised with a border when active.
pub fn file_tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_colour) = match (active, status) {
            (true, _) => (Some(EDITOR_BG), BORDER),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                (Some(HOVER), Color::TRANSPARENT)
            }
            _ => (None, Color::TRANSPARENT),
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { TEXT } else { MUTED },
            border: Border {
                color: border_colour,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..button::Style::default()
        }
    }
}

pub fn filter_input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(BG),
        border: Border {
            color: if focused { FAINT } else { BORDER },
            width: 1.0,
            radius: 9.0.into(),
        },
        icon: MUTED,
        placeholder: FAINT,
        value: TEXT,
        selection: Color { a: 0.35, ..ACCENT },
    }
}

pub fn sidebar_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR_BG)),
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn editor_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 10.0.into(),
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
    container(text(label).size(11).color(Color::WHITE))
        .padding([0, 6])
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(ACCENT)),
            border: border::rounded(8),
            ..container::Style::default()
        })
        .into()
}

/// The box behind a hover tooltip.
pub fn tooltip_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(TEXT)),
        text_color: Some(Color::WHITE),
        border: border::rounded(6),
        ..container::Style::default()
    }
}

/// claude.ai's beige bubble behind the user's own messages.
pub const USER_BUBBLE: Color = rgb(0xf0, 0xee, 0xe6);

/// An outlined chip, used for suggested questions.
/// A bordered chip that stays pressed while `active` (the chat's 3D and Chats buttons).
pub fn toggle_chip(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = chip(theme, status);
        if active {
            style.background = Some(Background::Color(SELECTED));
            style.border.color = FAINT;
        }
        style
    }
}

pub fn chip(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hovered { HOVER } else { EDITOR_BG })),
        text_color: TEXT,
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..button::Style::default()
    }
}

/// A round icon button filled with `fill` (send and stop in the composer).
pub fn round(fill: Color, enabled: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let mut c = fill;
        if !enabled {
            c.a = 0.35;
        } else if hovered {
            c = Color::from_rgb(c.r * 0.9, c.g * 0.9, c.b * 0.9);
        }
        button::Style {
            background: Some(Background::Color(c)),
            text_color: Color::WHITE,
            border: border::rounded(10),
            ..button::Style::default()
        }
    }
}

/// The composer box: white, a light border and a soft shadow, like claude.ai's.
pub fn composer_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.06),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 10.0,
        },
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

/// The drop-down list of a [`quiet_pick`]: a white card like claude.ai's menus.
pub fn quiet_menu(_: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: Background::Color(Color::WHITE),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 10.0.into(),
        },
        text_color: TEXT,
        selected_text_color: TEXT,
        selected_background: Background::Color(SELECTED),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.08),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
    }
}
