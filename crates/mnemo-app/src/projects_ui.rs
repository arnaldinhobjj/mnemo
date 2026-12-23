//! Projects, the way claude.ai has them: a page on the board that lists them, and one page
//! each with its lessons, the learner's instructions to Mnemo and the files it teaches
//! from. A project is a folder: one Mnemo makes, or any folder on the computer the learner
//! chooses. Lessons belong to the project they were started in and can be moved.

use std::path::{Path, PathBuf};

use iced::font::Weight;
use iced::widget::{
    button, column, container, pick_list, responsive, row, scrollable, text, text_editor,
    text_input, tooltip, Column, Space,
};
use iced::{Alignment, Background, Element, Font, Length, Padding, Task, Theme};
use mnemo_core::activity::{format_ago, ActivityKind};
use mnemo_core::chat_store::{self, ChatSummary};
use mnemo_core::project::{self, format_size, Project, ASSEMBLY_SUFFIX, MAX_INSTRUCTIONS};
use mnemo_core::{project_list, sources};

use crate::ui::{self, icon, BAD, BORDER, FAINT, MUTED, TEXT};
use crate::{file_name, settings_dir, App, Message};

/// The name field of the new-project form, so opening it can focus it.
pub const NAME: &str = "project-name";
const INSTRUCTIONS: &str = "project-instructions";

/// Files offered before **Show all**.
const FILES_SHOWN: usize = 6;

const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..ui::BODY
};
const MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..ui::BODY
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    List,
    New,
    /// The open project's own page.
    Open,
}

#[derive(Default)]
pub struct State {
    /// The projects page is on the board.
    pub open: bool,
    page: Page,
    /// The new project, or new wording for the open one while `renaming`.
    name: String,
    about: String,
    /// The learner's own folder for the new project; `None` for one Mnemo makes.
    folder: Option<PathBuf>,
    renaming: bool,
    /// The instructions being written.
    instructions: Option<text_editor::Content>,
    all_files: bool,
    archived: bool,
    /// The lesson being moved to another project.
    moving: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The list of projects.
    Show,
    /// The open project's page.
    ShowOpen,
    /// Opens a project and its page.
    Open(PathBuf),
    /// Opens a project, or none, staying where the learner is (the home screen's picker).
    Switch(Pick),
    New,
    Name(String),
    About(String),
    /// Opens the system's dialog ([`task`]).
    ChooseFolder,
    FolderChosen(Option<PathBuf>),
    /// Back to a folder Mnemo makes.
    OwnFolder,
    Create,
    Rename,
    RenameSave,
    Cancel,
    Instructions,
    Write(text_editor::Action),
    InstructionsSave,
    InstructionsCancel,
    /// Opens the system's dialog ([`task`]).
    AddFiles,
    FilesChosen(Vec<PathBuf>),
    Read(PathBuf, bool),
    AllFiles,
    Archive,
    Restore(PathBuf),
    Archived,
    /// Takes a folder that isn't there any more off the list.
    Forget(PathBuf),
    NewLesson,
    Move(String),
    MoveTo(String, Pick),
}

/// A row of the project picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    None,
    Project(String, PathBuf),
    New,
}

impl std::fmt::Display for Pick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Pick::None => f.write_str("No project"),
            Pick::Project(name, _) => f.write_str(name),
            Pick::New => f.write_str("New project…"),
        }
    }
}

fn msg(m: Msg) -> Message {
    Message::Projects(m)
}

/// The dialogs, which answer later. `None` for every other message.
pub fn task(m: &Msg) -> Option<Task<Message>> {
    // Headless checks have no dialogs: `MNEMO_PICK` answers with these paths.
    let pretend: Option<Vec<PathBuf>> =
        std::env::var_os("MNEMO_PICK").map(|v| std::env::split_paths(&v).collect());
    match m {
        Msg::ChooseFolder => Some(Task::perform(
            async move {
                if let Some(paths) = pretend {
                    return paths.into_iter().next();
                }
                rfd::AsyncFileDialog::new()
                    .set_title("Choose a folder for this project")
                    .pick_folder()
                    .await
                    .map(|f| f.path().to_path_buf())
            },
            |p| msg(Msg::FolderChosen(p)),
        )),
        Msg::AddFiles => Some(Task::perform(
            async move {
                if let Some(paths) = pretend {
                    return paths;
                }
                rfd::AsyncFileDialog::new()
                    .set_title("Choose files for Mnemo to teach from")
                    .add_filter("Files Mnemo can read", &sources::KINDS)
                    .pick_files()
                    .await
                    .unwrap_or_default()
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            },
            |p| msg(Msg::FilesChosen(p)),
        )),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------
// What the messages do

impl App {
    pub fn projects_message(&mut self, m: Msg) {
        if !matches!(m, Msg::Name(_) | Msg::About(_) | Msg::Write(_)) {
            self.projects_ui.error = None;
        }
        match m {
            Msg::Show => self.show_projects(Page::List),
            Msg::ShowOpen => self.show_projects(Page::Open),
            Msg::Open(root) => {
                if self.switch_project(Some(root)) {
                    self.show_projects(Page::Open);
                }
            }
            Msg::Switch(Pick::New) | Msg::New => {
                self.show_projects(Page::New);
                let s = &mut self.projects_ui;
                (s.name, s.about, s.folder) = Default::default();
                self.focus_after = Some(NAME);
            }
            Msg::Switch(Pick::None) => {
                self.switch_project(None);
            }
            Msg::Switch(Pick::Project(_, root)) => {
                self.switch_project(Some(root));
            }
            Msg::Name(s) => self.projects_ui.name = s,
            Msg::About(s) => self.projects_ui.about = s,
            // Their dialogs are opened by `task`.
            Msg::ChooseFolder | Msg::AddFiles => {}
            Msg::FolderChosen(None) => {}
            Msg::FolderChosen(Some(dir)) => {
                let home = std::env::var_os("HOME").map(PathBuf::from);
                match project_list::unsuitable(&dir, home.as_deref(), &self.projects_dir) {
                    Some(why) => self.projects_ui.error = Some(why.into()),
                    None => {
                        if self.projects_ui.name.trim().is_empty() {
                            self.projects_ui.name =
                                Project::open(&dir).map(|p| p.meta.name).unwrap_or_default();
                        }
                        self.projects_ui.folder = Some(dir);
                    }
                }
            }
            Msg::OwnFolder => self.projects_ui.folder = None,
            Msg::Create => self.create_project(),
            Msg::Rename => {
                if let Some(p) = &self.project {
                    self.projects_ui.name = p.meta.name.clone();
                    self.projects_ui.about = p.meta.about.clone();
                    self.projects_ui.renaming = true;
                    self.focus_after = Some(NAME);
                }
            }
            Msg::RenameSave => self.rename_project(),
            Msg::Cancel => {
                if self.projects_ui.page == Page::New {
                    self.projects_ui.page = Page::List;
                }
                self.projects_ui.renaming = false;
            }
            Msg::Instructions => {
                if let Some(p) = &self.project {
                    let mut c = text_editor::Content::with_text(&p.meta.instructions);
                    c.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                    self.projects_ui.instructions = Some(c);
                    self.focus_after = Some(INSTRUCTIONS);
                }
            }
            Msg::Write(a) => {
                if let Some(c) = &mut self.projects_ui.instructions {
                    c.perform(a);
                }
            }
            Msg::InstructionsCancel => self.projects_ui.instructions = None,
            Msg::InstructionsSave => {
                let Some(c) = self.projects_ui.instructions.take() else {
                    return;
                };
                let words = c.text().trim().to_string();
                if words.chars().count() > MAX_INSTRUCTIONS {
                    // Still open, so nothing written is lost.
                    self.projects_ui.instructions = Some(c);
                    self.projects_ui.error = Some(format!(
                        "That is too long: instructions can be {MAX_INSTRUCTIONS} characters. \
                         Longer material works better as a file."
                    ));
                    return;
                }
                self.change_project("Save the instructions for", |p| p.meta.instructions = words);
            }
            Msg::FilesChosen(files) => {
                for f in files {
                    self.add_source(&f);
                }
            }
            Msg::Read(file, on) => {
                self.change_project(
                    if on {
                        "Add a file to teach from in"
                    } else {
                        "Stop teaching from a file in"
                    },
                    |p| p.set_reads(&file, on),
                );
            }
            Msg::AllFiles => self.projects_ui.all_files = !self.projects_ui.all_files,
            Msg::Archive => {
                if self.change_project("Archive", |p| p.meta.archived = true) {
                    self.switch_project(None);
                    self.show_projects(Page::List);
                }
            }
            Msg::Restore(root) => {
                let restored = Project::open(&root).and_then(|mut p| {
                    p.meta.archived = false;
                    p.save()
                });
                self.projects_ui.error = restored.err().map(|e| e.to_string());
                self.refresh_tree();
            }
            Msg::Archived => self.projects_ui.archived = !self.projects_ui.archived,
            Msg::Forget(root) => {
                self.project_list.forget(&root);
                self.save_project_list();
            }
            Msg::NewLesson => self.apply(Message::ChatNew),
            Msg::Move(id) => {
                let s = &mut self.projects_ui;
                s.moving = (s.moving.as_deref() != Some(id.as_str())).then_some(id);
            }
            Msg::MoveTo(id, to) => self.move_lesson(&id, to),
        }
    }

    fn show_projects(&mut self, page: Page) {
        self.occlude = None;
        self.cards_open = false;
        self.map_open = false;
        self.history_open = false;
        self.sidebar_open = false;
        self.close_workspace();
        self.refresh_tree();
        self.projects_ui = State {
            open: true,
            page: if page == Page::Open && self.project.is_none() {
                Page::List
            } else {
                page
            },
            ..State::default()
        };
    }

    /// Opens another project, or none. The lesson on screen belongs to the project it was
    /// started in, so it is left (saved, under Lessons) and a new one starts. Returns
    /// whether that project is now open.
    pub fn switch_project(&mut self, to: Option<PathBuf>) -> bool {
        if self.project.as_ref().map(|p| &p.root) == to.as_ref() {
            return true;
        }
        let found = match &to {
            Some(dir) => match Project::open(dir) {
                Ok(p) => Some(p),
                Err(e) => {
                    let title = format!("Open project {}", dir.display());
                    let id = self.activity.start(ActivityKind::File, title);
                    self.activity.fail(id, e.to_string());
                    self.projects_ui.error = Some(format!(
                        "Couldn't open {}: the folder isn't there.",
                        dir.display()
                    ));
                    return false;
                }
            },
            None => None,
        };
        if !self.conversation.is_empty() || self.research.is_some() {
            self.apply(Message::ChatNew);
        }
        match found {
            Some(p) => {
                self.activity.record(
                    ActivityKind::File,
                    format!("Open project “{}”", p.meta.name),
                    vec![format!("Folder: {}", p.root.display())],
                );
                self.set_project(p);
            }
            None => self.leave_project(),
        }
        true
    }

    /// Opens the project a reopened lesson belongs to. One whose project can't be found
    /// keeps what it was filed under.
    pub fn follow_lesson(&mut self, name: Option<String>, id: Option<String>) {
        let mine = |p: &Project| chat_store::filed_in(id.as_deref(), name.as_deref(), &p.meta);
        if self.project.as_ref().is_some_and(mine) {
            return;
        }
        match self.projects.iter().find(|p| mine(p)).cloned() {
            Some(p) => self.set_project(p),
            None => {
                self.leave_project();
                self.filed = name.map(|n| (n, id));
            }
        }
    }

    pub fn save_project_list(&mut self) {
        if let Err(e) = self.project_list.save(&settings_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::File, "Save the list of projects");
            self.activity.fail(id, e.to_string());
        }
    }

    /// Changes the open project's settings and saves them. When they can't be saved the
    /// project stays as it was, and the page says so.
    fn change_project(&mut self, what: &str, change: impl FnOnce(&mut Project)) -> bool {
        let Some(old) = self.project.clone() else {
            return false;
        };
        let mut new = old;
        change(&mut new);
        let title = format!("{what} “{}”", new.meta.name);
        match new.save() {
            Ok(()) => {
                self.activity.record(ActivityKind::File, title, vec![]);
                self.project = Some(new);
                self.refresh_tree();
                true
            }
            Err(e) => {
                let id = self.activity.start(ActivityKind::File, title);
                self.activity.fail(id, e.to_string());
                self.projects_ui.error = Some(format!("Couldn't save that: {e}"));
                false
            }
        }
    }

    fn rename_project(&mut self) {
        let name = self.projects_ui.name.trim().to_string();
        let about = self.projects_ui.about.trim().to_string();
        let Some(old) = self.project.as_ref().map(|p| p.meta.clone()) else {
            return;
        };
        if name.is_empty() {
            return;
        }
        let lessons: Vec<String> = self
            .chat_history
            .iter()
            .filter(|c| c.is_in(&old))
            .map(|c| c.id.clone())
            .collect();
        let renamed = name != old.name;
        if !self.change_project("Rename a project to", |p| {
            p.meta.name = name;
            p.meta.about = about;
        }) {
            return;
        }
        self.projects_ui.renaming = false;
        if !renamed {
            return;
        }
        // Lessons show their project's name, and older ones are only tied to it by name.
        let meta = self.project.as_ref().map(|p| p.meta.clone());
        for id in lessons {
            self.file_lesson(&id, meta.as_ref());
        }
        self.chat_history = chat_store::list(&self.chats_dir);
    }

    fn file_lesson(&mut self, id: &str, to: Option<&project::ProjectMeta>) -> bool {
        match chat_store::file_in(&self.chats_dir, id, to) {
            Ok(()) => true,
            Err(e) => {
                let a = self.activity.start(ActivityKind::File, "Move a lesson");
                self.activity.fail(a, e.to_string());
                self.projects_ui.error = Some(format!("Couldn't move that lesson: {e}"));
                false
            }
        }
    }

    fn move_lesson(&mut self, id: &str, to: Pick) {
        self.projects_ui.moving = None;
        let target = match to {
            Pick::New => return,
            Pick::None => None,
            Pick::Project(_, root) => match self.projects.iter_mut().find(|p| p.root == root) {
                Some(p) => {
                    give_id(p);
                    Some(p.clone())
                }
                None => return,
            },
        };
        if !self.file_lesson(id, target.as_ref().map(|p| &p.meta)) {
            return;
        }
        self.activity.record(
            ActivityKind::File,
            match &target {
                Some(p) => format!("Move a lesson to “{}”", p.meta.name),
                None => "Take a lesson out of its project".into(),
            },
            vec![],
        );
        // The lesson on screen takes the open project with it.
        if self.chat_id.as_deref() == Some(id) {
            let meta = target.map(|p| p.meta);
            self.follow_lesson(
                meta.as_ref().map(|m| m.name.clone()),
                meta.map(|m| m.id).filter(|id| !id.is_empty()),
            );
        }
        self.chat_history = chat_store::list(&self.chats_dir);
    }

    fn create_project(&mut self) {
        let name = self.projects_ui.name.trim().to_string();
        let about = self.projects_ui.about.trim().to_string();
        let folder = self.projects_ui.folder.clone();
        if name.is_empty() {
            return;
        }
        let id = self
            .activity
            .start(ActivityKind::File, format!("Create project “{name}”"));
        let made = match &folder {
            Some(dir) => Project::link(dir, &name),
            None => Project::create(&self.projects_dir, &name),
        }
        .and_then(|mut p| {
            // A folder that was a project already keeps what it had, but for what was
            // written in the form.
            p.meta.name = name;
            p.meta.archived = false;
            if !about.is_empty() {
                p.meta.about = about;
            }
            p.save().map(|()| p)
        });
        let project = match made {
            Ok(p) => p,
            Err(e) => {
                self.projects_ui.error = Some(format!("Couldn't make the project: {e}"));
                self.activity.fail(id, e.to_string());
                return;
            }
        };
        self.activity
            .note(id, format!("Folder: {}", project.root.display()));
        if folder.is_none() {
            // Save the model on screen into the project, as the AI would after building it.
            let file = format!("engine{ASSEMBLY_SUFFIX}");
            let path = project.root.join("models").join(&file);
            let saved = serde_json::to_vec_pretty(&mnemo_3d::templates::engine_demo())
                .map_err(|e| e.to_string())
                .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()));
            match saved {
                Ok(()) => {
                    self.activity.note(id, format!("Saved models/{file}"));
                    self.outputs.push(path.clone());
                    self.model_path = Some(path);
                }
                Err(e) => self
                    .activity
                    .note(id, format!("Could not save the model: {e}")),
            }
        }
        self.activity.finish(id);
        // Whoever makes a project has begun: no welcome after it.
        self.first_run = None;
        if self.switch_project(Some(project.root)) {
            self.show_projects(Page::Open);
        }
    }

    /// The projects to choose from, by name.
    fn live_projects(&self) -> impl Iterator<Item = &Project> {
        self.projects.iter().filter(|p| !p.meta.archived)
    }

    fn picks(&self) -> Vec<Pick> {
        std::iter::once(Pick::None)
            .chain(
                self.live_projects()
                    .map(|p| Pick::Project(p.meta.name.clone(), p.root.clone())),
            )
            .collect()
    }
}

/// Gives a project from before ids its id, so its lessons can be tied to it. A folder
/// without a project file is only being looked at and stays as it is.
pub fn give_id(p: &mut Project) {
    if p.meta.id.is_empty() && p.root.join(project::PROJECT_FILE).is_file() {
        p.meta.id = project::ProjectMeta::new("").id;
        if p.save().is_err() {
            p.meta.id.clear();
        }
    }
}

// ---------------------------------------------------------------------------------------
// The home screen's picker

/// Which project the next lesson is in, over the opening question.
pub fn picker(app: &App) -> Element<'_, Message> {
    let now = match &app.project {
        Some(p) => Pick::Project(p.meta.name.clone(), p.root.clone()),
        None => Pick::None,
    };
    let mut picks = app.picks();
    picks.push(Pick::New);
    let list = pick_list(picks, Some(now), |p| msg(Msg::Switch(p)))
        .text_size(14)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
    row![icon(&ui::FOLDER, 16.0, MUTED), list]
        .push(app.project.is_some().then(|| {
            button(text("Instructions and files").size(13).color(MUTED))
                .padding([5, 8])
                .style(ui::icon_button)
                .on_press(msg(Msg::ShowOpen))
        }))
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

/// The button that moves a lesson to another project, for a row of a list of lessons.
pub fn move_button<'a>(id: &str) -> Element<'a, Message> {
    tooltip(
        button(icon(&ui::FOLDER, 15.0, FAINT))
            .padding(6)
            .style(ui::icon_button)
            .on_press(msg(Msg::Move(id.to_string()))),
        container(text("Move to a project").size(12)).padding([4, 8]),
        tooltip::Position::Bottom,
    )
    .style(ui::tooltip_box)
    .into()
}

/// Under a lesson being moved: where to.
pub fn move_to<'a>(app: &App, c: &ChatSummary) -> Option<Element<'a, Message>> {
    if app.projects_ui.moving.as_deref() != Some(c.id.as_str()) {
        return None;
    }
    let now = app
        .projects
        .iter()
        .find(|p| c.is_in(&p.meta))
        .map(|p| Pick::Project(p.meta.name.clone(), p.root.clone()))
        .unwrap_or(Pick::None);
    let id = c.id.clone();
    Some(
        container(
            row![
                text("Move to").size(13).color(MUTED),
                pick_list(app.picks(), Some(now), move |p| msg(Msg::MoveTo(
                    id.clone(),
                    p
                )))
                .text_size(13)
                .padding([5, 8])
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([2, 10])
        .into(),
    )
}

// ---------------------------------------------------------------------------------------
// The page on the board

fn chip<'a>(label: &'a str, m: Msg) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding([5, 12])
        .style(ui::chip)
        .on_press(msg(m))
        .into()
}

fn main_button<'a>(label: &'a str, m: Option<Msg>) -> Element<'a, Message> {
    button(text(label).size(14).font(MEDIUM))
        .padding([8, 16])
        .style(ui::round(ui::ACCENT, m.is_some()))
        .on_press_maybe(m.map(msg))
        .into()
}

fn rule<'a>() -> Element<'a, Message> {
    ui::line(Length::Fill, Length::Fixed(1.0), BORDER)
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let body = match (app.projects_ui.page, &app.project) {
        (Page::New, _) => new_form(app),
        (Page::Open, Some(p)) => project_page(app, p),
        _ => list(app),
    };
    // Said first, where it is seen, and always there so the fields below keep their focus.
    let error: Element<'_, Message> = match &app.projects_ui.error {
        Some(e) => text(e.as_str()).size(13).color(BAD).into(),
        None => Space::new().into(),
    };
    let body = column![error, body].spacing(10).max_width(980);
    container(
        scrollable(container(body).padding(Padding {
            top: 10.0,
            right: 28.0,
            bottom: 28.0,
            left: 24.0,
        }))
        .direction(ui::slim_scroll())
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(ui::page)
    .into()
}

fn list(app: &App) -> Element<'_, Message> {
    let now = chat_store::now_secs();
    let mut col = column![
        row![
            text("Projects")
                .size(24)
                .font(ui::DISPLAY)
                .width(Length::Fill),
            main_button("New project", Some(Msg::New)),
        ]
        .align_y(Alignment::Center),
        text(
            "A project keeps the lessons and files for one thing you are learning together, \
             with your own instructions for how Mnemo should teach it."
        )
        .size(14)
        .color(MUTED),
        Space::new().height(4),
    ]
    .spacing(8);

    // The ones learned in most recently first.
    let mut live: Vec<(&Project, usize, u64)> = app
        .live_projects()
        .map(|p| {
            let mut lessons = app.chat_history.iter().filter(|c| c.is_in(&p.meta));
            let last = lessons.next().map_or(p.meta.created, |c| c.updated);
            let n = app.chat_history.iter().filter(|c| c.is_in(&p.meta)).count();
            (p, n, last)
        })
        .collect();
    live.sort_by_key(|(_, _, last)| std::cmp::Reverse(*last));
    let missing = app.project_list.missing();
    if live.is_empty() && missing.is_empty() {
        col = col.push(text("No projects yet.").size(14).color(MUTED));
    }
    for (p, lessons, last) in live {
        let open = app.project.as_ref().map(|o| &o.root) == Some(&p.root);
        let about = if p.meta.about.is_empty() {
            short_path(&p.root)
        } else {
            p.meta.about.clone()
        };
        let when = if lessons == 0 {
            String::new()
        } else {
            format!(
                " · {}",
                format_ago(std::time::Duration::from_secs(now.saturating_sub(last)))
            )
        };
        let face = row![
            icon(&ui::FOLDER, 18.0, if open { TEXT } else { MUTED }),
            column![
                text(p.meta.name.as_str()).size(15).font(MEDIUM),
                one_line(about, 13.0, MUTED),
            ]
            .spacing(3)
            .width(Length::Fill),
            text(if lessons == 0 {
                "No lessons yet".to_string()
            } else {
                format!("{}{when}", count(lessons, "lesson"))
            })
            .size(13)
            .color(MUTED)
            .wrapping(text::Wrapping::None),
            text(if open { "Open" } else { "" })
                .size(13)
                .color(TEXT)
                .width(36),
        ]
        .spacing(14)
        .align_y(Alignment::Center);
        col = col.push(rule()).push(
            button(face)
                .width(Length::Fill)
                .padding([10, 8])
                .style(ui::plain_row)
                .on_press(msg(Msg::Open(p.root.clone()))),
        );
    }
    for dir in missing {
        col = col.push(rule()).push(
            container(
                row![
                    icon(&ui::FOLDER, 18.0, FAINT),
                    column![
                        text(file_name(dir)).size(15).color(MUTED),
                        text(format!(
                            "{} isn't there. It may have moved, or be on a disk that isn't \
                             plugged in.",
                            short_path(dir)
                        ))
                        .size(13)
                        .color(FAINT),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    chip("Take off the list", Msg::Forget(dir.clone())),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .padding([10, 8]),
        );
    }
    let archived: Vec<&Project> = app.projects.iter().filter(|p| p.meta.archived).collect();
    if !archived.is_empty() {
        let open = app.projects_ui.archived;
        col = col.push(rule()).push(
            button(
                row![
                    icon(
                        if open {
                            &ui::CHEVRON_DOWN
                        } else {
                            &ui::CHEVRON_RIGHT
                        },
                        14.0,
                        MUTED
                    ),
                    text(format!("Archived ({})", archived.len()))
                        .size(13)
                        .color(MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 8])
            .style(ui::icon_button)
            .on_press(msg(Msg::Archived)),
        );
        for p in archived.into_iter().filter(|_| open) {
            col = col.push(
                container(
                    row![
                        text(p.meta.name.as_str())
                            .size(14)
                            .color(MUTED)
                            .width(Length::Fill),
                        chip("Restore", Msg::Restore(p.root.clone())),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(Padding {
                    top: 2.0,
                    right: 8.0,
                    bottom: 2.0,
                    left: 30.0,
                }),
            );
        }
    }
    col.into()
}

/// The name and aim fields, shared by the new-project form and renaming.
fn fields(app: &App, send: Msg) -> Column<'_, Message> {
    let s = &app.projects_ui;
    column![
        text("Name").size(13).color(MUTED),
        text_input("e.g. How engines work", &s.name)
            .id(NAME)
            .on_input(|v| msg(Msg::Name(v)))
            .on_submit(msg(send.clone()))
            .size(15)
            .padding([9, 12])
            .style(ui::filter_input),
        Space::new().height(6),
        text("What are you working towards? (optional)")
            .size(13)
            .color(MUTED),
        text_input("e.g. Pass my biology exam in June", &s.about)
            .on_input(|v| msg(Msg::About(v)))
            .on_submit(msg(send))
            .size(15)
            .padding([9, 12])
            .style(ui::filter_input),
    ]
    .spacing(6)
}

fn new_form(app: &App) -> Element<'_, Message> {
    let s = &app.projects_ui;
    let option = |chosen: bool, title: &'static str, note: String, m: Msg| {
        button(
            column![
                text(title).size(14).font(MEDIUM),
                text(note).size(13).color(MUTED),
            ]
            .spacing(3),
        )
        .width(Length::Fill)
        .padding([10, 14])
        .style(ui::choice(chosen))
        .on_press(msg(m))
    };
    let ready = !s.name.trim().is_empty();
    column![
        text("New project").size(24).font(ui::DISPLAY),
        Space::new().height(8),
        fields(app, Msg::Create),
        Space::new().height(6),
        text("Where its files are kept").size(13).color(MUTED),
        option(
            s.folder.is_none(),
            "A new folder",
            format!("Made for you in {}", short_path(&app.projects_dir)),
            Msg::OwnFolder,
        ),
        option(
            s.folder.is_some(),
            "A folder I already have…",
            match &s.folder {
                Some(dir) => short_path(dir),
                None => "Mnemo reads only the files you pick, and saves its notes there".into(),
            },
            Msg::ChooseFolder,
        ),
        Space::new().height(8),
        row![
            main_button("Create project", ready.then_some(Msg::Create)),
            chip("Cancel", Msg::Cancel),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8)
    .max_width(560)
    .into()
}

fn project_page<'a>(app: &'a App, p: &'a Project) -> Element<'a, Message> {
    let s = &app.projects_ui;
    let head: Element<'_, Message> = if s.renaming {
        column![
            fields(app, Msg::RenameSave),
            row![
                main_button(
                    "Save",
                    (!s.name.trim().is_empty()).then_some(Msg::RenameSave)
                ),
                chip("Cancel", Msg::Cancel),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .max_width(560)
        .into()
    } else {
        column![text(p.meta.name.as_str()).size(24).font(ui::DISPLAY)]
            .push(
                (!p.meta.about.is_empty())
                    .then(|| text(p.meta.about.as_str()).size(15).color(MUTED)),
            )
            .push(
                row![
                    main_button("New lesson", Some(Msg::NewLesson)),
                    chip("Edit", Msg::Rename),
                    button(text("Show folder").size(13))
                        .padding([5, 12])
                        .style(ui::chip)
                        .on_press(Message::OpenExternally(p.root.clone())),
                    chip("Archive", Msg::Archive),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .push(one_line(short_path(&p.root), 12.0, FAINT))
            .spacing(10)
            .into()
    };
    // Two columns where there is room (not with a drawer open).
    let halves = responsive(move |room| {
        if room.width < 640.0 {
            column![instructions(app, p), files(app, p), lessons(app, p)]
                .spacing(24)
                .into()
        } else {
            row![
                container(lessons(app, p)).width(Length::FillPortion(5)),
                container(column![instructions(app, p), files(app, p)].spacing(24))
                    .width(Length::FillPortion(4)),
            ]
            .spacing(32)
            .into()
        }
    })
    .height(Length::Shrink);
    column![
        button(text("All projects").size(13).color(MUTED))
            .padding([4, 0])
            .style(ui::icon_button)
            .on_press(msg(Msg::Show)),
        head,
        Space::new().height(12),
        halves,
    ]
    .spacing(6)
    .into()
}

fn heading<'a>(title: &'a str, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
    row![text(title).size(15).font(SEMIBOLD).width(Length::Fill)]
        .push(action)
        .height(28)
        .align_y(Alignment::Center)
        .into()
}

fn lessons<'a>(app: &'a App, p: &'a Project) -> Element<'a, Message> {
    let now = chat_store::now_secs();
    let mut col = column![heading("Lessons", None)].spacing(2);
    let mut any = false;
    for c in app.chat_history.iter().filter(|c| c.is_in(&p.meta)) {
        any = true;
        let ago = format_ago(std::time::Duration::from_secs(
            now.saturating_sub(c.updated),
        ));
        col = col.push(rule()).push(
            row![
                button(
                    column![
                        one_line(c.title.clone(), 14.0, TEXT),
                        text(format!("{ago} · {}", count(c.messages, "message")))
                            .size(12)
                            .color(FAINT),
                    ]
                    .spacing(2),
                )
                .width(Length::Fill)
                .padding([8, 6])
                .style(ui::plain_row)
                .on_press(Message::OpenChat(c.id.clone())),
                move_button(&c.id),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        col = col.push(move_to(app, c));
    }
    if !any {
        col = col.push(
            text(
                "No lessons here yet. Start one, or move one in from Lessons with its folder \
                 button.",
            )
            .size(13)
            .color(MUTED),
        );
    }
    col.into()
}

fn instructions<'a>(app: &'a App, p: &'a Project) -> Element<'a, Message> {
    let words = p.meta.instructions.as_str();
    if let Some(draft) = &app.projects_ui.instructions {
        return column![
            heading("Instructions", None),
            container(
                text_editor(draft)
                    .id(INSTRUCTIONS)
                    .placeholder("Use examples from football. Keep it at GCSE level.")
                    .on_action(|a| msg(Msg::Write(a)))
                    .size(14)
                    .padding(10)
                    .min_height(120)
                    .max_height(320)
                    .style(|_: &Theme, _| text_editor::Style {
                        background: Background::Color(iced::Color::TRANSPARENT),
                        border: iced::Border::default(),
                        placeholder: FAINT,
                        value: TEXT,
                        selection: iced::Color {
                            a: 0.45,
                            ..ui::BLUE
                        },
                    }),
            )
            .style(ui::composer_box),
            row![
                main_button("Save", Some(Msg::InstructionsSave)),
                chip("Cancel", Msg::InstructionsCancel),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8)
        .into();
    }
    let (label, shown) = if words.is_empty() {
        (
            "Add",
            text("Tell Mnemo how to teach here: your level, what to focus on, the examples you like.")
                .size(13)
                .color(MUTED),
        )
    } else {
        ("Edit", text(words).size(14).color(TEXT))
    };
    column![
        heading("Instructions", Some(chip(label, Msg::Instructions))),
        shown
    ]
    .spacing(6)
    .into()
}

/// The files Mnemo teaches from, then the others in the folder it could read.
fn files<'a>(app: &'a App, p: &'a Project) -> Element<'a, Message> {
    let all = project::readable(&app.tree);
    let (used, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|n| p.reads(&n.path));
    let line = |n: &'a project::FileNode, on: bool| {
        let (mark, colour) = ui::file_icon(&n.path);
        let size = match n.node {
            project::Node::File { size, .. } => size,
            project::Node::Dir { .. } => 0,
        };
        row![
            button(
                row![
                    icon(mark, 16.0, colour),
                    container(one_line(n.name.clone(), 14.0, TEXT)).width(Length::Fill),
                    text(format_size(size))
                        .size(12)
                        .color(FAINT)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([5, 4])
            .style(ui::plain_row)
            .on_press(Message::OpenFile(n.path.clone())),
            button(text(if on { "Remove" } else { "Use" }).size(12))
                .padding([3, 9])
                .style(ui::chip)
                .on_press(msg(Msg::Read(n.path.clone(), !on))),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
    };
    let mut col = column![heading(
        "Files Mnemo teaches from",
        Some(chip("Add files", Msg::AddFiles))
    )]
    .spacing(4);
    if used.is_empty() {
        col = col.push(
            text(
                "Add PDFs, notes or saved web pages. Mnemo teaches from them and says which \
                 page each point comes from.",
            )
            .size(13)
            .color(MUTED),
        );
    } else {
        for n in &used {
            col = col.push(line(n, true));
        }
        col = col.push(
            text("These go with every question you ask in this project.")
                .size(12)
                .color(FAINT),
        );
    }
    if !others.is_empty() {
        col = col
            .push(Space::new().height(8))
            .push(text("Also in this folder").size(13).color(MUTED));
        let shown = if app.projects_ui.all_files {
            others.len()
        } else {
            FILES_SHOWN
        };
        for n in others.iter().take(shown) {
            col = col.push(line(n, false));
        }
        if others.len() > FILES_SHOWN {
            col = col.push(
                button(
                    text(if app.projects_ui.all_files {
                        "Show fewer".to_string()
                    } else {
                        format!("Show all {}", others.len())
                    })
                    .size(13)
                    .color(MUTED),
                )
                .padding([4, 4])
                .style(ui::icon_button)
                .on_press(msg(Msg::AllFiles)),
            );
        }
    }
    col.into()
}

// ---------------------------------------------------------------------------------------
// Small pieces

/// "1 lesson", "3 lessons".
fn count(n: usize, thing: &str) -> String {
    format!("{n} {thing}{}", if n == 1 { "" } else { "s" })
}

/// A path with the home folder as "~".
fn short_path(path: &Path) -> String {
    std::env::var_os("HOME")
        .and_then(|h| {
            path.strip_prefix(h)
                .ok()
                .map(|p| format!("~/{}", p.display()))
        })
        .unwrap_or_else(|| path.display().to_string())
}

/// Text cut with "…" at the room it has.
fn one_line<'a>(words: String, size: f32, colour: iced::Color) -> Element<'a, Message> {
    responsive(move |room| {
        text(ui::ellipsize(&words, room.width, |s| {
            ui::text_width(s, size, ui::BODY)
        }))
        .size(size)
        .color(colour)
        .wrapping(text::Wrapping::None)
        .into()
    })
    .height(Length::Shrink)
    .into()
}
