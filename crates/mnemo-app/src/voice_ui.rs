//! What voice input looks like: the microphone in the composer, the line above the text
//! while listening or writing down, and the settings card that sets Whisper up.

use iced::font::Weight;
use iced::widget::{button, container, pick_list, row, text, tooltip, Column, Row, Space};
use iced::{Alignment, Background, Border, Element, Font, Length};
use mnemo_app::voice::{self, Setup, State, Target};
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

/// A microphone for `target`'s box: starts listening, and while listening is a stop
/// button. Before Whisper is set up it opens the settings card. While another box is
/// listening it is greyed out. The composer's sits beside Send; the others are smaller.
pub fn mic_button(app: &App, target: Target) -> Element<'_, Message> {
    let v = &app.voice;
    let (size, pad) = if target == Target::Composer {
        (16.0, 8)
    } else {
        (14.0, 5)
    };
    // The composer's also stops a blank's recording: the chat scrolls as the listening
    // line grows, which moves the blank's own button, but never the composer's.
    let mine = v.target == target || (target == Target::Composer && v.target == Target::Blank);
    let (face, hint): (Element<'_, Message>, &str) = match &v.state {
        State::Recording(_) if mine => (
            button(icon(&ui::STOP, size, ui::on(ui::BAD)))
                .padding(pad)
                .style(ui::round(ui::BAD, true))
                .on_press(msg(VoiceMsg::Mic(target)))
                .into(),
            "Stop and write it down",
        ),
        State::Recording(_) | State::Transcribing(_) => (
            button(icon(&ui::MIC, size, FAINT))
                .padding(pad)
                .style(ui::icon_button)
                .into(),
            if mine {
                "Writing down what you said"
            } else {
                "Listening for another box"
            },
        ),
        State::Idle => (
            button(icon(&ui::MIC, size, if v.ready() { TEXT } else { MUTED }))
                .padding(pad)
                .style(ui::icon_button)
                .on_press(msg(VoiceMsg::Mic(target)))
                .into(),
            match (v.ready(), target) {
                (false, _) => "Set up voice input",
                (true, Target::Composer) => "Speak instead of typing",
                (true, _) => "Say your answer",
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

/// The words heard so far, newest last: only the end of a long stretch fits.
fn so_far(words: &str) -> String {
    const MAX: usize = 160;
    let count = words.chars().count();
    if count <= MAX {
        return words.to_string();
    }
    let tail: String = words.chars().skip(count - MAX).collect();
    // Start at a word, not in the middle of one.
    let tail = tail.split_once(' ').map_or(tail.as_str(), |(_, rest)| rest);
    format!("…{tail}")
}

/// What `target`'s box shows while listening (with the words so far) or writing down, or
/// why the last try gave nothing. `None` when there is nothing to say.
///
/// A blank's line shows above the composer: under the blank, inside the scrolling chat,
/// its growing words would push the blank (and its stop button) up under the pointer.
pub fn banner(app: &App, target: Target) -> Option<Element<'_, Message>> {
    let v = &app.voice;
    let shows = v.target == target || (target == Target::Composer && v.target == Target::Blank);
    if !shows {
        return None;
    }
    let wide = target == Target::Composer;
    let line = match &v.state {
        State::Recording(r) => {
            // Five dots that fill with how loud the microphone is.
            let lit = (r.level() * 12.0).ceil().clamp(0.0, 5.0) as usize;
            let mut dots = Row::new().spacing(3).align_y(Alignment::Center);
            for i in 0..5 {
                dots = dots.push(dot(if i < lit { ui::BAD } else { ui::BORDER }, 6.0));
            }
            let mut line = row![
                icon(&ui::MIC, 13.0, ui::BAD),
                text(format!("Listening · {}", voice::clock(r.elapsed())))
                    .size(12)
                    .color(TEXT)
                    .wrapping(text::Wrapping::None),
                dots,
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            line = line.push(if wide {
                Element::from(
                    text("Press stop when you're done")
                        .size(12)
                        .color(MUTED)
                        .width(Length::Fill),
                )
            } else {
                Space::new().width(Length::Fill).into()
            });
            line = line.push(
                button(text("Discard").size(12))
                    .padding([3, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::Discard)),
            );
            let heard = r.partial();
            let mut col = Column::new().spacing(6).push(line);
            if !heard.trim().is_empty() {
                col = col.push(text(so_far(heard.trim())).size(13).color(MUTED).font(Font {
                    style: iced::font::Style::Italic,
                    ..Font::DEFAULT
                }));
            }
            return Some(col.into());
        }
        State::Transcribing(_) => row![
            icon(&ui::MIC, 13.0, ui::BUSY),
            text(if wide {
                "Writing down what you said, on this computer…"
            } else {
                "Writing down what you said…"
            })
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

#[cfg(test)]
mod tests {
    use super::so_far;

    #[test]
    fn long_words_so_far_keep_their_end() {
        assert_eq!(so_far("the valve opens"), "the valve opens");
        let long = "word ".repeat(60);
        let shown = so_far(long.trim());
        assert!(shown.starts_with("…word"));
        assert!(shown.chars().count() <= 161);
        assert!(shown.ends_with("word"));
    }
}
