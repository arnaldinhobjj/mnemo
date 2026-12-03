//! The right-hand sidebar: Files (project tree), Activity (what Mnemo is doing) and Part
//! (the isolated side chat for the selected 3D part).

use std::time::Instant;

use iced::widget::{
    button, column, container, row, rule, scrollable, text, text_input, Column, Space,
};
use iced::{Alignment, Color, Element, Length};
use mnemo_core::activity::{format_elapsed, Activity, Status};
use mnemo_core::project::{format_size, FileNode, Node};

use crate::{App, Message, Tab};

const WIDTH: f32 = 340.0;
const MUTED: Color = Color::from_rgb(0.6, 0.62, 0.66);
const OK: Color = Color::from_rgb(0.45, 0.8, 0.55);
const BAD: Color = Color::from_rgb(0.95, 0.45, 0.4);
const BUSY: Color = Color::from_rgb(0.95, 0.75, 0.3);

pub fn view(app: &App) -> Element<'_, Message> {
    let tab_button = |label: String, tab: Tab| {
        let style = if app.tab == tab {
            button::primary
        } else {
            button::text
        };
        button(text(label).size(13))
            .style(style)
            .on_press(Message::SetTab(tab))
    };
    let running = app.activity.running();
    let activity_label = if running > 0 {
        format!("Activity ({running})")
    } else {
        "Activity".into()
    };
    let mut tabs = row![
        tab_button("Files".into(), Tab::Files),
        tab_button(activity_label, Tab::Activity)
    ]
    .spacing(4);
    if app.selected.is_some() {
        tabs = tabs.push(tab_button("Part".into(), Tab::Part));
    }

    let body = match app.tab {
        Tab::Files => files(app),
        Tab::Activity => activity(app),
        Tab::Part => part_chat(app),
    };
    container(column![tabs, rule::horizontal(1), body].spacing(10))
        .padding(12)
        .width(WIDTH)
        .height(Length::Fill)
        .into()
}

// ---------------------------------------------------------------------------------------
// Files

fn files(app: &App) -> Element<'_, Message> {
    let create = column![
        text(if app.project.is_some() {
            "New project"
        } else {
            "Create a project"
        })
        .size(15),
        text("A project keeps the notes, 3D models, videos and sources for one topic together.")
            .size(12)
            .color(MUTED),
        row![
            text_input("Project name, e.g. How engines work", &app.new_project_name)
                .on_input(Message::ProjectNameInput)
                .on_submit(Message::CreateProject)
                .size(13),
            button(text("Create").size(13)).on_press_maybe(
                (!app.new_project_name.trim().is_empty()).then_some(Message::CreateProject)
            ),
        ]
        .spacing(6),
        text(format!("Saved in {}", app.projects_dir.display()))
            .size(11)
            .color(MUTED),
    ]
    .spacing(6);

    let Some(project) = &app.project else {
        return column![create].into();
    };

    let header = row![
        column![
            text(project.meta.name.clone()).size(16),
            text(project.root.display().to_string())
                .size(11)
                .color(MUTED),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(text("↻").size(14))
            .style(button::text)
            .on_press(Message::RefreshFiles),
    ]
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(1);
    if app.tree.is_empty() {
        list = list.push(text("This project is empty.").size(13).color(MUTED));
    }
    for node in &app.tree {
        list = push_node(app, list, node, 0);
    }

    column![
        header,
        scrollable(list).height(Length::Fill),
        rule::horizontal(1),
        create
    ]
    .spacing(10)
    .height(Length::Fill)
    .into()
}

fn push_node<'a>(
    app: &'a App,
    mut list: Column<'a, Message>,
    node: &'a FileNode,
    depth: u16,
) -> Column<'a, Message> {
    let indent = Space::new().width(f32::from(depth) * 14.0);
    let opened = app.opened.as_ref().map(|f| f.path()) == Some(node.path.as_path())
        || (app.opened.is_none() && app.model_path.as_deref() == Some(node.path.as_path()));
    match &node.node {
        Node::Dir { children } => {
            let open = app.expanded.contains(&node.path);
            let arrow = if open { "▾" } else { "▸" };
            let label = row![indent, text(format!("{arrow} {}", node.name)).size(13)];
            list = list.push(
                button(label)
                    .style(button::text)
                    .width(Length::Fill)
                    .padding([3, 6])
                    .on_press(Message::ToggleDir(node.path.clone())),
            );
            if open {
                if children.is_empty() {
                    list = list.push(row![
                        Space::new().width(f32::from(depth + 1) * 14.0 + 6.0),
                        text("empty").size(12).color(MUTED)
                    ]);
                }
                for child in children {
                    list = push_node(app, list, child, depth + 1);
                }
            }
        }
        Node::File { kind, size } => {
            let label = row![
                indent,
                text(format!("{} {}", kind.icon(), node.name))
                    .size(13)
                    .width(Length::Fill),
                text(format_size(*size)).size(11).color(MUTED),
            ]
            .spacing(4)
            .align_y(Alignment::Center);
            list = list.push(
                button(label)
                    .style(if opened { button::subtle } else { button::text })
                    .width(Length::Fill)
                    .padding([3, 6])
                    .on_press(Message::OpenFile(node.path.clone())),
            );
        }
    }
    list
}

// ---------------------------------------------------------------------------------------
// Activity

fn activity(app: &App) -> Element<'_, Message> {
    if app.activity.is_empty() {
        return text("Nothing has happened yet.")
            .size(13)
            .color(MUTED)
            .into();
    }
    let now = Instant::now();
    let mut list = Column::new().spacing(6);
    for entry in app.activity.newest_first() {
        list = list.push(activity_row(app, entry, now));
    }
    column![
        text("Every step Mnemo takes, newest first. Click a step for details.")
            .size(12)
            .color(MUTED),
        scrollable(list).height(Length::Fill),
    ]
    .spacing(8)
    .height(Length::Fill)
    .into()
}

fn activity_row<'a>(app: &'a App, a: &'a Activity, now: Instant) -> Element<'a, Message> {
    let (glyph, colour) = match &a.status {
        Status::Running => ("●", BUSY),
        Status::Done => ("✓", OK),
        Status::Failed(_) => ("✕", BAD),
    };
    let expanded = app.expanded_activity.contains(&a.id);
    let head = row![
        text(glyph).size(13).color(colour).width(14),
        text(a.kind.label()).size(11).color(MUTED).width(54),
        text(a.title.clone()).size(13).width(Length::Fill),
        text(match a.elapsed(now) {
            // Instant steps get no timer; it would only read "0.0 s".
            d if d.as_millis() < 50 && a.status != Status::Running => String::new(),
            d => format_elapsed(d),
        })
        .size(11)
        .color(MUTED),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut col = column![head].spacing(4);
    if expanded {
        let mut details = Column::new().spacing(2);
        for line in &a.details {
            details = details.push(text(format!("• {line}")).size(12).color(MUTED));
        }
        if let Status::Failed(err) = &a.status {
            details = details.push(text(format!("Error: {err}")).size(12).color(BAD));
        }
        if a.details.is_empty() && !matches!(a.status, Status::Failed(_)) {
            details = details.push(text("No further detail.").size(12).color(MUTED));
        }
        col = col.push(row![Space::new().width(20), details]);
    }
    button(col)
        .style(if expanded {
            button::subtle
        } else {
            button::text
        })
        .width(Length::Fill)
        .padding([4, 6])
        .on_press(Message::ToggleActivity(a.id))
        .into()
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
        button(text("Close").size(13))
            .style(button::secondary)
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
        text(description).size(13),
        text(format!(
            "Context for this chat: this part, its neighbours, assembly step {}. Not the main chat.",
            part.stage + 1
        ))
        .size(11)
        .color(MUTED),
        scrollable(lines).height(Length::Fill),
        row![
            text_input(&format!("Ask about the {}…", part.name.to_lowercase()), &app.draft)
                .on_input(Message::ChatInput)
                .on_submit(Message::ChatSend)
                .size(13),
            button(text("Send").size(13)).on_press(Message::ChatSend),
        ]
        .spacing(6),
    ]
    .spacing(10)
    .height(Length::Fill)
    .into()
}
