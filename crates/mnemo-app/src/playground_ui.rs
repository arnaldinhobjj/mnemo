//! The code playground card in a reply (```` ```playground ```` blocks): the program,
//! **Run** (in `mnemo_core::playground`'s sandbox, on a background thread), what it
//! printed, **Edit** to change it, and **Ask about this** to send the code and its output.

use iced::widget::{button, column, container, row, text, text_editor, Column};
use iced::{Alignment, Element, Font, Length};
use mnemo_core::playground::Run;

use crate::ui::{self, BAD, FAINT, MUTED, TEXT};
use crate::Message;

/// One playground's own copy of the program (once edited or run) and its last run.
#[derive(Default)]
pub struct State {
    /// The program being edited; `None` until **Edit** is pressed.
    pub editor: Option<text_editor::Content>,
    pub running: bool,
    pub run: Option<Run>,
}

impl State {
    /// The program to run: the edited one, else the reply's.
    pub fn code(&self, original: &str) -> String {
        self.editor
            .as_ref()
            .map_or_else(|| original.to_string(), |e| e.text())
    }
}

/// The card for the playground `block` of message `msg`.
pub fn card<'a>(
    code: &'a str,
    state: Option<&'a State>,
    msg: usize,
    block: usize,
) -> Element<'a, Message> {
    let running = state.is_some_and(|s| s.running);
    let mut col = Column::new().spacing(10).push(
        row![
            text("Code playground · JavaScript")
                .size(13)
                .font(Font {
                    weight: iced::font::Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(TEXT)
                .width(Length::Fill),
            text("Runs here, in a sandbox: no files or internet")
                .size(11)
                .color(FAINT),
        ]
        .align_y(Alignment::Center),
    );
    let program: Element<'a, Message> = match state.and_then(|s| s.editor.as_ref()) {
        Some(content) => text_editor(content)
            .on_action(move |a| Message::PlayEdit(msg, block, a))
            .font(Font::MONOSPACE)
            .size(13)
            .padding(10)
            .height(Length::Shrink)
            .into(),
        None => container(text(code).font(Font::MONOSPACE).size(13).color(TEXT))
            .padding(10)
            .width(Length::Fill)
            .style(ui::code_panel)
            .into(),
    };
    col = col.push(program);
    let editing = state.is_some_and(|s| s.editor.is_some());
    let mut actions = row![button(
        text(if running { "Running…" } else { "Run" })
            .size(13)
            .color(ui::ON_ACCENT)
    )
    .padding([6, 16])
    .style(ui::round(ui::ACCENT, !running))
    .on_press_maybe((!running).then_some(Message::PlayRun(msg, block)))]
    .spacing(8)
    .align_y(Alignment::Center);
    if !editing {
        actions = actions.push(
            button(text("Edit").size(12))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::PlayEditStart(msg, block)),
        );
    }
    if state.is_some_and(|s| s.run.is_some()) {
        actions = actions.push(
            button(text("Ask about this").size(12))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::PlayAsk(msg, block)),
        );
    }
    col = col.push(actions);
    if let Some(run) = state.and_then(|s| s.run.as_ref()) {
        col = col.push(output(run));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// What a run printed, its last value and any error, like a console.
fn output<'a>(run: &Run) -> Element<'a, Message> {
    let line = |s: String, colour| text(s).font(Font::MONOSPACE).size(12).color(colour);
    let mut col = column![text(format!("Output · {} ms", run.took.as_millis()))
        .size(11)
        .color(FAINT)]
    .spacing(2);
    for l in &run.output {
        col = col.push(line(l.clone(), TEXT));
    }
    if run.cut > 0 {
        col = col.push(line(format!("… {} more lines", run.cut), FAINT));
    }
    if let Some(v) = &run.value {
        col = col.push(line(format!("→ {v}"), MUTED));
    }
    if let Some(e) = &run.error {
        col = col.push(line(e.clone(), BAD));
    }
    if run.output.is_empty() && run.value.is_none() && run.error.is_none() {
        col = col.push(line("(no output)".to_string(), FAINT));
    }
    container(col)
        .padding(10)
        .width(Length::Fill)
        .style(ui::code_panel)
        .into()
}
