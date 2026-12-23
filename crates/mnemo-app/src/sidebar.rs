//! The drawer beside the rail: Files (the project tree), Activity (what Mnemo is doing), You
//! (what the learner knows and how they learn best) and Part (the isolated side chat for
//! the selected 3D part). Styled after claude.ai's file browser
//! and session panel.

use std::time::Instant;

use iced::font::Weight;
use iced::widget::{
    button, column, container, row, scrollable, text, text_input, tooltip, Column, Row, Space,
};
use iced::{border, Alignment, Background, Border, Color, Element, Font, Length, Theme};
use mnemo_core::activity::{format_ago, format_elapsed, Activity, Status as StepStatus};
use mnemo_core::mastery::Status;
use mnemo_core::project::{FileNode, Node, Project};

use crate::ui::{self, icon, BAD, BORDER, BUSY, FAINT, GUIDE, MUTED, OK, TEXT};
use crate::{App, Group, Message, Tab};

const WIDTH: f32 = 330.0;
/// Height of one tree row, and the width of one indent level (chevron column).
const ROW_H: f32 = 28.0;
const INDENT: f32 = 18.0;

/// Widget id of the new-project name field, so opening the form can focus it.
pub const NEW_PROJECT_INPUT: &str = "new-project-name";

const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..ui::BODY
};

pub fn view(app: &App) -> Element<'_, Message> {
    let pill = |label: String, tab: Tab| {
        button(text(label).size(13))
            .padding([5, 12])
            .style(ui::pill(app.tab == tab))
            .on_press(Message::SetTab(tab))
    };
    let running = app.activity.running();
    let activity_label = if running > 0 {
        format!("Activity ({running})")
    } else {
        "Activity".into()
    };
    let mut tabs = row![
        pill("Files".into(), Tab::Files),
        pill(activity_label, Tab::Activity),
        pill("You".into(), Tab::You)
    ]
    .spacing(4);
    if app.selected.is_some() {
        tabs = tabs.push(pill("Part".into(), Tab::Part));
    }

    let body = match app.tab {
        Tab::Files => files(app),
        Tab::Activity => activity(app),
        Tab::Part => part_chat(app),
        Tab::You => you(app),
    };
    container(column![tabs, body].spacing(12))
        .padding(12)
        .width(WIDTH)
        .height(Length::Fill)
        .style(ui::sidebar_panel)
        .into()
}

fn separator<'a>() -> Element<'a, Message> {
    ui::line(Length::Fill, Length::Fixed(1.0), BORDER)
}

// ---------------------------------------------------------------------------------------
// Files

fn files(app: &App) -> Element<'_, Message> {
    let filter = container(
        row![
            icon(&ui::SEARCH, 15.0, MUTED),
            text_input("Filter files…", &app.filter)
                .on_input(Message::FilterInput)
                .size(14)
                .padding([6, 0])
                .style(|t, s| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    ..ui::filter_input(t, s)
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([0, 10])
    .style(|_: &Theme| container::Style {
        background: Some(Background::Color(ui::BG)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 9.0.into(),
        },
        ..container::Style::default()
    });
    let collapse = button(icon(&ui::COLLAPSE, 16.0, MUTED))
        .padding(7)
        .style(ui::icon_button)
        .on_press(Message::CollapseAll);
    let top = row![container(filter).width(Length::Fill), collapse]
        .spacing(6)
        .align_y(Alignment::Center);

    let roots = app.project_roots();
    let mut list = Column::new();
    let needle = app.filter.trim().to_lowercase();
    for project in &roots {
        let current = app.project.as_ref().map(|p| &p.root) == Some(&project.root);
        if !current && !needle.is_empty() && !project.meta.name.to_lowercase().contains(&needle) {
            continue;
        }
        list = push_root(app, list, project, current, &needle);
    }

    let mut col = column![top].spacing(10).height(Length::Fill);
    if roots.is_empty() {
        col = col.push(
            text("No projects yet. A project keeps the notes, 3D models, videos and sources for one topic together.")
                .size(13)
                .color(MUTED),
        );
    } else {
        col = col.push(
            scrollable(list)
                .direction(ui::slim_scroll())
                .height(Length::Fill),
        );
    }
    col = col.push(separator());
    if app.creating_project || roots.is_empty() {
        col = col.push(new_project_form(app));
    } else {
        col = col.push(
            button(
                row![
                    icon(&ui::PLUS, 16.0, MUTED),
                    text("New project").size(14).color(MUTED)
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(ui::row_button(false))
            .on_press(Message::ToggleNewProject),
        );
    }
    col.into()
}

fn new_project_form(app: &App) -> Element<'_, Message> {
    column![
        text("New project").size(14).font(SEMIBOLD),
        row![
            text_input("Name, e.g. How engines work", &app.new_project_name)
                .id(NEW_PROJECT_INPUT)
                .on_input(Message::ProjectNameInput)
                .on_submit(Message::CreateProject)
                .size(13)
                .padding([7, 10])
                .style(ui::filter_input),
            button(text("Create").size(13))
                .padding([7, 12])
                .style(ui::round(
                    ui::ACCENT,
                    !app.new_project_name.trim().is_empty()
                ))
                .on_press_maybe(
                    (!app.new_project_name.trim().is_empty()).then_some(Message::CreateProject)
                ),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(format!("Saved in {}", app.projects_dir.display()))
            .size(11)
            .color(FAINT),
    ]
    .spacing(8)
    .into()
}

/// A project folder at the top of the tree. The open project expands to its files; other
/// projects open when clicked.
fn push_root<'a>(
    app: &'a App,
    mut list: Column<'a, Message>,
    project: &Project,
    current: bool,
    needle: &str,
) -> Column<'a, Message> {
    let open = current && !app.root_collapsed;
    let chevron = if open {
        &ui::CHEVRON_DOWN
    } else {
        &ui::CHEVRON_RIGHT
    };
    let msg = if current {
        Message::ToggleRoot
    } else {
        Message::OpenProject(project.root.clone())
    };
    list = list.push(tree_row(
        0,
        icon(chevron, 14.0, MUTED),
        project.meta.name.clone(),
        false,
        msg,
    ));
    if open {
        let mut shown = 0;
        for node in &app.tree {
            if visible(node, needle) {
                list = push_node(app, list, node, 1, needle);
                shown += 1;
            }
        }
        if shown == 0 {
            let note = if needle.is_empty() {
                "empty"
            } else {
                "no matching files"
            };
            list = list.push(note_row(1, note));
        }
    }
    list
}

/// True if this node, or anything inside it, matches the filter.
fn visible(node: &FileNode, needle: &str) -> bool {
    if needle.is_empty() || node.name.to_lowercase().contains(needle) {
        return true;
    }
    match &node.node {
        Node::Dir { children } => children.iter().any(|c| visible(c, needle)),
        Node::File { .. } => false,
    }
}

fn push_node<'a>(
    app: &'a App,
    mut list: Column<'a, Message>,
    node: &'a FileNode,
    depth: usize,
    needle: &str,
) -> Column<'a, Message> {
    match &node.node {
        Node::Dir { children } => {
            // While filtering, folders open to show their matches.
            let open = !needle.is_empty() || app.expanded.contains(&node.path);
            let chevron = if open {
                &ui::CHEVRON_DOWN
            } else {
                &ui::CHEVRON_RIGHT
            };
            list = list.push(tree_row(
                depth,
                icon(chevron, 14.0, MUTED),
                node.name.clone(),
                false,
                Message::ToggleDir(node.path.clone()),
            ));
            if open {
                if children.is_empty() {
                    list = list.push(note_row(depth + 1, "empty"));
                }
                for child in children.iter().filter(|c| visible(c, needle)) {
                    list = push_node(app, list, child, depth + 1, needle);
                }
            }
        }
        Node::File { .. } => {
            let (handle, colour) = ui::file_icon(&node.path);
            list = list.push(tree_row(
                depth,
                icon(handle, 15.0, colour),
                node.name.clone(),
                app.is_active_path(&node.path),
                Message::OpenFile(node.path.clone()),
            ));
        }
    }
    list
}

/// Vertical indent guides, one per level above this row.
fn guides<'a>(mut r: Row<'a, Message>, depth: usize) -> Row<'a, Message> {
    for _ in 0..depth {
        r = r.push(
            container(ui::line(Length::Fixed(1.0), Length::Fill, GUIDE))
                .width(INDENT)
                .height(Length::Fill)
                .align_x(Alignment::Center),
        );
    }
    r
}

fn tree_row<'a>(
    depth: usize,
    lead: Element<'a, Message>,
    label: String,
    selected: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let r = guides(Row::new().height(ROW_H).align_y(Alignment::Center), depth)
        .push(container(lead).width(INDENT).align_x(Alignment::Center))
        .push(Space::new().width(6))
        .push(
            text(label)
                .size(14)
                .color(TEXT)
                .wrapping(text::Wrapping::None),
        );
    button(r)
        .padding([0, 6])
        .width(Length::Fill)
        .height(ROW_H)
        .clip(true)
        .style(ui::row_button(selected))
        .on_press(on_press)
        .into()
}

fn note_row<'a>(depth: usize, note: &'a str) -> Element<'a, Message> {
    container(
        guides(Row::new().height(ROW_H).align_y(Alignment::Center), depth)
            .push(Space::new().width(INDENT + 6.0))
            .push(text(note).size(13).color(FAINT)),
    )
    .padding([0, 6])
    .into()
}

// ---------------------------------------------------------------------------------------
// Activity

fn section<'a>(title: &'a str, body: Element<'a, Message>) -> Element<'a, Message> {
    column![text(title).size(14).font(SEMIBOLD).color(TEXT), body]
        .spacing(10)
        .into()
}

// ---------------------------------------------------------------------------------------
// You

/// The colour of a concept status.
fn status_colour(s: Status) -> Color {
    match s {
        Status::Mastered => ui::ACCENT_INK,
        Status::Solid => OK,
        Status::Landed => ui::LANDED,
        Status::Shaky => BUSY,
        Status::Learning => FAINT,
    }
}

fn dot<'a>(colour: Color) -> Element<'a, Message> {
    container(Space::new().width(8).height(8))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            border: border::rounded(4),
            ..container::Style::default()
        })
        .into()
}

fn you(app: &App) -> Element<'_, Message> {
    let content = column![
        section("Study plan", plan_section(app)),
        separator(),
        section("This week", week_section(app)),
        separator(),
        section("Coming back", rhythm_section(app)),
        separator(),
        section("Mnemo's character", character_section(app)),
        separator(),
        section("Display", display_section(app)),
        separator(),
        section("Reviews", stats_section(app)),
        separator(),
        section("Review schedule", schedule_section(app)),
        separator(),
        section("What you know", known_section(app)),
        button(text("Save a learning report to notes").size(12))
            .padding([4, 10])
            .style(ui::chip)
            .on_press(Message::ProgressReport),
        separator(),
        section("How well you judge", judge_section(app)),
        separator(),
        section("What has worked so far", ways_section(app)),
    ]
    .spacing(16)
    .padding(iced::Padding {
        right: 10.0,
        ..iced::Padding::ZERO
    });
    scrollable(content)
        .direction(ui::slim_scroll())
        .height(Length::Fill)
        .into()
}

fn known_section(app: &App) -> Element<'_, Message> {
    let concepts = app.concepts.by_recent();
    if concepts.is_empty() {
        return text(
            "Nothing yet. Each idea Mnemo teaches you appears here. It lands in its \
lesson, becomes solid when you get it right on a later day, and is mastered after three \
such days and explaining it back.",
        )
        .size(13)
        .color(MUTED)
        .into();
    }
    let counts = app.concepts.counts();
    // Five statuses don't fit on one line of the sidebar: the tally wraps. Hovering a
    // count says what the status takes.
    let mut tally = Row::new().spacing(12).align_y(Alignment::Center);
    for status in Status::ALL {
        if let Some(n) = counts.get(&status) {
            let count = row![
                dot(status_colour(status)),
                text(format!("{n} {}", status.label().to_lowercase()))
                    .size(12)
                    .color(MUTED)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center);
            tally = tally.push(tooltip(
                count,
                container(text(status.meaning()).size(12))
                    .padding([4, 8])
                    .max_width(230)
                    .style(ui::tooltip_box),
                // Under the pointer: centred on a count at the sidebar's edge it
                // would spill over the chat.
                tooltip::Position::FollowCursor,
            ));
        }
    }
    let now = mnemo_core::chat_store::now_secs();
    let mut head = column![tally.wrap().vertical_spacing(4)].spacing(6);
    if counts.contains_key(&Status::Landed) {
        // Landing is the day's success; say once what turns it into learning.
        head = head.push(
            text(
                "A landed idea becomes solid when you get it right, without help, a day \
or more later.",
            )
            .size(12)
            .color(FAINT),
        );
    }
    head = head.push(
        button(
            text(if app.map_open {
                "Close the mind map"
            } else {
                "See them as a mind map"
            })
            .size(12),
        )
        .padding([4, 10])
        .style(ui::chip)
        .on_press(Message::ToggleMap),
    );
    let mut col = column![head].spacing(14);
    // Ideas from two or more subjects: one foldable block per subject.
    let groups = app.concepts.by_subject();
    if groups.iter().filter(|g| g.subject.is_some()).count() >= 2 {
        for g in &groups {
            col = col.push(subject_block(app, g, now));
        }
        return col.into();
    }
    for status in Status::ALL {
        let group: Vec<_> = concepts.iter().filter(|c| c.status() == status).collect();
        if group.is_empty() {
            continue;
        }
        let mut list = column![row![
            dot(status_colour(status)),
            text(status.label()).size(12).color(MUTED),
        ]
        .spacing(6)
        .align_y(Alignment::Center)]
        .spacing(2);
        for c in group {
            list = list.push(idea_row(app, c, now, false));
        }
        col = col.push(list);
    }
    col.into()
}

/// Name shown for ideas with no subject when the others have one.
const NO_SUBJECT: &str = "Other ideas";

/// One subject in the You tab: a header that folds it (its name, how many of its ideas are
/// solid, and a bar of their statuses), then its ideas, each with its status.
fn subject_block<'a>(
    app: &'a App,
    g: &mnemo_core::mastery::SubjectGroup<'a>,
    now: u64,
) -> Element<'a, Message> {
    let name = g.subject.unwrap_or(NO_SUBJECT);
    let open = !app.subjects_closed.contains(&name.to_lowercase());
    let total = g.concepts.len();
    let header = row![
        icon(
            if open {
                &ui::CHEVRON_DOWN
            } else {
                &ui::CHEVRON_RIGHT
            },
            12.0,
            FAINT
        ),
        text(name.to_string())
            .size(13)
            .font(SEMIBOLD)
            .color(TEXT)
            .width(Length::Fill),
        text(format!("{} of {total} solid", g.known()))
            .size(12)
            .color(MUTED)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    // A thin bar with a segment per status, as wide as its share of the subject's ideas.
    let mut bar = Row::new().spacing(2).height(4);
    for status in Status::ALL {
        let n = g.concepts.iter().filter(|c| c.status() == status).count();
        if n > 0 {
            let colour = status_colour(status);
            bar = bar.push(
                container(Space::new())
                    .width(Length::FillPortion(n as u16))
                    .height(4)
                    .style(move |_: &Theme| container::Style {
                        background: Some(Background::Color(colour)),
                        border: border::rounded(2),
                        ..container::Style::default()
                    }),
            );
        }
    }
    let mut block = column![button(column![header, bar].spacing(6))
        .width(Length::Fill)
        .padding([5, 6])
        .style(ui::row_button(false))
        .on_press(Message::ToggleSubject(name.to_string()))]
    .spacing(2);
    if open {
        for c in &g.concepts {
            block = block.push(idea_row(app, c, now, true));
        }
    }
    block.into()
}

/// An idea's row in the You tab (it reopens its lesson), with its history under it when
/// open. `with_status` starts its summary with its status, for lists not grouped by status.
fn idea_row<'a>(
    app: &'a App,
    c: &'a mnemo_core::mastery::Concept,
    now: u64,
    with_status: bool,
) -> Element<'a, Message> {
    let status = c.status();
    let mut summary = c.summary();
    if c.fading(now) {
        summary.push_str(" · due a refresher");
    } else if c.ready(now) {
        summary.push_str(" · ready to lock in");
    }
    // "Landed today" is said on the row even under a "Landed" heading.
    let words = c.status_words(now);
    if with_status || words != status.label() {
        summary = if summary.is_empty() {
            words
        } else {
            format!("{words} · {summary}")
        };
    }
    let summary: Element<'a, Message> = if with_status {
        // The dot sits on the first line when the summary wraps.
        row![
            container(dot(status_colour(status))).padding(iced::Padding {
                top: 4.0,
                ..iced::Padding::ZERO
            }),
            text(summary).size(12).color(MUTED),
        ]
        .spacing(5)
        .into()
    } else {
        text(summary).size(12).color(MUTED).into()
    };
    let mut body = column![text(c.name.clone()).size(14).color(TEXT), summary]
        .spacing(1)
        .width(Length::Fill);
    // What it builds on, with the weak ones marked.
    let found = app.concepts.foundations(&c.name);
    if !found.is_empty() {
        let list: Vec<String> = found
            .iter()
            .map(|(n, s)| match s {
                Some(Status::Solid | Status::Mastered) => n.clone(),
                Some(s) => format!("{n} ({})", s.label().to_lowercase()),
                None => format!("{n} (not yet)"),
            })
            .collect();
        body = body.push(
            text(format!("Builds on {}", list.join(", ")))
                .size(12)
                .color(FAINT),
        );
    }
    // The way of explaining that made it land, when one has.
    if let Some(way) = c.landed_way() {
        body = body.push(
            row![
                icon(&ui::BULB, 12.0, ui::OK),
                text(format!("Landed {}", way.label()))
                    .size(12)
                    .color(ui::OK),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    // Where it has been used beyond its own lesson, unaided.
    let places = mnemo_core::transfer::places(c);
    if places > 0 {
        body = body.push(
            row![
                icon(&ui::CHECK, 12.0, ui::OK),
                text(format!(
                    "Used in {places} new situation{}",
                    if places == 1 { "" } else { "s" }
                ))
                .size(12)
                .color(ui::OK),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    // Its history behind a small toggle; rows with a lesson to reopen get a chevron.
    let history = c.history();
    let open = app.idea_open.as_deref() == Some(c.name.as_str());
    let mut line = row![body].spacing(6).align_y(Alignment::Center);
    if !history.is_empty() {
        line = line.push(history_toggle(&c.name, open));
    }
    line = line.push(
        tooltip(
            button(icon(&ui::DOC, 13.0, FAINT))
                .padding(3)
                .style(ui::icon_button)
                .on_press(Message::IdeaPage(c.name.clone())),
            container(text("Its page: everything on it, linked").size(12))
                .padding([4, 8])
                .style(ui::tooltip_box),
            tooltip::Position::Left,
        )
        .gap(4),
    );
    if c.chat.is_some() {
        line = line.push(icon(&ui::CHEVRON_RIGHT, 13.0, FAINT));
    }
    let mut out = column![button(line)
        .width(Length::Fill)
        .padding([5, 6])
        .style(ui::row_button(false))
        .on_press_maybe(c.chat.clone().map(Message::OpenChat))]
    .spacing(2);
    if open {
        out = out.push(idea_history(c, &history, now));
    }
    out.into()
}

/// The small clock on an idea's row that opens or closes its history.
fn history_toggle<'a>(name: &str, open: bool) -> Element<'a, Message> {
    let toggle = button(icon(&ui::HISTORY, 13.0, if open { TEXT } else { FAINT }))
        .padding(3)
        .style(ui::icon_button)
        .on_press(Message::ToggleIdeaHistory(name.to_string()));
    tooltip(
        toggle,
        container(
            text(if open {
                "Hide its history"
            } else {
                "Its history"
            })
            .size(12),
        )
        .padding([4, 8])
        .style(ui::tooltip_box),
        tooltip::Position::Left,
    )
    .gap(4)
    .into()
}

/// Most lines of an idea's history shown at once.
const HISTORY_LINES: usize = 10;

/// An idea's history under its row: what would move it up a status, its old mix-ups, then what
/// happened, newest first, with a dot for how it went (green showed understanding, amber
/// half, red not yet) and when.
fn idea_history<'a>(
    c: &mnemo_core::mastery::Concept,
    history: &[mnemo_core::mastery::Event],
    now: u64,
) -> Element<'a, Message> {
    let mut col = column![].spacing(5);
    if let Some(next) = c.next_step(now) {
        col = col.push(text(next).size(12).color(TEXT));
    }
    // Wrong ideas held on it before: a corrected one can come back, so they stay in view.
    for m in c.held_mixups() {
        col = col.push(
            text(format!("Easy to mix up · {} · {}", m.words(), m.state(now)))
                .size(12)
                .color(MUTED),
        );
    }
    for e in history.iter().take(HISTORY_LINES) {
        col = col.push(
            row![
                dot(match e.sign {
                    1.. => OK,
                    0 => BUSY,
                    _ => BAD,
                }),
                text(e.what.clone())
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fill),
                text(mnemo_core::mastery::ago(e.at, now))
                    .size(11)
                    .color(FAINT)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        );
    }
    if history.len() > HISTORY_LINES {
        col = col.push(
            text(format!("{} earlier", history.len() - HISTORY_LINES))
                .size(11)
                .color(FAINT),
        );
    }
    container(col)
        .padding(iced::Padding {
            top: 2.0,
            right: 6.0,
            bottom: 8.0,
            left: 16.0,
        })
        .width(Length::Fill)
        .into()
}

/// The last week: one square per day, filled on days with a review, and a line on the
/// rhythm to aim for (`mnemo_core::rhythm`).
/// A row of chips, the chosen one lit.
fn choice_row<'a, T: Copy + PartialEq + 'a>(
    label: &'a str,
    all: &[T],
    now: T,
    name: fn(T) -> &'static str,
    msg: fn(T) -> Message,
) -> Element<'a, Message> {
    let chips = all.iter().fold(row![].spacing(4), |r, c| {
        let on = *c == now;
        r.push(
            button(text(name(*c)).size(12))
                .padding([3, 9])
                .style(move |t: &Theme, st| {
                    if on {
                        ui::pill(true)(t, st)
                    } else {
                        ui::chip(t, st)
                    }
                })
                .on_press(msg(*c)),
        )
    });
    row![text(label).size(13).color(TEXT).width(Length::Fill), chips]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
}

/// Fixed gaps or FSRS, FSRS's retention target, and how well FSRS predicts this learner.
fn schedule_section(app: &App) -> Element<'_, Message> {
    use mnemo_core::fsrs::{Schedule, RETENTIONS};
    let now = app.checks.schedule;
    let kind = |s: Schedule| if s.is_fsrs() { "FSRS" } else { "Fixed gaps" };
    let mut col = column![choice_row(
        "Spacing",
        &[Schedule::Fixed, Schedule::Fsrs { retention: 0.9 }],
        if now.is_fsrs() {
            Schedule::Fsrs { retention: 0.9 }
        } else {
            Schedule::Fixed
        },
        kind,
        |s| Message::Schedule(match s {
            Schedule::Fixed => Schedule::Fixed,
            Schedule::Fsrs { .. } => Schedule::Fsrs { retention: 0.9 },
        }),
    )]
    .spacing(8);
    if now.is_fsrs() {
        let pct = |r: f64| match (r * 100.0).round() as u32 {
            80 => "80%",
            85 => "85%",
            90 => "90%",
            _ => "95%",
        };
        col = col.push(choice_row(
            "Remember",
            &RETENTIONS,
            RETENTIONS
                .iter()
                .copied()
                .min_by(|a, b| {
                    (a - now.retention())
                        .abs()
                        .total_cmp(&(b - now.retention()).abs())
                })
                .unwrap_or(0.9),
            pct,
            |r| Message::Schedule(Schedule::Fsrs { retention: r }),
        ));
    }
    let note = if now.is_fsrs() {
        "FSRS learns how hard each card is and sets its wait so you still remember it, \
about as often as you chose, when it comes back. Higher means more reviews. Cards keep their \
next date; the new waits start from their next answer."
    } else {
        "Each card you remember waits longer: 1, 3, 7, 14, 30, 60, then 120 days. FSRS \
is an option that sets the wait per card instead; the evidence that it helps is still thin, \
so fixed gaps stay the default."
    };
    col = col.push(text(note).size(12).color(MUTED));
    col = col.push(text(app.checks.fsrs.summary()).size(12).color(FAINT));
    col.into()
}

/// Text size and motion.
fn display_section(app: &App) -> Element<'_, Message> {
    use mnemo_core::display::{Motion, TextSize};
    let d = app.display;
    let motion_note = match (d.motion, app.reduce_motion()) {
        (Motion::FollowMac, true) => "The Mac asks for less motion",
        (Motion::FollowMac, false) => "The Mac allows motion",
        (_, true) => "Less motion",
        (_, false) => "Full motion",
    };
    let what = if app.reduce_motion() {
        ": animations wait for Play, and the palace cuts between stops instead of gliding."
    } else {
        ": animations play on their own, and the palace glides between stops."
    };
    column![
        choice_row(
            "Text",
            &TextSize::ALL,
            d.text,
            TextSize::name,
            Message::TextSize
        ),
        choice_row(
            "Motion",
            &Motion::ALL,
            d.motion,
            Motion::name,
            Message::Motion
        ),
        text(format!(
            "{motion_note}{what} ⌘+ and ⌘− change the text size."
        ))
        .size(12)
        .color(MUTED),
    ]
    .spacing(6)
    .into()
}

/// The voice picker's choices: the Voice input voice, or one of the voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoicePick {
    Usual,
    Own(mnemo_voice::speech::SpeechVoice),
}

impl std::fmt::Display for VoicePick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VoicePick::Usual => f.write_str("Same as Voice input"),
            VoicePick::Own(v) => f.write_str(v.name()),
        }
    }
}

/// Mnemo's tone and speaking voice in the open project.
fn character_section(app: &App) -> Element<'_, Message> {
    use mnemo_core::character::Character;
    let Some(project) = &app.project else {
        return text("Open a project to pick how Mnemo sounds in it.")
            .size(12)
            .color(MUTED)
            .into();
    };
    let now = project.meta.character;
    let chips = Character::ALL.iter().fold(row![].spacing(4), |r, c| {
        let on = *c == now;
        r.push(
            button(text(c.name()).size(12))
                .padding([3, 9])
                .style(move |t: &Theme, st| {
                    if on {
                        ui::pill(true)(t, st)
                    } else {
                        ui::chip(t, st)
                    }
                })
                .on_press(Message::CharacterPick(*c)),
        )
    });
    let voices: Vec<VoicePick> = std::iter::once(VoicePick::Usual)
        .chain(
            mnemo_voice::speech::SpeechVoice::ALL
                .iter()
                .map(|v| VoicePick::Own(*v)),
        )
        .collect();
    let chosen = project
        .meta
        .voice
        .as_ref()
        .and_then(|n| serde_json::from_value(serde_json::Value::String(n.clone())).ok())
        .map(VoicePick::Own)
        .unwrap_or(VoicePick::Usual);
    let voice_row = row![
        text("Voice").size(13).color(TEXT).width(Length::Fill),
        iced::widget::pick_list(voices, Some(chosen), |v| {
            Message::CharacterVoice(match v {
                VoicePick::Usual => None,
                VoicePick::Own(v) => Some(v),
            })
        })
        .text_size(12)
        .padding([3, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    column![
        chips,
        text(now.blurb()).size(12).color(MUTED),
        voice_row,
        text(format!(
            "Kept for {}; the way Mnemo teaches stays the same.",
            project.meta.name
        ))
        .size(12)
        .color(FAINT),
    ]
    .spacing(6)
    .into()
}

fn rhythm_section(app: &App) -> Element<'_, Message> {
    use mnemo_core::rhythm;
    let now = mnemo_core::chat_store::now_secs();
    let mut times = rhythm::review_times(&app.concepts, &app.palace.palace);
    times.extend(rhythm::card_times(&app.checks));
    let days = rhythm::week(&times, now);
    let square = |done: bool| -> Element<'_, Message> {
        container(Space::new().width(Length::Fill).height(14))
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: done.then_some(Background::Color(OK)),
                border: Border {
                    color: if done { OK } else { BORDER },
                    width: 1.0,
                    radius: 3.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    };
    column![
        row(days.iter().map(|&d| square(d))).spacing(4),
        row![
            text(format!("{} days ago", rhythm::DAYS - 1))
                .size(12)
                .color(FAINT)
                .width(Length::Fill),
            text("Today").size(12).color(FAINT),
        ],
        text(if app.concepts.by_recent().is_empty() {
            format!(
                "Days you come back to review show here. A few minutes on {} days a week \
is what makes ideas last.",
                rhythm::TARGET
            )
        } else {
            rhythm::summary_for(&days, app.reminders.goal())
        })
        .size(13)
        .color(MUTED),
    ]
    .push(
        (!app.concepts.by_recent().is_empty())
            .then(|| {
                use chrono::Datelike;
                let today = chrono::Local::now();
                rhythm::fresh_start(today.weekday().num_days_from_monday(), today.day())
            })
            .flatten()
            .map(|line| text(line).size(13).color(ui::ACCENT_INK)),
    )
    .push(goal_controls(app))
    .spacing(6)
    .padding(iced::Padding {
        right: 6.0,
        ..iced::Padding::ZERO
    })
    .into()
}

/// The weekly practice goal (days a week, − and +) and the time of day reminders may go
/// out from, or a way to turn reminders back on.
fn goal_controls(app: &App) -> Element<'_, Message> {
    use mnemo_core::reminders::TIMES;
    let goal = app.reminders.goal();
    let step = |label: &'static str, to: usize, ok: bool| {
        button(text(label).size(13).align_x(Alignment::Center))
            .width(26)
            .padding([2, 0])
            .style(ui::chip)
            .on_press_maybe(ok.then_some(Message::SetGoal(to as u8)))
    };
    let goal_row = row![
        text("Weekly goal").size(13).color(TEXT).width(Length::Fill),
        step("−", goal.saturating_sub(1), goal > 1),
        text(format!(
            "{goal} {} a week",
            if goal == 1 { "day" } else { "days" }
        ))
        .size(13)
        .color(TEXT)
        .width(100)
        .align_x(Alignment::Center),
        step("+", goal + 1, goal < mnemo_core::rhythm::DAYS),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let labels: Vec<&'static str> = TIMES.iter().map(|(l, _)| *l).collect();
    let time_row: Element<'_, Message> = if app.reminders.enabled {
        row![
            text("Remind me").size(13).color(TEXT).width(Length::Fill),
            iced::widget::pick_list(
                labels,
                Some(app.reminders.time_label()),
                Message::SetReminderTime
            )
            .text_size(13)
            .padding([3, 8])
            .style(ui::quiet_pick)
            .menu_style(ui::quiet_menu),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        row![
            text("Reminders are off")
                .size(13)
                .color(MUTED)
                .width(Length::Fill),
            button(text("Turn on").size(13))
                .padding([3, 10])
                .style(ui::chip)
                .on_press(Message::ToggleReminders),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    };
    let streak_row = row![
        text("Streak").size(13).color(TEXT).width(Length::Fill),
        button(text(if app.reminders.streak { "On" } else { "Off" }).size(12))
            .padding([3, 12])
            .style({
                let on = app.reminders.streak;
                move |t: &Theme, st| {
                    if on {
                        ui::pill(true)(t, st)
                    } else {
                        ui::chip(t, st)
                    }
                }
            })
            .on_press(Message::StreakToggle),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut col = column![goal_row, time_row, streak_row].spacing(6);
    if app.reminders.streak {
        let now = mnemo_core::chat_store::now_secs();
        let mut times = mnemo_core::rhythm::review_times(&app.concepts, &app.palace.palace);
        times.extend(mnemo_core::rhythm::card_times(&app.checks));
        // Lessons count too: anything taught or answered.
        times.extend(
            app.concepts
                .by_recent()
                .into_iter()
                .flat_map(|c| c.seen.iter().map(|s| s.at).chain([c.first])),
        );
        col = col.push(
            text(mnemo_core::rhythm::streak_words(
                mnemo_core::rhythm::streak(&times, now),
            ))
            .size(12)
            .color(MUTED),
        );
    }
    if goal < mnemo_core::rhythm::TARGET {
        col = col.push(
            text(format!(
                "{} days a week is what the research found works; fewer still helps.",
                mnemo_core::rhythm::TARGET
            ))
            .size(12)
            .color(FAINT),
        );
    }
    col.into()
}

/// The study plan: a form for a goal and its date until there is one, then the plan's
/// lessons by day, what is done, and the next one to start.
fn plan_section(app: &App) -> Element<'_, Message> {
    let now = mnemo_core::chat_store::now_secs();
    let Some(plan) = &app.plan else {
        let f = &app.plan_form;
        let field = |placeholder: &'static str, value: &str, on: fn(String) -> Message| {
            text_input(placeholder, value)
                .on_input(on)
                .on_submit(Message::PlanMake)
                .size(13)
                .padding([6, 8])
                .style(ui::filter_input)
        };
        let mut col = column![
            text(
                "Name a goal and its day. Mnemo plans the lessons over the days left, keeps \
the last days for reviews, and brings reviews back just before the day."
            )
            .size(13)
            .color(MUTED),
            field(
                "Goal, for example Pass the anatomy exam",
                &f.goal,
                Message::PlanGoal
            ),
            row![
                field("Date, like 2027-03-20", &f.date, Message::PlanDate),
                button(text("Make a plan").size(13).color(ui::ON_ACCENT))
                    .padding([6, 12])
                    .style(ui::round(ui::ACCENT, !app.conversation.is_streaming()))
                    .on_press_maybe(
                        (!app.conversation.is_streaming()).then_some(Message::PlanMake)
                    ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8);
        if let Some(e) = &f.error {
            col = col.push(text(e.as_str()).size(12).color(BAD));
        }
        return col.into();
    };
    let total = plan.steps.len().max(1);
    let share = plan.done() as f32 / total as f32;
    let part = |portion: f32, colour: Color| -> Option<Element<'_, Message>> {
        let portion = (portion * 1000.0).round() as u16;
        (portion > 0).then(|| {
            container(Space::new().width(Length::Fill).height(6))
                .width(Length::FillPortion(portion))
                .style(move |_: &Theme| container::Style {
                    background: Some(Background::Color(colour)),
                    border: border::rounded(3),
                    ..container::Style::default()
                })
                .into()
        })
    };
    let bar = Row::new()
        .push(part(share, OK))
        .push(part(1.0 - share, BORDER))
        .spacing(2);
    let mut col = column![
        row![
            text(plan.goal.as_str())
                .size(14)
                .font(SEMIBOLD)
                .color(TEXT)
                .width(Length::Fill),
            text(day_label(plan.deadline)).size(12).color(MUTED),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        bar,
        text(plan.standing(now)).size(13).color(MUTED),
    ]
    .spacing(8);
    if plan.can_place() {
        // Before the first lesson: skip what the learner knows already.
        let free = !app.conversation.is_streaming();
        col = col.push(
            row![
                text("Know some of it already?")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fill),
                button(text("Find where to start").size(12))
                    .padding([3, 10])
                    .style(ui::chip)
                    .on_press_maybe(free.then_some(Message::PlanPlace)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let next = plan.next();
    let today = mnemo_core::plan::day_of(now);
    for (i, s) in plan.steps.iter().enumerate() {
        let done = s.done.is_some();
        let tick = button(
            text(if done { "✓" } else { " " })
                .size(12)
                .color(ui::ON_ACCENT)
                .align_x(Alignment::Center),
        )
        .width(20)
        .padding([1, 0])
        .style(ui::round(if done { OK } else { BORDER }, true))
        .on_press(Message::PlanTick(i));
        let late = !done && s.day < today;
        let mut about = column![
            text(s.title.as_str())
                .size(13)
                .color(if done { MUTED } else { TEXT }),
            text(match (s.ready, s.day == today) {
                _ if s.placed => "Known already".to_string(),
                (true, _) => "Ready check passed".to_string(),
                (false, true) => "Today".to_string(),
                (false, false) => day_label(s.day),
            })
            .size(11)
            .color(if late {
                BAD
            } else if s.ready || s.placed {
                OK
            } else {
                FAINT
            }),
        ]
        .spacing(1)
        .width(Length::Fill);
        if next == Some(i) {
            let free = !app.conversation.is_streaming();
            about = about.push(
                row![
                    button(text("Start").size(12))
                        .padding([3, 10])
                        .style(ui::chip)
                        .on_press_maybe(free.then_some(Message::PlanStart(i))),
                    // Before it counts as done: a few checks without help.
                    button(text("Ready to move on?").size(12))
                        .padding([3, 10])
                        .style(ui::chip)
                        .on_press_maybe(free.then_some(Message::PlanReady(i))),
                ]
                .spacing(6)
                .padding(iced::Padding {
                    top: 4.0,
                    ..iced::Padding::ZERO
                }),
            );
        }
        let line = row![tick, about].spacing(8).align_y(Alignment::Start);
        col = col.push(line);
    }
    col = col.push(
        button(text("Drop this plan").size(12).color(FAINT))
            .padding(0)
            .style(button::text)
            .on_press(Message::PlanDrop),
    );
    col.into()
}

/// A day as "Fri 18 Dec".
fn day_label(t: u64) -> String {
    chrono::DateTime::from_timestamp(t as i64, 0)
        .map(|d| d.format("%a %-d %b").to_string())
        .unwrap_or_default()
}

/// The weekly recap: new ideas, ideas made solid, reviews and sittings over the last
/// seven days, and what is due over the next seven.
fn week_section(app: &App) -> Element<'_, Message> {
    use mnemo_core::{rhythm, stats};
    let now = mnemo_core::chat_store::now_secs();
    let mut times = rhythm::review_times(&app.concepts, &app.palace.palace);
    times.extend(rhythm::card_times(&app.checks));
    let r = stats::week(&app.concepts, &times, &stats::deck(&app.checks, now), now);
    let names = |label: &'static str, names: &[String]| -> Option<Element<'_, Message>> {
        if names.is_empty() {
            return None;
        }
        let mut shown = names
            .iter()
            .take(stats::RECAP_NAMES)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if names.len() > stats::RECAP_NAMES {
            shown.push_str(&format!(" and {} more", names.len() - stats::RECAP_NAMES));
        }
        Some(
            column![
                text(label).size(12).font(SEMIBOLD).color(MUTED),
                text(shown).size(13).color(TEXT),
            ]
            .spacing(2)
            .into(),
        )
    };
    let mut col = column![text(r.headline()).size(13).color(TEXT)].spacing(8);
    if let Some(e) = names("New", &r.new) {
        col = col.push(e);
    }
    if let Some(e) = names("Made solid", &r.solid) {
        col = col.push(e);
    }
    col.push(text(r.ahead()).size(13).color(MUTED)).into()
}

/// Review stats: how much of what comes back is remembered, the cards in reviews, a
/// 30-day forecast of reviews due, and a four-week calendar of days with a review.
fn stats_section(app: &App) -> Element<'_, Message> {
    use mnemo_core::{rhythm, stats};
    let now = mnemo_core::chat_store::now_secs();
    let s = stats::deck(&app.checks, now);
    if s.cards == 0 && s.hard == 0 {
        return text(
            "Quick checks and memory cards you answer come back in reviews. How much you \
remember, and what is coming up, shows here.",
        )
        .size(13)
        .color(MUTED)
        .into();
    }
    let figure = |value: String, label: String| -> Element<'_, Message> {
        column![
            text(value).size(20).font(SEMIBOLD).color(TEXT),
            text(label).size(12).color(MUTED),
        ]
        .spacing(2)
        .width(Length::Fill)
        .into()
    };
    let figures = row![
        figure(
            s.remembered_percent()
                .map_or("–".to_string(), |p| format!("{p}%")),
            "remembered".to_string(),
        ),
        figure(
            s.cards.to_string(),
            format!("in reviews, {} settled", s.settled),
        ),
        figure(s.next_week().to_string(), "due this week".to_string()),
    ]
    .spacing(8);
    // The forecast: a bar per day, as high as its share of the busiest day.
    let peak = s.peak().max(1) as f32;
    let bar = |n: usize| -> Element<'_, Message> {
        let h = if n == 0 {
            1.0
        } else {
            4.0 + 32.0 * n as f32 / peak
        };
        container(
            container(Space::new().width(Length::Fill).height(h))
                .width(Length::Fill)
                .style(move |_: &Theme| container::Style {
                    background: Some(Background::Color(if n == 0 { BORDER } else { MUTED })),
                    border: border::rounded(1),
                    ..container::Style::default()
                }),
        )
        .height(36)
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Bottom)
        .into()
    };
    let forecast = column![
        text(format!(
            "Coming up: {} in the next {} days, {} on the busiest",
            s.forecast.iter().sum::<usize>(),
            stats::FORECAST_DAYS,
            s.peak()
        ))
        .size(12)
        .color(MUTED),
        row(s.forecast.iter().map(|&n| bar(n))).spacing(2),
        row![
            text("Today").size(11).color(FAINT).width(Length::Fill),
            text(format!("In {} days", stats::FORECAST_DAYS - 1))
                .size(11)
                .color(FAINT),
        ],
    ]
    .spacing(4);
    // The calendar: four weeks of days with a review, a row a week, oldest first.
    let mut times = rhythm::review_times(&app.concepts, &app.palace.palace);
    times.extend(rhythm::card_times(&app.checks));
    let days = stats::days(&times, now, stats::CALENDAR_DAYS);
    let studied = days.iter().filter(|d| **d).count();
    let cell = |done: bool| -> Element<'_, Message> {
        container(Space::new().width(Length::Fill).height(10))
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: done.then_some(Background::Color(OK)),
                border: Border {
                    color: if done { OK } else { BORDER },
                    width: 1.0,
                    radius: 2.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    };
    let calendar = column![
        text(format!(
            "Days with a review: {studied} of the last {}",
            stats::CALENDAR_DAYS
        ))
        .size(12)
        .color(MUTED),
        Column::with_children(
            days.chunks(7)
                .map(|w| row(w.iter().map(|&d| cell(d))).spacing(3).into()),
        )
        .spacing(3),
    ]
    .spacing(4);
    let mut col = column![
        figures,
        forecast,
        calendar,
        text(s.note()).size(13).color(MUTED)
    ]
    .spacing(12);
    if s.hard > 0 {
        col = col.push(
            text(match s.hard {
                1 => "1 hard card is out of reviews until it's taught another way.".to_string(),
                n => format!("{n} hard cards are out of reviews until they're taught another way."),
            })
            .size(12)
            .color(MUTED),
        );
    }
    col.padding(iced::Padding {
        right: 6.0,
        ..iced::Padding::ZERO
    })
    .into()
}

/// How often the learner is right when sure and when guessing (calibration).
fn judge_section(app: &App) -> Element<'_, Message> {
    let c = app.concepts.calibration();
    if c.is_empty() {
        return text(
            "Say whether you're sure or guessing before answering a quick check, and \
this shows how well your confidence matches your answers.",
        )
        .size(13)
        .color(MUTED)
        .into();
    }
    let line = |label: &'static str, (right, all): (usize, usize)| {
        row![
            text(label).size(13).color(TEXT).width(Length::Fill),
            text(if all == 0 {
                "none yet".to_string()
            } else {
                format!("{right} of {all} right")
            })
            .size(12)
            .color(MUTED),
        ]
        .align_y(Alignment::Center)
    };
    let mut col = column![
        line("When you're sure", c.sure),
        line("When you're guessing", c.guessing),
    ]
    .spacing(6);
    if let Some(note) = c.note() {
        col = col.push(text(note).size(12).color(MUTED));
    }
    col.into()
}

fn ways_section(app: &App) -> Element<'_, Message> {
    let mut ways: Vec<_> = app
        .learner
        .approaches
        .iter()
        .filter(|(_, t)| t.tried > 0)
        .collect();
    if ways.is_empty() {
        return text(
            "When an explanation doesn't land, Mnemo tries another kind (a story, a \
picture, a song…) and keeps a record here of which kinds have landed for you. It picks a \
way by what the idea is first, and uses this record only to choose between ways that suit \
it.",
        )
        .size(13)
        .color(MUTED)
        .into();
    }
    ways.sort_by(|a, b| {
        app.learner
            .score(*b.0)
            .total_cmp(&app.learner.score(*a.0))
            .then(a.0.cmp(b.0))
    });
    let mut col = Column::new().spacing(8).push(
        text(
            "What has landed so far, not a fixed style: Mnemo picks a way by what the idea \
is, and uses this to choose between ways that suit it.",
        )
        .size(12)
        .color(MUTED),
    );
    for (approach, t) in ways {
        let share = (t.landed as f32 + 0.5 * t.partly as f32) / t.tried as f32;
        let words = match (t.landed, t.partly) {
            (l, 0) => format!("{l} of {} landed", t.tried),
            (l, p) => format!("{l} of {} landed, {p} partly", t.tried),
        };
        let filled = ((share * 100.0).round() as u16).min(100);
        let mut bar = Row::new();
        if filled > 0 {
            bar = bar.push(ui::line(
                Length::FillPortion(filled),
                Length::Fixed(4.0),
                OK,
            ));
        }
        if filled < 100 {
            bar = bar.push(ui::line(
                Length::FillPortion(100 - filled),
                Length::Fixed(4.0),
                GUIDE,
            ));
        }
        col = col.push(
            column![
                row![
                    text(capitalised(approach.label()))
                        .size(13)
                        .color(TEXT)
                        .width(Length::Fill),
                    text(words).size(12).color(MUTED),
                ]
                .align_y(Alignment::Center),
                bar,
            ]
            .spacing(4),
        );
    }
    let forget: Element<'_, Message> = if app.confirm_forget {
        row![
            text("Forget these?").size(12).color(MUTED),
            Space::new().width(Length::Fill),
            button(text("Forget").size(12))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(Message::ForgetApproachesConfirm(true)),
            button(text("Keep").size(12))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(Message::ForgetApproachesConfirm(false)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        row![
            Space::new().width(Length::Fill),
            button(text("Start over").size(12))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(Message::ForgetApproaches),
        ]
        .into()
    };
    col.push(forget).into()
}

/// "with a song" → "With a song".
fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn activity(app: &App) -> Element<'_, Message> {
    let content = column![
        section("Project", project_section(app)),
        separator(),
        section("Steps", steps_section(app)),
        separator(),
        section("Outputs", outputs_section(app)),
    ]
    .spacing(16)
    .padding(iced::Padding {
        right: 10.0,
        ..iced::Padding::ZERO
    });
    scrollable(content)
        .direction(ui::slim_scroll())
        .height(Length::Fill)
        .into()
}

fn info_row<'a>(
    lead: Element<'a, Message>,
    label: String,
    trailing: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        lead,
        text(label)
            .size(14)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill),
        trailing
    ]
    .spacing(10)
    .height(26)
    .align_y(Alignment::Center)
    .into()
}

fn project_section(app: &App) -> Element<'_, Message> {
    let project_row = match &app.project {
        Some(p) => info_row(
            icon(&ui::FOLDER, 17.0, MUTED),
            p.meta.name.clone(),
            button(icon(&ui::EXTERNAL, 15.0, MUTED))
                .padding(5)
                .style(ui::icon_button)
                .on_press(Message::OpenExternally(p.root.clone()))
                .into(),
        ),
        None => info_row(
            icon(&ui::FOLDER, 17.0, FAINT),
            "No project open".into(),
            button(icon(&ui::PLUS, 15.0, MUTED))
                .padding(5)
                .style(ui::icon_button)
                .on_press(Message::ToggleNewProject)
                .into(),
        ),
    };
    let model_row = info_row(
        icon(&ui::CUBE, 17.0, MUTED),
        app.scene.name.clone(),
        text(format!("{} parts", app.scene.parts.len()))
            .size(13)
            .color(MUTED)
            .into(),
    );
    column![project_row, model_row].spacing(4).into()
}

fn steps_section(app: &App) -> Element<'_, Message> {
    let log = &app.activity;
    let total = log.len();
    let counts = log.count_by_kind();

    let summary = row![
        text(if total == 1 {
            "1 step".to_string()
        } else {
            format!("{total} steps")
        })
        .size(14),
        Space::new().width(Length::Fill),
        text(format!(
            "{} running · {} failed",
            log.running(),
            log.failed()
        ))
        .size(13)
        .color(MUTED),
    ];

    // The bar: one coloured segment per kind, sized by its share of the steps.
    let used: Vec<_> = counts.iter().filter(|(_, n)| *n > 0).collect();
    let mut bar = Row::new().spacing(2).height(6);
    if used.is_empty() {
        bar = bar.push(ui::swatch(GUIDE, Length::Fill, 6.0, 3.0.into()));
    }
    for (i, (kind, n)) in used.iter().enumerate() {
        let radius = border::Radius {
            top_left: if i == 0 { 3.0 } else { 0.0 },
            bottom_left: if i == 0 { 3.0 } else { 0.0 },
            top_right: if i + 1 == used.len() { 3.0 } else { 0.0 },
            bottom_right: if i + 1 == used.len() { 3.0 } else { 0.0 },
        };
        let portion = u16::try_from(*n).unwrap_or(u16::MAX).max(1);
        bar = bar.push(ui::swatch(
            ui::kind_colour(*kind),
            Length::FillPortion(portion),
            6.0,
            radius,
        ));
    }

    let mut legend = Column::new().spacing(6);
    for (kind, n) in counts {
        let active = n > 0;
        let colour = if active { ui::kind_colour(kind) } else { GUIDE };
        let label_colour = if active { TEXT } else { FAINT };
        let pct = if active {
            format!("{:.1}%", n as f32 * 100.0 / total.max(1) as f32)
        } else {
            "—".into()
        };
        legend = legend.push(
            row![
                ui::swatch(colour, Length::Fixed(12.0), 12.0, 3.0.into()),
                text(kind.label())
                    .size(14)
                    .color(label_colour)
                    .width(Length::Fill),
                text(n.to_string())
                    .size(13)
                    .color(if active { MUTED } else { FAINT })
                    .width(40)
                    .align_x(Alignment::End),
                text(pct)
                    .size(13)
                    .color(if active { MUTED } else { FAINT })
                    .width(56)
                    .align_x(Alignment::End),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    let now = Instant::now();
    let mut groups = Column::new().spacing(2);
    for group in [Group::Running, Group::Failed, Group::All] {
        let entries: Vec<&Activity> = log
            .newest_first()
            .filter(|a| match group {
                Group::Running => a.status == StepStatus::Running,
                Group::Failed => matches!(a.status, StepStatus::Failed(_)),
                Group::All => true,
            })
            .collect();
        let open = app.open_groups.contains(&group);
        let chevron = if open {
            &ui::CHEVRON_DOWN
        } else {
            &ui::CHEVRON_RIGHT
        };
        groups = groups.push(
            button(
                row![
                    icon(chevron, 14.0, MUTED),
                    text(group.label()).size(14).width(Length::Fill),
                    text(entries.len().to_string()).size(13).color(MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([5, 4])
            .style(ui::row_button(false))
            .on_press(Message::ToggleGroup(group)),
        );
        if open {
            if entries.is_empty() {
                groups =
                    groups.push(container(text("None").size(13).color(FAINT)).padding([4, 26]));
            }
            for a in entries {
                groups = groups.push(activity_row(app, a, now));
            }
        }
    }

    let footnote = match log.latest() {
        Some(a) => format!(
            "Last step {}",
            format_ago(now.saturating_duration_since(a.started))
        ),
        None => "Nothing has happened yet.".into(),
    };

    column![
        summary,
        bar,
        legend,
        Space::new().height(4),
        groups,
        text(footnote).size(12).color(FAINT),
    ]
    .spacing(10)
    .into()
}

fn activity_row<'a>(app: &'a App, a: &'a Activity, now: Instant) -> Element<'a, Message> {
    let (glyph, colour) = match &a.status {
        StepStatus::Running => ("●", BUSY),
        StepStatus::Done => ("✓", OK),
        StepStatus::Failed(_) => ("✕", BAD),
    };
    let expanded = app.expanded_activity.contains(&a.id);
    let head = row![
        text(glyph).size(12).color(colour).width(14),
        text(a.title.clone()).size(13).width(Length::Fill),
        text(match a.elapsed(now) {
            // Instant steps get no timer; it would only read "0.0 s".
            d if d.as_millis() < 50 && a.status != StepStatus::Running => String::new(),
            d => format_elapsed(d),
        })
        .size(12)
        .color(MUTED),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut col = column![head].spacing(4);
    if expanded {
        let mut details = Column::new().spacing(3);
        details = details.push(text(a.kind.label()).size(11).color(ui::kind_colour(a.kind)));
        for line in &a.details {
            details = details.push(text(line.clone()).size(12).color(MUTED));
        }
        if let StepStatus::Failed(err) = &a.status {
            details = details.push(text(format!("Error: {err}")).size(12).color(BAD));
        }
        col = col.push(row![Space::new().width(22), details]);
    }
    container(
        button(col)
            .style(ui::row_button(expanded))
            .width(Length::Fill)
            .padding([5, 6])
            .on_press(Message::ToggleActivity(a.id)),
    )
    .padding(iced::Padding {
        left: 18.0,
        ..iced::Padding::ZERO
    })
    .into()
}

fn outputs_section(app: &App) -> Element<'_, Message> {
    let outputs = app.visible_outputs();
    if outputs.is_empty() {
        return text("Files Mnemo makes in this project (models, notes, videos) show up here.")
            .size(13)
            .color(FAINT)
            .into();
    }
    let mut col = Column::new().spacing(2);
    for path in outputs {
        let (handle, colour) = ui::file_icon(path);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        col = col.push(
            button(
                row![
                    icon(handle, 17.0, colour),
                    text(name).size(14).wrapping(text::Wrapping::None)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([5, 4])
            .clip(true)
            .style(ui::row_button(app.is_active_path(path)))
            .on_press(Message::OpenFile(path.clone())),
        );
    }
    col.into()
}

// ---------------------------------------------------------------------------------------
// Part side chat

fn part_chat(app: &App) -> Element<'_, Message> {
    let Some(i) = app.selected else {
        return text("Click a part of the model to ask about it.")
            .size(13)
            .color(MUTED)
            .into();
    };
    let part = &app.scene.parts[i];
    let header = row![
        text(part.name.clone()).size(20).width(Length::Fill),
        button(icon(&ui::CLOSE, 16.0, MUTED))
            .padding(6)
            .style(ui::icon_button)
            .on_press(Message::ClearSelection),
    ]
    .align_y(Alignment::Center);

    let mut lines = column![].spacing(6);
    for line in app.part_chats.get(&part.id).into_iter().flatten() {
        let who = if line.from_user { "You" } else { "Mnemo" };
        lines = lines.push(text(format!("{who}: {}", line.text)).size(13));
    }
    let description = if part.description.is_empty() {
        "No description yet.".to_string()
    } else {
        part.description.clone()
    };
    column![
        header,
        text(description).size(14),
        text(format!(
            "Context for this chat: this part, its neighbours, assembly step {}. Not the main chat.",
            part.stage + 1
        ))
        .size(12)
        .color(FAINT),
        scrollable(lines).direction(ui::slim_scroll()).height(Length::Fill),
        row![
            text_input(&format!("Ask about the {}…", part.name.to_lowercase()), &app.draft)
                .on_input(Message::ChatInput)
                .on_submit(Message::ChatSend)
                .size(13)
                .padding([7, 10])
                .style(ui::filter_input),
            button(text("Send").size(13))
                .padding([7, 12])
                .on_press(Message::ChatSend),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .height(Length::Fill)
    .into()
}
