//! What voice input looks like: the microphone in the composer, the line above the text
//! while listening or writing down, and the settings card that sets Whisper up.

use iced::font::Weight;
use iced::widget::{button, container, pick_list, row, text, tooltip, Column, Row, Space};
use iced::{Alignment, Background, Border, Element, Font, Length};
use mnemo_app::voice::{self, Setup, State};
use mnemo_voice::Model;

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::{App, Message, VoiceMsg};

fn msg(m: VoiceMsg) -> Message {
    Message::Voice(m)
}

/// A small round dot.
fn dot<'a>(colour: iced::Color, size: f32) -> Element<'a, Message> {
    ui::swatch(colour, Length::Fixed(size), size, (size / 2.0).into())
}

/// A folder as the learner knows it: `~/Mnemo/Models/whisper`.
fn short_path(path: &std::path::Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// The microphone button beside Send: starts listening, and while listening is a stop
/// button. Before Whisper is set up it opens the settings card.
pub fn mic_button(app: &App) -> Element<'_, Message> {
    let v = &app.voice;
    let (face, hint): (Element<'_, Message>, &str) = match &v.state {
        State::Recording(_) => (
            button(icon(&ui::STOP, 16.0, ui::on(ui::BAD)))
                .padding(8)
                .style(ui::round(ui::BAD, true))
                .on_press(msg(VoiceMsg::Mic))
                .into(),
            "Stop and write it down",
        ),
        State::Transcribing(_) => (
            button(icon(&ui::MIC, 16.0, FAINT))
                .padding(8)
                .style(ui::icon_button)
                .into(),
            "Writing down what you said",
        ),
        State::Idle => (
            button(icon(&ui::MIC, 16.0, if v.ready() { TEXT } else { MUTED }))
                .padding(8)
                .style(ui::icon_button)
                .on_press(msg(VoiceMsg::Mic))
                .into(),
            if v.ready() {
                "Speak instead of typing"
            } else {
                "Set up voice input"
            },
        ),
    };
    tooltip(
        face,
        container(text(hint).size(12)).padding([4, 8]),
        tooltip::Position::Top,
    )
    .style(ui::tooltip_box)
    .into()
}

/// The line above the composer's text while listening or writing down, or why the last
/// try gave nothing. `None` when there is nothing to say.
pub fn banner(app: &App) -> Option<Element<'_, Message>> {
    let v = &app.voice;
    let line = match &v.state {
        State::Recording(r) => {
            // Five dots that fill with how loud the microphone is.
            let lit = (r.level() * 12.0).ceil().clamp(0.0, 5.0) as usize;
            let mut dots = Row::new().spacing(3).align_y(Alignment::Center);
            for i in 0..5 {
                dots = dots.push(dot(if i < lit { ui::BAD } else { ui::BORDER }, 6.0));
            }
            row![
                icon(&ui::MIC, 13.0, ui::BAD),
                text(format!("Listening · {}", voice::clock(r.elapsed())))
                    .size(12)
                    .color(TEXT),
                dots,
                text("Press stop when you're done")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fill),
                button(text("Discard").size(12))
                    .padding([3, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::Discard)),
            ]
        }
        State::Transcribing(_) => row![
            icon(&ui::MIC, 13.0, ui::BUSY),
            text("Writing down what you said, on this computer…")
                .size(12)
                .color(MUTED)
                .width(Length::Fill),
        ],
        State::Idle => {
            let note = v.note.as_ref()?;
            row![
                icon(&ui::MIC, 13.0, ui::BAD),
                text(note.clone())
                    .size(12)
                    .color(ui::BAD)
                    .width(Length::Fill),
            ]
        }
    };
    Some(line.spacing(6).align_y(Alignment::Center).into())
}

/// A thin download bar: ink on a quiet rail.
fn bar<'a>(done: u64, total: u64) -> Element<'a, Message> {
    let filled = (done.min(total) * 1000).checked_div(total).unwrap_or(0) as u16;
    let part = |portion: u16, fill| {
        container(Space::new().height(6))
            .width(Length::FillPortion(portion.max(1)))
            .style(move |_| container::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
    };
    let mut r = Row::new().width(Length::Fill);
    if filled > 0 {
        r = r.push(part(filled, TEXT));
    }
    if filled < 1000 {
        r = r.push(part(1000 - filled, ui::BORDER));
    }
    r.into()
}

/// Above the composer when open: what voice input is, and the one button that sets
/// Whisper up (or, once set up, how to use it and how to remove it).
pub fn card(app: &App) -> Element<'_, Message> {
    let v = &app.voice;
    if !v.open {
        return Space::new().height(0).into();
    }
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let model = v.settings.model;
    let close = button(icon(&ui::CLOSE, 15.0, MUTED))
        .padding(4)
        .style(ui::icon_button)
        .on_press(msg(VoiceMsg::ToggleSettings));
    let mut body = Column::new().spacing(8);
    body = body.push(
        row![
            text("Voice input").size(14).font(semibold),
            Space::new().width(Length::Fill),
            close
        ]
        .align_y(Alignment::Center),
    );
    body = body.push(
        text(
            "Speak your questions and answers instead of typing them. Whisper, a free \
             speech-to-text AI, writes down what you say on this computer: your voice is \
             never sent anywhere.",
        )
        .size(13)
        .color(MUTED),
    );
    let picker = |enabled: bool| {
        let p = pick_list(&Model::ALL[..], Some(model), |m| {
            msg(VoiceMsg::PickModel(m))
        })
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
        let e: Element<'_, Message> = if enabled {
            p.into()
        } else {
            text(model.to_string()).size(13).color(MUTED).into()
        };
        e
    };
    let folder = short_path(v.models_dir());
    if let Some((done, total)) = v.downloading() {
        body = body.push(
            row![
                text(format!(
                    "Downloading the {} model · {}",
                    model.name(),
                    voice::progress_text(done, total)
                ))
                .size(13)
                .width(Length::Fill),
                button(text("Cancel").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::CancelSetup)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        body = body.push(bar(done, total));
        body = body.push(
            text("You can keep using Mnemo while it downloads.")
                .size(12)
                .color(FAINT),
        );
    } else if v.ready() {
        body = body.push(
            row![
                dot(ui::OK, 8.0),
                text(format!("Whisper is ready · {} model", model.name()))
                    .size(13)
                    .font(semibold),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            text(
                "Press the microphone in the message box, speak, then press stop. What you \
                 said appears in the box, for you to check before sending.",
            )
            .size(13)
            .color(MUTED),
        );
        body = body.push(
            row![
                picker(true),
                Space::new().width(Length::Fill),
                button(text("Remove model").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::Remove)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("You speak").size(13).color(MUTED),
                pick_list(
                    &mnemo_voice::Language::ALL[..],
                    Some(v.settings.language()),
                    |l| msg(VoiceMsg::PickLanguage(l)),
                )
                .text_size(13)
                .padding([5, 8])
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
                text("Naming it helps with short answers.")
                    .size(12)
                    .color(FAINT),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    } else {
        let failed = match &v.setup {
            Setup::Failed(e) => Some(e.clone()),
            _ => None,
        };
        body = body.push(
            row![
                picker(true),
                Space::new().width(Length::Fill),
                button(
                    text(if failed.is_some() {
                        "Try again"
                    } else {
                        "Set up Whisper"
                    })
                    .size(14)
                    .color(ui::ON_ACCENT)
                    .wrapping(text::Wrapping::None)
                )
                .padding([6, 14])
                .style(ui::round(ui::ACCENT, true))
                .on_press(msg(VoiceMsg::SetUp)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        if let Some(e) = failed {
            body = body.push(text(e).size(12).color(ui::BAD));
        }
        body = body.push(
            text(format!(
                "One free download of {} MB, kept in {folder}. Nothing else to install.",
                model.mib()
            ))
            .size(12)
            .color(FAINT),
        );
    }
    container(body)
        .padding([12, 14])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}
