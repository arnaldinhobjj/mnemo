//! Mnemo desktop app (Milestone 0 spike + project workspace).
//!
//! Layout: a rail at the left, the board (`board.rs`: the lesson's pictures, the 3D model,
//! the palace, cards, the map or an open file) and the conversation at the right
//! (`chat.rs`). The rail also opens a drawer beside it: past chats, or the sidebar with
//! - Files: the project's folder tree; click a file to open it.
//! - Activity: every step Mnemo takes (loading models, writing files, chat replies…).
//! - Part: the isolated side chat for the selected 3D part.
//!
//! Usage: mnemo-app [--project <folder>] [--projects-dir <folder>] [model.glb]

mod ai_ui;
mod board;
mod call;
mod cards;
mod chat;
mod editor;
mod engine_captions;
mod engine_run;
mod graph;
mod handout;
#[cfg(test)]
mod live_check;
mod mind_map;
mod occlude;
mod palace_view;
mod playground_ui;
mod shortcuts;
mod sidebar;
mod slash;
mod tutor;
mod ui;
mod voice_ui;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use iced::font::Weight;
use iced::widget::text::Span;
use iced::widget::{
    button, column, container, image, markdown, rich_text, row, scrollable, shader, slider, span,
    text, text_editor, Column, Row,
};
use iced::{Alignment, Color, Element, Font, Length, Subscription, Task};
use mnemo_3d::{gltf_load, templates, AssemblySpec, Pose, Scene};
use mnemo_app::model_view::{self, ModelView};
use mnemo_app::narration::{Driver, Narration};
use mnemo_app::notify;
use mnemo_app::research;
use mnemo_app::sketch;
use mnemo_app::talk::{self, Talk};
use mnemo_app::team;
use mnemo_app::video_jobs::{self, FilmState, JoinState, News, SceneState};
use mnemo_app::video_player::{self, skip_target, Player, PlayerKey, SKIP_SECONDS};
use mnemo_app::viewer::{self, Viewer, ViewerMessage};
use mnemo_app::voice::{self, Voice};
use mnemo_core::activity::{ActivityKind, ActivityLog};
use mnemo_core::chat::{word_chunks, Conversation, Speaker};
use mnemo_core::chat_store::{self, ChatSummary, SavedChat};
use mnemo_core::reminders::Reminders;
use mnemo_core::video::{Maker, Storyboard, VideoSettings};
use mnemo_core::Depth;
use mnemo_llm::anthropic;
use mnemo_llm::keys::{self, KeyStore};
use mnemo_llm::video::VideoAi;

use crate::chat::ModelChoice;
use crate::editor::{Editor, EditorMsg};
use crate::engine_captions::CaptionHold;
use crate::engine_run::{EngineRun, Speed};
use crate::palace_view::{PalaceMsg, PalaceView};
use mnemo_app::engine_sound::{self, EngineSound, SoundMode};
use mnemo_core::project::{format_size, FileKind, FileNode, Project, ASSEMBLY_SUFFIX};

use crate::ui::{icon, FAINT, MUTED, TEXT};

/// The AI team card: the local AI and who sits in which seat.
#[derive(Debug, Clone)]
pub enum AiMsg {
    /// Open or close the card.
    Toggle,
    /// The local server's address, as typed.
    Url(String),
    /// Ask the server at that address which models it has.
    FindModels,
    /// The local server's key, as typed (only for servers that ask for one).
    Key(String),
    /// Use this model of the local server.
    PickModel(String),
    /// Stop using the local AI.
    ForgetLocal,
    /// Send messages through the orchestrator, or straight to the chat's AI.
    Team(bool),
    /// Which AI a seat uses.
    Seat(mnemo_core::team::Role, mnemo_core::team::Ai),
}

/// What the microphone and the voice settings card can ask for.
#[derive(Debug, Clone)]
pub enum VoiceMsg {
    /// A microphone button: start listening for that box, or stop and write it down.
    Mic(voice::Target),
    /// Throw the recording away.
    Discard,
    /// Show or hide the voice settings card.
    ToggleSettings,
    PickModel(mnemo_voice::Model),
    PickLanguage(mnemo_voice::Language),
    /// Download the chosen Whisper model.
    SetUp,
    CancelSetup,
    /// Delete the downloaded model.
    Remove,
    /// See what the microphone, the download or Whisper has finished.
    Tick,
    /// Start or end a spoken conversation.
    Talk,
    /// Stop what Mnemo is saying aloud.
    TalkSkip,
    /// Hold the voice where it is, or carry on.
    TalkPause,
    /// Say the last sentence again.
    TalkAgain,
    /// The learner has finished what they were saying: don't wait for a pause.
    TalkDone,
    /// Close the microphone without ending the conversation, or open it again.
    TalkMute,
    /// How quickly Mnemo talks.
    TalkPace(mnemo_voice::speech::Pace),
    PickSpeech(mnemo_voice::speech::SpeechVoice),
    /// Download the chosen speaking voice.
    SetUpSpeech,
    CancelSpeechSetup,
    RemoveSpeech,
}

/// Largest text file read into the viewer; bigger files are cut off with a note.
const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// Most lines shown (and syntax-highlighted) in the text viewer.
const MAX_TEXT_LINES: usize = 3_000;

/// Opening view: from the front (timing) end and the intake side, slightly above.
const DEFAULT_YAW: f32 = -0.75;
const DEFAULT_PITCH: f32 = 0.32;

fn main() -> iced::Result {
    let mut app = iced::application(App::new, App::update, App::view)
        .title(App::title)
        .theme(|_: &App| ui::theme());
    for file in ui::FONT_FILES {
        app = app.font(file);
    }
    app.default_font(ui::BODY)
        // Smooth edges on the pictures, which are drawn as filled shapes.
        .antialiasing(true)
        .subscription(App::subscription)
        .scale_factor(|app: &App| app.display.text.scale())
        .window_size((1440.0, 860.0))
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Files,
    Activity,
    Part,
    /// What the learner knows, and which ways of explaining work for them.
    You,
}

/// What was open before a message, to see what it opened (`App::settle`).
struct Places {
    workspace: Option<(Option<usize>, bool, bool)>,
    page: board::Stage,
    reviewing: bool,
    drawer: Option<Tab>,
    chats: bool,
    picture: Option<(usize, usize)>,
}

/// The collapsible step lists in the Activity panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Running,
    Failed,
    All,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Running => "Running",
            Group::Failed => "Failed",
            Group::All => "All steps",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Viewer(ViewerMessage),
    SetExplode(f32),
    ResetView,
    // Running the engine
    EngineToggle,
    EngineStep(f32),
    EngineFrame(iced::time::Instant),
    // Teaching animations in chat replies, by (message, block)
    AnimFrame(iced::time::Instant),
    /// Every screen refresh while the palace camera glides between walk stops.
    PalaceFrame(iced::time::Instant),
    /// A minute passed: redraw so the due badges count palace objects and quick checks that
    /// came due, and send a review reminder if one is due.
    DueTick,
    /// Mnemo's window came to the front (true) or went behind another (false).
    WindowFocus(bool),
    /// A file dropped on the window: kept as a source of the open project.
    FileDropped(std::path::PathBuf),
    /// Turns teaching from the project's sources on or off.
    SourcesToggle,
    /// Shows or hides the keyboard shortcut sheet (⌘/).
    ShortcutsToggle,
    /// Search everything (⌘K): open the panel, a new query, open hit `.0`, close.
    SearchOpen,
    SearchAll(String),
    SearchPick(usize),
    SearchClose,
    /// Starts a focus session, or stops the one running.
    FocusToggle,
    /// A second of a focus session.
    FocusTick,
    /// Opens the slash-command menu in the composer, to run a command by name (⌘⇧P).
    PaletteOpen,
    /// Turn review reminders on or off.
    ToggleReminders,
    /// The weekly practice goal: days a week with a review (1 to 7).
    SetGoal(u8),
    /// Shows or hides the gentle streak in the You tab.
    StreakToggle,
    /// Text size (You tab, or ⌘+ / ⌘− / ⌘0).
    TextSize(mnemo_core::display::TextSize),
    /// How reviews are spaced (You tab, Review schedule).
    Schedule(mnemo_core::fsrs::Schedule),
    /// One text size bigger (`true`) or smaller.
    TextStep(bool),
    Motion(mnemo_core::display::Motion),
    /// Mnemo's tone in the open project.
    CharacterPick(mnemo_core::character::Character),
    /// The open project's speaking voice; `None` follows Voice input.
    CharacterVoice(Option<mnemo_voice::speech::SpeechVoice>),
    /// The time of day reminders may go out from (a label of `reminders::TIMES`).
    SetReminderTime(&'static str),
    AnimToggle(usize, usize),
    AnimRestart(usize, usize),
    /// Uncovers a predict-first animation without a prediction.
    AnimReveal(usize, usize),
    SetRpm(f32),
    SetThrottle(f32),
    SetEngineSpeed(Speed),
    ToggleCutaway,
    ToggleStrokeColours,
    ToggleCaptions,
    FollowCylinder(usize),
    SetSound(SoundMode),
    ClearSelection,
    // Engine editor
    ShowEditor,
    CloseEditor,
    Editor(EditorMsg),
    ChatInput(String),
    ChatSend,
    // Sidebar
    SetTab(Tab),
    ToggleSidebar,
    ProjectNameInput(String),
    ToggleNewProject,
    CreateProject,
    OpenProject(PathBuf),
    ToggleRoot,
    FilterInput(String),
    CollapseAll,
    ToggleDir(PathBuf),
    OpenFile(PathBuf),
    ShowModel,
    ActivateTab(usize),
    CloseTab(usize),
    OpenExternally(PathBuf),
    ToggleActivity(u64),
    ToggleGroup(Group),
    Tick,
    // Main chat
    ToggleChat,
    ChatAction(text_editor::Action),
    ChatSubmit,
    ChatSuggest(String),
    /// Explain this concept back in your own words (the composer's teach-back mode).
    TeachBack(String),
    TeachBackCancel,
    /// Puts the composer in step check mode for the problem on this concept.
    StepsStart(String),
    /// Step check mode again, with the steps that held already in the composer.
    StepsFix(String, String),
    StepsCancel,
    /// "Show me": the learner's best try first (the composer's attempt mode), then the
    /// worked answer against it.
    AttemptFirst,
    AttemptCancel,
    /// No try: the worked answer straight away.
    AttemptCantStart,
    /// How sure the learner is before picking an option in the open quick check (pressing
    /// the chosen one again clears it).
    QuizSure(mnemo_core::quiz::Sure),
    /// Rule a wrong option out of the open quick check, as a hint.
    QuizRuleOut,
    /// Choose an answer to one of the questions asked before a lesson (question, pick);
    /// it can be changed until the lesson is started.
    DiagnosePick(usize, mnemo_core::diagnosis::Pick),
    /// Typing into the open fill-in-the-blank check.
    BlankInput(String),
    /// Send the typed answer to the open fill-in-the-blank check.
    BlankSubmit,
    /// Answers the blank in a review: `true` with what is typed, `false` for "I don't
    /// know yet".
    ReviewFill(bool),
    /// Putting the open ordering check's steps in order: place a step (its index), take
    /// back the step at a position, send the finished order.
    OrderPlace(usize),
    OrderTakeBack(usize),
    OrderSubmit,
    /// Sends the finished order in a review.
    ReviewOrder,
    /// The hint on the open fill-in-the-blank check (its first letter and length).
    BlankHint,
    /// Opens or closes an idea's history in the You tab.
    ToggleIdeaHistory(String),
    /// Folds or unfolds a subject's ideas in the You tab (by its name, any case).
    ToggleSubject(String),
    /// Moves the highlight in the slash-command menu (Up −1, Down +1).
    SlashMove(i32),
    /// Runs the highlighted slash command (Enter or Tab).
    SlashRun,
    /// Closes the slash-command menu, clearing the composer (Esc).
    SlashClose,
    /// Runs a slash command picked from the menu: clears the composer, leaves teach-back
    /// mode, then does it.
    Slash(Box<Message>),
    /// Closes the offer to teach an idea back (for this session).
    TeachOfferClose(String),
    /// The hint on the open ordering check: places the first step.
    OrderHint,
    /// Reviewing quick checks from earlier lessons (on the empty chat).
    ReviewStart,
    /// A memory card in a review: show its palace hint, turn it over, mark it.
    FlashHint,
    FlashShow,
    FlashGrade(mnemo_core::palace::Grade),
    /// Opens or closes the memory cards panel.
    ToggleCards,
    /// The memory card form (a new card, or the one being edited).
    Card(cards::FormMsg),
    /// Shows one pack in the cards panel (`None`: every card; "" the cards in no pack).
    CardPack(Option<String>),
    /// Saves a pack as one file to send to someone.
    SharePack(String),
    /// Starts a quick match round with the shown pack's cards (`None`: every pack).
    MatchStart(Option<String>),
    /// Picks a tile: a front, or a back, by pair.
    MatchPick(mnemo_core::matching::Side, usize),
    MatchClose,
    /// The learner has read which saved work couldn't be read.
    UnreadableSeen,
    /// A second of a quick match round (the clock moves).
    MatchTick,
    /// Saves a pack as Anki's text notes, for Anki's File → Import.
    AnkiExport(String),
    /// Saves the open chat as a lesson handout in the project's notes.
    Handout,
    /// Takes the attached photo off the next message.
    PhotoClear,
    /// A graph's slider moved: (message, block, slider, value).
    PlotSlide(usize, usize, usize, f64),
    /// The function typed under a graph.
    PlotDraft(usize, usize, String),
    /// Draws the typed function on the graph.
    PlotAdd(usize, usize),
    /// Takes a curve off a graph.
    PlotRemove(usize, usize, usize),
    /// `/graph`: a graph to try functions on.
    GraphOpen,
    /// Opens an idea's page (made fresh): everything Mnemo holds on it, linked.
    IdeaPage(String),
    /// Shows or hides the mind map.
    ToggleMap,
    /// The map's subject (`None`: every idea).
    MapSubject(Option<String>),
    /// An idea clicked on the map (`None`: empty space).
    MapPick(Option<String>),
    /// Asks the tutor about an idea from the map.
    MapAsk(String),
    /// The picture card editor.
    Occlude(occlude::Msg),
    /// Runs code playground `.1` of message `.0`.
    PlayRun(usize, usize),
    PlayDone(usize, usize, mnemo_core::playground::Run),
    /// Makes the playground's program editable.
    PlayEditStart(usize, usize),
    PlayEdit(usize, usize, text_editor::Action),
    /// Sends the program and what it printed, asking what happened.
    PlayAsk(usize, usize),
    /// Opens an empty code playground (`/code`).
    PlaygroundOpen,
    /// Plays the spoken recap `.1` of message `.0`.
    RecapPlay(usize, usize),
    RecapStop,
    RecapTick,
    /// Opens (or closes) the roleplay set-up above the composer.
    RoleplaySetup,
    RoleplayWho(String),
    /// Starts a roleplay with who is given, or who was typed.
    RoleplayStart(Option<String>),
    /// Ends the roleplay and asks for notes.
    RoleplayEnd,
    /// Leaves the roleplay without notes.
    RoleplayCancel,
    /// Saves a report of what the learner studied and knows in the project's notes.
    ProgressReport,
    /// Reviews the due cards of one pack.
    ReviewPack(String),
    /// Asks Mnemo for more cards like the learner's own card at this deck index, in a
    /// new chat (so a lesson under way is left as it is).
    CardMore(usize),
    /// Shows one of the cards panel's tabs, opening the panel if it is closed.
    CardTab(cards::Tab),
    ReviewPick(usize),
    /// "I don't know yet" on a multiple-choice check in a review.
    ReviewDontKnow,
    ReviewNext,
    ReviewEnd,
    /// Ask Mnemo about the check just missed in a review.
    ReviewAsk,
    /// Teach a hard card's idea another way (deck index): it goes back in reviews.
    Rescue(usize),
    /// Open the lesson a reviewed check came from.
    ReviewOpenLesson(String),
    /// A key for the open quick check or review: pick an option, move on, close.
    AnswerKey(chat::AnswerKey),
    ChatStop,
    /// Takes a queued message out without sending it.
    QueueRemove(usize),
    /// Puts a queued message back in the composer to change it (whatever the composer
    /// held takes its place in the queue).
    QueueEdit(usize),
    /// Sends the first queued message now (the queue holds after a stop or a failure).
    QueueSendNext,
    ChatNew,
    /// Show or hide the Connect Claude card (API key).
    ToggleConnect,
    KeyInput(String),
    KeySave,
    KeyForget,
    /// Make (or retry) the explainer video in this message.
    VideoMake(usize),
    /// Stop the video being made in message `i`.
    VideoCancel(usize),
    VideoPlay(PathBuf),
    /// Play a video file in the app, in the given place, under the given label.
    PlayerOpen(PlayerPlace, PathBuf, String),
    PlayerToggle,
    /// Dragging the time slider (seconds), then letting go.
    PlayerDrag(f32),
    PlayerSeek,
    PlayerClose,
    PlayerFrame(iced::time::Instant),
    /// Jump this many seconds forward (or back, if negative).
    PlayerSkip(f64),
    /// Show the player over the whole window, or back in its place.
    PlayerFull(bool),
    /// A key pressed while no text box had it, for the player's shortcuts.
    PlayerKey(PlayerKey),
    /// Check whether Claude has marked the walk's typed answer, or answered a new quick
    /// check without its key (`verify`).
    MarkTick,
    /// Take this deck card out of reviews: the learner says it has a mistake.
    ReportCheck(usize),
    /// Join the finished scenes of the video in this message into one file (again).
    VideoJoin(usize),
    /// Have the video this message ordered written (again), or stop that.
    VideoOrder(usize),
    VideoOrderCancel(usize),
    /// Open or close the video AI settings in this message's video card.
    VideoConnect(usize),
    /// Speaking instead of typing: the composer's microphone and the Whisper setup card.
    Voice(VoiceMsg),
    VideoKeyInput(String),
    VideoKeySave,
    VideoKeyForget,
    VideoAuto(bool),
    /// Clips speak the narration (true) or have music only.
    VideoNarration(bool),
    /// Who makes the videos: Mnemo (8-bit, free) or the paid video AI.
    VideoMaker(Maker),
    /// Set the monthly video spending limit in whole dollars (`None`: no limit).
    VideoCap(Option<u32>),
    /// Collect news from the background video jobs.
    VideoTick,
    /// Show or hide the list of past chats.
    ToggleHistory,
    OpenChat(String),
    /// Forget which ways of explaining worked (asks first).
    ForgetApproaches,
    ForgetApproachesConfirm(bool),
    /// First press asks for confirmation; the second deletes.
    DeleteChat(String),
    CancelDelete,
    /// Filter past chats by title and message text.
    ChatSearch(String),
    RenameStart(String),
    RenameInput(String),
    RenameSubmit,
    RenameCancel,
    /// Hovering over a message (shows its Edit button).
    HoverMessage(Option<usize>),
    /// Edit one of the user's earlier messages, then ask again from there.
    EditMessage(usize),
    EditAction(text_editor::Action),
    /// Highlight to act: show reply `i` as selectable text.
    SelectStart(usize),
    SelectAction(text_editor::Action),
    /// Leave the selectable text.
    SelectDone,
    /// Ask Mnemo about the selected words.
    SelectAsk,
    /// Open a new memory card with the selected words on its back.
    SelectCard,
    /// Add the selected words to the project's `notes/highlights.md`.
    SelectNote,
    EditSubmit,
    EditCancel,
    /// Show or hide the 3D workspace (viewer, editor and file tabs).
    ToggleWorkspace,
    /// The rail: back to the lesson's pictures, the memory cards, the mind map, or a
    /// drawer (pressed again, it closes).
    RailLearn,
    RailCards,
    RailMap,
    RailDrawer(Tab),
    /// Puts picture (message, block) on the board.
    BoardShow(usize, usize),
    /// Goes to step `.2` of the scene on the board.
    BoardBeat(usize, usize, usize),
    /// Drawing on the board.
    Sketch(sketch::Msg),
    /// A named thing in the board's picture was pressed (nothing: put it away), and one of
    /// the questions about it was picked.
    PointAt(String),
    AskAbout(String),
    /// The model on the board: turning it, running it, its sliders and its parts.
    Model(model_view::Msg),
    /// Shows or hides how Mnemo answers (research, sources, the model…) in the composer.
    ComposerMore,
    /// The memory palace: show it in the workspace, act on it, open one item's lesson
    /// (by topic and title, as a reply names it).
    ShowPalace,
    Palace(PalaceMsg),
    OpenPalaceItem(String, String),
    SetDepth(Depth),
    SetModel(ModelChoice),
    Ai(AiMsg),
    StreamTick,
    LinkClicked(markdown::Uri),
    /// Research first: turn it on or off for the next new chat.
    ResearchToggle,
    /// Guide me: Mnemo answers with questions and hints until the learner has tried.
    GuideToggle,
    /// The monthly limit for Claude, in dollars (`None`: no limit).
    SpendCap(Option<u32>),
    /// The study plan form: the goal, the date, and asking Mnemo for the lessons.
    PlanGoal(String),
    PlanDate(String),
    PlanMake,
    /// Marks lesson `.0` of the plan done, or not done again.
    PlanTick(usize),
    /// Starts lesson `.0` of the plan in a new chat.
    PlanStart(usize),
    /// The first-run card: what to learn, why (a chip), days a week; start or skip.
    FirstSubject(String),
    FirstWhy(usize),
    FirstDays(u8),
    FirstStart,
    FirstSkip,
    /// Starts the ready-to-move-on check for plan lesson `.0`.
    PlanReady(usize),
    /// Starts the course placement for the plan.
    PlanPlace,
    /// Drops the plan.
    PlanDrop,
    /// Rate reply `.0`: helpful (`true`) or not; the same rating again takes it back.
    Rate(usize, bool),
    /// "This looks wrong" on reply `.0`: ask for it to be checked and corrected.
    LooksWrong(usize),
    /// Stop the research under way.
    ResearchCancel,
    /// Research the same question again after it failed or did not pass.
    ResearchRetry,
    /// Give up on the paper and teach the question without one.
    ResearchSkip,
    /// Show or hide the open chat's paper.
    PaperToggle,
}

/// A research run for the open (still empty) chat: where it stands, for the card.
pub struct Research {
    pub question: String,
    events: mpsc::Receiver<research::Progress>,
    cancel: Arc<AtomicBool>,
    /// The Activity step for this run.
    activity: u64,
    /// The draft being worked on (0 is the first).
    pub round: u32,
    /// The reviewer has the draft (otherwise the researcher is writing it).
    pub reviewing: bool,
    /// Pages the researcher's searches have returned so far.
    pub pages: usize,
    /// The paper's title, once a draft exists.
    pub title: Option<String>,
    /// Each review so far, in order, with what the citation check found and whether it
    /// passed.
    pub reviews: Vec<(
        mnemo_core::paper::Review,
        mnemo_core::paper::Citations,
        bool,
    )>,
    /// Set when the run is over without a paper to teach from: why, in words to show.
    pub ended: Option<String>,
    /// The paper that did not pass, kept so it can still be read.
    pub kept: Option<String>,
}

/// What the AI team is doing on the reply in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamStage {
    /// The orchestrator is choosing a specialist.
    Routing,
    Writing(mnemo_core::team::Specialist),
    /// The orchestrator is checking the draft.
    Checking(mnemo_core::team::Specialist),
    /// The draft came back and is being written again (which rewrite this is).
    Rewriting(mnemo_core::team::Specialist, u32),
}

/// A reply streaming into the main chat.
/// The picture held on one of its steps: which, for how long, and how long the step
/// before it was on (so nothing jumps between them).
struct Beat {
    key: (usize, usize),
    k: usize,
    secs: f32,
    before: f32,
}

struct Stream {
    source: StreamSource,
    /// The Activity step for this reply.
    activity: u64,
    /// What each request behind the reply used, for Activity once it ends.
    spent: Vec<anthropic::Usage>,
}

enum StreamSource {
    /// The built-in reply shown while no AI is connected, word by word.
    Placeholder { chunks: Vec<String>, next: usize },
    /// An AI (Claude or the local one), alone or as a team, answering on a worker thread.
    /// Setting `cancel` stops it. `name` is what to call it in a sentence.
    Ai {
        events: mpsc::Receiver<team::Event>,
        cancel: Arc<AtomicBool>,
        name: &'static str,
    },
}

pub struct ChatLine {
    pub from_user: bool,
    pub text: String,
}

/// A run of syntax-highlighted text within one line.
pub struct Chunk {
    text: String,
    color: Option<Color>,
    font: Option<Font>,
}

/// A file open in its own tab of the main area (the 3D explorer is the first tab).
/// Where the video player is showing.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerPlace {
    /// The video of this chat message: on the board, or in its card when the board shows
    /// something else.
    Chat(usize),
    /// In this video file's tab.
    File(PathBuf),
}

/// The video playing in the app (one at a time).
pub struct Playing {
    pub place: PlayerPlace,
    pub label: String,
    pub player: Player,
    /// The frame on screen, and which of the player's frames it is.
    pub image: Option<image::Handle>,
    shown: u64,
    /// Where the time slider is while being dragged.
    pub drag: Option<f32>,
    /// Shown over the whole window.
    pub full: bool,
}

impl Playing {
    /// Takes the frames that are due and makes the newest one an image.
    fn tick(&mut self) {
        self.player.tick();
        if self.player.generation != self.shown {
            self.shown = self.player.generation;
            self.image = self.player.frame().map(|f| {
                image::Handle::from_rgba(video_player::FRAME_W, video_player::FRAME_H, f.to_vec())
            });
        }
    }
}

pub enum OpenedFile {
    Text {
        path: PathBuf,
        /// Highlighted lines, at most [`MAX_TEXT_LINES`].
        lines: Vec<Vec<Chunk>>,
        /// True if the file had more lines or bytes than are shown.
        truncated: bool,
    },
    Image {
        path: PathBuf,
        handle: image::Handle,
    },
    /// A Markdown note, shown formatted (links to chats reopen them).
    Markdown {
        path: PathBuf,
        content: Box<markdown::Content>,
    },
    /// Video, audio, PDF and unknown files: shown as a card with "Open in default app".
    Other {
        path: PathBuf,
        kind: FileKind,
        size: u64,
    },
}

impl OpenedFile {
    pub fn path(&self) -> &Path {
        match self {
            OpenedFile::Text { path, .. }
            | OpenedFile::Image { path, .. }
            | OpenedFile::Markdown { path, .. }
            | OpenedFile::Other { path, .. } => path,
        }
    }
}

pub struct App {
    // 3D explorer
    scene: Arc<Scene>,
    scene_key: u64,
    /// File the model came from, if it was opened from the project.
    model_path: Option<PathBuf>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    explode: f32,
    distance: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
    /// Crank angle, speed and controls for a model that can run (the engine).
    engine: EngineRun,
    /// The caption shown over the view while the engine runs.
    captions: CaptionHold,
    /// Engine sound, played on its own thread.
    sound: EngineSound,
    /// The engine editor, created the first time it is opened.
    editor: Option<Editor>,
    /// The editor is showing (when no file tab is active).
    editor_shown: bool,
    /// The memory palace is showing (when no file tab is active).
    palace_shown: bool,
    palace: PalaceView,
    /// Review reminders (system notifications when palace objects are due).
    reminders: Reminders,
    /// Mnemo's window is in front (reminders only go out when it isn't).
    focused: bool,
    /// The editor's tab is in the tab strip. It is hidden until "Open editor" is pressed.
    editor_open: bool,
    /// Side-chat threads keyed by part id. Deliberately a separate store from any
    /// main-chat history: nothing here is ever sent to or read from the main chat.
    part_chats: HashMap<String, Vec<ChatLine>>,
    draft: String,
    // Project + sidebar
    projects_dir: PathBuf,
    project: Option<Project>,
    /// Every project in `projects_dir`, shown as top-level folders in the Files tree.
    projects: Vec<Project>,
    tree: Vec<FileNode>,
    expanded: HashSet<PathBuf>,
    root_collapsed: bool,
    filter: String,
    /// Open file tabs, and which one is showing (`None` = the 3D explorer).
    opened: Vec<OpenedFile>,
    active: Option<usize>,
    new_project_name: String,
    creating_project: bool,
    tab: Tab,
    sidebar_open: bool,
    activity: ActivityLog,
    expanded_activity: HashSet<u64>,
    open_groups: HashSet<Group>,
    /// Files Mnemo wrote this session, listed under Outputs in the Activity panel.
    outputs: Vec<PathBuf>,
    /// The 3D workspace (viewer, run panel, editor, file tabs) is showing. Hidden at start:
    /// the chat and the Activity panel are the default; the 3D button opens it.
    workspace_open: bool,
    /// The picture the learner put back on the board (`None`: the latest).
    pub board_pick: Option<(usize, usize)>,
    /// What the learner has drawn over the picture on the board.
    pub sketch: sketch::Sketch,
    /// The thing in the picture the learner pressed, waiting for them to pick a question.
    pub pointed_at: Option<String>,
    /// The reply being said aloud, line by line: its place in the conversation, and where
    /// the voice is in it.
    pub narration: Option<(usize, Narration)>,
    /// A question has gone unanswered for a while: a hint is offered on the board.
    pub offer_help: bool,
    /// The models the tutor made in this chat, as the learner has left them.
    pub models: std::collections::HashMap<(usize, usize), ModelView>,
    /// The step the board's picture is held on, by the voice or by the learner.
    beat: Option<Beat>,
    /// The next message is a drawing made on the board.
    drawing_sent: bool,
    /// How Mnemo answers is shown in the composer.
    pub composer_more: bool,
    // Main chat
    chat_open: bool,
    /// Where past chats are saved (`~/Mnemo/Chats`).
    chats_dir: PathBuf,
    /// The open chat's id and creation time once it has been saved.
    chat_id: Option<String>,
    chat_created: u64,
    /// Past chats, newest first, and whether the list is showing.
    chat_history: Vec<ChatSummary>,
    history_open: bool,
    /// The memory cards panel is showing, with its form.
    pub cards_open: bool,
    pub card_form: cards::Form,
    /// The pack the cards panel shows (`None`: every card).
    pub card_pack: Option<String>,
    /// A quick match round (Cards panel), while one is open.
    pub match_round: Option<mnemo_core::matching::Round>,
    /// What happened to the last pack shared or opened, for the Cards panel.
    pub share_note: Option<String>,
    /// The cards panel's tab: the learner's own cards, or the generated ones.
    pub card_tab: cards::Tab,
    /// Chat waiting for a second press to be deleted.
    confirm_delete: Option<String>,
    /// The open chat's own title, if the user renamed it.
    chat_title: Option<String>,
    /// Search text for the list of past chats.
    chat_search: String,
    /// Chat being renamed in the list, and the title typed so far.
    renaming: Option<(String, String)>,
    /// Message under the mouse, and the user message being edited with its draft.
    hovered_message: Option<usize>,
    editing: Option<(usize, text_editor::Content)>,
    /// A reply shown as selectable text (Highlight to act), and what the last note said.
    selecting: Option<(usize, text_editor::Content)>,
    select_note: Option<String>,
    conversation: Conversation,
    /// Parsed blocks (Markdown and animations) for each message, in step with
    /// `conversation.messages`.
    chat_blocks: Vec<Vec<chat::ReplyBlock>>,
    /// Playback of each animation in the chat, by (message, block).
    anim_clocks: HashMap<(usize, usize), chat::AnimClock>,
    /// Each graph's sliders and typed function, by (message, block).
    pub plots: HashMap<(usize, usize), graph::State>,
    /// Code playgrounds in the open chat, by (message, block): the edited program and its run.
    pub plays: HashMap<(usize, usize), playground_ui::State>,
    /// The mind map is shown in place of the chat, for one subject or all.
    pub map_open: bool,
    pub map_subject: Option<String>,
    /// The idea clicked on the map.
    pub map_pick: Option<String>,
    /// The latest try at each phrase to say aloud, by (message, block).
    pub says: HashMap<(usize, usize), mnemo_core::pronounce::Attempt>,
    /// Predict-first animations the learner chose to watch without predicting.
    pub revealed: std::collections::HashSet<(usize, usize)>,
    anim_last: Option<iced::time::Instant>,
    composer: text_editor::Content,
    depth: Depth,
    model: ModelChoice,
    /// Where the Anthropic API key is kept, and the key in use.
    keys: KeyStore,
    api_key: Option<(String, keys::Source)>,
    connect_open: bool,
    /// Voice input: the microphone, the Whisper model and its setup.
    voice: Voice,
    /// A spoken conversation under way: Mnemo listens, and reads its replies aloud.
    talk: Option<Talk>,
    /// Why the last spoken conversation ended on its own, shown until the next one.
    talk_note: Option<String>,
    /// The videos asked for while talking (`call.rs`).
    pub call: call::Videos,
    /// The input to put the cursor in after this update (what was said just landed there).
    focus_after: Option<&'static str>,
    key_draft: String,
    key_error: Option<String>,
    /// The local AI and the AI team (`ai.json`), and whether their card is open.
    pub ai: mnemo_core::team::Settings,
    pub ai_open: bool,
    /// The local server's address as typed in the card.
    pub local_url: String,
    /// The models the local server listed (or why it could not), and the request for them
    /// while it is under way.
    pub local_models: Option<Result<Vec<String>, String>>,
    /// The local server's key as typed in the card, until a model is picked and it is saved.
    pub local_key: String,
    /// The local server's key in use: saved from the card, or `MNEMO_LOCAL_API_KEY`.
    pub local_key_saved: Option<(String, keys::Source)>,
    local_finding: Option<mpsc::Receiver<Result<Vec<String>, String>>>,
    /// What the team is doing on the reply in progress, for the line above it.
    pub team_stage: Option<TeamStage>,
    /// Claude was busy and the reply in progress is waiting to ask again: the line shown
    /// above it.
    pub reply_wait: Option<String>,
    /// The AI is thinking before it writes: who, and since when (the line above the reply).
    pub reply_thinking: Option<(&'static str, std::time::Instant)>,
    stream: Option<Stream>,
    /// Research first: whether the next new chat starts with a researched, reviewed
    /// paper; the run under way; every paper kept (`~/Mnemo/Papers`); the open chat's
    /// paper, and whether it is shown.
    pub research_first: bool,
    /// A photo of a problem waiting to go with the next message (dropped on the window).
    pub photo: Option<PathBuf>,
    /// The spoken recap being played: (message, block, playback).
    pub recap: Option<(usize, usize, mnemo_app::recap_play::Playback)>,
    /// Why the last recap couldn't play or stopped early.
    pub recap_note: Option<String>,
    /// The roleplay under way in this chat, if any.
    pub roleplay: Option<mnemo_core::roleplay::Roleplay>,
    /// The roleplay set-up above the composer, with who was typed so far.
    pub roleplay_setup: Option<String>,
    /// The picture card editor, while it is open.
    pub occlude: Option<occlude::Editor>,
    /// Guide me is on (see `tutor::GUIDE_ME`); it can be turned off mid-chat.
    pub guide_me: bool,
    /// Teach from my sources: the project's `sources/` files go with each question.
    pub use_sources: bool,
    /// How many readable files the open project's `sources/` holds.
    pub source_count: usize,
    /// The keyboard shortcut sheet (⌘/) is open.
    shortcuts_open: bool,
    /// Search everything (⌘K): the query while the panel is open, and what it found.
    pub search_all: Option<String>,
    pub search_hits: Vec<mnemo_core::search::Hit>,
    /// A focus session: when it started, its Activity entry, and whether its break began.
    focus_session: Option<(u64, u64, bool)>,
    pub research: Option<Research>,
    pub papers: mnemo_core::paper::Papers,
    pub paper: Option<String>,
    pub paper_open: bool,
    pub paper_blocks: Vec<chat::ReplyBlock>,
    /// Explainer videos: the chosen video AI, its key, and every clip's state by
    /// (storyboard id, scene). Jobs report back over `video_rx`.
    video_settings: VideoSettings,
    /// What Claude cost each month, and the learner's monthly limit for it.
    spending: mnemo_core::spend::Spending,
    /// The study plan with a goal date, if the learner made one.
    plan: Option<mnemo_core::plan::Plan>,
    /// The first-run welcome card's answers, while it is showing.
    pub first_run: Option<FirstRunForm>,
    /// Saved work that couldn't be read at the start, a line each, until the learner has
    /// seen it.
    pub unreadable: Vec<String>,
    /// The ready-to-move-on check running in this chat, if any.
    ready_check: Option<mnemo_core::plan::ReadyCheck>,
    /// The course placement running in this chat, if any.
    placement: Option<mnemo_core::plan::Placement>,
    /// Text size and motion (You tab, Display).
    display: mnemo_core::display::Display,
    /// The Mac's own Reduce motion setting, read at start.
    mac_reduces_motion: bool,
    /// The You tab's form for a new plan.
    plan_form: PlanForm,
    video_key: Option<(String, keys::Source)>,
    video_states: HashMap<(String, usize), SceneState>,
    /// The 8-bit videos drawn this session, by storyboard id.
    films: HashMap<String, FilmState>,
    /// The Activity entry of each storyboard being made.
    video_activity: HashMap<String, u64>,
    /// Storyboard id → the flag that cancels its running clips.
    video_cancels: HashMap<String, Arc<AtomicBool>>,
    video_tx: mpsc::Sender<News>,
    video_rx: mpsc::Receiver<News>,
    /// Claude marking a typed answer on a palace walk: the stop, and where the mark arrives.
    /// Which ways of explaining tend to work for this learner (`~/Mnemo/Learner`).
    pub learner: mnemo_core::teaching::Learner,
    /// The concept the learner is explaining back, while the composer is in teach-back mode.
    pub teach_back: Option<String>,
    /// Whether the composer is waiting for the learner's try before the worked answer.
    pub attempting: bool,
    /// The concept of the problem whose steps the learner is writing (step check mode).
    pub steps_for: Option<String>,
    /// Messages written while the tutor was answering, sent in turn.
    pub outbox: Outbox,
    /// How sure the learner said they are about the open quick check.
    pub quiz_sure: Option<mnemo_core::quiz::Sure>,
    /// Options of the open quick check that hints ruled out, in order.
    pub quiz_ruled: Vec<usize>,
    /// What the learner has chosen so far on the open "Before we start" card, per question.
    pub diagnose_picks: Vec<Option<mnemo_core::diagnosis::Pick>>,
    /// What the learner is typing into the open fill-in-the-blank check.
    pub blank_draft: String,
    /// The hint was taken on the open fill-in-the-blank or ordering check (lesson or
    /// review); cleared with the drafts.
    pub check_hint: bool,
    /// The idea whose history is open in the You tab (its name, as shown).
    pub idea_open: Option<String>,
    /// Subjects folded in the You tab this session (lower case).
    pub subjects_closed: Vec<String>,
    /// The highlighted row of the slash-command menu (among the commands that can run).
    pub slash_sel: usize,
    /// Ideas whose "explain it back" offer was closed this session.
    pub teach_offer_closed: Vec<String>,
    /// The steps placed so far in the open ordering check (indices into its steps).
    pub order_draft: Vec<usize>,
    /// Quick checks answered in lessons, asked again on a spaced schedule.
    pub checks: mnemo_core::checks::Deck,
    /// Every concept taught, with how well it is known (`~/Mnemo/Learner/concepts.json`).
    pub concepts: mnemo_core::mastery::Concepts,
    /// The You tab is asking whether to forget the ways-that-work tally.
    pub confirm_forget: bool,
    /// A review of due quick checks in progress.
    pub review: Option<Review>,
    marking: Option<(
        palace_view::Stop,
        mpsc::Receiver<mnemo_app::marking::Marking>,
    )>,
    /// New quick checks Claude is answering without their key: the card's question, the
    /// version asked (`None` for the question itself, else the index of a variant), what
    /// was asked, and the answer to come.
    verifying: Vec<(
        String,
        Option<usize>,
        mnemo_core::checks::Check,
        mpsc::Receiver<mnemo_app::verify::Verdict>,
    )>,
    /// For each storyboard being made: every scene's clip, the joined video's file and the
    /// title, fixed when it started (the learner may switch chats meanwhile).
    video_files: HashMap<String, (Vec<PathBuf>, PathBuf, String)>,
    /// Joining each storyboard's scenes into one video, and its Activity entry.
    video_joins: HashMap<String, JoinState>,
    video_join_activity: HashMap<String, u64>,
    /// The video playing in the app, if any.
    player: Option<Playing>,
    /// The message whose video card shows the video AI settings.
    video_connect: Option<usize>,
    video_key_draft: String,
    video_key_error: Option<String>,
}

struct Args {
    project: Option<PathBuf>,
    projects_dir: Option<PathBuf>,
    model: Option<PathBuf>,
    /// A file to take as if it were dropped on the window once the app is open.
    drop: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        project: None,
        projects_dir: None,
        model: None,
        drop: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--project" => args.project = it.next().map(PathBuf::from),
            "--projects-dir" => args.projects_dir = it.next().map(PathBuf::from),
            "--drop" => args.drop = it.next().map(PathBuf::from),
            _ => args.model = Some(PathBuf::from(a)),
        }
    }
    args
}

/// What `/graph` shows the learner as having asked.
/// What `/code` shows as the learner's message.
const PLAYGROUND_ASK: &str = "Open a code playground.";

const GRAPH_ASK: &str = "Show me a graph I can try functions on.";

/// What a photo sent without words asks.
const PHOTO_ONLY: &str = "Can you help me with the problem in this photo?";

/// The pictures a message carries, read from disk; one that is gone or too big is left out.
fn load_images(paths: &[String]) -> Vec<anthropic::Image> {
    paths
        .iter()
        .filter_map(|p| {
            let path = Path::new(p);
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            let bytes = std::fs::read(path).ok()?;
            anthropic::Image::from_file(&bytes, ext).ok()
        })
        .collect()
}

/// The pack picture cards go in.
const PICTURE_PACK: &str = "Pictures";

/// `name` in `dir`, or "name 2", "name 3"… when a file there already has it.
fn unused_name(dir: &Path, name: &str) -> PathBuf {
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let mut to = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem} {n}.{ext}"));
        n += 1;
    }
    to
}

/// The user's saved library parts: next to the projects folder, shared by all projects.
fn parts_dir(projects_dir: &Path) -> PathBuf {
    projects_dir.parent().unwrap_or(projects_dir).join("Parts")
}

/// Where past chats are saved: `Chats` next to the projects folder (`~/Mnemo/Chats`).
/// Where app settings live (`~/Mnemo/Settings`; on macOS the API key is in the Keychain).
fn settings_dir(projects_dir: &Path) -> PathBuf {
    projects_dir
        .parent()
        .unwrap_or(projects_dir)
        .join("Settings")
}

/// Where the Whisper speech models are kept (`~/Mnemo/Models/whisper`).
fn whisper_dir(projects_dir: &Path) -> PathBuf {
    projects_dir
        .parent()
        .unwrap_or(projects_dir)
        .join("Models")
        .join("whisper")
}

/// Where the memory palace is kept (`~/Mnemo/Palace`).
fn palace_dir(projects_dir: &Path) -> PathBuf {
    projects_dir.parent().unwrap_or(projects_dir).join("Palace")
}

/// A message the learner wrote while the tutor was still answering, waiting its turn,
/// with the composer's mode when it was written.
#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub text: String,
    /// The concept being taught back, when it was written in teach-back mode.
    pub teach_back: Option<String>,
    /// Whether it is the learner's try before the worked answer.
    pub attempting: bool,
    /// The concept of the problem, when it gives the learner's steps.
    pub steps_for: Option<String>,
}

/// Messages waiting to go to the tutor, sent one by one, each when the reply before it
/// has finished.
#[derive(Debug, Default)]
pub struct Outbox {
    pub items: Vec<Queued>,
}

impl Outbox {
    pub fn push(&mut self, q: Queued) {
        self.items.push(q);
    }

    /// The next message to send, taken out of the queue.
    pub fn take_next(&mut self) -> Option<Queued> {
        (!self.items.is_empty()).then(|| self.items.remove(0))
    }

    pub fn remove(&mut self, i: usize) -> Option<Queued> {
        (i < self.items.len()).then(|| self.items.remove(i))
    }

    /// Takes message `i` out to edit it; `draft` (what the composer held, if anything)
    /// takes its place, so nothing typed is lost.
    pub fn edit(&mut self, i: usize, draft: Option<Queued>) -> Option<Queued> {
        let item = self.items.get_mut(i)?;
        match draft {
            Some(d) => Some(std::mem::replace(item, d)),
            None => Some(self.items.remove(i)),
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// A review of due quick checks: one at a time, options shuffled; blanks are typed.
/// Where the answer keys go (`App::answer_target`).
pub enum AnswerTarget {
    Review,
    /// The latest reply's open multiple-choice check.
    Lesson(mnemo_core::quiz::Quiz),
}

pub struct Review {
    /// Deck indices, in the order asked. A missed check is added again at the end, so it
    /// can be got right once before the review ends (at most [`Review::MAX_ASKS`] times).
    pub queue: Vec<usize>,
    pub at: usize,
    /// How many checks the review started with; the rest of the queue are second tries.
    pub first: usize,
    /// The current check, a quiz's options shuffled.
    pub check: mnemo_core::checks::Check,
    /// The current check is another version of its card's question (`Card::asked`).
    pub fresh: bool,
    /// The option picked on a multiple-choice check.
    pub picked: Option<usize>,
    /// What was typed on a blank, once answered (`Some(None)`: "I don't know yet").
    pub typed: Option<Option<String>>,
    /// The order given on an ordering check, once answered.
    pub ordered: Option<Vec<usize>>,
    /// How sure the learner said they were about the current check's pick.
    pub sure: Option<mnemo_core::quiz::Sure>,
    /// The learner said they don't know the current multiple-choice check yet.
    pub dont_know: bool,
    /// The current check was answered after its hint (`App::check_hint`).
    pub hinted: bool,
    /// A memory card's back is showing.
    pub turned: bool,
    /// How the learner marked the memory card shown.
    pub grade: Option<mnemo_core::palace::Grade>,
    /// What the review holds, in the singular: "quick check", "memory card", or "item"
    /// when it mixes the two.
    pub what: &'static str,
    /// First tries answered right.
    pub right: usize,
    /// Of the right answers, those given after a hint: they keep their wait.
    pub helped: usize,
    /// Checks missed at first and answered right on another try in this review.
    pub relearnt: usize,
    /// Deck cards this review made hard (missed on [`mnemo_core::checks::HARD_AFTER`]
    /// days): out of reviews, offered to be taught another way.
    pub hard: Vec<usize>,
    /// Ideas this review made solid or mastered, with the new status ("solid"): said at the
    /// end, since an answer from memory on a later day is real progress.
    pub grown: Vec<(String, &'static str)>,
    /// About the answer just given: the learner's old mix-up on this check came back, or
    /// was put right (`mnemo_core::mixups`).
    pub hunch: Option<String>,
}

/// What the learner is told about saved work in `file` that couldn't be read, kept as `kept`.
fn unreadable_line(file: &str, kept: Option<String>) -> String {
    let what = match file {
        "palace.json" => "Your memory palace starts",
        "concepts.json" => "The record of what you know starts",
        "checks.json" => "Your quick checks and memory cards start",
        "learner.json" => "The notes on how you learn best start",
        _ => "The saved work in it starts",
    };
    match kept {
        Some(kept) => format!("{what} empty. The damaged file is kept as {kept}."),
        None => format!("{what} empty. The damaged file, {file}, couldn't be copied."),
    }
}

/// Said under a right review answer on a check the learner once got wrong by a mix-up: the
/// old belief beside the right one, now that the right one came from memory.
fn put_right_words(m: &mnemo_core::mixups::Mixup) -> String {
    format!(
        "You once picked {}{} This time the right idea won.",
        m.words(),
        if m.words().ends_with(['.', '!', '?']) {
            ""
        } else {
            "."
        }
    )
}

/// Said under a wrong review answer that is the same as an earlier one.
fn came_back_words(m: &mnemo_core::mixups::Mixup, right: &str, now: u64) -> String {
    format!(
        "You picked this {} too. Old hunches often come back after they've been put right. \
Before you go on, say to yourself why “{right}” beats “{}”.",
        mnemo_core::mastery::ago(m.last, now),
        m.picked
    )
}

/// Why a check the learner reported is out of reviews.
const REPORTED: &str = "you reported a mistake in it";

/// What the learner asks Mnemo for a hard card: the idea again, another way than before,
/// then a fresh check on it. None for a card that is not hard.
fn rescue_message(card: &mnemo_core::checks::Card) -> Option<String> {
    if !card.is_hard() {
        return None;
    }
    let idea = if card.concept.trim().is_empty() {
        "it".to_string()
    } else {
        format!("“{}”", card.concept.trim())
    };
    Some(format!(
        "I keep missing this in my reviews: “{}” (the answer is “{}”). Teach {idea} again, \
a different way from before, then give me a fresh quick check on it.",
        card.check.question(),
        card.check.answer()
    ))
}

/// This month, as `YYYY-MM` (UTC), the key for spending.
/// The first-run welcome card's answers.
#[derive(Debug, Clone, Default)]
pub struct FirstRunForm {
    pub subject: String,
    /// An index into `welcome::WHYS`.
    pub why: Option<usize>,
    pub days: u8,
    pub error: Option<String>,
}

/// The You tab's form for a new study plan.
#[derive(Debug, Clone, Default)]
struct PlanForm {
    goal: String,
    /// `YYYY-MM-DD`.
    date: String,
    error: Option<String>,
}

/// A file name from a title: lower case, words joined by "-", at most 60 characters.
fn file_slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(60).collect();
    match out.trim_matches('-') {
        "" => "chat".to_string(),
        s => s.to_string(),
    }
}

fn this_month() -> String {
    mnemo_core::video::month_of(std::time::SystemTime::now())
}

/// The hour of the day on the Mac's clock (0 to 23), for the reminder's time of day.
fn local_hour() -> u8 {
    use chrono::Timelike;
    chrono::Local::now().hour() as u8
}

/// "s" unless there is exactly one.
fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// A review's Activity entry once `done` of its checks have had a first try: "Reviewed 3
/// quick checks", or "Reviewed 1 of 3…" with how many are still due when it was left
/// part-way; then the score, how many of the right ones took a hint, and how many missed
/// ones came right on another try.
fn review_summary(r: &Review, done: usize) -> (String, Vec<String>) {
    let (total, what) = (r.first, r.what);
    let mut detail = vec![format!("{} of {done} right", r.right)];
    if r.helped > 0 {
        detail.push(format!("{} after a hint", r.helped));
    }
    if r.relearnt > 0 {
        detail.push(format!("{} right on another try", r.relearnt));
    }
    let title = if done >= total {
        format!("Reviewed {total} {what}{}", plural(total))
    } else {
        detail.push(format!(
            "Stopped part-way: {} still due for next time",
            total - done
        ));
        format!("Reviewed {done} of {total} {what}{}", plural(total))
    };
    (title, detail)
}

impl Review {
    fn start(deck: &mnemo_core::checks::Deck, queue: Vec<usize>, now: u64) -> Option<Review> {
        let first = *queue.first()?;
        let (check, fresh) = Self::shown(&deck.cards[first], now);
        let cards = queue
            .iter()
            .filter(|&&i| deck.cards[i].check.is_flash())
            .count();
        Some(Review {
            what: match cards {
                0 => "quick check",
                n if n == queue.len() => "memory card",
                _ => "item",
            },
            check,
            fresh,
            first: queue.len(),
            queue,
            at: 0,
            picked: None,
            typed: None,
            ordered: None,
            sure: None,
            dont_know: false,
            hinted: false,
            turned: false,
            grade: None,
            right: 0,
            helped: 0,
            relearnt: 0,
            hard: Vec::new(),
            grown: Vec::new(),
            hunch: None,
        })
    }

    /// Most times one check is asked in a review. After two misses in a row the answer on
    /// the card is not helping: it is left for the hour-later retry, or for asking Mnemo.
    pub const MAX_ASKS: usize = 3;

    /// Whether the check shown is another try at one missed earlier in this review.
    pub fn retry(&self) -> bool {
        self.at >= self.first
    }

    /// Whether the check shown will be asked again before the review ends.
    pub fn comes_back(&self) -> bool {
        self.card()
            .is_some_and(|c| self.queue.iter().skip(self.at + 1).any(|&q| q == c))
    }

    /// How many of the review's checks have had their first try.
    pub fn done(&self) -> usize {
        (self.at + usize::from(self.answered())).min(self.first)
    }

    /// Counts the answer to the check shown, and brings a missed check back at the end of
    /// the review until it is right once: one right recall in each sitting is what makes
    /// the next sitting's recall hold. If the review is closed first, the deck's
    /// hour-later retry still stands.
    fn count(&mut self, right: bool, hinted: bool) {
        if self.retry() {
            self.relearnt += usize::from(right);
        } else {
            self.right += usize::from(right);
            self.helped += usize::from(right && hinted);
        }
        let Some(card) = self.card() else {
            return;
        };
        if !right && self.queue.iter().filter(|&&c| c == card).count() < Self::MAX_ASKS {
            self.queue.push(card);
        }
    }

    /// How a card is shown: the version to ask (`Card::asked`), a quiz with its options
    /// shuffled, a blank as it is. The flag says whether it is another version.
    fn shown(card: &mnemo_core::checks::Card, seed: u64) -> (mnemo_core::checks::Check, bool) {
        use mnemo_core::checks::Check;
        match card.asked() {
            (Check::Choice(q), fresh) => (Check::Choice(q.shuffled(seed)), fresh),
            other => other,
        }
    }

    /// The deck index of the check shown, until the review is finished.
    pub fn card(&self) -> Option<usize> {
        self.queue.get(self.at).copied()
    }

    pub fn finished(&self) -> bool {
        self.at >= self.queue.len()
    }

    pub fn answered(&self) -> bool {
        self.picked.is_some()
            || self.dont_know
            || self.typed.is_some()
            || self.ordered.is_some()
            || self.grade.is_some()
    }

    /// Whether the answer shown took help: a hint, or a memory card half remembered.
    pub fn helped(&self) -> bool {
        self.hinted || self.grade == Some(mnemo_core::palace::Grade::Half)
    }

    /// Whether the current check was answered right (a misspelt blank counts).
    pub fn was_right(&self) -> bool {
        use mnemo_core::checks::Check;
        match (&self.check, self.picked, &self.typed) {
            (Check::Choice(q), Some(k), _) => q.is_right(k),
            (Check::Blank(b), _, Some(Some(t))) => b.grade(t).counts(),
            (Check::Order(o), _, _) => self.ordered.as_ref().is_some_and(|k| o.is_right(k)),
            // A memory card is marked by the learner: half counts, as a hinted answer does.
            (Check::Flash(_), _, _) => {
                matches!(self.grade, Some(g) if g != mnemo_core::palace::Grade::Missed)
            }
            _ => false,
        }
    }

    fn next(&mut self, deck: &mnemo_core::checks::Deck, now: u64) {
        self.at += 1;
        self.show(deck, now);
    }

    /// Stops asking deck card `card` in this review: later tries go, and when the check
    /// shown is it and not answered yet, it goes too (from the count) and the next shows.
    fn drop_card(&mut self, card: usize, deck: &mnemo_core::checks::Deck, now: u64) {
        let keep_shown = self.answered();
        let from = if keep_shown { self.at + 1 } else { self.at };
        let mut k = from;
        while k < self.queue.len() {
            if self.queue[k] == card {
                self.queue.remove(k);
                if k < self.first {
                    self.first -= 1;
                }
            } else {
                k += 1;
            }
        }
        if !keep_shown {
            self.show(deck, now);
        }
    }

    /// Shows the check at `at` afresh.
    fn show(&mut self, deck: &mnemo_core::checks::Deck, now: u64) {
        self.picked = None;
        self.typed = None;
        self.ordered = None;
        self.sure = None;
        self.dont_know = false;
        self.hinted = false;
        self.turned = false;
        self.grade = None;
        self.hunch = None;
        if let Some(c) = self.card().and_then(|i| deck.cards.get(i)) {
            (self.check, self.fresh) = Self::shown(c, now.wrapping_add(self.at as u64));
        }
    }

    /// What the learner asks Mnemo about a check they just answered: why their answer was
    /// right (**Explain my answer**, after a right one), or help with one they missed.
    pub fn ask_about(&self) -> Option<String> {
        use mnemo_core::checks::Check;
        if self.was_right() {
            return self.explain_right();
        }
        let sure = if self.sure == Some(mnemo_core::quiz::Sure::Sure) {
            " I was sure of it."
        } else {
            ""
        };
        match (&self.check, self.picked, &self.typed) {
            (Check::Choice(q), None, _) if self.dont_know => Some(format!(
                "I didn't know a quick check in my review: “{}” (the answer is “{}”). Can you \
help me understand it?",
                q.question, q.options[q.answer].text
            )),
            (Check::Choice(q), Some(k), _) => Some(format!(
                "I got a quick check wrong in my review: “{}” I picked “{}”, but the answer is “{}”.\
{sure} Can you explain it another way?",
                q.question, q.options[k].text, q.options[q.answer].text
            )),
            (Check::Blank(b), _, Some(Some(t))) => Some(format!(
                "I got a fill-in-the-blank wrong in my review: “{}” I wrote “{t}”, but the answer \
is “{}”. Can you explain it another way?",
                b.prompt, b.answers[0]
            )),
            (Check::Blank(b), _, Some(None)) => Some(format!(
                "I couldn't fill in a blank in my review: “{}” (the answer is “{}”). Can you \
help me remember it?",
                b.prompt, b.answers[0]
            )),
            (Check::Flash(f), _, _) => Some(format!(
                "I couldn't remember one of my memory cards: “{}” (the answer is “{}”). Can \
you help me remember it?",
                f.front, f.back
            )),
            (Check::Order(o), _, _) => {
                let given = self.ordered.as_ref()?;
                let names = |k: &[usize]| {
                    k.iter()
                        .map(|&i| o.steps[i].as_str())
                        .collect::<Vec<_>>()
                        .join(" → ")
                };
                let right: Vec<usize> = (0..o.steps.len()).collect();
                Some(format!(
                    "I got the order wrong in my review: “{}” I put {}, but it is {}. Can you \
explain why it goes in that order?",
                    o.prompt,
                    names(given),
                    names(&right)
                ))
            }
            _ => None,
        }
    }

    /// Asking why a right answer is right (and, for a quick check, why the others are
    /// wrong): a right answer can be half a guess, and the reason is what lasts. None for a
    /// memory card, which the learner marks themselves.
    fn explain_right(&self) -> Option<String> {
        use mnemo_core::checks::Check;
        let guessed = if self.sure == Some(mnemo_core::quiz::Sure::Guessing) {
            " I was guessing."
        } else {
            ""
        };
        match (&self.check, self.picked, &self.typed) {
            (Check::Choice(q), Some(k), _) => Some(format!(
                "Explain my answer: in my review, “{}” I picked “{}”, which is right.{guessed} \
Why is it right, and why are the other options wrong?",
                q.question, q.options[k].text
            )),
            (Check::Blank(b), _, Some(Some(t))) => Some(format!(
                "Explain my answer: in my review, “{}” I wrote “{t}”, which is right.{guessed} \
Why is that the answer?",
                b.prompt
            )),
            (Check::Order(o), _, _) => Some(format!(
                "Explain my answer: in my review I put “{}” in the right order: {}. Why does \
it have to go in that order?",
                o.prompt,
                o.steps.join(" → ")
            )),
            _ => None,
        }
    }
}

/// An Anki text export dropped on the window: a `.tsv`, or a `.txt` or `.csv` that starts
/// with Anki's `#separator` header (other text files are sources).
fn is_anki_file(path: &std::path::Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "tsv" => true,
        "txt" | "csv" => {
            use std::io::Read;
            let mut head = [0u8; 64];
            let n = std::fs::File::open(path)
                .and_then(|mut f| f.read(&mut head))
                .unwrap_or(0);
            mnemo_core::anki::looks_like(&String::from_utf8_lossy(&head[..n]))
        }
        _ => false,
    }
}

/// The Mac's Reduce motion setting (System Settings, Accessibility, Display); off
/// elsewhere. `MNEMO_REDUCE_MOTION=1` stands in for it in checks.
fn mac_reduces_motion() -> bool {
    if let Ok(v) = std::env::var("MNEMO_REDUCE_MOTION") {
        return mnemo_core::display::mac_setting(&v);
    }
    if !cfg!(target_os = "macos") {
        return false;
    }
    std::process::Command::new("defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .map(|o| mnemo_core::display::mac_setting(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(false)
}

/// Where the learner profile is kept (`~/Mnemo/Learner`): which ways of explaining work.
fn learner_dir(projects_dir: &Path) -> PathBuf {
    projects_dir
        .parent()
        .unwrap_or(projects_dir)
        .join("Learner")
}

/// "Claude" stays, "the local AI" becomes "The local AI", to start a sentence.
fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Where research papers are kept: `Papers` beside `Projects`.
fn papers_dir(projects_dir: &Path) -> PathBuf {
    projects_dir.parent().unwrap_or(projects_dir).join("Papers")
}

fn chats_dir(projects_dir: &Path) -> PathBuf {
    projects_dir.parent().unwrap_or(projects_dir).join("Chats")
}

/// Where editor designs go when no project is open.
fn designs_dir(projects_dir: &Path) -> PathBuf {
    projects_dir
        .parent()
        .unwrap_or(projects_dir)
        .join("Designs")
}

fn default_projects_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MNEMO_PROJECTS_DIR") {
        return dir.into();
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into());
    home.join("Mnemo").join("Projects")
}

/// Loads a model file: glTF/GLB, or Mnemo's own `*.assembly.json`.
fn load_model(path: &Path) -> Result<Scene, String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.ends_with(ASSEMBLY_SUFFIX) {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let spec: AssemblySpec =
            serde_json::from_slice(&bytes).map_err(|e| format!("not a valid assembly: {e}"))?;
        spec.validate()
            .map_err(|e| format!("invalid assembly: {e}"))?;
        Ok(Scene::from_spec(&spec))
    } else {
        gltf_load::load_glb_file(path).map_err(|e| e.to_string())
    }
}

/// Splits text into lines and highlights each one for its file type (by extension).
fn highlight(body: &str, ext: &str) -> Vec<Vec<Chunk>> {
    use iced::highlighter::{Settings, Stream, Theme as Palette};
    let mut stream = Stream::new(&Settings {
        theme: Palette::Base16Ocean,
        token: ext.to_string(),
    });
    body.lines()
        .take(MAX_TEXT_LINES)
        .map(|line| {
            let line = line.replace('\t', "    ");
            let chunks = stream
                .highlight_line(&line)
                .map(|(range, h)| Chunk {
                    text: line[range].to_string(),
                    color: h.color().map(ui::code_colour),
                    font: h.font(),
                })
                .collect();
            stream.commit();
            chunks
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string()
}

impl App {
    fn new() -> Self {
        let args = parse_args();
        let mut activity = ActivityLog::default();

        let demo = || Scene::from_spec(&templates::engine_demo());
        let scene = match &args.model {
            Some(path) => {
                let id = activity.start(ActivityKind::Model, format!("Load {}", path.display()));
                match load_model(path) {
                    Ok(s) => {
                        activity.finish(id);
                        s
                    }
                    Err(e) => {
                        activity.fail(id, e);
                        demo()
                    }
                }
            }
            None => demo(),
        };
        activity.record(
            ActivityKind::Model,
            format!("Showing “{}”", scene.name),
            vec![format!(
                "{} parts, {} triangles",
                scene.parts.len(),
                scene.triangle_count()
            )],
        );

        let (video_tx, video_rx) = mpsc::channel();
        let mut app = Self {
            distance: scene.default_explode_distance(),
            engine: EngineRun::new(scene.mechanism.as_ref()),
            captions: CaptionHold::default(),
            sound: EngineSound::new(),
            editor: None,
            editor_shown: false,
            editor_open: false,
            palace_shown: false,
            palace: PalaceView::new(PathBuf::new()),
            reminders: Reminders::default(),
            focused: true,
            scene: Arc::new(scene),
            scene_key: viewer::next_scene_key(),
            model_path: None,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            zoom: 1.0,
            explode: 0.0,
            hovered: None,
            selected: None,
            part_chats: HashMap::new(),
            draft: String::new(),
            projects_dir: args.projects_dir.unwrap_or_else(default_projects_dir),
            project: None,
            projects: Vec::new(),
            tree: Vec::new(),
            expanded: HashSet::new(),
            root_collapsed: false,
            filter: String::new(),
            opened: Vec::new(),
            active: None,
            new_project_name: String::new(),
            creating_project: false,
            tab: Tab::Activity,
            sidebar_open: false,
            activity,
            expanded_activity: HashSet::new(),
            open_groups: HashSet::from([Group::All]),
            outputs: Vec::new(),
            workspace_open: false,
            board_pick: None,
            sketch: Default::default(),
            pointed_at: None,
            narration: None,
            offer_help: false,
            models: Default::default(),
            beat: None,
            drawing_sent: false,
            composer_more: false,
            chat_open: true,
            chats_dir: PathBuf::new(),
            chat_id: None,
            chat_created: 0,
            chat_history: Vec::new(),
            history_open: false,
            cards_open: false,
            card_form: Default::default(),
            card_pack: None,
            match_round: None,
            share_note: None,
            card_tab: Default::default(),
            confirm_delete: None,
            chat_title: None,
            chat_search: String::new(),
            renaming: None,
            hovered_message: None,
            selecting: None,
            select_note: None,
            editing: None,
            conversation: Conversation::default(),
            chat_blocks: Vec::new(),
            anim_clocks: HashMap::new(),
            plots: HashMap::new(),
            plays: HashMap::new(),
            says: HashMap::new(),
            recap: None,
            recap_note: None,
            roleplay: None,
            roleplay_setup: None,
            occlude: None,
            map_open: false,
            map_subject: None,
            map_pick: None,
            revealed: Default::default(),
            anim_last: None,
            composer: text_editor::Content::new(),
            depth: Depth::default(),
            model: ModelChoice::default(),
            keys: KeyStore::new(PathBuf::new()),
            api_key: None,
            connect_open: false,
            voice: Voice::load(Path::new(""), Path::new("")),
            talk: None,
            talk_note: None,
            call: call::Videos::default(),
            focus_after: None,
            key_draft: String::new(),
            key_error: None,
            ai: mnemo_core::team::Settings::default(),
            ai_open: false,
            local_url: String::new(),
            local_models: None,
            local_key: String::new(),
            local_key_saved: None,
            local_finding: None,
            team_stage: None,
            reply_wait: None,
            reply_thinking: None,
            stream: None,
            research_first: false,
            photo: None,
            guide_me: false,
            use_sources: true,
            source_count: 0,
            shortcuts_open: false,
            search_all: None,
            search_hits: Vec::new(),
            focus_session: None,
            research: None,
            papers: Default::default(),
            paper: None,
            paper_open: false,
            paper_blocks: Vec::new(),
            video_settings: VideoSettings::default(),
            spending: Default::default(),
            plan: None,
            ready_check: None,
            placement: None,
            first_run: None,
            unreadable: Vec::new(),
            display: Default::default(),
            mac_reduces_motion: mac_reduces_motion(),
            plan_form: PlanForm::default(),
            video_key: None,
            video_states: HashMap::new(),
            films: HashMap::new(),
            video_activity: HashMap::new(),
            video_cancels: HashMap::new(),
            video_tx,
            video_rx,
            marking: None,
            verifying: Vec::new(),
            learner: Default::default(),
            teach_back: None,
            attempting: false,
            steps_for: None,
            outbox: Outbox::default(),
            quiz_sure: None,
            quiz_ruled: Vec::new(),
            diagnose_picks: Vec::new(),
            blank_draft: String::new(),
            check_hint: false,
            idea_open: None,
            subjects_closed: Vec::new(),
            slash_sel: 0,
            teach_offer_closed: Vec::new(),
            order_draft: Vec::new(),
            checks: Default::default(),
            concepts: Default::default(),
            confirm_forget: false,
            review: None,
            video_files: HashMap::new(),
            video_joins: HashMap::new(),
            video_join_activity: HashMap::new(),
            player: None,
            video_connect: None,
            video_key_draft: String::new(),
            video_key_error: None,
        };
        app.projects = Project::list(&app.projects_dir);
        app.chats_dir = chats_dir(&app.projects_dir);
        app.palace = PalaceView::new(palace_dir(&app.projects_dir));
        app.reminders = Reminders::load(&palace_dir(&app.projects_dir));
        app.learner = mnemo_core::teaching::Learner::load(&learner_dir(&app.projects_dir));
        app.checks = mnemo_core::checks::Deck::load(&learner_dir(&app.projects_dir));
        app.concepts = mnemo_core::mastery::Concepts::load(&learner_dir(&app.projects_dir));
        app.papers = mnemo_core::paper::Papers::load(&papers_dir(&app.projects_dir));
        app.note_unreadable();
        app.keys = KeyStore::new(settings_dir(&app.projects_dir));
        app.api_key = app.keys.get();
        app.ai = mnemo_core::team::Settings::load(&settings_dir(&app.projects_dir));
        app.local_url = app.ai.local_url.clone();
        app.local_key_saved = app.local_keys().get();
        // The model picked last time, while it can still answer; else the local AI when it
        // is the only one connected.
        app.model = ModelChoice::at_launch(
            &app.ai.chat_model,
            app.api_key.is_some(),
            app.ai.local_ready(),
        );
        app.video_settings = VideoSettings::load(&settings_dir(&app.projects_dir));
        app.spending = mnemo_core::spend::Spending::load(&settings_dir(&app.projects_dir));
        app.plan = mnemo_core::plan::Plan::load(&learner_dir(&app.projects_dir));
        app.display = mnemo_core::display::Display::load(&learner_dir(&app.projects_dir));
        app.palace.reduce_motion = app.reduce_motion();
        app.video_key = app.video_keys().get();
        app.voice = Voice::load(
            &settings_dir(&app.projects_dir),
            &whisper_dir(&app.projects_dir),
        );
        app.chat_history = chat_store::list(&app.chats_dir);
        // A first start: no projects, no chats and no setup done before.
        if !mnemo_core::welcome::FirstRun::done(&learner_dir(&app.projects_dir))
            && Project::list(&app.projects_dir).is_empty()
            && app.chat_history.is_empty()
        {
            app.first_run = Some(FirstRunForm {
                days: app.reminders.goal.max(1),
                ..Default::default()
            });
        }
        if let Some(dir) = args.project {
            match Project::open(&dir) {
                Ok(p) => {
                    app.activity.record(
                        ActivityKind::File,
                        format!("Open project “{}”", p.meta.name),
                        vec![format!("Folder: {}", p.root.display())],
                    );
                    app.set_project(p);
                }
                Err(e) => {
                    let id = app.activity.start(
                        ActivityKind::File,
                        format!("Open project {}", dir.display()),
                    );
                    app.activity.fail(id, e.to_string());
                }
            }
        }
        if let Some(file) = args.drop {
            app.file_dropped(file);
        }
        app
    }

    /// Tells the learner which saved work couldn't be read at the start (on the empty chat,
    /// in Activity and in the palace) and where the old file is.
    fn note_unreadable(&mut self) {
        for file in mnemo_core::store::take_unreadable() {
            let name = |p: &std::path::Path| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            let line = unreadable_line(&name(&file.path), file.kept.as_deref().map(name));
            let id = self
                .activity
                .start(ActivityKind::File, format!("Read {}", name(&file.path)));
            if let Some(kept) = &file.kept {
                self.activity
                    .note(id, format!("Kept as {}", kept.display()));
            }
            self.activity.fail(id, line.clone());
            if name(&file.path) == "palace.json" {
                self.palace.error = Some(line.clone());
            }
            self.unreadable.push(line);
        }
    }

    fn title(&self) -> String {
        match &self.project {
            Some(p) => format!("{} — Mnemo", p.meta.name),
            None => "Mnemo".into(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        // Keeps the file list in step with the disk, and running timers and "2 minutes
        // ago" labels ticking.
        let tick =
            if self.project.is_some() || self.activity.running() > 0 || self.tab == Tab::Activity {
                iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick)
            } else {
                Subscription::none()
            };
        let stream = if self.stream.is_some() || self.researching() || self.local_finding.is_some()
        {
            iced::time::every(Duration::from_millis(40)).map(|_| Message::StreamTick)
        } else {
            Subscription::none()
        };
        // Every screen refresh while the engine runs.
        let engine = if self.engine.running && self.scene.can_run() {
            iced::window::frames().map(Message::EngineFrame)
        } else {
            Subscription::none()
        };
        // Every screen refresh while an animation in the chat is playing.
        let anims = if self.chat_open && self.animations_playing() {
            iced::window::frames().map(Message::AnimFrame)
        } else {
            Subscription::none()
        };
        let palace = if self.palace.gliding() {
            iced::window::frames().map(Message::PalaceFrame)
        } else {
            Subscription::none()
        };
        // Objects and quick checks come due as time passes: redraw now and then so the due
        // badges keep up, and check whether a review reminder should go out.
        let now = chat_store::now_secs();
        let due_now = self.palace.due_now() + self.checks.due_count(now);
        let due = if self.palace.due_later()
            || self.checks.due_later(now)
            || (self.reminders.enabled && due_now > 0)
        {
            iced::time::every(Duration::from_secs(60)).map(|_| Message::DueTick)
        } else {
            Subscription::none()
        };
        // Whether Mnemo is in front, for review reminders.
        let focus = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(iced::window::Event::Focused) => Some(Message::WindowFocus(true)),
            iced::Event::Window(iced::window::Event::FileDropped(p)) => {
                Some(Message::FileDropped(p))
            }
            iced::Event::Window(iced::window::Event::Unfocused) => {
                Some(Message::WindowFocus(false))
            }
            _ => None,
        });
        // News from video jobs; they poll the provider every few seconds themselves.
        let videos = if self.video_states.values().any(|s| !s.is_done())
            || self.video_joins.values().any(|j| *j == JoinState::Joining)
            || self
                .films
                .values()
                .any(|f| matches!(f, FilmState::Making(_)))
            || self.writing_videos()
        {
            iced::time::every(Duration::from_millis(500)).map(|_| Message::VideoTick)
        } else {
            Subscription::none()
        };
        let player = if self
            .player
            .as_ref()
            .is_some_and(|p| p.player.is_playing() || p.player.loading())
        {
            iced::window::frames().map(Message::PlayerFrame)
        } else {
            Subscription::none()
        };
        // The player's shortcuts, only for keys no text box took.
        let keys = if self.player.is_some() {
            iced::event::listen_with(|event, status, _| match (event, status) {
                (
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key, modifiers, ..
                    }),
                    iced::event::Status::Ignored,
                ) => PlayerKey::from_press(&key, modifiers).map(Message::PlayerKey),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let marking = if self.marking.is_some() || !self.verifying.is_empty() {
            iced::time::every(Duration::from_millis(150)).map(|_| Message::MarkTick)
        } else {
            Subscription::none()
        };
        // Answer keys with nothing focused (the composer handles its own, see
        // `chat::composer_keys`), only while a quick check or review is open.
        let answer_keys = if self.answer_target().is_some() {
            iced::event::listen_with(|event, status, _| {
                if status == iced::event::Status::Captured {
                    return None;
                }
                match event {
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key,
                        modifiers,
                        ..
                    }) if !(modifiers.command() || modifiers.control() || modifiers.alt()) => {
                        chat::answer_key(&key, true).map(Message::AnswerKey)
                    }
                    _ => None,
                }
            })
        } else {
            Subscription::none()
        };
        let model = match board::current(self).and_then(|k| self.models.get(&k)) {
            Some(v) if board::stage(self) == board::Stage::Lesson => {
                v.subscription().map(Message::Model)
            }
            _ => Subscription::none(),
        };
        // Undo, redo and Esc while the learner draws on the board.
        let drawing = if self.sketch.is_drawing() {
            iced::event::listen_with(|event, status, _| match (event, status) {
                (
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key, modifiers, ..
                    }),
                    iced::event::Status::Ignored,
                ) => sketch::key(&key, modifiers).map(Message::Sketch),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        // The microphone's clock and level, the model download and Whisper at work.
        let voice = if self.voice.busy() || self.talk.is_some() {
            iced::time::every(Duration::from_millis(150)).map(|_| Message::Voice(VoiceMsg::Tick))
        } else {
            Subscription::none()
        };
        let focus_clock = if self.focus_session.is_some() {
            iced::time::every(Duration::from_secs(1)).map(|_| Message::FocusTick)
        } else {
            Subscription::none()
        };
        // The quick match clock, while a round is under way.
        let match_clock = if self
            .match_round
            .as_ref()
            .is_some_and(|r| r.finished.is_none())
        {
            iced::time::every(Duration::from_secs(1)).map(|_| Message::MatchTick)
        } else {
            Subscription::none()
        };
        // The line being said in a spoken recap.
        let recap = if self.recap.is_some() {
            iced::time::every(Duration::from_millis(200)).map(|_| Message::RecapTick)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            recap,
            shortcuts::listen(self.shortcuts_open || self.search_all.is_some()),
            focus_clock,
            match_clock,
            drawing,
            model,
            voice,
            tick,
            stream,
            engine,
            anims,
            palace,
            due,
            focus,
            videos,
            player,
            keys,
            marking,
            answer_keys,
        ])
    }

    fn voice_message(&mut self, m: VoiceMsg) {
        match m {
            VoiceMsg::Mic(target) => {
                // The microphone is the conversation's while it lasts.
                if self.talk.is_some() {
                    return;
                }
                self.voice.mic(target);
                if self.voice.open {
                    self.connect_open = false;
                    self.ai_open = false;
                }
            }
            VoiceMsg::Discard => self.voice.discard(),
            VoiceMsg::ToggleSettings => {
                self.voice.open = !self.voice.open;
                if self.voice.open {
                    self.connect_open = false;
                    self.ai_open = false;
                }
            }
            VoiceMsg::PickModel(model) => {
                if let Err(e) = self.voice.pick_model(model) {
                    let id = self
                        .activity
                        .start(ActivityKind::Voice, "Save voice settings");
                    self.activity.fail(id, e);
                }
            }
            VoiceMsg::PickLanguage(language) => {
                if let Err(e) = self.voice.pick_language(language) {
                    let id = self
                        .activity
                        .start(ActivityKind::Voice, "Save voice settings");
                    self.activity.fail(id, e);
                }
            }
            VoiceMsg::SetUp => self.voice.set_up(),
            VoiceMsg::CancelSetup => self.voice.cancel_setup(),
            VoiceMsg::Remove => {
                let name = self.voice.settings.model.name();
                let id = self.activity.start(
                    ActivityKind::Voice,
                    format!("Remove Whisper's {name} model"),
                );
                match self.voice.remove() {
                    Ok(()) => self.activity.finish(id),
                    Err(e) => self.activity.fail(id, e),
                }
            }
            VoiceMsg::Talk => {
                if self.talk.is_some() {
                    self.end_talk(None);
                } else {
                    self.start_talk();
                }
            }
            VoiceMsg::TalkPause => {
                if let Some(t) = &self.talk {
                    if t.paused() {
                        t.resume();
                    } else {
                        t.pause();
                    }
                }
            }
            VoiceMsg::TalkAgain => {
                if let Some(t) = &self.talk {
                    t.say_again();
                }
            }
            VoiceMsg::TalkDone => {
                if let Some(t) = &self.talk {
                    t.done();
                }
            }
            VoiceMsg::TalkMute => {
                if let Some(t) = &self.talk {
                    t.set_muted(!t.muted());
                }
            }
            VoiceMsg::TalkPace(pace) => {
                if let Some(t) = &self.talk {
                    t.set_pace(pace);
                }
            }
            VoiceMsg::TalkSkip => {
                if let Some(t) = &mut self.talk {
                    t.interrupt();
                    t.forget_reply();
                }
            }
            VoiceMsg::PickSpeech(v) => {
                if let Err(e) = self.voice.pick_speech(v) {
                    let id = self
                        .activity
                        .start(ActivityKind::Voice, "Save voice settings");
                    self.activity.fail(id, e);
                }
            }
            VoiceMsg::SetUpSpeech => self.voice.set_up_speech(),
            VoiceMsg::CancelSpeechSetup => self.voice.cancel_speech_setup(),
            VoiceMsg::RemoveSpeech => {
                let name = self.voice.settings.speech.name();
                let id = self
                    .activity
                    .start(ActivityKind::Voice, format!("Remove the voice {name}"));
                if self
                    .talk
                    .as_ref()
                    .is_some_and(|t| t.voice == self.voice.settings.speech)
                {
                    self.end_talk(None);
                }
                match self.voice.remove_speech() {
                    Ok(()) => self.activity.finish(id),
                    Err(e) => self.activity.fail(id, e),
                }
            }
            VoiceMsg::Tick => {
                self.talk_step();
                for event in self.voice.poll() {
                    match event {
                        voice::Event::Heard(target, said) => self.heard(target, &said),
                        voice::Event::NotHeard(_)
                        | voice::Event::SetupCancelled
                        | voice::Event::SpeechSetupCancelled => {}
                        voice::Event::SpeechSetupDone(v) => {
                            self.activity.record(
                                ActivityKind::Voice,
                                format!("Set up the voice {} for talking with Mnemo", v.name()),
                                vec![],
                            );
                        }
                        voice::Event::SpeechSetupFailed(e) => {
                            let id = self.activity.start(
                                ActivityKind::Voice,
                                "Set up a voice for talking with Mnemo",
                            );
                            self.activity.fail(id, e);
                        }
                        voice::Event::SetupDone(model) => {
                            self.activity.record(
                                ActivityKind::Voice,
                                format!("Set up Whisper for voice input ({} model)", model.name()),
                                vec![],
                            );
                        }
                        voice::Event::SetupFailed(e) => {
                            let id = self
                                .activity
                                .start(ActivityKind::Voice, "Set up Whisper for voice input");
                            self.activity.fail(id, e);
                        }
                    }
                }
            }
        }
    }

    /// The first-run card's Start: a project for the subject, the weekly goal, and a short
    /// first lesson.
    fn first_start(&mut self) {
        let Some(form) = &mut self.first_run else {
            return;
        };
        let subject = match mnemo_core::welcome::check_subject(&form.subject) {
            Ok(s) => s,
            Err(e) => {
                form.error = Some(e.to_string());
                return;
            }
        };
        let why = form
            .why
            .and_then(|i| mnemo_core::welcome::WHYS.get(i))
            .map(|s| s.to_string())
            .unwrap_or_default();
        let days = form.days;
        let project = match Project::create(&self.projects_dir, &subject) {
            Ok(p) => p,
            Err(e) => {
                form.error = Some(format!("Couldn't make a project folder: {e}"));
                return;
            }
        };
        self.first_run = None;
        self.activity.record(
            ActivityKind::File,
            format!("Create project “{}”", project.meta.name),
            vec![format!("Folder: {}", project.root.display())],
        );
        self.set_project(project);
        self.reminders.goal = days;
        self.save_reminders();
        let saved = mnemo_core::welcome::FirstRun {
            subject: subject.clone(),
            why: why.clone(),
            at: chat_store::now_secs(),
        }
        .save(&learner_dir(&self.projects_dir));
        if let Err(e) = saved {
            let id = self
                .activity
                .start(ActivityKind::File, "Save first-run setup");
            self.activity.fail(id, e.to_string());
        }
        self.apply(Message::ChatSuggest(mnemo_core::welcome::lesson_request(
            &subject, &why,
        )));
    }

    /// Holds the picture at `key` on step `k`, from the step's start.
    fn hold_beat(&mut self, key: (usize, usize), k: usize) {
        let before = match &self.beat {
            Some(b) if b.key == key && b.k == k => return,
            Some(b) if b.key == key => b.secs,
            _ => 0.0,
        };
        self.beat = Some(Beat {
            key,
            k,
            secs: 0.0,
            before,
        });
    }

    /// Sets the clock of the picture at `key` to the step it is held on.
    fn show_beat(&mut self, key: (usize, usize)) {
        let (Some(b), Some(chat::ReplyBlock::Scene(s))) = (
            self.beat.as_ref().filter(|b| b.key == key),
            self.chat_blocks.get(key.0).and_then(|bs| bs.get(key.1)),
        ) else {
            return;
        };
        let t = s.hold_after(b.k, b.secs, b.before);
        let fresh = self.fresh_clock();
        self.anim_clocks.entry(key).or_insert(fresh).t = t;
    }

    /// Less motion: the learner's choice, or the Mac's.
    pub fn reduce_motion(&self) -> bool {
        self.display.reduce_motion(self.mac_reduces_motion)
    }

    /// A new chat animation's clock: waiting for Play when motion is reduced.
    fn fresh_clock(&self) -> chat::AnimClock {
        chat::AnimClock {
            t: 0.0,
            paused: self.reduce_motion(),
        }
    }

    fn save_display(&mut self) {
        if let Err(e) = self.display.save(&learner_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::File, "Save display settings");
            self.activity.fail(id, e.to_string());
        }
    }

    /// Writes the open project's character and voice to its project file.
    fn save_character(&mut self) {
        let Some(p) = &self.project else { return };
        let what = match p.meta.character {
            mnemo_core::character::Character::Warm => "Mnemo's usual tone".to_string(),
            c => format!("a {} tone", c.name().to_lowercase()),
        };
        let voice = self
            .project_voice()
            .map(|v| v.name().to_string())
            .unwrap_or_else(|| "the Voice input voice".into());
        let title = format!("Set Mnemo's character for {}", p.meta.name);
        match p.save() {
            Ok(()) => {
                self.activity.record(
                    ActivityKind::File,
                    title,
                    vec![format!("Speaks in {what}, with {voice}")],
                );
            }
            Err(e) => {
                let id = self.activity.start(ActivityKind::File, title);
                self.activity.fail(id, e.to_string());
            }
        }
    }

    /// The open project's own speaking voice, if it has one.
    fn project_voice(&self) -> Option<mnemo_voice::speech::SpeechVoice> {
        let name = self.project.as_ref()?.meta.voice.clone()?;
        serde_json::from_value(serde_json::Value::String(name)).ok()
    }

    /// Starts a spoken conversation, or opens the voice card when Whisper or the voice
    /// isn't set up yet.
    fn start_talk(&mut self) {
        self.talk_note = None;
        if !self.voice.ready() || !self.voice.speech_ready() {
            self.voice.open = true;
            self.connect_open = false;
            self.ai_open = false;
            return;
        }
        self.voice.discard();
        // The project's own voice when it is on this computer; Supertonic's speakers all
        // come in one download, so any of them is there once one is.
        let voice = self
            .project_voice()
            .filter(|v| v.installed(self.voice.voices_dir()))
            .unwrap_or(self.voice.settings.speech);
        let setup = talk::Setup {
            voice,
            voices_dir: self.voice.voices_dir().to_path_buf(),
            whisper: self.voice.engine(),
            whisper_model: self.voice.model_path(),
            language: self.voice.settings.language(),
            mock: std::env::var("MNEMO_VOICE_MOCK")
                .ok()
                .filter(|s| !s.is_empty()),
            speakers: mnemo_voice::echo::Speakers::shared(),
        };
        match Talk::start(setup) {
            Ok(t) => {
                t.set_pace(self.voice.settings.pace);
                self.activity.record(
                    ActivityKind::Voice,
                    format!("Start talking with Mnemo (voice: {})", voice.name()),
                    vec!["Listening, writing down and speaking all happen on this computer".into()],
                );
                self.talk = Some(t);
            }
            Err(e) => {
                let id = self
                    .activity
                    .start(ActivityKind::Voice, "Start talking with Mnemo");
                self.activity.fail(id, e.clone());
                self.talk_note = Some(e);
            }
        }
    }

    /// Ends the spoken conversation; `why` when it ended on its own.
    fn end_talk(&mut self, why: Option<String>) {
        let Some(t) = self.talk.take() else { return };
        t.stop();
        self.narration = None;
        self.offer_help = false;
        match why {
            None => {
                self.activity
                    .record(ActivityKind::Voice, "Stop talking with Mnemo", vec![]);
            }
            Some(e) => {
                let id = self
                    .activity
                    .start(ActivityKind::Voice, "Talking with Mnemo stopped");
                self.activity.fail(id, e.clone());
                self.talk_note = Some(e);
            }
        }
    }

    /// Acts on what the spoken conversation did: the learner's turn goes to the tutor as
    /// their message, talking over Mnemo stops the reply, and each answer's delay is noted.
    fn talk_step(&mut self) {
        let Some(t) = &mut self.talk else { return };
        let events = t.poll();
        for event in events {
            match event {
                talk::Event::Said {
                    text,
                    stopped,
                    whisper,
                } => {
                    if self.conversation.is_streaming() {
                        self.end_stream(true);
                    }
                    if let Some(t) = &mut self.talk {
                        t.interrupt();
                        t.forget_reply();
                        t.awaiting = true;
                    }
                    self.offer_help = false;
                    self.ask_over_video(text);
                    // Its answer is timed from here.
                    if let Some(t) = &mut self.talk {
                        t.turn = Some((stopped, whisper));
                    }
                    self.follow_reply();
                }
                talk::Event::OverVideo => self.hold_video(true),
                talk::Event::VideoGoesOn => self.hold_video(false),
                talk::Event::Video(ask) => self.steer_video(ask),
                talk::Event::Interrupted => {
                    if self.conversation.is_streaming() {
                        self.end_stream(true);
                    }
                    if let Some(t) = &mut self.talk {
                        t.forget_reply();
                    }
                    self.activity.record(
                        ActivityKind::Voice,
                        "You talked over Mnemo, so it stopped to listen",
                        vec![],
                    );
                }
                talk::Event::Spoke(at) => {
                    let Some((stopped, whisper)) = self.talk.as_mut().and_then(|t| t.turn.take())
                    else {
                        continue;
                    };
                    let total = at.saturating_duration_since(stopped);
                    let pause = self.talk.as_ref().map(Talk::waited).unwrap_or_default();
                    self.activity.record(
                        ActivityKind::Voice,
                        format!(
                            "Answered aloud {} after you stopped talking",
                            talk::seconds(total)
                        ),
                        vec![
                            format!("Waiting for the end of your turn: {}", talk::seconds(pause)),
                            format!("Whisper writing it down: {}", talk::seconds(whisper)),
                            format!(
                                "Claude's first sentence and the voice: {}",
                                talk::seconds(total.saturating_sub(pause + whisper))
                            ),
                        ],
                    );
                }
                talk::Event::Problem(e) => {
                    let id = self
                        .activity
                        .start(ActivityKind::Voice, "Talking with Mnemo");
                    self.activity.fail(id, e);
                }
                talk::Event::Ended(e) => self.end_talk(Some(e)),
            }
        }
        self.narrate();
        self.call_step();
        let busy = self.busy();
        // A quick check on screen is a question too: thinking time, not a missed turn.
        let checking = !busy && self.answer_target().is_some();
        if let Some(t) = &self.talk {
            t.expect_answer(checking);
        }
        if let Some(t) = &mut self.talk {
            if t.awaiting && t.following().is_none() && !t.speaking() && !busy {
                t.awaiting = false;
            }
        }
    }

    /// Follows the voice through the reply: the words under the board and the picture's
    /// step are the ones being said.
    fn narrate(&mut self) {
        let Some(t) = &mut self.talk else { return };
        let moments = t.moments();
        for m in &moments {
            match m {
                talk::Moment::Unanswered => self.offer_help = true,
                talk::Moment::Pace(pace) => {
                    if let Err(e) = self.voice.pick_pace(*pace) {
                        let id = self
                            .activity
                            .start(ActivityKind::Voice, "Save voice settings");
                        self.activity.fail(id, e);
                    }
                }
                _ => {}
            }
            if let Some((_, n)) = &mut self.narration {
                n.hear(m);
            }
        }
        let Some((msg, n)) = &mut self.narration else {
            return;
        };
        n.tick(std::time::Instant::now());
        if n.line().is_none() {
            return;
        }
        let msg = *msg;
        // Only the reply's own picture: one put back on the board keeps its own time.
        let Some(key) = board::current(self).filter(|k| k.0 == msg) else {
            return;
        };
        if let Some(chat::ReplyBlock::Scene(s)) =
            self.chat_blocks.get(key.0).and_then(|bs| bs.get(key.1))
        {
            let beats = s.beats();
            let k = self
                .narration
                .as_ref()
                .map_or(0, |(_, n)| n.beat_for(beats));
            self.hold_beat(key, k);
        }
    }

    /// Reads the reply aloud as it streams in, during a spoken conversation.
    fn follow_reply(&mut self) {
        let Some(t) = &mut self.talk else { return };
        let messages = &self.conversation.messages;
        if t.awaiting && t.following().is_none() {
            if let Some(i) = messages.len().checked_sub(1) {
                if messages[i].speaker == Speaker::Mnemo && messages[i].streaming {
                    t.read_reply(i);
                    self.narration = Some((i, Narration::new(Driver::Voice)));
                }
            }
        }
        let Some(i) = t.following() else { return };
        let Some(m) = messages.get(i) else {
            t.forget_reply();
            return;
        };
        if m.stopped {
            t.interrupt();
            t.forget_reply();
            return;
        }
        let words = chat::model_text(&m.text);
        t.follow(words, !m.streaming);
        if let Some((_, n)) = self.narration.as_mut().filter(|(at, _)| *at == i) {
            n.follow(words, !m.streaming, std::time::Instant::now());
        }
    }

    /// Puts what the learner said into the box they spoke into, after anything already
    /// typed there, for them to check before sending. A walk or check that closed while
    /// Whisper worked gets nothing.
    fn heard(&mut self, target: voice::Target, said: &str) {
        use text_editor::{Action, Edit, Motion};
        let joined = |typed: &str| {
            let typed = typed.trim_end_matches('\n');
            if typed.is_empty() || typed.ends_with(char::is_whitespace) {
                format!("{typed}{said}")
            } else {
                format!("{typed} {said}")
            }
        };
        match target {
            voice::Target::Composer => {
                self.composer.perform(Action::Move(Motion::DocumentEnd));
                let text = self.composer.text();
                let typed = text.trim_end_matches('\n');
                let added = joined(typed)[typed.len()..].to_string();
                self.composer
                    .perform(Action::Edit(Edit::Paste(Arc::new(added))));
                self.focus_after = Some(chat::COMPOSER);
            }
            voice::Target::Walk => {
                let Some(typed) = self.palace.walk_answer() else {
                    return;
                };
                let answer = joined(typed);
                self.palace.set_walk_answer(answer);
                self.focus_after = Some(palace_view::WALK_INPUT);
            }
            voice::Target::Say(m, b) => {
                let Some(chat::ReplyBlock::Say(say)) =
                    self.chat_blocks.get(m).and_then(|bs| bs.get(b))
                else {
                    return;
                };
                let say = say.clone();
                let attempt = mnemo_core::pronounce::compare(&say.phrase, said);
                self.activity.record(
                    ActivityKind::Voice,
                    format!("Said “{}” aloud", say.phrase),
                    vec![
                        format!("Whisper heard “{}”", attempt.heard),
                        attempt.summary(),
                    ],
                );
                self.says.insert((m, b), attempt);
                return;
            }
            voice::Target::Blank => {
                // Only a single word or short phrase fits a gap.
                self.blank_draft = joined(&self.blank_draft)
                    .trim_end_matches(['.', '!', '?'])
                    .to_string();
                self.focus_after = Some(chat::BLANK);
            }
        }
        let words = said.split_whitespace().count();
        self.activity.record(
            ActivityKind::Voice,
            format!(
                "Wrote down {words} spoken word{} with Whisper, on this computer",
                if words == 1 { "" } else { "s" }
            ),
            vec![],
        );
    }

    /// What the answer keys act on now, if anything: the review on the empty chat, or the
    /// open multiple-choice check in the latest reply. Both only while the chat is shown.
    pub fn answer_target(&self) -> Option<AnswerTarget> {
        if !self.chat_open || self.history_open || self.cards_open || self.editing.is_some() {
            return None;
        }
        if self.conversation.is_empty() {
            return self.review.as_ref().map(|_| AnswerTarget::Review);
        }
        let last = self.conversation.messages.last()?;
        if last.speaker != Speaker::Mnemo || last.streaming || last.stopped {
            return None;
        }
        chat::quiz_of(&last.text).map(AnswerTarget::Lesson)
    }

    /// The slash commands matching the composer, while it holds "/" and a word (also while
    /// teaching an idea back: an explanation is never a lone "/word").
    pub fn slash_entries(&self) -> Option<Vec<slash::Entry>> {
        let q = slash::query(&self.composer.text())?;
        Some(slash::matches(&slash::Ctx::of(self), &q))
    }

    /// Whether the tutor (or a research run) is still busy, so a message must wait.
    pub fn busy(&self) -> bool {
        self.conversation.is_streaming() || self.researching()
    }

    /// What the composer holds, with its mode, taking it out (and leaving the mode).
    fn take_composer(&mut self) -> Option<Queued> {
        let mut text = self.composer.text().trim().to_string();
        if text.is_empty() {
            // A photo on its own is a problem to work through.
            self.photo.as_ref()?;
            text = PHOTO_ONLY.to_string();
        }
        self.composer = text_editor::Content::new();
        let attempting = std::mem::take(&mut self.attempting);
        Some(Queued {
            text,
            teach_back: self.teach_back.take(),
            attempting,
            steps_for: self.steps_for.take(),
        })
    }

    /// Sends what the composer holds (wrapped as a teach-back or a try while in that
    /// mode). While the tutor is still answering it joins the queue instead.
    fn send_composer(&mut self) {
        self.slash_sel = 0;
        // At the monthly limit, the text stays in the composer and the API key card says
        // why.
        if self.refuse_if_capped() {
            return;
        }
        let Some(q) = self.take_composer() else {
            return;
        };
        if self.busy() || !self.outbox.is_empty() {
            self.outbox.push(q);
            // Nothing running (the queue held after a stop): send the first now.
            if !self.busy() {
                self.send_next_queued();
            }
        } else {
            self.send_queued(q);
        }
    }

    fn send_queued(&mut self, q: Queued) {
        let question = match (&q.teach_back, &q.steps_for) {
            (Some(concept), _) => mnemo_core::feedback::message(concept, &q.text),
            (None, Some(concept)) => mnemo_core::steps::message(concept, &q.text),
            (None, None) if q.attempting => chat::attempt_message(&q.text),
            (None, None) => q.text,
        };
        self.begin(question);
    }

    /// Sends the first queued message, when nothing is running.
    fn send_next_queued(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(q) = self.outbox.take_next() {
            self.send_queued(q);
        }
    }

    /// Which answer keys would do something now: how many options a digit can pick (0 for
    /// none) and whether Enter moves the review on. The composer takes only these, so any
    /// other key still types.
    pub fn live_answer_keys(&self) -> (usize, bool) {
        use mnemo_core::checks::Check;
        match (self.answer_target(), &self.review) {
            (Some(AnswerTarget::Review), Some(r)) if r.finished() || r.answered() => (0, true),
            (Some(AnswerTarget::Review), Some(r)) => match &r.check {
                Check::Choice(q) => (q.options.len(), false),
                // A memory card: Enter turns it over, then 1 to 3 mark it.
                Check::Flash(_) if r.turned => (3, false),
                Check::Flash(_) => (0, true),
                _ => (0, false),
            },
            (Some(AnswerTarget::Lesson(q)), _) => (q.options.len(), false),
            _ => (0, false),
        }
    }

    /// Acts on an answer key (`chat::answer_key`): the same messages the buttons send, so
    /// keys and clicks are recorded alike.
    fn answer_key(&mut self, key: chat::AnswerKey) {
        use chat::AnswerKey;
        use mnemo_core::checks::Check;
        match (self.answer_target(), key) {
            (Some(AnswerTarget::Review), AnswerKey::Pick(k)) => {
                if let Some(r) = &self.review {
                    match &r.check {
                        Check::Choice(q) if !r.answered() && k < q.options.len() => {
                            self.apply(Message::ReviewPick(k));
                        }
                        Check::Flash(_) if !r.answered() && r.turned => {
                            if let Some(&g) = cards::GRADES.get(k) {
                                self.apply(Message::FlashGrade(g));
                            }
                        }
                        _ => {}
                    }
                }
            }
            (Some(AnswerTarget::Review), AnswerKey::Next) => {
                if let Some(r) = &self.review {
                    if r.finished() {
                        self.apply(Message::ReviewEnd);
                    } else if r.answered() {
                        self.apply(Message::ReviewNext);
                    } else if r.check.is_flash() && !r.turned {
                        self.apply(Message::FlashShow);
                    }
                }
            }
            (Some(AnswerTarget::Review), AnswerKey::Close) => self.apply(Message::ReviewEnd),
            (Some(AnswerTarget::Lesson(q)), AnswerKey::Pick(k))
                if k < q.options.len() && !self.quiz_ruled.contains(&k) =>
            {
                let answer = q.answer_message_full(k, self.quiz_sure, self.quiz_ruled.len());
                self.apply(Message::ChatSuggest(answer));
            }
            _ => {}
        }
    }

    /// When the focus session under way started.
    pub fn focus_started(&self) -> Option<u64> {
        self.focus_session.map(|(s, _, _)| s)
    }

    /// Review reminders are switched on (the palace's bell).
    pub fn reminders_on(&self) -> bool {
        self.reminders.enabled
    }

    /// Sends a review reminder when palace objects or quick checks are due and Mnemo is in
    /// the background (at most about once a day; see `Reminders::should_send`), and logs it
    /// in Activity.
    fn remind_if_due(&mut self) {
        let now = chat_store::now_secs();
        // Nothing pulls the learner away during a focus session.
        if self.focus_session.is_some() {
            return;
        }
        let (objects, (checks, cards)) = (self.palace.due_now(), self.checks.due_kinds(now));
        if !self
            .reminders
            .should_send(objects + checks + cards, self.focused, now, local_hour())
        {
            return;
        }
        let (title, body) = Reminders::message_for(objects, checks, cards);
        let id = self.activity.start(ActivityKind::Brain, "Review reminder");
        self.activity.note(id, body.clone());
        match notify::send(&title, &body) {
            Ok(()) => self.activity.finish(id),
            Err(e) => self
                .activity
                .fail(id, format!("Couldn't show a notification: {e}")),
        }
        // Counted as sent either way, so a missing notifier isn't retried every minute.
        self.reminders.last_sent = now;
        self.save_reminders();
    }

    /// Adds what a request to Claude cost to the month.
    fn note_cost(&mut self, u: &anthropic::Usage) {
        if let Some(cost) = u.cost().filter(|c| *c > 0.0) {
            self.spending.add(&this_month(), cost);
            self.save_spending();
        }
    }

    fn save_spending(&mut self) {
        if let Err(e) = self.spending.save(&settings_dir(&self.projects_dir)) {
            self.key_error = Some(format!("Couldn't save this month's spending: {e}"));
        }
    }

    /// The monthly limit for Claude is reached and the chat would go to Claude (a local AI
    /// costs nothing, so it carries on).
    pub fn claude_capped(&self) -> bool {
        let to_claude = self
            .seat(mnemo_core::team::Ai::Chat)
            .is_some_and(|s| !s.backend.is_local());
        to_claude
            && matches!(
                self.spending.standing(&this_month()),
                mnemo_core::spend::Standing::Reached(..)
            )
    }

    /// What to say about the monthly limit for Claude, if anything.
    pub fn spend_note(&self) -> Option<String> {
        self.spending.note(&this_month())
    }

    /// Claude spending this month, in dollars.
    pub fn claude_spent_this_month(&self) -> f64 {
        self.spending.spent_in(&this_month())
    }

    /// At the limit: opens the API key card with why, and logs it once; true if refused.
    fn refuse_if_capped(&mut self) -> bool {
        if !self.claude_capped() {
            return false;
        }
        let note = self.spend_note().unwrap_or_default();
        if self.key_error.as_deref() != Some(note.as_str()) {
            self.activity.record(
                ActivityKind::Brain,
                "Not sent: monthly Claude limit reached".to_string(),
                vec![note.clone()],
            );
        }
        self.key_error = Some(note);
        self.connect_open = true;
        true
    }

    fn save_reminders(&mut self) {
        if let Err(e) = self.reminders.save(&palace_dir(&self.projects_dir)) {
            self.palace.error = Some(format!("Couldn't save the reminder setting: {e}"));
        }
    }

    fn set_project(&mut self, project: Project) {
        self.expanded.clear();
        for folder in ["notes", "models"] {
            self.expanded.insert(project.root.join(folder));
        }
        // Tabs belong to the project they were opened from.
        self.opened.clear();
        self.active = None;
        self.project = Some(project);
        if let Some(ed) = self.editor.as_mut() {
            ed.set_designs_dir(self.project.as_ref().map_or_else(
                || designs_dir(&self.projects_dir),
                |p| p.root.join("models"),
            ));
        }
        self.root_collapsed = false;
        self.creating_project = false;
        self.filter.clear();
        self.refresh_tree();
        self.tab = Tab::Files;
        self.sidebar_open = true;
    }

    fn refresh_tree(&mut self) {
        self.tree = self.project.as_ref().map(Project::tree).unwrap_or_default();
        self.source_count = self
            .project
            .as_ref()
            .map_or(0, |p| mnemo_core::sources::files(&p.root).len());
        self.projects = Project::list(&self.projects_dir);
        self.outputs.retain(|p| p.exists());
    }

    /// Top-level folders of the Files tree: every project, including the open one even if
    /// it lives outside the projects folder.
    pub fn project_roots(&self) -> Vec<Project> {
        let mut roots = self.projects.clone();
        if let Some(p) = &self.project {
            if !roots.iter().any(|r| r.root == p.root) {
                roots.push(p.clone());
            }
        }
        roots
    }

    /// True if `path` is the file in the tab that is showing.
    pub fn is_active_path(&self, path: &Path) -> bool {
        match self.active {
            Some(i) => self.opened.get(i).map(OpenedFile::path) == Some(path),
            None => self.model_path.as_deref() == Some(path),
        }
    }

    /// Outputs that belong to the open project.
    pub fn visible_outputs(&self) -> Vec<&PathBuf> {
        match &self.project {
            Some(p) => self
                .outputs
                .iter()
                .filter(|o| o.starts_with(&p.root))
                .collect(),
            None => Vec::new(),
        }
    }

    fn open_project(&mut self, dir: PathBuf) {
        match Project::open(&dir) {
            Ok(p) => {
                self.activity.record(
                    ActivityKind::File,
                    format!("Open project “{}”", p.meta.name),
                    vec![format!("Folder: {}", p.root.display())],
                );
                self.set_project(p);
            }
            Err(e) => {
                let id = self.activity.start(
                    ActivityKind::File,
                    format!("Open project {}", dir.display()),
                );
                self.activity.fail(id, e.to_string());
            }
        }
    }

    fn set_scene(&mut self, scene: Scene, path: Option<PathBuf>) {
        self.distance = scene.default_explode_distance();
        self.scene = Arc::new(scene);
        self.scene_key = viewer::next_scene_key();
        self.model_path = path;
        self.editor_shown = false;
        self.hovered = None;
        self.selected = None;
        self.part_chats.clear();
        self.engine = EngineRun::new(self.scene.mechanism.as_ref());
        self.captions.clear();
        self.sync_engine(false);
        self.reset_view();
    }

    /// Passes the engine state to the sound thread and picks the caption to show. `hold`
    /// keeps a caption up long enough to read while the engine runs on its own.
    fn sync_engine(&mut self, hold: bool) {
        let now = std::time::Instant::now();
        let run = &self.engine;
        let m = self
            .scene
            .mechanism
            .as_ref()
            .filter(|_| self.scene.can_run());
        self.sound.update(engine_sound::Params {
            mode: if m.is_some() {
                run.sound
            } else {
                SoundMode::Off
            },
            running: run.running,
            rpm: run.rpm,
            redline_rpm: m.map_or(8000.0, |m| m.redline_rpm),
            throttle: run.throttle,
            firing_deg: m.map_or_else(Vec::new, |m| m.firing_deg.clone()),
            cycle_deg: m.map_or(720.0, |m| m.cycle_deg),
            crank_deg: run.crank_deg,
            crank_at: now,
            crank_rate: run.screen_rate(),
            volume: 0.7,
        });
        let next = (run.captions && run.started)
            .then(|| {
                engine_captions::caption(&self.scene, run.follow, run.crank_deg, run.screen_rate())
            })
            .flatten();
        self.captions.offer(next, now, hold && run.running);
    }

    fn reset_view(&mut self) {
        self.yaw = DEFAULT_YAW;
        self.pitch = DEFAULT_PITCH;
        self.zoom = 1.0;
        self.explode = 0.0;
    }

    fn fallback_tab(&self) -> Tab {
        if self.project.is_some() {
            Tab::Files
        } else {
            Tab::Activity
        }
    }

    fn create_project(&mut self) {
        let name = self.new_project_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let id = self
            .activity
            .start(ActivityKind::File, format!("Create project “{name}”"));
        match Project::create(&self.projects_dir, &name) {
            Ok(project) => {
                self.activity
                    .note(id, format!("Folder: {}", project.root.display()));
                // Save the model on screen into the project, as the AI would after building it.
                let file = format!("engine{ASSEMBLY_SUFFIX}");
                let spec_path = project.root.join("models").join(&file);
                let saved = serde_json::to_vec_pretty(&templates::engine_demo())
                    .map_err(|e| e.to_string())
                    .and_then(|json| std::fs::write(&spec_path, json).map_err(|e| e.to_string()));
                match saved {
                    Ok(()) => {
                        self.activity.note(id, format!("Saved models/{file}"));
                        self.outputs.push(spec_path.clone());
                        self.model_path = Some(spec_path);
                    }
                    Err(e) => self
                        .activity
                        .note(id, format!("Could not save the model: {e}")),
                }
                self.activity.finish(id);
                self.new_project_name.clear();
                self.set_project(project);
            }
            Err(e) => self.activity.fail(id, e.to_string()),
        }
    }

    fn open_file(&mut self, path: PathBuf) {
        let Some(project) = &self.project else { return };
        // Only files inside the project can be opened from the sidebar.
        if !project.contains(&path) {
            return;
        }
        // Already open: just switch to its tab.
        if let Some(i) = self.opened.iter().position(|f| f.path() == path) {
            self.active = Some(i);
            return;
        }
        let rel = path
            .strip_prefix(&project.root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let id = self
            .activity
            .start(ActivityKind::File, format!("Open {rel}"));
        let kind = FileKind::from_path(&path);
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        match kind {
            FileKind::Model3d => match load_model(&path) {
                Ok(scene) => {
                    self.activity.note(
                        id,
                        format!(
                            "{} parts, {} triangles",
                            scene.parts.len(),
                            scene.triangle_count()
                        ),
                    );
                    self.set_scene(scene, Some(path));
                    self.active = None;
                    self.activity.finish(id);
                }
                Err(e) => self.activity.fail(id, e),
            },
            FileKind::Text
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("md")) =>
            {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let body =
                            String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_TEXT_BYTES)]);
                        self.activity
                            .note(id, format!("Markdown, {}", format_size(size)));
                        self.push_tab(OpenedFile::Markdown {
                            content: Box::new(markdown::Content::parse(&body)),
                            path,
                        });
                        self.activity.finish(id);
                    }
                    Err(e) => self.activity.fail(id, e.to_string()),
                }
            }
            FileKind::Text => match std::fs::read(&path) {
                Ok(bytes) => {
                    let body = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_TEXT_BYTES)]);
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("txt")
                        .to_ascii_lowercase();
                    let lines = highlight(&body, &ext);
                    let truncated =
                        bytes.len() > MAX_TEXT_BYTES || body.lines().count() > lines.len();
                    self.activity
                        .note(id, format!("{} lines, {}", lines.len(), format_size(size)));
                    self.push_tab(OpenedFile::Text {
                        path,
                        lines,
                        truncated,
                    });
                    self.activity.finish(id);
                }
                Err(e) => self.activity.fail(id, e.to_string()),
            },
            FileKind::Image => {
                self.push_tab(OpenedFile::Image {
                    handle: image::Handle::from_path(&path),
                    path,
                });
                self.activity.finish(id);
            }
            _ => {
                self.push_tab(OpenedFile::Other { path, kind, size });
                self.activity.finish(id);
            }
        }
    }

    fn push_tab(&mut self, file: OpenedFile) {
        // A file opens in the workspace, so show it.
        self.workspace_open = true;
        self.opened.push(file);
        self.active = Some(self.opened.len() - 1);
    }

    /// Stops a video playing in the chat (message numbers change with the chat).
    fn close_chat_player(&mut self) {
        if matches!(
            self.player.as_ref().map(|p| &p.place),
            Some(PlayerPlace::Chat(_))
        ) {
            self.player = None;
        }
    }

    fn close_tab(&mut self, i: usize) {
        if i >= self.opened.len() {
            return;
        }
        if self.player.as_ref().map(|p| &p.place)
            == Some(&PlayerPlace::File(self.opened[i].path().to_path_buf()))
        {
            self.player = None;
        }
        self.opened.remove(i);
        self.active = match self.active {
            // Closing the showing tab moves to its left neighbour, or the 3D explorer.
            Some(a) if a == i => i.checked_sub(1).or(if self.opened.is_empty() {
                None
            } else {
                Some(0)
            }),
            Some(a) if a > i => Some(a - 1),
            other => other,
        };
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // Opening the new-project form puts the cursor straight into its name field.
        let focus_name = matches!(message, Message::ToggleNewProject) && !self.creating_project;
        // A playground run happens on its own thread; its result comes back as PlayDone.
        if let Message::PlayRun(m, b) = message {
            return self.play_run(m, b);
        }
        // New chats and opening the chat put the cursor in the composer.
        let focus_search = matches!(message, Message::ToggleHistory) && !self.history_open;
        let focus_rename = matches!(message, Message::RenameStart(_));
        let focus_edit = matches!(message, Message::EditMessage(_));
        let focus_key = (matches!(message, Message::ToggleConnect) && !self.connect_open)
            || matches!(message, Message::KeyForget);
        // Each stop of a palace walk puts the cursor in the answer box.
        let focus_walk = matches!(
            message,
            Message::Palace(
                PalaceMsg::StartWalk(_)
                    | PalaceMsg::StartReview(_)
                    | PalaceMsg::WalkMissed
                    | PalaceMsg::WalkGrade(_)
            )
        );
        let focus_video_key = matches!(message, Message::VideoConnect(i) if self.video_connect != Some(i))
            || matches!(message, Message::VideoKeyForget);
        let focus_composer = matches!(
            message,
            Message::ChatNew
                | Message::OpenChat(_)
                | Message::TeachBack(_)
                | Message::StepsStart(_)
                | Message::StepsFix(..)
                | Message::AttemptFirst
                | Message::QueueEdit(_)
        ) || (matches!(message, Message::ToggleChat) && !self.chat_open);
        // Plotting a function keeps the cursor in the graph's box, for the next one.
        let focus_plot = match message {
            Message::PlotAdd(m, b) => Some(graph::input_id(m, b)),
            // A box just drawn on a picture: type what it hides straight away.
            Message::Occlude(occlude::Msg::Add(_)) => self
                .occlude
                .as_ref()
                .filter(|ed| ed.boxes.len() < mnemo_core::flash::MAX_COVERS)
                .map(|ed| occlude::label_id(ed.boxes.len())),
            _ => None,
        };
        let before = self.open_places();
        self.apply(message);
        self.settle(before);
        if let Some(id) = focus_plot {
            return iced::widget::operation::focus(id);
        }
        if let Some(id) = self.focus_after.take() {
            return iced::widget::operation::focus(id);
        }
        if focus_search {
            iced::widget::operation::focus(chat::SEARCH)
        } else if focus_rename {
            iced::widget::operation::focus(chat::RENAME)
        } else if focus_edit {
            iced::widget::operation::focus(chat::EDIT)
        } else if focus_key {
            iced::widget::operation::focus(chat::KEY)
        } else if focus_video_key {
            iced::widget::operation::focus(chat::VIDEO_KEY)
        } else if focus_name {
            iced::widget::operation::focus(sidebar::NEW_PROJECT_INPUT)
        } else if focus_walk && self.palace.walk.is_some() {
            iced::widget::operation::focus(palace_view::WALK_INPUT)
        } else if focus_composer {
            iced::widget::operation::focus(chat::COMPOSER)
        } else {
            Task::none()
        }
    }

    /// What is open, to tell after a message what it opened.
    fn open_places(&self) -> Places {
        Places {
            workspace: self.workspace_open.then_some((
                self.active,
                self.palace_shown,
                self.editor_shown,
            )),
            page: board::stage(self),
            reviewing: self.review.is_some(),
            drawer: self.sidebar_open.then_some(self.tab),
            chats: self.history_open,
            picture: board::current(self),
        }
    }

    /// The board shows one thing, and there is one drawer: whatever the last message
    /// opened closes what was there. Kept in one place, since many paths open them.
    fn settle(&mut self, before: Places) {
        let now = self.open_places();
        if now.workspace.is_some() && now.workspace != before.workspace {
            self.cards_open = false;
            self.map_open = false;
            self.occlude = None;
        } else if self.workspace_open
            && ((now.page != before.page && now.page != board::Stage::Workspace)
                || (now.reviewing && !before.reviewing))
        {
            self.close_workspace();
        }
        if now.chats && !before.chats {
            self.sidebar_open = false;
        } else if now.drawer.is_some() && now.drawer != before.drawer {
            self.history_open = false;
        }
        // A drawing belongs to the picture under it.
        if now.picture != before.picture {
            self.sketch.new_board(board::ASPECT);
        }
        // A model the tutor made is set up the first time it is on the board.
        let blocks = &self.chat_blocks;
        self.models.retain(|k, view| {
            matches!(
                blocks.get(k.0).and_then(|bs| bs.get(k.1)),
                Some(chat::ReplyBlock::Model(m)) if m.title == view.model().title
            )
        });
        if let Some(k) = now.picture {
            if let Some(chat::ReplyBlock::Model(m)) =
                self.chat_blocks.get(k.0).and_then(|bs| bs.get(k.1))
            {
                self.models.entry(k).or_insert_with(|| ModelView::new(m));
            }
        }
        // Mnemo's opening question needs the conversation's composer back.
        if self.conversation.is_empty() && board::stage(self) == board::Stage::Lesson {
            self.chat_open = true;
        }
    }

    /// Takes the 3D model, palace or file off the board. Nothing keeps running out of sight.
    fn close_workspace(&mut self) {
        self.workspace_open = false;
        if self.engine.running {
            // Paused the usual way, so Activity records it.
            self.apply(Message::EngineToggle);
        }
    }

    /// Sends what was drawn on the board, over its picture, with what is typed (or a plain
    /// "look at this"). It breaks in on a reply under way, like speaking would.
    fn send_drawing(&mut self) {
        let shapes = board::shapes(self);
        let under = match &shapes {
            Some(s) => sketch::Background::Shapes(s),
            None => sketch::Background::Night,
        };
        let dir = self.chats_dir.join("drawings");
        let kept = self
            .sketch
            .to_png(under, iced::Size::new(1120.0, 700.0))
            .and_then(|png| {
                let to = unused_name(&dir, "drawing.png");
                std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::write(&to, png))
                    .map(|_| to)
                    .map_err(|e| e.to_string())
            });
        match kept {
            Ok(path) => {
                self.photo = Some(path);
                self.drawing_sent = true;
                let _ = self.sketch.update(sketch::Msg::Close);
                if self.conversation.is_streaming() {
                    self.end_stream(true);
                }
                if self.composer.text().trim().is_empty() {
                    self.begin(board::ABOUT_DRAWING.to_string());
                } else {
                    self.send_composer();
                }
            }
            Err(e) => {
                let id = self
                    .activity
                    .start(ActivityKind::File, "Send your drawing to Mnemo");
                self.activity.fail(id, e);
            }
        }
    }

    /// The 3D model is on the board.
    pub fn model_on_board(&self) -> bool {
        self.workspace_open && self.active.is_none() && !self.palace_shown && !self.editor_shown
    }

    fn apply(&mut self, message: Message) {
        match message {
            Message::RailLearn => {
                self.close_workspace();
                self.cards_open = false;
                self.map_open = false;
                self.occlude = None;
                self.history_open = false;
                self.sidebar_open = false;
                self.chat_open = true;
            }
            Message::RailCards => {
                if !self.cards_open {
                    self.apply(Message::ToggleCards);
                }
            }
            Message::RailMap => {
                if !self.map_open {
                    self.apply(Message::ToggleMap);
                }
            }
            Message::RailDrawer(tab) => {
                if self.sidebar_open && !self.history_open && self.tab == tab {
                    self.sidebar_open = false;
                } else {
                    self.apply(Message::SetTab(tab));
                    self.history_open = false;
                }
            }
            Message::BoardShow(m, b) => {
                self.apply(Message::RailLearn);
                self.close_chat_player();
                self.board_pick = Some((m, b));
                self.anim_last = None;
            }
            Message::BoardBeat(m, b, k) => {
                self.hold_beat((m, b), k);
                self.show_beat((m, b));
            }
            Message::PointAt(thing) => {
                self.pointed_at = (!thing.is_empty()).then_some(thing);
            }
            Message::AskAbout(question) => {
                self.pointed_at = None;
                self.apply(Message::ChatSuggest(question));
            }
            Message::Model(m) => {
                let asked = board::current(self)
                    .and_then(|k| self.models.get_mut(&k))
                    .and_then(|v| v.update(m));
                if let Some(model_view::Event::Ask { name, .. }) = asked {
                    self.apply(Message::ChatSuggest(format!(
                        "Tell me more about the {} in this model.",
                        name.to_lowercase()
                    )));
                }
            }
            Message::Sketch(m) => {
                // The picture holds still while it is drawn on.
                if matches!(m, sketch::Msg::Open) {
                    if let Some(k) = board::current(self) {
                        self.anim_clocks.entry(k).or_default().paused = true;
                    }
                }
                if self.sketch.update(m) {
                    self.send_drawing();
                }
            }
            Message::ComposerMore => self.composer_more = !self.composer_more,
            Message::Viewer(m) => match m {
                ViewerMessage::Orbit(d) => {
                    self.yaw -= d.x * 0.008;
                    self.pitch = (self.pitch + d.y * 0.008).clamp(-1.4, 1.4);
                }
                ViewerMessage::ExplodeBy(d) => self.explode = (self.explode + d).clamp(0.0, 1.0),
                ViewerMessage::ZoomBy(f) => self.zoom = (self.zoom * f).clamp(0.15, 4.0),
                ViewerMessage::Hover(h) | ViewerMessage::HoverAt(h, _) => self.hovered = h,
                ViewerMessage::Select(s) => {
                    self.selected = s;
                    self.draft.clear();
                    if s.is_some() {
                        self.tab = Tab::Part;
                        self.sidebar_open = true;
                    } else if self.tab == Tab::Part {
                        self.tab = self.fallback_tab();
                    }
                }
            },
            Message::SetExplode(v) => self.explode = v.clamp(0.0, 1.0),
            Message::ResetView => self.reset_view(),
            Message::EngineToggle => {
                self.engine.toggle();
                self.sync_engine(false);
                let (what, verb) = (self.scene.name.clone(), self.engine.running);
                self.activity.record(
                    ActivityKind::Model,
                    format!(
                        "{} the {}",
                        if verb { "Run" } else { "Pause" },
                        what.to_lowercase()
                    ),
                    vec![format!(
                        "{:.0} rpm, throttle {:.0}%, {}",
                        self.engine.rpm,
                        self.engine.throttle * 100.0,
                        self.engine.speed
                    )],
                );
            }
            Message::EngineStep(deg) => {
                self.engine.step(deg);
                self.sync_engine(false);
            }
            Message::PalaceFrame(now) => self.palace.frame(now),
            Message::DueTick => self.remind_if_due(),
            Message::WindowFocus(f) => self.focused = f,
            Message::FileDropped(p) => self.file_dropped(p),
            Message::PhotoClear => self.photo = None,
            Message::PlotSlide(m, b, k, v) => {
                let Some(plot) = self.plot_at(m, b) else {
                    return;
                };
                let start: Vec<f64> = plot.sliders.iter().map(|s| s.value).collect();
                let state = self.plots.entry((m, b)).or_default();
                if state.values.len() < start.len() {
                    state.values = start;
                }
                if let Some(slot) = state.values.get_mut(k) {
                    *slot = v;
                }
            }
            Message::PlotDraft(m, b, s) => {
                let state = self.plots.entry((m, b)).or_default();
                state.draft = s;
                state.error = None;
            }
            Message::PlotAdd(m, b) => self.plot_add(m, b),
            Message::PlotRemove(m, b, k) => {
                if let Some(mut plot) = self.plot_at(m, b) {
                    if k < plot.curves.len() {
                        plot.curves.remove(k);
                        self.plot_save(m, b, &plot);
                    }
                }
            }
            Message::GraphOpen => self.graph_open(),
            Message::IdeaPage(name) => self.idea_page(&name),
            Message::ToggleMap => {
                self.occlude = None;
                self.map_open = !self.map_open;
                self.map_pick = None;
                if self.map_open {
                    self.history_open = false;
                    self.cards_open = false;
                    self.chat_open = true;
                }
            }
            Message::Occlude(m) => self.occlude(m),
            Message::PlayRun(..) => {}
            Message::PlayDone(m, b, run) => {
                let state = self.plays.entry((m, b)).or_default();
                state.running = false;
                state.run = Some(run);
            }
            Message::PlayEditStart(m, b) => {
                if let Some(code) = self.play_code(m, b) {
                    self.plays.entry((m, b)).or_default().editor =
                        Some(text_editor::Content::with_text(&code));
                }
            }
            Message::PlayEdit(m, b, action) => {
                if let Some(e) = self.plays.get_mut(&(m, b)).and_then(|s| s.editor.as_mut()) {
                    e.perform(action);
                }
            }
            Message::PlayAsk(m, b) => {
                let ask = self.play_code(m, b).zip(
                    self.plays
                        .get(&(m, b))
                        .and_then(|s| s.run.as_ref())
                        .cloned(),
                );
                if let Some((code, run)) = ask {
                    self.apply(Message::ChatSuggest(mnemo_core::playground::ask_about(
                        &code, &run,
                    )));
                }
            }
            Message::PlaygroundOpen => self.playground_open(),
            Message::RecapPlay(m, b) => self.recap_play(m, b),
            Message::RecapStop => self.recap = None,
            Message::RecapTick => {
                if self.recap.as_ref().is_some_and(|(_, _, p)| p.done()) {
                    if let Some((_, _, p)) = self.recap.take() {
                        self.recap_note = p.error();
                    }
                }
            }
            Message::RoleplaySetup => {
                self.roleplay_setup = match self.roleplay_setup {
                    Some(_) => None,
                    None => Some(String::new()),
                };
            }
            Message::RoleplayWho(v) => self.roleplay_setup = Some(v),
            Message::RoleplayStart(who) => {
                let who = who
                    .or_else(|| self.roleplay_setup.clone())
                    .unwrap_or_default();
                let Some(who) = mnemo_core::roleplay::tidy(&who) else {
                    return;
                };
                if self.conversation.is_streaming() {
                    return;
                }
                self.roleplay_setup = None;
                if !self.conversation.messages.is_empty() {
                    self.apply(Message::ChatNew);
                }
                // `ask` reads who to play from the message itself.
                self.apply(Message::ChatSuggest(mnemo_core::roleplay::request(&who)));
            }
            Message::RoleplayEnd => {
                self.apply(Message::ChatSuggest(mnemo_core::roleplay::END.to_string()))
            }
            Message::RoleplayCancel => self.roleplay = None,
            Message::MapSubject(s) => {
                self.map_subject = s;
                self.map_pick = None;
            }
            Message::MapPick(name) => self.map_pick = name,
            Message::MapAsk(name) => {
                self.map_open = false;
                self.map_pick = None;
                self.apply(Message::ChatNew);
                self.apply(Message::ChatSuggest(format!("Tell me about “{name}”.")));
            }
            Message::ShortcutsToggle => {
                if self.search_all.is_some() {
                    // Esc closes the search first.
                    self.search_all = None;
                } else {
                    self.shortcuts_open = !self.shortcuts_open;
                }
            }
            Message::SearchOpen => {
                self.shortcuts_open = false;
                self.chat_history = chat_store::list(&self.chats_dir);
                self.search_all = Some(String::new());
                self.search_hits.clear();
                self.focus_after = Some(shortcuts::SEARCH_ALL);
            }
            Message::SearchAll(q) => {
                self.search_hits = mnemo_core::search::all(
                    &q,
                    &self.chat_history,
                    self.project.as_ref().map(|p| p.root.as_path()),
                    &self.checks,
                    &self.papers,
                    &self.palace.palace,
                );
                self.search_all = Some(q);
            }
            Message::SearchClose => self.search_all = None,
            Message::SearchPick(i) => {
                use mnemo_core::search::Hit;
                let Some(hit) = self.search_hits.get(i).cloned() else {
                    return;
                };
                self.search_all = None;
                match hit {
                    Hit::Chat { id, .. } | Hit::Paper { chat: Some(id), .. } => {
                        self.leave_review();
                        self.chat_open = true;
                        self.history_open = false;
                        self.cards_open = false;
                        self.open_chat(&id);
                    }
                    Hit::Paper { chat: None, .. } => {}
                    Hit::Note { path, .. } => {
                        self.workspace_open = true;
                        self.open_file(path);
                    }
                    Hit::Card { .. } => {
                        self.chat_open = true;
                        self.history_open = false;
                        self.cards_open = true;
                    }
                    Hit::Palace { .. } => self.apply(Message::ShowPalace),
                }
            }
            Message::FocusToggle => {
                let now = chat_store::now_secs();
                match self.focus_session.take() {
                    Some((started, id, _)) => {
                        self.activity.note(
                            id,
                            format!(
                                "Stopped after {} min",
                                now.saturating_sub(started).div_ceil(60)
                            ),
                        );
                        self.activity.finish(id);
                    }
                    None => {
                        let id = self.activity.start(
                            ActivityKind::Brain,
                            format!(
                                "Focus session: {} min, then a {}-minute break",
                                mnemo_core::focus::WORK / 60,
                                mnemo_core::focus::BREAK / 60
                            ),
                        );
                        self.activity
                            .note(id, "Review reminders wait until it's over");
                        self.focus_session = Some((now, id, false));
                    }
                }
            }
            Message::FocusTick => self.focus_tick(),
            Message::PaletteOpen => {
                self.shortcuts_open = false;
                self.chat_open = true;
                self.composer = text_editor::Content::with_text("/");
                self.composer
                    .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                self.slash_sel = 0;
                self.focus_after = Some(chat::COMPOSER);
            }
            Message::SourcesToggle => {
                self.use_sources = !self.use_sources;
                self.activity.record(
                    ActivityKind::Brain,
                    if self.use_sources {
                        "Teaching from your sources".to_string()
                    } else {
                        "Not teaching from your sources".to_string()
                    },
                    Vec::new(),
                );
            }
            Message::ToggleReminders => {
                self.reminders.enabled = !self.reminders.enabled;
                self.save_reminders();
            }
            Message::StreakToggle => {
                self.reminders.streak = !self.reminders.streak;
                self.save_reminders();
            }
            Message::Schedule(s) => {
                self.checks.schedule = s;
                self.activity.record(
                    ActivityKind::File,
                    match s {
                        mnemo_core::fsrs::Schedule::Fixed => "Reviews: fixed gaps".to_string(),
                        mnemo_core::fsrs::Schedule::Fsrs { retention } => {
                            format!("Reviews: FSRS, aiming for {:.0}%", retention * 100.0)
                        }
                    },
                    Vec::new(),
                );
                self.save_checks();
            }
            Message::TextSize(s) => {
                self.display.text = s;
                self.save_display();
            }
            Message::TextStep(bigger) => {
                self.display.text = self.display.text.step(bigger);
                self.save_display();
            }
            Message::Motion(m) => {
                self.display.motion = m;
                self.palace.reduce_motion = self.reduce_motion();
                self.save_display();
            }
            Message::CharacterPick(c) => {
                if let Some(p) = &mut self.project {
                    p.meta.character = c;
                    self.save_character();
                }
            }
            Message::CharacterVoice(v) => {
                if let Some(p) = &mut self.project {
                    p.meta.voice = v.and_then(|v| {
                        serde_json::to_value(v)
                            .ok()
                            .and_then(|j| j.as_str().map(str::to_string))
                    });
                    self.save_character();
                }
            }
            Message::SetGoal(days) => {
                self.reminders.goal = days.clamp(1, mnemo_core::rhythm::DAYS as u8);
                self.save_reminders();
            }
            Message::SetReminderTime(label) => {
                if let Some((_, hour)) = mnemo_core::reminders::TIMES
                    .iter()
                    .find(|(l, _)| *l == label)
                {
                    self.reminders.hour = *hour;
                    self.save_reminders();
                }
            }
            Message::AnimFrame(now) => {
                let dt = self
                    .anim_last
                    .map(|last| now.saturating_duration_since(last).as_secs_f32().min(0.25))
                    .unwrap_or(0.0);
                self.anim_last = Some(now);
                let fresh = self.fresh_clock();
                for key in self.animation_keys() {
                    let clock = self.anim_clocks.entry(key).or_insert(fresh);
                    if clock.paused {
                        continue;
                    }
                    match &mut self.beat {
                        Some(b) if b.key == key => {
                            b.secs += dt;
                            self.show_beat(key);
                        }
                        _ => clock.t += dt,
                    }
                }
            }
            Message::AnimToggle(m, b) => {
                let fresh = self.fresh_clock();
                let clock = self.anim_clocks.entry((m, b)).or_insert(fresh);
                clock.paused = !clock.paused;
                self.anim_last = None;
            }
            Message::AnimReveal(m, b) => {
                self.revealed.insert((m, b));
                let fresh = self.fresh_clock();
                self.anim_clocks.insert((m, b), fresh);
            }
            Message::AnimRestart(m, b) => {
                self.beat = None;
                self.anim_clocks.insert((m, b), chat::AnimClock::default());
                self.anim_last = None;
            }
            Message::EngineFrame(now) => {
                self.engine.advance(now);
                self.sync_engine(true);
            }
            Message::SetRpm(v) => {
                self.engine.rpm = v;
                self.sync_engine(false);
            }
            Message::SetThrottle(v) => {
                self.engine.throttle = v.clamp(0.0, 1.0);
                self.sync_engine(false);
            }
            Message::SetEngineSpeed(s) => {
                self.engine.speed = s;
                self.sync_engine(false);
            }
            Message::ToggleCutaway => self.engine.cutaway = !self.engine.cutaway,
            Message::ToggleStrokeColours => {
                self.engine.stroke_colours = !self.engine.stroke_colours
            }
            Message::ToggleCaptions => {
                self.engine.captions = !self.engine.captions;
                self.sync_engine(false);
            }
            Message::FollowCylinder(n) => {
                self.engine.follow = n;
                self.sync_engine(false);
            }
            Message::SetSound(mode) => {
                self.engine.sound = mode;
                self.sync_engine(false);
            }
            Message::ClearSelection => {
                self.selected = None;
                if self.tab == Tab::Part {
                    self.tab = self.fallback_tab();
                }
            }
            Message::ChatInput(s) => self.draft = s,
            Message::ChatSend => self.send_part_chat(),
            Message::SetTab(t) => {
                self.tab = t;
                self.sidebar_open = true;
            }
            Message::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            Message::ProjectNameInput(s) => self.new_project_name = s,
            Message::ToggleNewProject => {
                self.creating_project = !self.creating_project;
                self.tab = Tab::Files;
                self.sidebar_open = true;
            }
            Message::CreateProject => self.create_project(),
            Message::OpenProject(p) => self.open_project(p),
            Message::ToggleRoot => self.root_collapsed = !self.root_collapsed,
            Message::FilterInput(s) => self.filter = s,
            Message::CollapseAll => self.expanded.clear(),
            Message::Tick => self.refresh_tree(),
            Message::ToggleDir(p) => {
                if !self.expanded.remove(&p) {
                    self.expanded.insert(p);
                }
            }
            Message::OpenFile(p) => self.open_file(p),
            Message::ShowModel => {
                self.workspace_open = true;
                self.active = None;
                self.editor_shown = false;
                self.palace_shown = false;
            }
            Message::ShowPalace => {
                self.workspace_open = true;
                self.active = None;
                self.editor_shown = false;
                self.palace_shown = true;
            }
            Message::Palace(m) => {
                if matches!(m, PalaceMsg::WalkReveal) {
                    self.mark_answer();
                }
                if let Some(r) = self.palace.update(m) {
                    let mut lines = vec![format!("{} of {} remembered", r.remembered, r.total)];
                    if r.half > 0 {
                        lines.push(format!("{} half remembered", r.half));
                    }
                    if !r.missed.is_empty() {
                        lines.push(format!("Missed: {}", r.missed.join(", ")));
                    }
                    self.activity
                        .record(ActivityKind::Brain, r.title.clone(), lines);
                }
            }
            Message::OpenPalaceItem(topic, title) => {
                self.apply(Message::ShowPalace);
                self.palace.update(PalaceMsg::EndWalk);
                let at = self
                    .palace
                    .palace
                    .locate(self.chat_id.as_deref(), &topic, &title);
                if let Some((h, i)) = at {
                    self.palace.open_item(h, i);
                }
            }
            Message::CloseEditor => {
                // The design is kept; opening the editor again brings it back.
                self.editor_open = false;
                self.editor_shown = false;
            }
            Message::ShowEditor => {
                self.workspace_open = true;
                self.active = None;
                self.palace_shown = false;
                self.editor_shown = true;
                self.editor_open = true;
                if self.editor.is_none() {
                    let designs = self.project.as_ref().map_or_else(
                        || designs_dir(&self.projects_dir),
                        |p| p.root.join("models"),
                    );
                    let ed = Editor::new(parts_dir(&self.projects_dir), designs);
                    self.activity.record(
                        ActivityKind::Model,
                        "Open the engine editor",
                        vec![format!("{} parts in the library", ed.library.len())],
                    );
                    self.editor = Some(ed);
                }
            }
            Message::Editor(m) => {
                let Some(ed) = self.editor.as_mut() else {
                    return;
                };
                match ed.update(m) {
                    editor::Effect::None => {}
                    editor::Effect::Explore(spec) => {
                        let scene = Scene::from_spec(&spec);
                        self.activity.record(
                            ActivityKind::Model,
                            format!("Showing “{}” from the editor", spec.name),
                            vec![format!(
                                "{} parts, {} triangles",
                                scene.parts.len(),
                                scene.triangle_count()
                            )],
                        );
                        self.set_scene(scene, None);
                        self.active = None;
                    }
                    editor::Effect::Wrote(path, what) => {
                        self.activity.record(
                            ActivityKind::File,
                            what,
                            vec![format!("Wrote {}", path.display())],
                        );
                        self.outputs.push(path);
                        self.refresh_tree();
                    }
                }
            }
            Message::ActivateTab(i) => {
                if i < self.opened.len() {
                    self.active = Some(i);
                }
            }
            Message::CloseTab(i) => self.close_tab(i),
            Message::OpenExternally(p) => {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                let id = self.activity.start(
                    ActivityKind::File,
                    format!("Open {} in the default app", p.display()),
                );
                match std::process::Command::new(opener).arg(&p).spawn() {
                    Ok(_) => self.activity.finish(id),
                    Err(e) => self.activity.fail(id, e.to_string()),
                }
            }
            Message::ToggleActivity(id) => {
                if !self.expanded_activity.remove(&id) {
                    self.expanded_activity.insert(id);
                }
            }
            Message::ToggleGroup(g) => {
                if !self.open_groups.remove(&g) {
                    self.open_groups.insert(g);
                }
            }
            Message::ToggleChat => self.chat_open = !self.chat_open,
            Message::ChatAction(action) => {
                if action.is_edit() {
                    self.slash_sel = 0;
                }
                self.composer.perform(action);
            }
            Message::SlashMove(by) => {
                let n = self.slash_entries().map_or(0, |e| slash::runnable(&e));
                if n > 0 {
                    self.slash_sel = (self.slash_sel as i32 + by).rem_euclid(n as i32) as usize;
                }
            }
            Message::SlashRun => match self.slash_entries() {
                // Not a command after all ("/etc"): send it as it is.
                Some(entries) if entries.is_empty() => self.send_composer(),
                Some(entries) => {
                    let n = slash::runnable(&entries);
                    if n > 0 {
                        let run = entries[self.slash_sel.min(n - 1)].run.clone();
                        if let Ok(m) = run {
                            self.apply(Message::Slash(Box::new(m)));
                        }
                    }
                }
                None => self.send_composer(),
            },
            Message::SlashClose => {
                self.composer = text_editor::Content::new();
                self.slash_sel = 0;
            }
            Message::Slash(m) => {
                // A command leaves teach-back mode (`/teach` enters it again).
                self.composer = text_editor::Content::new();
                self.slash_sel = 0;
                self.teach_back = None;
                self.attempting = false;
                self.steps_for = None;
                self.apply(*m);
            }
            Message::ChatSubmit => {
                // "/hint" sent with the button runs the command, as Enter does.
                if self.slash_entries().is_some() {
                    self.apply(Message::SlashRun);
                } else {
                    self.send_composer();
                }
            }
            Message::TeachBack(concept) => {
                self.attempting = false;
                self.steps_for = None;
                self.teach_back = Some(concept);
            }
            Message::StepsStart(concept) => {
                self.teach_back = None;
                self.attempting = false;
                self.steps_for = Some(concept);
            }
            Message::StepsFix(concept, kept) => {
                self.teach_back = None;
                self.attempting = false;
                self.steps_for = Some(concept);
                self.composer = text_editor::Content::with_text(&kept);
                self.composer
                    .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            }
            Message::StepsCancel => self.steps_for = None,
            Message::TeachBackCancel => self.teach_back = None,
            Message::AttemptFirst => {
                self.teach_back = None;
                self.steps_for = None;
                self.attempting = true;
            }
            Message::AttemptCancel => self.attempting = false,
            Message::AttemptCantStart => {
                if !self.conversation.is_streaming() {
                    self.ask(chat::CANT_START.into());
                }
            }
            Message::TeachOfferClose(concept) => self.teach_offer_closed.push(concept),
            Message::QuizSure(s) => {
                self.quiz_sure = (self.quiz_sure != Some(s)).then_some(s);
            }
            Message::DiagnosePick(k, pick) => {
                if self.diagnose_picks.len() <= k {
                    self.diagnose_picks.resize(k + 1, None);
                }
                self.diagnose_picks[k] = Some(pick);
            }
            Message::BlankInput(s) => self.blank_draft = s,
            Message::BlankSubmit => {
                let typed = std::mem::take(&mut self.blank_draft);
                if !typed.trim().is_empty() {
                    self.apply(Message::ChatSuggest(
                        mnemo_core::blank::Blank::answer_message(&typed, self.check_hint),
                    ));
                }
            }
            Message::QuizRuleOut => {
                let seed = chat_store::now_secs();
                if let Some(k) = self
                    .conversation
                    .messages
                    .last()
                    .filter(|m| m.speaker == Speaker::Mnemo && !m.streaming)
                    .and_then(|m| chat::quiz_of(&m.text))
                    .and_then(|q| q.rule_out(&self.quiz_ruled, seed))
                {
                    self.quiz_ruled.push(k);
                }
            }
            Message::OrderPlace(k) => {
                if !self.order_draft.contains(&k) {
                    self.order_draft.push(k);
                }
            }
            Message::OrderTakeBack(at) => {
                if at < self.order_draft.len() {
                    self.order_draft.remove(at);
                }
            }
            Message::OrderSubmit => {
                let answer = self
                    .conversation
                    .messages
                    .last()
                    .filter(|m| m.speaker == Speaker::Mnemo)
                    .and_then(|m| chat::order_of(&m.text))
                    .filter(|o| o.steps.len() == self.order_draft.len())
                    .map(|o| o.answer_message(&self.order_draft, self.check_hint));
                if let Some(answer) = answer {
                    self.order_draft.clear();
                    self.apply(Message::ChatSuggest(answer));
                }
            }
            Message::BlankHint => self.check_hint = true,
            Message::ToggleIdeaHistory(name) => {
                self.idea_open = (self.idea_open.as_ref() != Some(&name)).then_some(name);
            }
            Message::ToggleSubject(subject) => {
                let k = subject.to_lowercase();
                match self.subjects_closed.iter().position(|s| *s == k) {
                    Some(i) => {
                        self.subjects_closed.remove(i);
                    }
                    None => self.subjects_closed.push(k),
                }
            }
            Message::OrderHint => {
                self.check_hint = true;
                self.order_draft.retain(|&k| k != 0);
                self.order_draft.insert(0, 0);
            }
            Message::ReviewOrder => {
                if let Some(r) = &mut self.review {
                    if let mnemo_core::checks::Check::Order(o) = &r.check {
                        if !r.answered() && o.steps.len() == self.order_draft.len() {
                            r.hinted = self.check_hint;
                            r.ordered = Some(std::mem::take(&mut self.order_draft));
                            self.review_answered();
                        }
                    }
                }
            }
            Message::ReviewStart => {
                let now = mnemo_core::chat_store::now_secs();
                let queue = self.checks.due(now, mnemo_core::checks::REVIEW_LIMIT);
                self.start_review(queue, now);
            }
            Message::ReviewPack(pack) => {
                let now = mnemo_core::chat_store::now_secs();
                let queue = self
                    .checks
                    .due_in_pack(&pack, now, mnemo_core::checks::REVIEW_LIMIT);
                self.start_review(queue, now);
            }
            Message::CardMore(i) => {
                let request = match self.checks.cards.get(i).map(|c| &c.check) {
                    Some(mnemo_core::checks::Check::Flash(f)) => mnemo_core::flash::more_like(f),
                    _ => return,
                };
                if !self.conversation.is_streaming() {
                    if !self.conversation.is_empty() {
                        self.apply(Message::ChatNew);
                    }
                    self.ask(request);
                }
            }
            Message::CardTab(tab) => {
                if !self.cards_open {
                    self.apply(Message::ToggleCards);
                }
                self.card_tab = tab;
                self.card_form = Default::default();
            }
            Message::SharePack(pack) => self.share_pack(&pack),
            Message::MatchStart(pack) => {
                let now = chat_store::now_secs();
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(now);
                self.match_round =
                    mnemo_core::matching::Round::new(&self.checks, pack.as_deref(), now, seed);
                self.cards_open = true;
                self.history_open = false;
            }
            Message::MatchPick(side, pair) => {
                let now = chat_store::now_secs();
                if let Some(r) = &mut self.match_round {
                    let done = r.finished.is_some();
                    r.pick(side, pair, now);
                    if !done && r.finished.is_some() {
                        let result = r.result();
                        let pack = r.pack.clone().unwrap_or_else(|| "every pack".into());
                        self.activity.record(
                            ActivityKind::Thinking,
                            format!("Quick match: {pack}"),
                            vec![
                                result,
                                "A warm-up: the cards' reviews are unchanged".to_string(),
                            ],
                        );
                    }
                }
            }
            Message::MatchClose => self.match_round = None,
            Message::MatchTick => {}
            Message::AnkiExport(pack) => self.share_pack_as(&pack, true),
            Message::Handout => {
                let title = self.conversation.title();
                let text = handout::lesson(&title, &self.conversation.messages);
                let name = format!("handouts/{}", handout::file_name(&title));
                self.save_note(&name, &text, format!("Saved a handout of “{title}”"));
            }
            Message::ProgressReport => {
                let now = chat_store::now_secs();
                let text = handout::progress(&self.concepts, &self.checks, now);
                let name = format!(
                    "reports/learning-report-{}.md",
                    mnemo_core::plan::date_words(now)
                );
                self.save_note(&name, &text, "Saved a learning report".to_string());
            }
            Message::CardPack(pack) => {
                self.card_pack = pack;
                self.card_form = Default::default();
            }
            Message::ReviewPick(k) => {
                if let Some(r) = &mut self.review {
                    if !r.answered() {
                        r.sure = self.quiz_sure;
                        r.picked = Some(k);
                        self.review_answered();
                    }
                }
            }
            Message::UnreadableSeen => self.unreadable.clear(),
            Message::FlashHint => {
                if let Some(r) = &mut self.review {
                    if r.check.is_flash() && !r.answered() {
                        r.hinted = true;
                    }
                }
            }
            Message::FlashShow => {
                if let Some(r) = &mut self.review {
                    if r.check.is_flash() && !r.answered() {
                        r.turned = true;
                        // The answer is on screen: a quick check on the idea soon after
                        // shows what is still in mind, not what was learnt.
                        let idea = r
                            .card()
                            .and_then(|i| self.checks.cards.get(i))
                            .map(|c| c.concept.clone())
                            .unwrap_or_default();
                        self.concepts.explained(&idea, chat_store::now_secs());
                        self.save_concepts();
                    }
                }
            }
            Message::FlashGrade(grade) => {
                let mut marked = false;
                if let Some(r) = &mut self.review {
                    if r.check.is_flash() && r.turned && !r.answered() {
                        r.grade = Some(grade);
                        marked = true;
                    }
                }
                if marked {
                    self.review_answered();
                    // A card that was remembered needs no second look: straight on. A
                    // missed one stays, with its answer and what to do about it.
                    if grade != mnemo_core::palace::Grade::Missed {
                        self.apply(Message::ReviewNext);
                    }
                }
            }
            Message::ToggleCards => {
                self.map_open = false;
                self.occlude = None;
                self.cards_open = !self.cards_open;
                self.history_open = false;
                self.card_form = Default::default();
                if self.cards_open {
                    // Cards are edited and deleted here, which a review under way would
                    // lose track of.
                    self.leave_review();
                }
            }
            Message::Card(m) => self.card_form_update(m),
            Message::ReviewDontKnow => {
                if let Some(r) = &mut self.review {
                    if !r.answered() {
                        r.dont_know = true;
                        self.review_answered();
                    }
                }
            }
            Message::ReviewFill(know) => {
                if let Some(r) = &mut self.review {
                    let typed = std::mem::take(&mut self.blank_draft);
                    let typed = typed.trim();
                    if !r.answered() && (!know || !typed.is_empty()) {
                        r.hinted = self.check_hint;
                        r.typed = Some(know.then(|| typed.to_string()));
                        self.review_answered();
                    }
                }
            }
            Message::ReviewNext => {
                if let Some(r) = &mut self.review {
                    r.next(&self.checks, mnemo_core::chat_store::now_secs());
                    self.quiz_sure = None;
                    self.blank_draft.clear();
                    self.check_hint = false;
                    self.order_draft.clear();
                    if r.finished() {
                        let (title, detail) = review_summary(r, r.first);
                        self.activity.record(ActivityKind::Brain, title, detail);
                    }
                }
            }
            Message::ReviewEnd => {
                self.leave_review();
                self.quiz_sure = None;
            }
            Message::ReviewAsk => {
                let question = self.review.as_ref().and_then(Review::ask_about);
                self.leave_review();
                if let Some(question) = question {
                    if !self.conversation.is_streaming() {
                        self.ask(question);
                    }
                }
            }
            Message::Rescue(i) => self.rescue(i),
            Message::SelectStart(i) => {
                if let Some(m) = self.conversation.messages.get(i) {
                    let plain = chat::plain_reply(&m.text);
                    self.selecting = Some((i, text_editor::Content::with_text(&plain)));
                    self.select_note = None;
                }
            }
            Message::SelectAction(action) => {
                // Read-only: moving and selecting, never editing.
                if let Some((_, content)) = &mut self.selecting {
                    if !action.is_edit() {
                        content.perform(action);
                    }
                }
            }
            Message::SelectDone => {
                self.selecting = None;
                self.select_note = None;
            }
            Message::SelectAsk => {
                if let Some(sel) = self.selection() {
                    if !self.conversation.is_streaming() {
                        self.selecting = None;
                        self.ask(chat::ask_about_selection(&sel));
                    }
                }
            }
            Message::SelectCard => {
                if let Some(sel) = self.selection() {
                    self.selecting = None;
                    if !self.cards_open {
                        self.apply(Message::ToggleCards);
                    }
                    self.card_tab = cards::Tab::Mine;
                    self.card_form = cards::Form {
                        back: sel,
                        ..Default::default()
                    };
                }
            }
            Message::SelectNote => {
                if let Some(sel) = self.selection() {
                    self.select_note = Some(self.add_highlight(&sel));
                }
            }
            Message::AnswerKey(k) => self.answer_key(k),
            Message::ReviewOpenLesson(id) => {
                self.leave_review();
                self.open_chat(&id);
            }
            Message::ChatSuggest(question) => {
                if !self.conversation.is_streaming() && !self.researching() {
                    self.begin(question);
                }
            }
            Message::ChatStop => self.end_stream(true),
            Message::QueueRemove(i) => {
                self.outbox.remove(i);
            }
            Message::QueueEdit(i) => {
                let draft = self.take_composer();
                if let Some(q) = self.outbox.edit(i, draft) {
                    self.composer = text_editor::Content::with_text(&q.text);
                    self.composer
                        .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                    self.teach_back = q.teach_back;
                    self.attempting = q.attempting;
                    self.steps_for = q.steps_for;
                }
            }
            Message::QueueSendNext => self.send_next_queued(),
            Message::ToggleHistory => {
                self.cards_open = false;
                self.map_open = false;
                self.occlude = None;
                self.history_open = !self.history_open;
                self.confirm_delete = None;
                self.renaming = None;
                if self.history_open {
                    self.chat_history = chat_store::list(&self.chats_dir);
                }
            }
            Message::OpenChat(id) => self.open_chat(&id),
            Message::ForgetApproaches => self.confirm_forget = true,
            Message::ForgetApproachesConfirm(yes) => {
                self.confirm_forget = false;
                if yes {
                    self.learner = Default::default();
                    if let Err(e) = self.learner.save(&learner_dir(&self.projects_dir)) {
                        let id = self
                            .activity
                            .start(ActivityKind::Brain, "Save the learner profile");
                        self.activity.fail(id, e.to_string());
                    } else {
                        self.activity.record(
                            ActivityKind::Brain,
                            "Forgot which ways of explaining work",
                            Vec::new(),
                        );
                    }
                }
            }
            Message::DeleteChat(id) => {
                if self.confirm_delete.as_deref() == Some(id.as_str()) {
                    self.delete_chat(&id);
                } else {
                    self.confirm_delete = Some(id);
                }
            }
            Message::CancelDelete => self.confirm_delete = None,
            Message::ChatSearch(q) => self.chat_search = q,
            Message::RenameStart(id) => {
                let current = self
                    .chat_history
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.title.clone())
                    .unwrap_or_default();
                self.confirm_delete = None;
                self.renaming = Some((id, current));
            }
            Message::RenameInput(t) => {
                if let Some((_, draft)) = &mut self.renaming {
                    *draft = t;
                }
            }
            Message::RenameSubmit => {
                if let Some((id, draft)) = self.renaming.take() {
                    self.rename_chat(&id, &draft);
                }
            }
            Message::RenameCancel => self.renaming = None,
            Message::HoverMessage(i) => self.hovered_message = i,
            Message::EditMessage(i) => {
                let text = self
                    .conversation
                    .messages
                    .get(i)
                    .filter(|m| m.speaker == Speaker::User)
                    .map(|m| m.text.clone());
                if let Some(text) = text {
                    self.editing = Some((i, text_editor::Content::with_text(&text)));
                }
            }
            Message::EditAction(action) => {
                if let Some((_, content)) = &mut self.editing {
                    content.perform(action);
                }
            }
            Message::EditCancel => self.editing = None,
            Message::EditSubmit => {
                if let Some((i, content)) = self.editing.take() {
                    let text = content.text().trim().to_string();
                    if !text.is_empty() {
                        self.resend_from(i, text);
                    }
                }
            }
            Message::ToggleWorkspace => {
                if self.workspace_open {
                    self.close_workspace();
                    self.chat_open = true;
                } else {
                    self.workspace_open = true;
                }
            }
            Message::ChatNew => {
                self.close_workspace();
                self.board_pick = None;
                self.beat = None;
                self.pointed_at = None;
                self.recap = None;
                self.recap_note = None;
                self.map_open = false;
                self.occlude = None;
                self.roleplay = None;
                self.roleplay_setup = None;
                self.ready_check = None;
                self.placement = None;
                self.end_stream(true);
                self.stop_research("Left for a new chat");
                self.set_paper(None);
                self.history_open = false;
                self.cards_open = false;
                self.confirm_delete = None;
                self.chat_id = None;
                self.chat_title = None;
                self.editing = None;
                self.teach_back = None;
                self.attempting = false;
                self.steps_for = None;
                self.conversation = Conversation::default();
                self.outbox.clear();
                self.chat_blocks.clear();
                self.anim_clocks.clear();
                self.plots.clear();
                self.says.clear();
                self.plays.clear();
                self.revealed.clear();
                self.selecting = None;
                self.video_connect = None;
                self.close_chat_player();
                self.composer = text_editor::Content::new();
            }
            Message::SetDepth(d) => self.depth = d,
            Message::SetModel(m) => self.set_model(m),
            Message::Voice(m) => self.voice_message(m),
            Message::Ai(m) => self.ai_message(m),
            Message::ToggleConnect => {
                self.voice.open = false;
                self.ai_open = false;
                self.connect_open = !self.connect_open;
                self.key_draft.clear();
                self.key_error = None;
            }
            Message::KeyInput(k) => {
                self.key_draft = k;
                self.key_error = None;
            }
            Message::KeySave => match self.keys.save(&self.key_draft) {
                Ok(()) => {
                    self.key_draft.clear();
                    self.key_error = None;
                    self.api_key = self.keys.get();
                    self.connect_open = false;
                    self.activity.record(
                        ActivityKind::Tool,
                        "Connect Claude with an API key",
                        vec![],
                    );
                }
                Err(e) => self.key_error = Some(e),
            },
            Message::KeyForget => {
                match self.keys.forget() {
                    Ok(()) => {
                        self.activity.record(
                            ActivityKind::Tool,
                            "Remove the saved API key",
                            vec![],
                        );
                    }
                    Err(e) => self.key_error = Some(e),
                }
                self.api_key = self.keys.get();
            }
            Message::VideoMake(i) => self.make_video(i),
            Message::VideoCancel(i) => {
                if let Some(board) = self.board_in(i) {
                    if let Some(flag) = self.video_cancels.get(&board.id()) {
                        flag.store(true, Ordering::Relaxed);
                    }
                }
            }
            Message::VideoPlay(path) => video_jobs::open(&path),
            Message::PlayerOpen(place, path, label) => {
                self.open_player(place, &path, label, 0.0, true)
            }
            Message::PlayerToggle => {
                if let Some(p) = &mut self.player {
                    if p.player.ended() {
                        // Play again from the start.
                        let (place, path, label) = (
                            p.place.clone(),
                            p.player.path().to_path_buf(),
                            p.label.clone(),
                        );
                        self.open_player(place, &path, label, 0.0, true);
                    } else if p.player.is_playing() {
                        p.player.pause();
                    } else {
                        p.player.play();
                    }
                }
            }
            Message::PlayerDrag(t) => {
                if let Some(p) = &mut self.player {
                    p.drag = Some(t);
                }
            }
            Message::PlayerSeek => {
                if let Some(p) = &self.player {
                    if let Some(t) = p.drag {
                        let playing = p.player.is_playing() || p.player.ended();
                        let (place, path, label) = (
                            p.place.clone(),
                            p.player.path().to_path_buf(),
                            p.label.clone(),
                        );
                        self.open_player(place, &path, label, f64::from(t), playing);
                    }
                }
            }
            Message::PlayerClose => self.player = None,
            Message::PlayerSkip(by) => self.skip_player(by),
            Message::PlayerFull(on) => {
                if let Some(p) = &mut self.player {
                    p.full = on;
                }
            }
            Message::PlayerKey(key) => {
                let full = self.player.as_ref().map(|p| p.full);
                match (key, full) {
                    (_, None) => {}
                    (PlayerKey::Toggle, _) => self.apply(Message::PlayerToggle),
                    (PlayerKey::Back, _) => self.skip_player(-SKIP_SECONDS),
                    (PlayerKey::Forward, _) => self.skip_player(SKIP_SECONDS),
                    (PlayerKey::Full, Some(f)) => self.apply(Message::PlayerFull(!f)),
                    (PlayerKey::Leave, Some(true)) => self.apply(Message::PlayerFull(false)),
                    (PlayerKey::Leave, _) => {}
                }
            }
            Message::ReportCheck(i) => self.report_check(i),
            Message::MarkTick => {
                self.poll_verdicts();
                if let Some((stop, rx)) = &self.marking {
                    match rx.try_recv() {
                        Ok(mark) => {
                            self.palace.set_mark(*stop, mark);
                            self.marking = None;
                        }
                        Err(mpsc::TryRecvError::Empty) => {}
                        Err(mpsc::TryRecvError::Disconnected) => self.marking = None,
                    }
                }
            }
            Message::PlayerFrame(_) => {
                if let Some(p) = &mut self.player {
                    p.tick();
                }
            }
            Message::VideoJoin(i) => {
                if let Some(board) = self.board_in(i) {
                    let (clips, out) = self.video_files_for(&board);
                    self.start_join(board.id(), board.title.clone(), clips, out);
                }
            }
            Message::VideoConnect(i) => {
                self.video_connect = (self.video_connect != Some(i)).then_some(i);
                self.video_key_draft.clear();
                self.video_key_error = None;
            }
            Message::VideoKeyInput(k) => {
                self.video_key_draft = k;
                self.video_key_error = None;
            }
            Message::VideoKeySave => match self.video_keys().save(&self.video_key_draft) {
                Ok(()) => {
                    self.video_key_draft.clear();
                    self.video_key = self.video_keys().get();
                    let i = self.video_connect.take();
                    self.activity.record(
                        ActivityKind::Tool,
                        format!("Connect {} for videos", self.video_ai().label()),
                        vec![],
                    );
                    // Make the video the learner was looking at, if they already agreed to
                    // the price; otherwise the card now shows it.
                    if let Some(i) = i {
                        if self.video_settings.automatic && self.video_price_agreed() {
                            self.make_video(i);
                        }
                    }
                }
                Err(e) => self.video_key_error = Some(e),
            },
            Message::VideoKeyForget => {
                if let Err(e) = self.video_keys().forget() {
                    self.video_key_error = Some(e);
                }
                self.video_key = self.video_keys().get();
            }
            Message::VideoAuto(on) => {
                self.video_settings.automatic = on;
                self.save_video_settings();
            }
            Message::VideoNarration(on) => {
                self.video_settings.narration = on;
                self.save_video_settings();
            }
            Message::VideoMaker(maker) => {
                self.video_settings.maker = maker;
                self.save_video_settings();
            }
            Message::VideoCap(cap) => {
                self.video_settings.monthly_cap = cap.map(f64::from);
                self.save_video_settings();
            }
            Message::VideoOrder(i) => self.take_order(i),
            Message::VideoOrderCancel(i) => self.cancel_order(i),
            Message::VideoTick => {
                self.collect_orders();
                self.collect_video_news();
            }
            Message::StreamTick => {
                self.stream_step();
                self.research_step();
                self.local_step();
                self.follow_reply();
            }
            Message::ResearchToggle => self.research_first = !self.research_first,
            Message::Rate(i, helpful) => {
                if let Some(m) = self
                    .conversation
                    .messages
                    .get_mut(i)
                    .filter(|m| m.speaker == Speaker::Mnemo && !m.streaming)
                {
                    m.rating = if m.rating == Some(helpful) {
                        None
                    } else {
                        Some(helpful)
                    };
                    let rating = m.rating;
                    let approach = chat::teaching_note(&m.text)
                        .map(|n| format!("Explained {}", n.approach.label()));
                    if let Some(r) = rating {
                        self.activity.record(
                            ActivityKind::Brain,
                            if r {
                                "Rated a reply helpful".to_string()
                            } else {
                                "Rated a reply not helpful".to_string()
                            },
                            approach.into_iter().collect(),
                        );
                    }
                    self.save_chat();
                }
            }
            Message::LooksWrong(i) => {
                if !self.conversation.is_streaming() && i + 1 == self.conversation.messages.len() {
                    if let Some(m) = self.conversation.messages.get_mut(i) {
                        m.rating = Some(false);
                    }
                    self.ask(chat::LOOKS_WRONG.to_string());
                }
            }
            Message::PlanGoal(g) => {
                self.plan_form.goal = g;
                self.plan_form.error = None;
            }
            Message::PlanDate(d) => {
                self.plan_form.date = d;
                self.plan_form.error = None;
            }
            Message::PlanMake => {
                use mnemo_core::plan;
                let now = mnemo_core::chat_store::now_secs();
                match plan::check_goal(&self.plan_form.goal, &self.plan_form.date, now) {
                    Err(why) => self.plan_form.error = Some(why.to_string()),
                    Ok(deadline) => {
                        let days =
                            deadline.saturating_sub(plan::day_of(now)) / mnemo_core::palace::DAY;
                        let ask =
                            plan::request(&self.plan_form.goal, &plan::date_words(deadline), days);
                        if !self.conversation.messages.is_empty() {
                            self.apply(Message::ChatNew);
                        }
                        self.apply(Message::ChatSuggest(ask));
                    }
                }
            }
            Message::PlanTick(i) => {
                let now = mnemo_core::chat_store::now_secs();
                if let Some(p) = &mut self.plan {
                    p.toggle(i, now);
                }
                self.save_plan();
            }
            Message::PlanStart(i) => {
                if let Some(ask) = self.plan.as_ref().and_then(|p| p.lesson_request(i)) {
                    if !self.conversation.messages.is_empty() {
                        self.apply(Message::ChatNew);
                    }
                    self.apply(Message::ChatSuggest(ask));
                }
            }
            Message::FirstSubject(s) => {
                if let Some(f) = &mut self.first_run {
                    f.subject = s;
                    f.error = None;
                }
            }
            Message::FirstWhy(i) => {
                if let Some(f) = &mut self.first_run {
                    f.why = if f.why == Some(i) { None } else { Some(i) };
                }
            }
            Message::FirstDays(d) => {
                if let Some(f) = &mut self.first_run {
                    f.days = d.clamp(1, mnemo_core::rhythm::DAYS as u8);
                }
            }
            Message::FirstSkip => {
                self.first_run = None;
                let _ =
                    mnemo_core::welcome::FirstRun::default().save(&learner_dir(&self.projects_dir));
            }
            Message::FirstStart => self.first_start(),
            Message::PlanReady(i) => {
                let Some((ask, title)) = self
                    .plan
                    .as_ref()
                    .and_then(|p| Some((p.ready_request(i)?, p.steps.get(i)?.title.clone())))
                else {
                    return;
                };
                if !self.conversation.messages.is_empty() {
                    self.apply(Message::ChatNew);
                }
                self.ready_check = Some(mnemo_core::plan::ReadyCheck::new(i, &title));
                self.apply(Message::ChatSuggest(ask));
            }
            Message::PlanPlace => {
                let Some((ask, placement)) =
                    self.plan.as_ref().filter(|p| p.can_place()).and_then(|p| {
                        Some((p.placement_request(), mnemo_core::plan::Placement::new(p)?))
                    })
                else {
                    return;
                };
                if !self.conversation.messages.is_empty() {
                    self.apply(Message::ChatNew);
                }
                self.placement = Some(placement);
                self.apply(Message::ChatSuggest(ask));
            }
            Message::PlanDrop => {
                if let Err(e) = mnemo_core::plan::Plan::remove(&learner_dir(&self.projects_dir)) {
                    self.plan_form.error = Some(format!("Couldn't drop the plan: {e}"));
                } else {
                    self.plan = None;
                    self.activity.record(
                        ActivityKind::Brain,
                        "Dropped the study plan".to_string(),
                        Vec::new(),
                    );
                }
            }
            Message::SpendCap(cap) => {
                self.spending.monthly_cap = cap.map(f64::from);
                self.save_spending();
                if !self.claude_capped() {
                    self.key_error = None;
                }
            }
            Message::GuideToggle => {
                self.guide_me = !self.guide_me;
                self.activity.record(
                    ActivityKind::Brain,
                    if self.guide_me {
                        "Guide me on: questions and hints first".to_string()
                    } else {
                        "Guide me off".to_string()
                    },
                    Vec::new(),
                );
            }
            Message::ResearchCancel => self.stop_research("Cancelled by the user"),
            Message::ResearchRetry => {
                if let Some(r) = self.research.take() {
                    self.start_research(r.question);
                }
            }
            Message::ResearchSkip => {
                if let Some(r) = self.research.take() {
                    self.paper = None;
                    self.ask(r.question);
                }
            }
            Message::PaperToggle => {
                self.paper_open = !self.paper_open;
                self.paper_blocks = match (self.paper_open, self.shown_paper()) {
                    (true, Some(p)) => chat::blocks(&p.paper.markdown()),
                    _ => Vec::new(),
                };
            }
            Message::LinkClicked(uri) => {
                // Links between notes: an idea's page, or a file of the project.
                if let Some(name) = mnemo_core::ideas::read_idea_link(uri.as_str()) {
                    self.idea_page(&name);
                    return;
                }
                if let Some(rel) = mnemo_core::ideas::read_file_link(uri.as_str()) {
                    if let Some(root) = self.project.as_ref().map(|p| p.root.clone()) {
                        self.workspace_open = true;
                        self.open_file(root.join(rel));
                    }
                    return;
                }
                // A daily note's link back to a chat reopens it.
                if let Some(id) = mnemo_core::daily::read_chat_link(uri.as_str()) {
                    let id = id.to_string();
                    self.leave_review();
                    self.chat_open = true;
                    self.open_chat(&id);
                    return;
                }
                // Otherwise only web links; anything else in a reply is ignored.
                if uri.starts_with("http://") || uri.starts_with("https://") {
                    let opener = if cfg!(target_os = "macos") {
                        "open"
                    } else {
                        "xdg-open"
                    };
                    let _ = std::process::Command::new(opener).arg(uri.as_str()).spawn();
                }
            }
        }
    }

    /// (message, block) of every animation in the chat.
    fn animation_keys(&self) -> Vec<(usize, usize)> {
        self.chat_blocks
            .iter()
            .enumerate()
            .flat_map(|(m, blocks)| {
                blocks.iter().enumerate().filter_map(move |(b, block)| {
                    matches!(
                        block,
                        chat::ReplyBlock::Animation(_)
                            | chat::ReplyBlock::Predict(_)
                            | chat::ReplyBlock::Scene(_)
                    )
                    .then_some((m, b))
                })
            })
            .collect()
    }

    fn animations_playing(&self) -> bool {
        self.animation_keys().iter().any(|k| {
            !self
                .anim_clocks
                .get(k)
                .map_or(self.reduce_motion(), |c| c.paused)
        })
    }

    /// Closes the review. One left part-way (some checks answered, others not) is logged in
    /// Activity with how far it got, like a finished one; the unanswered checks stay due.
    fn leave_review(&mut self) {
        let Some(r) = self.review.take() else {
            return;
        };
        let done = r.done();
        if r.finished() || done == 0 {
            return;
        }
        let (title, detail) = review_summary(&r, done);
        self.activity.record(ActivityKind::Brain, title, detail);
    }

    /// Records the review's current answer: in the deck, and as evidence for its concept.
    fn review_answered(&mut self) {
        use mnemo_core::quiz::Sure;
        let Some(r) = &mut self.review else {
            return;
        };
        let right = r.was_right();
        let (sure, hinted) = (r.sure, r.helped());
        r.count(right, hinted);
        let Some(card) = r.card() else {
            return;
        };
        let flash = r.check.is_flash();
        let now = mnemo_core::chat_store::now_secs();
        if self
            .checks
            .record(card, mnemo_core::checks::Outcome::of(right, hinted), now)
        {
            // Missed on too many days: no more tries in this review, and it waits to be
            // taught another way.
            r.hard.push(card);
            r.drop_card(card, &self.checks, now);
            self.activity.record(
                ActivityKind::Brain,
                format!("“{}” is a hard card", r.check.question()),
                vec![
                    format!(
                        "Missed on {} different days.",
                        mnemo_core::checks::HARD_AFTER
                    ),
                    "Out of reviews until it's taught another way.".to_string(),
                ],
            );
        }
        self.save_checks();
        // A memory card is marked by the learner, so it moves on the ladder but is not
        // evidence for its idea: only an answer the app or Claude marks is.
        if flash {
            return;
        }
        if let Some(c) = self.checks.cards.get(card) {
            let (concept, chat) = (c.concept.clone(), c.chat.clone());
            let asked = c.check.question().to_string();
            self.note_hunch(
                &concept,
                &asked,
                right && !hinted && sure != Some(Sure::Guessing),
                now,
            );
            self.record_concept(
                &concept,
                chat,
                Some(mnemo_core::mastery::Evidence::Check {
                    right,
                    guessed: sure == Some(Sure::Guessing),
                    helped: hinted,
                    sure: sure == Some(Sure::Sure),
                }),
            );
        }
    }

    /// Sets the review's answer beside the learner's old mix-ups on that check: a wrong pick
    /// is noted (and said to be the same as last time when it is), an unaided right answer a
    /// day or more later puts the old one right. Saved with the evidence that follows.
    fn note_hunch(&mut self, concept: &str, question: &str, right_unaided: bool, now: u64) {
        use mnemo_core::checks::Check;
        let Some(r) = &mut self.review else {
            return;
        };
        r.hunch = match (&r.check, r.picked) {
            _ if right_unaided => self
                .concepts
                .put_right(concept, question, now)
                .map(|m| put_right_words(&m)),
            (Check::Choice(q), Some(k)) if !q.is_right(k) => self
                .concepts
                .mixed_up(
                    concept,
                    question,
                    (&q.options[k].text, &q.options[k].why),
                    r.sure == Some(mnemo_core::quiz::Sure::Sure),
                    now,
                )
                .map(|m| came_back_words(&m, &q.options[q.answer].text, now)),
            _ => None,
        };
    }

    /// When the learner's message answers the quick check in the last reply: tells Claude
    /// how it went, logs it, keeps it for reviews and records it for the concept. "I don't
    /// know yet" is an honest gap: taught as new, and asked again soon like a miss.
    fn record_quiz(&mut self, question: &str) -> String {
        use mnemo_core::quiz::Sure;
        let Some(q) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::quiz_of(&m.text))
        else {
            return String::new();
        };
        if mnemo_core::quiz::dont_know(question) {
            let answer = q.options[q.answer].text.clone();
            self.activity.record(
                ActivityKind::Brain,
                "Quick check: didn't know yet".to_string(),
                vec![q.question.clone(), "Picked: (I don't know yet)".to_string()],
            );
            let note = format!(
                "The learner said they don't know the answer to the quick check \"{}\" yet (it \
is \"{answer}\"). That is honest, not a mistake: teach the idea briefly as new, a different \
way from before, then check it again in a new form.",
                q.question
            );
            if self.placement.is_some() {
                // Placement answers aren't evidence and aren't kept: nothing was taught.
                self.record_placement(false);
                return format!(
                    "The learner said they don't know the answer to the placement check \"{}\" \
yet (it is \"{answer}\"). That is honest: the lesson will teach it.",
                    q.question
                );
            }
            self.keep_quiz(q, false, false, None);
            self.record_ready(false);
            return note;
        }
        let Some(k) = q.chosen(question) else {
            return String::new();
        };
        let right = q.is_right(k);
        let sure = mnemo_core::quiz::confidence(question);
        let ruled = mnemo_core::quiz::ruled_out(question);
        let mut quiz_note = if right {
            format!(
                "The learner just answered the quick check \"{}\" with \"{}\": right.",
                q.question, q.options[k].text
            )
        } else {
            format!(
                "The learner just answered the quick check \"{}\" with \"{}\": not \
right (that option shows: {}). The right answer is \"{}\". Address that exact \
misconception.",
                q.question, q.options[k].text, q.options[k].why, q.options[q.answer].text
            )
        };
        match (right, sure) {
            (false, Some(Sure::Sure)) => quiz_note.push_str(
                " They were sure of it: a confident error. Say warmly that it is a \
common, understandable mistake, show plainly why that option fails, then why the right one \
works; a confident error that is corrected well is remembered best.",
            ),
            (true, Some(Sure::Guessing)) => quiz_note.push_str(
                " But they were guessing, so treat it as not known yet: explain briefly \
why it is right, and check it again soon in a new form.",
            ),
            (true, Some(Sure::Sure)) => quiz_note.push_str(" They were sure, and right: move on."),
            (false, Some(Sure::Guessing)) => quiz_note.push_str(
                " They said they were guessing, so teach it as new rather than as a \
mistake to undo.",
            ),
            (_, None) => {}
        }
        if ruled > 0 {
            quiz_note.push_str(&format!(
                " They used a hint first that ruled out {ruled} wrong option{}, so a \
right answer shows less than an unaided one: check it again later without help.",
                if ruled == 1 { "" } else { "s" }
            ));
        }
        let how = match (right, sure) {
            (true, Some(Sure::Guessing)) => "right (a guess)",
            (true, _) => "right",
            (false, Some(Sure::Sure)) => "not yet (was sure)",
            (false, _) => "not yet",
        };
        let how = if ruled > 0 {
            format!("{how}, after a hint")
        } else {
            how.to_string()
        };
        self.activity.record(
            ActivityKind::Brain,
            format!("Quick check: {how}"),
            vec![q.question.clone(), format!("Picked: {}", q.options[k].text)],
        );
        // A ready check and a placement count only unaided answers: no hint, not a guess.
        let unaided = right && ruled == 0 && sure != Some(Sure::Guessing);
        if self.placement.is_some() {
            // Placement answers aren't evidence and aren't kept: nothing was taught.
            self.record_placement(unaided);
            return format!(
                "The learner just answered the placement check \"{}\": {}. The right answer \
is \"{}\".",
                q.question,
                if unaided {
                    "right, without help"
                } else {
                    "not right, or not without help"
                },
                q.options[q.answer].text
            );
        }
        let missed = (!right).then(|| (q.question.clone(), q.options[k].clone()));
        self.keep_quiz(q, right, ruled > 0, sure);
        // The mix-up is kept on the idea; one picked before is said to have come back.
        if let (Some((asked, option)), Some(note)) = (
            missed,
            chat::teaching_notes(&self.conversation.messages).last(),
        ) {
            let now = mnemo_core::chat_store::now_secs();
            if let Some(m) = self.concepts.mixed_up(
                &note.concept,
                &asked,
                (&option.text, &option.why),
                sure == Some(Sure::Sure),
                now,
            ) {
                quiz_note.push_str(&format!(
                    " They held this same mix-up before ({}): say kindly that old hunches \
come back, and set the two ideas side by side.",
                    mnemo_core::mastery::ago(m.last, now)
                ));
            }
            self.save_concepts();
        }
        self.record_ready(unaided);
        quiz_note
    }

    /// The picture card editor: open it on the composer's photo, draw and label boxes, and
    /// keep one card per labelled box in the Pictures pack.
    fn occlude(&mut self, m: occlude::Msg) {
        use occlude::Msg;
        match m {
            Msg::Open => {
                let Some(photo) = self.photo.clone() else {
                    return;
                };
                match occlude::Editor::open(photo) {
                    Ok(ed) => {
                        self.occlude = Some(ed);
                        self.map_open = false;
                        self.cards_open = false;
                        self.history_open = false;
                        self.chat_open = true;
                    }
                    Err(e) => {
                        let id = self
                            .activity
                            .start(ActivityKind::File, "Make picture cards".to_string());
                        self.activity.fail(id, e);
                    }
                }
            }
            Msg::Close => self.occlude = None,
            Msg::Title(t) => {
                if let Some(ed) = &mut self.occlude {
                    ed.title = t;
                }
            }
            Msg::Add(c) => {
                if let Some(ed) = &mut self.occlude {
                    if ed.boxes.len() < mnemo_core::flash::MAX_COVERS {
                        ed.boxes.push((c, String::new()));
                        ed.error = None;
                        return;
                    }
                    ed.error = Some(format!(
                        "A picture takes at most {} boxes.",
                        mnemo_core::flash::MAX_COVERS
                    ));
                }
            }
            Msg::Label(i, v) => {
                if let Some((_, l)) = self.occlude.as_mut().and_then(|ed| ed.boxes.get_mut(i)) {
                    *l = v;
                }
            }
            Msg::Remove(i) => {
                if let Some(ed) = &mut self.occlude {
                    if i < ed.boxes.len() {
                        ed.boxes.remove(i);
                    }
                }
            }
            Msg::Save => {
                let Some(ed) = &mut self.occlude else {
                    return;
                };
                let cards =
                    mnemo_core::flash::occlusion(&ed.image.to_string_lossy(), &ed.title, &ed.boxes);
                let pack = self
                    .checks
                    .packs()
                    .into_iter()
                    .find(|p| mnemo_core::flash::same_pack(p, PICTURE_PACK))
                    .unwrap_or_else(|| PICTURE_PACK.to_string());
                let now = chat_store::now_secs();
                let mut made = Vec::new();
                for card in cards {
                    let card = card.in_pack(&pack).by_me();
                    let front = card.front.clone();
                    if self.checks.add_card(card, None, "", now, now).is_some() {
                        made.push(front);
                    }
                }
                if made.is_empty() {
                    ed.error = Some(
                        "Cards for this picture are already in your deck: give it another name."
                            .to_string(),
                    );
                    return;
                }
                self.occlude = None;
                self.save_checks();
                self.activity.record(
                    ActivityKind::Brain,
                    format!(
                        "Made {} picture card{}",
                        made.len(),
                        if made.len() == 1 { "" } else { "s" }
                    ),
                    made,
                );
                // Show them where they are kept.
                self.card_pack = Some(pack);
                self.cards_open = true;
            }
        }
    }

    /// Counts an answer of the placement running in this chat; once it is over, skips the
    /// lessons found known and spreads the rest from today.
    fn record_placement(&mut self, unaided: bool) {
        let Some(p) = &mut self.placement else {
            return;
        };
        if p.record(unaided) != Some(true) {
            return;
        }
        let (known, asked) = (p.known.clone(), p.asked);
        let now = chat_store::now_secs();
        let mut start = None;
        if let Some(plan) = &mut self.plan {
            plan.place(&known, now);
            start = plan
                .next()
                .and_then(|i| plan.steps.get(i))
                .map(|s| s.title.clone());
        }
        self.save_plan();
        self.activity.record(
            ActivityKind::Brain,
            format!(
                "Placement: {} of {asked} lessons known already",
                known.len()
            ),
            vec![match start {
                Some(t) => format!("The plan starts with {t}"),
                None => "Every lesson is known already: reviews keep it fresh".to_string(),
            }],
        );
    }

    /// Counts an answer of the ready check running in this chat, and ticks its plan lesson
    /// once every answer was right without help.
    fn record_ready(&mut self, unaided: bool) {
        let Some(rc) = &mut self.ready_check else {
            return;
        };
        let Some(passed) = rc.record(unaided) else {
            return;
        };
        let (step, title, right) = (rc.step, rc.title.clone(), rc.right);
        let words = format!(
            "{right} of {} right without help",
            mnemo_core::plan::READY_QUESTIONS
        );
        if passed {
            let now = chat_store::now_secs();
            if let Some(p) = &mut self.plan {
                p.pass(step, now);
            }
            self.save_plan();
        }
        self.activity.record(
            ActivityKind::Brain,
            format!(
                "Ready check {}: {title}",
                if passed { "passed" } else { "not yet" }
            ),
            vec![
                words,
                if passed {
                    "The plan lesson is done".to_string()
                } else {
                    "The plan lesson stays open; try again after another look".to_string()
                },
            ],
        );
    }

    /// Keeps an answered lesson quick check: in the review deck (pointing back to this
    /// chat) and as evidence for the reply's concept.
    fn keep_quiz(
        &mut self,
        q: mnemo_core::quiz::Quiz,
        right: bool,
        helped: bool,
        sure: Option<mnemo_core::quiz::Sure>,
    ) {
        use mnemo_core::quiz::Sure;
        let concept = chat::teaching_notes(&self.conversation.messages)
            .last()
            .map(|n| n.concept.clone())
            .unwrap_or_default();
        // Save first so the card can point back to this chat.
        self.save_chat();
        let before = self.checks.cards.len();
        self.checks.add(
            mnemo_core::checks::Check::Choice(q),
            self.chat_id.clone(),
            &concept,
            mnemo_core::checks::Outcome::of(right, helped),
            mnemo_core::chat_store::now_secs(),
        );
        self.save_checks();
        self.verify_new(before);
        self.check_in_sight(&concept);
        self.record_concept(
            &concept,
            self.chat_id.clone(),
            Some(mnemo_core::mastery::Evidence::Check {
                right,
                guessed: sure == Some(Sure::Guessing),
                helped,
                sure: sure == Some(Sure::Sure),
            }),
        );
    }

    /// When the learner's message answers the ordering check in the last reply: tells
    /// Claude how it went, logs it, keeps it for reviews and records it for the concept.
    fn record_order(&mut self, question: &str) -> String {
        use mnemo_core::order::Order;
        let Some(o) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::order_of(&m.text))
        else {
            return String::new();
        };
        let Some(given) = o.read(question) else {
            return String::new();
        };
        let right = o.is_right(&given);
        let hinted = Order::hinted(question);
        let mut note = match Order::mix_up(&given) {
            None => format!(
                "The learner just put the steps of \"{}\" in the right order. They see how the \
steps connect: move on.",
                o.prompt
            ),
            Some((a, b)) => format!(
                "The learner just put the steps of \"{}\" in this order: {}. {} of {} are in \
the right place; the right order is {}. They put \"{}\" before \"{}\": explain why \"{}\" has \
to come first (what it makes possible, or what would go wrong the other way round), then \
let them try the order again in their head.",
                o.prompt,
                given
                    .iter()
                    .map(|&k| o.steps[k].as_str())
                    .collect::<Vec<_>>()
                    .join(" → "),
                Order::in_place(&given),
                o.steps.len(),
                o.steps.join(" → "),
                o.steps[b],
                o.steps[a],
                o.steps[a],
            ),
        };
        if hinted {
            note.push_str(&format!(
                " The first step (\"{}\") was given to them as a hint, so a right order is not \
yet secure: check it again later without help.",
                o.steps[0]
            ));
        }
        self.activity.record(
            ActivityKind::Brain,
            format!(
                "Put in order: {}{}",
                if right { "right" } else { "not yet" },
                if hinted { ", after a hint" } else { "" }
            ),
            vec![
                o.prompt.clone(),
                format!("{} of {} in place", Order::in_place(&given), o.steps.len()),
            ],
        );
        let concept = chat::teaching_notes(&self.conversation.messages)
            .last()
            .map(|n| n.concept.clone())
            .unwrap_or_default();
        // Keep it to ask again later; save first so it can point back to this chat.
        self.save_chat();
        self.checks.add(
            mnemo_core::checks::Check::Order(o),
            self.chat_id.clone(),
            &concept,
            mnemo_core::checks::Outcome::of(right, hinted),
            mnemo_core::chat_store::now_secs(),
        );
        self.save_checks();
        self.check_in_sight(&concept);
        self.record_concept(
            &concept,
            self.chat_id.clone(),
            Some(mnemo_core::mastery::Evidence::Check {
                right,
                guessed: false,
                helped: hinted,
                sure: false,
            }),
        );
        note
    }

    /// If `question` answers the latest reply's fill-in-the-blank check: grade it, log it,
    /// record it for the concept, and return what to tell Claude about it.
    fn record_blank(&mut self, question: &str) -> String {
        use mnemo_core::blank::{Blank, Grade};
        let Some(b) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::blank_of(&m.text))
        else {
            return String::new();
        };
        let Some(typed) = Blank::typed(question) else {
            return String::new();
        };
        let grade = typed.map_or(Grade::DontKnow, |t| b.grade(t));
        let hinted = typed.is_some() && Blank::hinted(question);
        let answer = &b.answers[0];
        let mut note = match (grade, typed) {
            (Grade::Right, Some(t)) => format!(
                "The learner just filled in the blank \"{}\" from memory with \"{t}\": right. \
Recalled, not recognised: a strong sign. Move on.",
                b.prompt
            ),
            (Grade::Close, Some(t)) => format!(
                "The learner just filled in the blank \"{}\" with \"{t}\": right, misspelt (it is \
\"{answer}\"). Count it as known; mention the spelling in a few words only.",
                b.prompt
            ),
            (Grade::Wrong, Some(t)) => format!(
                "The learner just filled in the blank \"{}\" with \"{t}\": not right; the answer \
is \"{answer}\". Work out what their word shows they think, address that, and give one \
memorable link to the right word.",
                b.prompt
            ),
            _ => format!(
                "The learner said they don't know the blank in \"{}\" yet (the answer is \
\"{answer}\"). That is honest, not a mistake: teach it briefly as new, with a hook to \
remember it by, and check it again later.",
                b.prompt
            ),
        };
        if hinted {
            note.push_str(&format!(
                " They took a hint first (\"{}\"), so a right answer is not yet secure: \
check it again later without help.",
                b.hint()
            ));
        }
        let how = match grade {
            Grade::Right => "right",
            Grade::Close => "right (misspelt)",
            Grade::Wrong => "not yet",
            Grade::DontKnow => "didn't know yet",
        };
        let after = if hinted { ", after a hint" } else { "" };
        self.activity.record(
            ActivityKind::Brain,
            format!("Fill in the blank: {how}{after}"),
            vec![
                b.prompt.clone(),
                format!("Typed: {}", typed.unwrap_or("(I don't know yet)")),
            ],
        );
        let concept = chat::teaching_notes(&self.conversation.messages)
            .last()
            .map(|n| n.concept.clone())
            .unwrap_or_default();
        // Keep it to ask again later; save first so it can point back to this chat.
        self.save_chat();
        let before = self.checks.cards.len();
        self.checks.add(
            mnemo_core::checks::Check::Blank(b.clone()),
            self.chat_id.clone(),
            &concept,
            mnemo_core::checks::Outcome::of(grade.counts(), hinted),
            mnemo_core::chat_store::now_secs(),
        );
        self.save_checks();
        self.verify_new(before);
        self.check_in_sight(&concept);
        self.record_concept(
            &concept,
            self.chat_id.clone(),
            Some(mnemo_core::mastery::Evidence::Check {
                right: grade.counts(),
                guessed: false,
                helped: hinted,
                sure: false,
            }),
        );
        note
    }

    /// When the learner's message answers (or skips) the questions the last reply asked
    /// before a lesson: logs it and tells Claude how each went, so the lesson can be
    /// pitched. Nothing was taught yet, so it is neither evidence of learning nor kept
    /// for reviews.
    fn record_diagnosis(&mut self, question: &str) -> String {
        let Some(d) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::diagnosis_of(&m.text))
        else {
            return String::new();
        };
        if mnemo_core::diagnosis::skipped(question) {
            self.activity.record(
                ActivityKind::Brain,
                "Before the lesson: questions skipped".to_string(),
                vec!["The lesson starts from the basics".to_string()],
            );
            return mnemo_core::diagnosis::skip_note();
        }
        let Some(picks) = d.read(question) else {
            return String::new();
        };
        let lines = d
            .questions
            .iter()
            .zip(&picks)
            .map(|(q, p)| match p {
                mnemo_core::diagnosis::Pick::Option(i) => format!(
                    "{} {} ({})",
                    q.question,
                    q.options[*i].text,
                    if q.is_right(*i) { "right" } else { "not yet" }
                ),
                mnemo_core::diagnosis::Pick::DontKnow => {
                    format!("{} (didn't know yet)", q.question)
                }
            })
            .collect();
        self.activity.record(
            ActivityKind::Brain,
            format!(
                "Before the lesson: {} of {} known already",
                d.right(&picks),
                d.questions.len()
            ),
            lines,
        );
        d.note(&picks)
    }

    /// Sends a question to the main chat and starts streaming the reply: from Claude when a
    /// Claude model is chosen and a key is set, otherwise the built-in placeholder.
    fn ask(&mut self, question: String) {
        if self.refuse_if_capped() {
            return;
        }
        // A run that ended without a paper to teach from gives way to the conversation.
        if self.research.as_ref().is_some_and(|r| r.ended.is_some()) {
            self.research = None;
        }
        // Something typed or pressed during a spoken conversation breaks in like words do,
        // and is answered aloud.
        if let Some(t) = &mut self.talk {
            t.interrupt();
            t.forget_reply();
            t.turn = None;
            t.awaiting = true;
        }
        self.offer_help = false;
        self.teach_back = None;
        self.attempting = false;
        self.steps_for = None;
        self.leave_review();
        self.quiz_sure = None;
        self.quiz_ruled.clear();
        self.diagnose_picks.clear();
        // A roleplay starts, ends (the next reply gives notes) or is over after its notes,
        // read from the learner's own message so a typed one works too.
        if let Some(who) = mnemo_core::roleplay::read_request(&question) {
            self.roleplay = mnemo_core::roleplay::Roleplay::new(&who);
        } else if mnemo_core::roleplay::is_end(&question) {
            if let Some(r) = &mut self.roleplay {
                r.ending = true;
            }
        } else if self.roleplay.as_ref().is_some_and(|r| r.ending) {
            self.roleplay = None;
        }
        self.blank_draft.clear();
        self.check_hint = false;
        self.order_draft.clear();
        // Going back over an idea counts as seeing it, so it leaves "Pick up where you left
        // off" at once.
        if let Some((concept, _)) = mnemo_core::mastery::read_refresher(&question) {
            let concept = concept.to_string();
            self.record_concept(&concept, None, None);
        }
        // An answer to the latest reply's check: log it, and say plainly to Claude whether
        // it was right.
        let mut quiz_note = self.record_quiz(&question);
        if quiz_note.is_empty() {
            quiz_note = self.record_blank(&question);
        }
        if quiz_note.is_empty() {
            quiz_note = self.record_order(&question);
        }
        if quiz_note.is_empty() {
            quiz_note = self.record_diagnosis(&question);
        }
        // A deeper lesson opening a chat: Claude is told so, and asks what the learner
        // already knows first when the subject is new to them.
        if mnemo_core::diagnosis::applies(self.depth, self.conversation.is_empty())
            && chat::own_words(&question)
        {
            quiz_note = mnemo_core::diagnosis::context(
                self.depth,
                &self.concepts.subjects(),
                !self.concepts.concepts.is_empty(),
            );
        }
        // A problem from a new situation: Claude is told which idea to set it on, the
        // learner isn't.
        let situation = if mnemo_core::transfer::read(&question).is_some() {
            mnemo_core::transfer::context(
                mnemo_core::transfer::ready(&self.concepts, mnemo_core::chat_store::now_secs())
                    .first()
                    .copied(),
            )
        } else {
            String::new()
        };
        // A photo dropped on the window goes with this message.
        let photos: Vec<String> = self
            .photo
            .take()
            .map(|p| p.to_string_lossy().into_owned())
            .into_iter()
            .collect();
        let selected = self.selected.map(|i| &self.scene.parts[i]);
        let selected_name = selected.map(|p| p.name.clone());

        // A teach-back or a refresher is named by its heading line.
        let named = if mnemo_core::chat::headed(&question) {
            question.lines().next().unwrap_or_default()
        } else {
            question.as_str()
        };
        let mut title: String = named.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.chars().count() > 40 {
            title = title.chars().take(40).collect::<String>() + "…";
        }
        let id = self
            .activity
            .start(ActivityKind::Thinking, format!("Reply to “{title}”"));
        self.activity
            .note(id, format!("Model: {} · Depth: {}", self.model, self.depth));
        self.activity.note(
            id,
            format!(
                "Context: {} ({} parts){}",
                self.scene.name,
                self.scene.parts.len(),
                selected_name
                    .as_ref()
                    .map(|p| format!(", {p} selected"))
                    .unwrap_or_default()
            ),
        );

        let source = if let Some(seat) = self.seat(mnemo_core::team::Ai::Chat) {
            // Everything said so far, then the new question.
            let mut turns: Vec<anthropic::Turn> = self
                .conversation
                .messages
                .iter()
                .map(|m| anthropic::Turn {
                    role: match m.speaker {
                        Speaker::User => anthropic::Role::User,
                        Speaker::Mnemo => anthropic::Role::Assistant,
                    },
                    text: match m.speaker {
                        Speaker::User => m.text.clone(),
                        Speaker::Mnemo => chat::model_text(&m.text).to_string(),
                    },
                    images: load_images(&m.images),
                })
                .collect();
            turns.push(anthropic::Turn {
                role: anthropic::Role::User,
                text: question.clone(),
                images: load_images(&photos),
            });
            if !photos.is_empty() && matches!(seat.backend, mnemo_llm::Backend::Local(_)) {
                self.activity
                    .note(id, "This AI can't see pictures: only the text is sent");
            }
            let request = anthropic::Request {
                model: seat.model,
                system: tutor::system_prompt(self.video_settings.maker),
                context: tutor::context(&tutor::Context {
                    depth: self.depth,
                    scene: &self.scene.name,
                    parts: self.scene.parts.iter().map(|p| p.name.as_str()).collect(),
                    selected: selected.map(|p| (p.name.as_str(), p.description.as_str())),
                    project: self.project.as_ref().map(|p| p.meta.name.as_str()),
                    teaching: [
                        // A ready-to-move-on check: one unaided check at a time.
                        self.ready_check
                            .as_ref()
                            .map(|r| r.context())
                            .unwrap_or_default(),
                        // A roleplay: Mnemo in character, or the notes at the end.
                        self.roleplay
                            .as_ref()
                            .map(|r| r.context())
                            .unwrap_or_default(),
                        // A course placement: one check per plan lesson, in order.
                        self.placement
                            .as_ref()
                            .zip(self.plan.as_ref())
                            .map(|(p, plan)| p.context(&plan.goal))
                            .unwrap_or_default(),
                        // The tone picked for this project (You tab, Mnemo's character).
                        self.project
                            .as_ref()
                            .map(|p| mnemo_core::character::context(p.meta.character))
                            .unwrap_or_default(),
                        quiz_note,
                        situation,
                        self.concepts.mixups_context(
                            chat::teaching_notes(&self.conversation.messages)
                                .last()
                                .map(|n| n.concept.as_str()),
                            &question,
                            mnemo_core::chat_store::now_secs(),
                        ),
                        {
                            let notes = chat::teaching_notes(&self.conversation.messages);
                            let past = notes
                                .last()
                                .map(|n| self.concepts.past(&n.concept))
                                .unwrap_or_default();
                            mnemo_core::teaching::context_with(&notes, &self.learner, &past)
                        },
                        self.concepts.context(mnemo_core::chat_store::now_secs()),
                        // Guide me: questions and hints until the learner has tried.
                        if self.guide_me {
                            tutor::GUIDE_ME.to_string()
                        } else {
                            String::new()
                        },
                        // A photo of a problem: say what's in it, then guide.
                        if photos.is_empty() {
                            String::new()
                        } else if std::mem::take(&mut self.drawing_sent) {
                            tutor::DRAWING.to_string()
                        } else {
                            tutor::PHOTO.to_string()
                        },
                        // Talking out loud: replies written for the ear.
                        match &self.talk {
                            Some(t) => [
                                tutor::SPOKEN.to_string(),
                                self.videos_context(),
                                t.take_interruption()
                                    .map(|cut| cut.context())
                                    .unwrap_or_default(),
                            ]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                            None => String::new(),
                        },
                        // Teach from my sources: the project's own files, to cite.
                        match (&self.project, self.use_sources && self.source_count > 0) {
                            (Some(p), true) => {
                                mnemo_core::sources::context(&mnemo_core::sources::load(&p.root))
                            }
                            _ => String::new(),
                        },
                        // The reviewed paper this chat teaches from, when there is one.
                        self.paper
                            .as_deref()
                            .and_then(|id| self.papers.get(id))
                            .map(|p| p.context())
                            .unwrap_or_default(),
                        chat::teaching_notes(&self.conversation.messages)
                            .last()
                            .map(|n| self.concepts.foundations_context(&n.concept))
                            .unwrap_or_default(),
                        // What worked on this idea before: the latest one taught here, or
                        // the one a refresher goes back to.
                        chat::teaching_notes(&self.conversation.messages)
                            .last()
                            .map(|n| n.concept.clone())
                            .or_else(|| {
                                mnemo_core::mastery::read_refresher(&question)
                                    .map(|(c, _)| c.to_string())
                            })
                            .map(|c| self.concepts.ways_context(&c))
                            .unwrap_or_default(),
                    ]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n"),
                }),
                turns,
                // On a call a quick answer matters more than a long thought.
                effort: if self.talk.is_some() {
                    anthropic::Effort::Low
                } else {
                    tutor::effort(self.depth)
                },
                max_tokens: 64_000,
                web_search: None,
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let name = seat.backend.name();
            // A spoken conversation reads the reply aloud as it is written, so a draft
            // that may be replaced would be heard twice: it goes straight to the chat's AI.
            let events = if self.ai.team && self.talk.is_none() {
                let seats = self.seats(&seat);
                self.activity.note(
                    id,
                    format!(
                        "AI team: orchestrator on {}; at most {} rewrites",
                        seats.orchestrator.label,
                        mnemo_core::team::MAX_REDOS
                    ),
                );
                self.team_stage = Some(TeamStage::Routing);
                team::spawn(seats, request, cancel.clone())
            } else {
                team::direct(seat, request, cancel.clone())
            };
            StreamSource::Ai {
                events,
                cancel,
                name,
            }
        } else {
            let reason = if self.model.claude().is_none() {
                "No local AI is connected: placeholder reply"
            } else {
                "No API key: placeholder reply"
            };
            self.activity.note(id, reason);
            let reply = chat::placeholder_reply(&chat::ReplyContext {
                question: &question,
                depth: self.depth,
                model: self.model,
                scene: &self.scene.name,
                parts: self.scene.parts.len(),
                selected: selected_name.as_deref(),
                project: self.project.as_ref().map(|p| p.meta.name.as_str()),
            });
            StreamSource::Placeholder {
                chunks: word_chunks(&reply).into_iter().map(String::from).collect(),
                next: 0,
            }
        };

        // The board goes to the pictures of the answer.
        self.close_chat_player();
        self.board_pick = None;
        self.pointed_at = None;
        self.map_open = false;
        self.occlude = None;
        // The composer moves from the middle of the board to the conversation.
        if self.conversation.is_empty() && self.talk.is_none() {
            self.focus_after = Some(chat::COMPOSER);
        }
        // User messages show as plain bubbles, so they need no blocks.
        self.conversation.push_user_with(question, photos);
        self.chat_blocks.push(Vec::new());
        self.conversation.start_reply();
        self.chat_blocks.push(Vec::new());
        self.stream = Some(Stream {
            source,
            activity: id,
            spent: Vec::new(),
        });
        self.history_open = false;
        self.cards_open = false;
        self.save_chat();
        self.tie_paper();
    }

    /// Sends a learner message: to the research agent first when Research first is on and
    /// this opens a chat (never for a refresher, a review or practice, which go back to
    /// ideas already taught), otherwise straight to the tutor.
    fn begin(&mut self, question: String) {
        if self.research_first
            && self.can_research().is_ok()
            && !mnemo_core::chat::headed(&question)
        {
            self.start_research(question);
        } else {
            self.ask(question);
        }
    }

    /// Whether a research run is still working.
    pub fn researching(&self) -> bool {
        self.research.as_ref().is_some_and(|r| r.ended.is_none())
    }

    /// Whether Research first can run for the next message: a new chat, with Claude
    /// connected. Otherwise why not, in the learner's words.
    pub fn can_research(&self) -> Result<(), &'static str> {
        if self.model.claude().is_none() {
            Err("Needs a Claude model: a local AI can't search the web")
        } else if self.api_key.is_none() {
            Err("Connect Claude first")
        } else if !self.conversation.is_empty() || self.research.is_some() {
            Err("Only at the start of a chat")
        } else {
            Ok(())
        }
    }

    /// The paper the chat's card shows: the open chat's, or the one a run just kept.
    pub fn shown_paper(&self) -> Option<&mnemo_core::paper::Stored> {
        let kept = self.research.as_ref().and_then(|r| r.kept.as_deref());
        kept.or(self.paper.as_deref())
            .and_then(|id| self.papers.get(id))
    }

    fn set_paper(&mut self, id: Option<String>) {
        self.paper = id;
        self.paper_open = false;
        self.paper_blocks.clear();
    }

    /// Once the chat has an id, its paper is tied to it, so reopening the chat finds it.
    fn tie_paper(&mut self) {
        let (Some(paper), Some(chat)) = (self.paper.clone(), self.chat_id.clone()) else {
            return;
        };
        if self.papers.get(&paper).is_some_and(|p| p.chat.is_none()) {
            self.papers.set_chat(&paper, &chat);
            self.save_papers();
        }
    }

    fn save_papers(&mut self) {
        if let Err(e) = self.papers.save(&papers_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::File, "Save the research papers");
            self.activity.fail(id, e.to_string());
        }
    }

    /// Starts the research agent on `question`; the lesson follows when its paper passes
    /// review.
    fn start_research(&mut self, question: String) {
        let (Some(model), Some((key, _))) = (self.model.claude(), &self.api_key) else {
            self.ask(question);
            return;
        };
        let mut title: String = question.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.chars().count() > 40 {
            title = title.chars().take(40).collect::<String>() + "…";
        }
        let activity = self
            .activity
            .start(ActivityKind::Tool, format!("Research “{title}”"));
        self.activity.note(
            activity,
            format!("Model: {} · Depth: {}", self.model, self.depth),
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let events = research::spawn(
            anthropic::Config::new(key.clone()),
            model,
            question.clone(),
            self.depth,
            cancel.clone(),
        );
        self.set_paper(None);
        self.history_open = false;
        self.cards_open = false;
        self.research = Some(Research {
            question,
            events,
            cancel,
            activity,
            round: 0,
            reviewing: false,
            pages: 0,
            title: None,
            reviews: Vec::new(),
            ended: None,
            kept: None,
        });
    }

    /// Stops the run under way, if any, and clears its card.
    fn stop_research(&mut self, why: &str) {
        if let Some(r) = self.research.take() {
            r.cancel.store(true, Ordering::Relaxed);
            if r.ended.is_none() {
                self.activity.note(r.activity, why);
                self.activity.finish(r.activity);
            }
        }
        self.paper_open = false;
        self.paper_blocks.clear();
    }

    /// Takes in what the research thread has reported since the last tick.
    fn research_step(&mut self) {
        use research::Progress;
        let Some(r) = &mut self.research else {
            return;
        };
        if r.ended.is_some() {
            return;
        }
        let activity = r.activity;
        let mut finished = None;
        loop {
            match r.events.try_recv() {
                Ok(Progress::Researching { round }) => {
                    r.round = round;
                    r.reviewing = false;
                    self.activity.note(
                        activity,
                        if round == 0 {
                            "Researcher: searching and writing the paper".to_string()
                        } else {
                            format!("Researcher: revision {round}")
                        },
                    );
                }
                Ok(Progress::Found { pages }) => r.pages = pages,
                Ok(Progress::Reviewing { title, .. }) => {
                    r.reviewing = true;
                    r.title = Some(title);
                    self.activity.note(
                        activity,
                        format!("Reviewer: reading ({} pages found)", r.pages),
                    );
                }
                Ok(Progress::Reviewed {
                    review,
                    citations,
                    passed,
                    ..
                }) => {
                    self.activity.note(
                        activity,
                        format!(
                            "Reviewer: {} · {}",
                            if passed { "passed" } else { "sent back" },
                            research::marks(&review)
                        ),
                    );
                    r.reviews.push((review, citations, passed));
                }
                Ok(Progress::Finished(outcome)) => {
                    finished = Some(Ok(*outcome));
                    break;
                }
                Ok(Progress::Failed(message)) => {
                    finished = Some(Err(message));
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    finished = Some(Err("The research stopped unexpectedly.".into()));
                    break;
                }
            }
        }
        match finished {
            None => {}
            Some(Err(message)) => {
                self.activity.fail(activity, message.clone());
                if let Some(r) = &mut self.research {
                    r.ended = Some(message);
                }
            }
            Some(Ok(outcome)) => {
                let question = self
                    .research
                    .as_ref()
                    .map(|r| r.question.clone())
                    .unwrap_or_default();
                let passed = outcome.passed;
                let stored = mnemo_core::paper::Stored {
                    id: String::new(),
                    question: question.clone(),
                    paper: outcome.paper,
                    review: outcome.review,
                    citations: outcome.citations,
                    revisions: outcome.revisions,
                    passed,
                    at: chat_store::now_secs(),
                    chat: None,
                };
                let line = stored.line();
                let kept = match self.papers.add(&papers_dir(&self.projects_dir), stored) {
                    Ok(file) => {
                        self.activity
                            .note(activity, format!("{line} · {}", file.display()));
                        self.papers.papers.last().map(|p| p.id.clone())
                    }
                    Err(e) => {
                        self.activity
                            .note(activity, format!("Couldn't save the paper: {e}"));
                        None
                    }
                };
                if passed && kept.is_some() {
                    // The paper goes to the tutor, and the lesson starts.
                    self.activity.finish(activity);
                    self.research = None;
                    self.set_paper(kept);
                    self.ask(question);
                } else {
                    let why = if passed {
                        "The paper passed review but could not be saved.".to_string()
                    } else {
                        format!(
                            "The paper did not pass review after {} revisions, so it was not \
given to the tutor.",
                            mnemo_core::paper::MAX_REVISIONS
                        )
                    };
                    self.activity.fail(activity, why.clone());
                    if let Some(r) = &mut self.research {
                        r.ended = Some(why);
                        r.kept = kept;
                    }
                }
            }
        }
    }

    /// Adds text to the reply in progress and re-renders it (an animation block only
    /// appears once it is closed).
    fn append_reply(&mut self, chunk: &str) {
        self.conversation.append(chunk);
        if let (Some(blocks), Some(m)) = (
            self.chat_blocks.last_mut(),
            self.conversation.messages.last(),
        ) {
            *blocks = chat::blocks(&m.text);
        }
        self.take_new_order();
    }

    /// Moves the reply in progress along: the next placeholder word, or whatever Claude
    /// has sent since the last tick.
    fn stream_step(&mut self) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        let activity = stream.activity;
        match &mut stream.source {
            StreamSource::Placeholder { chunks, next } => {
                let chunk = chunks.get(*next).cloned();
                *next += 1;
                let finished = *next >= chunks.len();
                if let Some(chunk) = chunk {
                    self.append_reply(&chunk);
                }
                if finished {
                    self.end_stream(false);
                }
            }
            StreamSource::Ai { events, name, .. } => {
                let name = *name;
                let mut batch = Vec::new();
                let mut gone = false;
                loop {
                    match events.try_recv() {
                        Ok(e) => batch.push(e),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            gone = true;
                            break;
                        }
                    }
                }
                let mut text = String::new();
                let mut end: Option<Result<String, String>> = None;
                for e in batch {
                    let e = match e {
                        team::Event::Reply(e) => e,
                        other => {
                            // What was written so far belongs to the draft before this
                            // step.
                            if !text.is_empty() {
                                self.append_reply(&std::mem::take(&mut text));
                            }
                            self.team_event(activity, other);
                            continue;
                        }
                    };
                    match e {
                        anthropic::Event::Started { model } => {
                            // A try that got through: no longer waiting to ask again.
                            self.reply_wait = None;
                            self.activity.note(activity, format!("Answered by {model}"));
                        }
                        anthropic::Event::Retrying {
                            wait,
                            attempt,
                            tries,
                            reason,
                        } => {
                            let line = chat::retry_line(name, wait, attempt, tries);
                            self.activity.note(
                                activity,
                                format!(
                                    "{reason} Try {attempt} of {tries} in {} s",
                                    wait.as_secs_f32().ceil()
                                ),
                            );
                            self.reply_wait = Some(line);
                            self.reply_thinking = None;
                        }
                        anthropic::Event::Thinking => {
                            self.reply_wait = None;
                            if self.reply_thinking.is_none() {
                                self.reply_thinking = Some((name, std::time::Instant::now()));
                            }
                        }
                        anthropic::Event::Text(t) => {
                            self.reply_wait = None;
                            self.reply_thinking = None;
                            text.push_str(&t);
                        }
                        anthropic::Event::Usage(u) => {
                            self.note_cost(&u);
                            if let Some(s) = &mut self.stream {
                                s.spent.push(u);
                            }
                        }
                        anthropic::Event::FellBack { from, to } => {
                            self.activity
                                .note(activity, format!("{from} declined; {to} answered instead"));
                        }
                        anthropic::Event::Done { stop_reason } => end = Some(Ok(stop_reason)),
                        anthropic::Event::Failed(m) => end = Some(Err(m)),
                        // The tutor's own requests don't search.
                        anthropic::Event::Searching | anthropic::Event::Source { .. } => {}
                    }
                }
                if !text.is_empty() {
                    self.append_reply(&text);
                }
                if end.is_none() && gone {
                    end = Some(Err("The reply stopped unexpectedly.".into()));
                }
                match end {
                    None => {}
                    Some(Ok(reason)) => {
                        match reason.as_str() {
                            "refusal" => self.append_reply(&format!(
                                "\n\n*{} declined to answer this one. Try asking it another way.*",
                                capitalised(name)
                            )),
                            "max_tokens" => {
                                self.append_reply("\n\n*The answer hit the length limit.*")
                            }
                            _ => {}
                        }
                        self.end_stream(false);
                    }
                    Some(Err(message)) => {
                        let note = chat::failure_note(
                            self.conversation
                                .messages
                                .last()
                                .map_or("", |m| m.text.as_str()),
                            &message,
                        );
                        self.append_reply(&note);
                        if let Some(s) = self.stream.take() {
                            self.team_stage = None;
                            self.reply_wait = None;
                            self.reply_thinking = None;
                            self.conversation.end_reply(false);
                            if let Some(line) = chat::spent_line(&s.spent) {
                                self.activity.note(s.activity, line);
                            }
                            self.activity.fail(s.activity, message);
                            self.save_chat();
                        }
                    }
                }
            }
        }
    }

    /// Takes in a step of the AI team's work on the reply in progress: the line above the
    /// reply, the note kept with it, and Activity.
    fn team_event(&mut self, activity: u64, event: team::Event) {
        use mnemo_core::team::MAX_REDOS;
        match event {
            team::Event::Reply(_) => {}
            team::Event::Routing => self.team_stage = Some(TeamStage::Routing),
            team::Event::Routed(route) => {
                self.team_stage = Some(TeamStage::Writing(route.to));
                self.activity.note(
                    activity,
                    if route.why.is_empty() {
                        format!("Orchestrator: sent to the {}", route.to.name())
                    } else {
                        format!(
                            "Orchestrator: sent to the {} ({})",
                            route.to.name(),
                            route.why
                        )
                    },
                );
                if let Some(note) = self.conversation.team_note() {
                    note.by = route.to;
                    note.why = route.why;
                }
            }
            team::Event::Checking { .. } => {
                let by = self
                    .conversation
                    .team_note()
                    .map(|n| n.by)
                    .unwrap_or_default();
                self.team_stage = Some(TeamStage::Checking(by));
            }
            team::Event::Checked { check, .. } => {
                if check.ok {
                    self.activity
                        .note(activity, "Orchestrator: checked the reply, nothing to fix");
                } else {
                    self.activity.note(
                        activity,
                        format!("Orchestrator: sent it back. {}", check.issues.join(" ")),
                    );
                }
                if let Some(note) = self.conversation.team_note() {
                    note.passed = check.ok;
                    if !check.ok {
                        note.issues = check.issues;
                    }
                }
            }
            team::Event::Redo { round, to } => {
                self.team_stage = Some(TeamStage::Rewriting(to, round));
                self.activity.note(
                    activity,
                    format!("{}: writing it again ({round} of {MAX_REDOS})", to.name()),
                );
                if let Some(note) = self.conversation.team_note() {
                    note.by = to;
                    note.redos = round;
                    note.passed = false;
                }
                // The new draft takes the old one's place.
                self.conversation.restart_reply();
                if let Some(blocks) = self.chat_blocks.last_mut() {
                    blocks.clear();
                }
            }
            team::Event::Unchecked(why) => {
                self.activity.note(
                    activity,
                    format!("Orchestrator: couldn't check the reply. {why}"),
                );
                if let Some(note) = self.conversation.team_note() {
                    note.unchecked = Some(why);
                }
            }
        }
    }

    /// The AI in a seat, when it is connected: Claude needs a key, the local AI a chosen
    /// model. "Same as the chat" follows the composer's model picker.
    pub fn seat(&self, ai: mnemo_core::team::Ai) -> Option<team::Seat> {
        use mnemo_core::team::Ai;
        let claude = |model: anthropic::Model, label: String| {
            self.api_key.as_ref().map(|(key, _)| team::Seat {
                backend: mnemo_llm::Backend::Claude(anthropic::Config::new(key.clone())),
                model,
                label,
            })
        };
        let choice = match ai {
            Ai::Chat => self.model,
            Ai::Opus => ModelChoice::ClaudeOpus,
            Ai::Sonnet => ModelChoice::ClaudeSonnet,
            Ai::Haiku => ModelChoice::ClaudeHaiku,
            Ai::Local => ModelChoice::Local,
        };
        match choice.claude() {
            Some(model) => claude(model, choice.to_string()),
            None => self.ai.local_ready().then(|| team::Seat {
                backend: mnemo_llm::Backend::Local(
                    mnemo_llm::local::Config::new(
                        self.ai.local_url.clone(),
                        self.ai.local_model.clone(),
                    )
                    .with_key(self.local_key_saved.as_ref().map(|(k, _)| k.as_str())),
                ),
                // Not used by a local AI.
                model: anthropic::Model::Haiku,
                label: format!("Local AI ({})", self.ai.local_model),
            }),
        }
    }

    /// Who sits where for the next reply. A seat whose AI is not connected is taken by the
    /// chat's AI (`chat`), so the team always has every seat filled.
    fn seats(&self, chat: &team::Seat) -> team::Seats {
        use mnemo_core::team::{Role, Specialist};
        let of = |role: Role| self.seat(self.ai.ai(role)).unwrap_or_else(|| chat.clone());
        team::Seats {
            orchestrator: of(Role::Orchestrator),
            tutor: of(Role::Specialist(Specialist::Tutor)),
            examiner: of(Role::Specialist(Specialist::Examiner)),
            cards: of(Role::Specialist(Specialist::Cards)),
            coach: of(Role::Specialist(Specialist::Coach)),
        }
    }

    /// Where the local server's key is kept.
    fn local_keys(&self) -> KeyStore {
        KeyStore::for_service(settings_dir(&self.projects_dir), keys::Service::Local)
    }

    /// The key to try with the local server: the one being typed, else the one in use.
    fn local_key_to_try(&self) -> Option<String> {
        keys::clean(&self.local_key)
            .or_else(|| self.local_key_saved.as_ref().map(|(k, _)| k.clone()))
    }

    /// The composer's model list: use this AI, and start with it next time too.
    fn set_model(&mut self, m: ModelChoice) {
        self.model = m;
        if self.ai.chat_model != m.id() {
            self.ai.chat_model = m.id().to_string();
            self.save_ai();
        }
    }

    fn save_ai(&mut self) {
        if let Err(e) = self.ai.save(&settings_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::File, "Save the AI settings");
            self.activity.fail(id, e.to_string());
        }
    }

    fn ai_message(&mut self, m: AiMsg) {
        match m {
            AiMsg::Toggle => {
                self.ai_open = !self.ai_open;
                if self.ai_open {
                    self.connect_open = false;
                    self.voice.open = false;
                }
            }
            AiMsg::Url(url) => {
                self.local_url = url;
                self.local_models = None;
            }
            AiMsg::FindModels => {
                let url = mnemo_llm::local::clean_url(&self.local_url);
                self.local_url = url.clone();
                self.local_models = None;
                let key = self.local_key_to_try();
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(mnemo_llm::local::models(&url, key.as_deref()));
                });
                self.local_finding = Some(rx);
            }
            AiMsg::Key(key) => self.local_key = key,
            AiMsg::PickModel(model) => {
                self.ai.local_url = mnemo_llm::local::clean_url(&self.local_url);
                self.ai.local_model = model;
                self.save_ai();
                // The key typed to list the models is the one this server takes: keep it.
                if let Some(key) = keys::clean(&self.local_key) {
                    match self.local_keys().save(&key) {
                        Ok(()) => self.local_key_saved = Some((key, keys::Source::Saved)),
                        Err(e) => {
                            let id = self
                                .activity
                                .start(ActivityKind::File, "Save the local AI's key");
                            self.activity.fail(id, e);
                        }
                    }
                    self.local_key.clear();
                }
                self.activity.record(
                    ActivityKind::Tool,
                    format!("Connect the local AI “{}”", self.ai.local_model),
                    vec![format!("Server: {}", self.ai.local_url)],
                );
                // A learner with no Claude key connected a local AI to use it.
                if self.api_key.is_none() {
                    self.set_model(ModelChoice::Local);
                }
            }
            AiMsg::ForgetLocal => {
                self.ai.local_model.clear();
                self.local_models = None;
                self.local_key.clear();
                // A key from the environment stays: Mnemo didn't save it.
                if matches!(self.local_key_saved, Some((_, keys::Source::Saved))) {
                    if let Err(e) = self.local_keys().forget() {
                        let id = self
                            .activity
                            .start(ActivityKind::File, "Forget the local AI's key");
                        self.activity.fail(id, e);
                    }
                    self.local_key_saved = self.local_keys().get();
                }
                if self.model == ModelChoice::Local {
                    self.set_model(ModelChoice::default());
                }
                self.save_ai();
                self.activity
                    .record(ActivityKind::Tool, "Disconnect the local AI", vec![]);
            }
            AiMsg::Team(on) => {
                self.ai.team = on;
                self.save_ai();
                self.activity.record(
                    ActivityKind::Tool,
                    if on {
                        "Turn the AI team on"
                    } else {
                        "Turn the AI team off"
                    },
                    vec![],
                );
            }
            AiMsg::Seat(role, ai) => {
                self.ai.set_ai(role, ai);
                self.save_ai();
            }
        }
    }

    /// Takes in the local server's list of models once it has answered.
    fn local_step(&mut self) {
        let Some(rx) = &self.local_finding else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.local_models = Some(result);
                self.local_finding = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.local_models = Some(Err("The search for models stopped unexpectedly.".into()));
                self.local_finding = None;
            }
        }
    }

    /// Whether the local server is being asked for its models.
    pub fn finding_local_models(&self) -> bool {
        self.local_finding.is_some()
    }

    /// Ends the reply in progress, finished or stopped by the user.
    fn end_stream(&mut self, stopped: bool) {
        let Some(stream) = self.stream.take() else {
            return;
        };
        if let StreamSource::Ai { cancel, .. } = &stream.source {
            cancel.store(true, Ordering::Relaxed);
        }
        self.team_stage = None;
        self.reply_wait = None;
        self.reply_thinking = None;
        self.conversation.end_reply(stopped);
        if let Some(line) = chat::spent_line(&stream.spent) {
            self.activity.note(stream.activity, line);
        }
        if stopped {
            self.activity.note(stream.activity, "Stopped by the user");
        } else {
            // Saved first so what is learned can point back to this chat.
            self.save_chat();
            self.store_in_palace();
            self.keep_cards();
            self.learn_from_reply();
            self.record_feedback();
            self.record_recall();
            self.record_steps();
            self.keep_study_guide();
            self.keep_plan();
            self.write_daily_note();
        }
        self.activity.finish(stream.activity);
        self.save_chat();
        if !stopped && self.video_settings.automatic {
            if let Some(i) = self.conversation.messages.len().checked_sub(1) {
                let free = self.board_in(i).is_some_and(|b| b.film.is_some());
                if free || (self.video_key.is_some() && self.video_price_agreed()) {
                    self.make_video(i);
                }
            }
        }
        // The next queued message goes once a reply has finished; a stop holds the queue.
        if !stopped {
            self.send_next_queued();
        }
    }

    /// Moves the open video `by` seconds, keeping it playing or paused.
    fn skip_player(&mut self, by: f64) {
        let Some(p) = &self.player else { return };
        let end = p.player.duration().unwrap_or(0.0);
        let to = skip_target(p.player.position(), by, end);
        let playing = p.player.is_playing() || (p.player.ended() && by < 0.0);
        let (place, path, label) = (
            p.place.clone(),
            p.player.path().to_path_buf(),
            p.label.clone(),
        );
        self.open_player(place, &path, label, to, playing);
    }

    /// After a check was kept for reviews: when it is a new card (the deck grew past
    /// `before`) and Claude is connected, asks Claude to answer it, and each of its other
    /// versions, without the key (`verify`), so a wrong one can be taken out.
    fn verify_new(&mut self, before: usize) {
        use mnemo_core::checks::Check;
        if self.checks.cards.len() <= before {
            return;
        }
        let Some((key, _)) = &self.api_key else {
            return;
        };
        let check = self.checks.cards[self.checks.cards.len() - 1].check.clone();
        let mut asks: Vec<(Option<usize>, Check)> = vec![(None, check.clone())];
        if let Check::Choice(q) = &check {
            for (k, v) in q.variants.iter().enumerate() {
                asks.push((Some(k), Check::Choice(v.clone())));
            }
        }
        for (version, asked) in asks {
            if let Some(req) = mnemo_app::verify::request(&asked) {
                let rx = mnemo_app::verify::spawn(anthropic::Config::new(key.clone()), req);
                self.verifying
                    .push((check.question().to_string(), version, asked, rx));
            }
        }
    }

    /// Takes in Claude's answers to new checks. Where one differs from the key, the
    /// check (or that other version of it) is taken out and Activity says why.
    fn poll_verdicts(&mut self) {
        use mnemo_app::verify::{self, Verdict};
        use mnemo_core::checks::Check;
        let mut done = Vec::new();
        self.verifying
            .retain(|(question, version, asked, rx)| match rx.try_recv() {
                Ok(v) => {
                    done.push((question.clone(), *version, asked.clone(), v));
                    false
                }
                Err(mpsc::TryRecvError::Empty) => true,
                Err(mpsc::TryRecvError::Disconnected) => false,
            });
        for (question, version, asked, verdict) in done {
            let Verdict::Answered(answer) = verdict else {
                continue;
            };
            if verify::agrees(&asked, &answer) != Some(false) {
                continue;
            }
            let Some(i) = self.checks.find(&question) else {
                continue;
            };
            let theirs = verify::shown_answer(&asked, &answer);
            let key = match &asked {
                Check::Choice(q) => q.options[q.answer].text.clone(),
                Check::Blank(b) => b.answers[0].clone(),
                Check::Order(_) | Check::Flash(_) => continue,
            };
            let lines = vec![
                asked.question().to_string(),
                format!("Its answer: “{key}”"),
                format!("Claude, without the key: “{theirs}”"),
            ];
            match version {
                None => {
                    self.checks.flag(
                        i,
                        &format!("Claude, answering it without the key, said “{theirs}”"),
                    );
                    let mut lines = lines;
                    lines.push("Taken out of reviews until it is checked.".to_string());
                    self.activity.record(
                        ActivityKind::Brain,
                        "A quick check may be wrong".to_string(),
                        lines,
                    );
                }
                Some(_) => {
                    if let Check::Choice(q) = &mut self.checks.cards[i].check {
                        q.variants
                            .retain(|v| !v.question.eq_ignore_ascii_case(asked.question()));
                    }
                    let mut lines = lines;
                    lines.push("Reviews won't ask this version.".to_string());
                    self.activity.record(
                        ActivityKind::Brain,
                        "Dropped a new version of a quick check".to_string(),
                        lines,
                    );
                }
            }
            self.save_checks();
        }
    }

    /// The words selected in the reply shown as selectable text, trimmed; `None` when
    /// nothing is selected.
    fn selection(&self) -> Option<String> {
        let (_, content) = self.selecting.as_ref()?;
        let sel = chat::whole_words(&content.text(), &content.selection()?);
        let sel = sel.split_whitespace().collect::<Vec<_>>().join(" ");
        (!sel.is_empty()).then_some(sel)
    }

    /// Adds a highlight to the open project's `notes/highlights.md`, with the chat it came
    /// from; returns the line to show under the reply.
    fn add_highlight(&mut self, sel: &str) -> String {
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else {
            return "Open a project to keep notes.".to_string();
        };
        let path = root.join("notes").join("highlights.md");
        let title = self.conversation.title();
        let line = format!("- “{sel}” (from the chat “{title}”)\n");
        let result = (|| -> std::io::Result<()> {
            use std::io::Write;
            std::fs::create_dir_all(root.join("notes"))?;
            let fresh = !path.exists();
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;
            if fresh {
                f.write_all(b"# Highlights\n\nWords kept from Mnemo's replies.\n\n")?;
            }
            f.write_all(line.as_bytes())
        })();
        match result {
            Ok(()) => {
                self.activity.record(
                    ActivityKind::File,
                    "Added a highlight to notes".to_string(),
                    vec![sel.to_string(), "notes/highlights.md".to_string()],
                );
                "Added to notes/highlights.md.".to_string()
            }
            Err(e) => format!("Couldn't add it to notes: {e}"),
        }
    }

    /// Moves a focus session along: notes the break when it begins (with a notification,
    /// since the learner may be in another app) and closes the session when it is over.
    fn focus_tick(&mut self) {
        use mnemo_core::focus::{phase, Phase, BREAK, WORK};
        let Some((started, id, on_break)) = self.focus_session else {
            return;
        };
        match phase(started, chat_store::now_secs()) {
            Phase::Work(_) => {}
            Phase::Break(_) if !on_break => {
                self.activity.note(
                    id,
                    format!("{} minutes of focus done; break started", WORK / 60),
                );
                let _ = notify::send(
                    "Time for a break",
                    &format!(
                        "{} minutes of focus done. Back in {}.",
                        WORK / 60,
                        BREAK / 60
                    ),
                );
                self.focus_session = Some((started, id, true));
            }
            Phase::Break(_) => {}
            Phase::Done => {
                self.activity.note(id, "Break over");
                self.activity.finish(id);
                self.focus_session = None;
            }
        }
    }

    /// Brings today's learning note in the open project up to date (`notes/daily/`).
    fn write_daily_note(&mut self) {
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else {
            return;
        };
        let chats = self.chats_dir.clone();
        let title = |id: &str| chat_store::load(&chats, id).ok().map(|c| c.title());
        if let Err(e) = mnemo_core::daily::write(
            &root,
            &self.concepts,
            &self.checks,
            chat_store::now_secs(),
            &title,
        ) {
            let id = self
                .activity
                .start(ActivityKind::File, "Update today's learning note");
            self.activity.fail(id, e.to_string());
        }
    }

    /// Writes `text` to `notes/<name>` in the open project, opens it in a tab and logs it.
    fn save_note(&mut self, name: &str, text: &str, what: String) {
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else {
            let id = self.activity.start(ActivityKind::File, what);
            self.activity.fail(id, "Open a project to keep notes in.");
            return;
        };
        let path = root.join("notes").join(name);
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text));
        match written {
            Ok(()) => {
                self.activity
                    .record(ActivityKind::File, what, vec![format!("notes/{name}")]);
                self.refresh_tree();
                // Reopen it fresh if an older copy is open.
                if let Some(i) = self.opened.iter().position(|f| f.path() == path) {
                    self.opened.remove(i);
                    self.active = None;
                }
                self.workspace_open = true;
                self.open_file(path);
            }
            Err(e) => {
                let id = self.activity.start(ActivityKind::File, what);
                self.activity.fail(id, e.to_string());
            }
        }
    }

    /// Saves pack `pack`'s memory cards as one file in `Shared` (beside `Projects`), to
    /// send to someone, and shows it in the Finder.
    fn share_pack(&mut self, pack: &str) {
        self.share_pack_as(pack, false)
    }

    /// Saves a pack to `~/Mnemo/Shared`: as a `.mnemopack`, or for Anki (`anki`).
    fn share_pack_as(&mut self, pack: &str, anki: bool) {
        use mnemo_core::checks::Check;
        let cards: Vec<&mnemo_core::flash::Flash> = self
            .checks
            .in_pack(pack)
            .into_iter()
            .filter_map(|i| match &self.checks.cards[i].check {
                Check::Flash(f) => Some(f),
                _ => None,
            })
            .collect();
        if cards.is_empty() {
            return;
        }
        let dir = self
            .projects_dir
            .parent()
            .unwrap_or(&self.projects_dir)
            .join("Shared");
        let (path, text) = if anki {
            (
                dir.join(mnemo_core::anki::file_name(pack)),
                mnemo_core::anki::export(pack, &cards),
            )
        } else {
            (
                dir.join(mnemo_core::share::file_name(pack)),
                mnemo_core::share::export(pack, &cards),
            )
        };
        let n = cards.len();
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text)) {
            Ok(()) => {
                let s = if n == 1 { "" } else { "s" };
                self.share_note = Some(if anki {
                    format!(
                        "Saved {n} card{s} for Anki as {}. In Anki, choose File → Import and \
pick that file; the cards go into the deck “{pack}”.",
                        path.display()
                    )
                } else {
                    format!(
                        "Saved {n} card{s} as {}. Send that file; whoever opens it in Mnemo \
(drop it on the window) gets the pack, without your review history.",
                        path.display()
                    )
                });
                self.activity.record(
                    ActivityKind::File,
                    format!(
                        "{} the pack {pack}",
                        if anki { "Saved for Anki" } else { "Shared" }
                    ),
                    vec![path.display().to_string()],
                );
                if cfg!(target_os = "macos") {
                    let _ = std::process::Command::new("open")
                        .arg("-R")
                        .arg(&path)
                        .spawn();
                }
            }
            Err(e) => self.share_note = Some(format!("Couldn't save the pack: {e}")),
        }
    }

    /// Opens a shared pack dropped on the window: its cards join the learner's own, in a
    /// pack of its name (a card with the same front already kept is left as it is).
    fn open_pack(&mut self, path: &std::path::Path) {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let read = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| {
                if is_anki_file(path) {
                    mnemo_core::anki::import(&t, &stem).map_err(str::to_string)
                } else {
                    mnemo_core::share::import(&t).map_err(str::to_string)
                }
            });
        self.chat_open = true;
        self.history_open = false;
        self.cards_open = true;
        match read {
            Ok((pack, cards)) => {
                let now = chat_store::now_secs();
                let total = cards.len();
                let added = cards
                    .into_iter()
                    .filter(|c| {
                        self.checks
                            .add_card(c.clone(), None, "", now, now)
                            .is_some()
                    })
                    .count();
                self.save_checks();
                self.card_pack = Some(pack.clone());
                self.card_tab = cards::Tab::Mine;
                self.share_note = Some(match added {
                    0 => format!("You already have every card in “{pack}”."),
                    n if n == total => format!("Added the pack “{pack}”: {n} cards, due now."),
                    n => format!(
                        "Added {n} cards to “{pack}”; {} you already had.",
                        total - n
                    ),
                });
                self.activity.record(
                    ActivityKind::File,
                    format!("Opened the pack {pack}"),
                    vec![format!("{added} of {total} cards added")],
                );
            }
            Err(e) => self.share_note = Some(e),
        }
    }

    /// Keeps a file dropped on the window as a source of the open project.
    /// The graph in block `b` of message `m`, if that block is one.
    fn plot_at(&self, m: usize, b: usize) -> Option<mnemo_core::plot::Plot> {
        match self.chat_blocks.get(m)?.get(b)? {
            chat::ReplyBlock::Plot(p) => Some(p.clone()),
            _ => None,
        }
    }

    /// Draws the function typed under a graph on it, or says why it can't.
    fn plot_add(&mut self, m: usize, b: usize) {
        let Some(mut plot) = self.plot_at(m, b) else {
            return;
        };
        let draft = self
            .plots
            .get(&(m, b))
            .map(|s| s.draft.trim().to_string())
            .unwrap_or_default();
        if draft.is_empty() || plot.curves.len() >= mnemo_core::plot::MAX_CURVES {
            return;
        }
        match mnemo_core::plot::Curve::new(&draft, String::new(), &plot.names()) {
            Ok(curve) => {
                self.activity.record(
                    ActivityKind::Thinking,
                    format!("Plotted y = {}", curve.text),
                    vec![plot.describe()],
                );
                plot.curves.push(curve);
                self.plot_save(m, b, &plot);
                let state = self.plots.entry((m, b)).or_default();
                state.draft.clear();
                state.error = None;
            }
            Err(e) => self.plots.entry((m, b)).or_default().error = Some(e),
        }
    }

    /// Writes a changed graph back into its message, so the chat keeps it and the tutor
    /// sees what is on it.
    fn plot_save(&mut self, m: usize, b: usize, plot: &mnemo_core::plot::Plot) {
        let n = self.chat_blocks[m][..b]
            .iter()
            .filter(|x| matches!(x, chat::ReplyBlock::Plot(_)))
            .count();
        let Some(msg) = self.conversation.messages.get_mut(m) else {
            return;
        };
        if let Some(text) = chat::replace_plot(&msg.text, n, &plot.to_json()) {
            msg.text = text;
            self.chat_blocks[m] = chat::blocks(&self.conversation.messages[m].text);
            self.save_chat();
        }
    }

    /// Writes idea `name`'s page into `notes/ideas/` and opens it.
    fn idea_page(&mut self, name: &str) {
        let Some(c) = self.concepts.get(name).cloned() else {
            let id = self
                .activity
                .start(ActivityKind::File, format!("Open the page of “{name}”"));
            self.activity
                .fail(id, "Mnemo hasn't taught this idea yet, so it has no page.");
            return;
        };
        let chats: Vec<(String, String)> = self
            .chat_history
            .iter()
            .filter(|s| s.taught(&c.name) || c.chat.as_deref() == Some(s.id.as_str()))
            .map(|s| (s.id.clone(), s.title.clone()))
            .collect();
        let notes = self
            .project
            .as_ref()
            .map(|p| mnemo_core::ideas::mentions(&p.root, &c.name))
            .unwrap_or_default();
        let text = mnemo_core::ideas::page(
            &c,
            &self.concepts,
            &self.checks,
            &chats,
            &notes,
            mnemo_core::chat_store::now_secs(),
        );
        let file = format!("ideas/{}", mnemo_core::ideas::file_name(&c.name));
        self.save_note(&file, &text, format!("Opened the page of “{}”", c.name));
    }

    /// `/graph`: a blank graph in the chat, made here without asking the tutor.
    /// The program in playground `b` of message `m`: as edited, else as the reply wrote it.
    fn play_code(&self, m: usize, b: usize) -> Option<String> {
        let original = self
            .chat_blocks
            .get(m)?
            .get(b)
            .and_then(|block| match block {
                chat::ReplyBlock::Playground(code) => Some(code.as_str()),
                _ => None,
            })?;
        Some(
            self.plays
                .get(&(m, b))
                .map_or_else(|| original.to_string(), |s| s.code(original)),
        )
    }

    /// Runs playground `b` of message `m` in the sandbox, on its own thread.
    fn play_run(&mut self, m: usize, b: usize) -> Task<Message> {
        let Some(code) = self.play_code(m, b) else {
            return Task::none();
        };
        let state = self.plays.entry((m, b)).or_default();
        if state.running {
            return Task::none();
        }
        state.running = true;
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(mnemo_core::playground::run(&code));
        });
        Task::perform(rx, move |run| {
            Message::PlayDone(
                m,
                b,
                run.unwrap_or_else(|_| mnemo_core::playground::Run {
                    error: Some("The run stopped unexpectedly.".to_string()),
                    ..Default::default()
                }),
            )
        })
    }

    /// Plays recap `b` of message `m` with the speaking voices, or opens the voice card
    /// when none is set up.
    fn recap_play(&mut self, m: usize, b: usize) {
        let Some(r) = self
            .chat_blocks
            .get(m)
            .and_then(|bs| bs.get(b))
            .and_then(|x| match x {
                chat::ReplyBlock::Recap(r) => Some(r.clone()),
                _ => None,
            })
        else {
            return;
        };
        let mock = std::env::var("MNEMO_VOICE_MOCK").is_ok_and(|s| !s.is_empty());
        if !self.voice.speech_ready() && !mock {
            self.recap_note =
                Some("Set up a speaking voice first, in the Voice input card below.".into());
            self.voice.open = true;
            return;
        }
        // Talk with Mnemo uses the same speakers.
        if self.talk.is_some() {
            self.recap_note = Some("Stop talking with Mnemo to hear the recap.".into());
            return;
        }
        self.recap_note = None;
        let host = self
            .project_voice()
            .filter(|v| v.installed(self.voice.voices_dir()))
            .unwrap_or(self.voice.settings.speech);
        let language = self.voice.settings.language();
        let language = if language == mnemo_voice::Language::AUTO {
            "en"
        } else {
            language.code
        };
        let lines = r
            .lines
            .iter()
            .map(|l| (l.voice == mnemo_core::recap::Voice::Guest, l.text.clone()))
            .collect();
        let playback = mnemo_app::recap_play::Playback::start(
            lines,
            host,
            self.voice.voices_dir().to_path_buf(),
            language,
            mock,
        );
        self.activity.record(
            ActivityKind::Voice,
            format!("Play a spoken recap ({} lines)", r.lines.len()),
            vec![format!(
                "Voices: {} and {}",
                host.name(),
                mnemo_app::recap_play::guest_for(host).name()
            )],
        );
        self.recap = Some((m, b, playback));
    }

    /// `/code`: an empty playground, without asking Claude.
    fn playground_open(&mut self) {
        if self.busy() {
            return;
        }
        self.composer = text_editor::Content::new();
        self.conversation.push_user(PLAYGROUND_ASK);
        self.chat_blocks.push(Vec::new());
        let reply = chat::playground_reply();
        self.conversation.start_reply();
        self.conversation.append(&reply);
        self.conversation.end_reply(false);
        self.chat_blocks.push(chat::blocks(&reply));
        self.history_open = false;
        self.cards_open = false;
        self.save_chat();
    }

    fn graph_open(&mut self) {
        if self.busy() {
            return;
        }
        self.composer = text_editor::Content::new();
        self.conversation.push_user(GRAPH_ASK);
        self.chat_blocks.push(Vec::new());
        let reply = chat::graph_reply();
        self.conversation.start_reply();
        self.conversation.append(&reply);
        self.conversation.end_reply(false);
        self.chat_blocks.push(chat::blocks(&reply));
        self.history_open = false;
        self.cards_open = false;
        self.save_chat();
    }

    /// A file dropped on the window: a card pack or Anki notes open as cards, a picture
    /// goes with the next message, anything else becomes one of the project's sources.
    fn file_dropped(&mut self, p: PathBuf) {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_string();
        if ext.eq_ignore_ascii_case(mnemo_core::share::EXTENSION) || is_anki_file(&p) {
            self.open_pack(&p)
        } else if anthropic::Image::media_type(&ext).is_some() {
            self.attach_photo(&p)
        } else {
            self.add_source(&p)
        }
    }

    /// Attaches a photo to the next message, kept in the project's `photos` folder.
    fn attach_photo(&mut self, from: &std::path::Path) {
        let name = from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = from
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let checked = std::fs::read(from)
            .map_err(|e| format!("Couldn't read it: {e}"))
            .and_then(|bytes| anthropic::Image::from_file(&bytes, ext));
        if let Err(e) = checked {
            let id = self
                .activity
                .start(ActivityKind::File, format!("Attach a photo: {name}"));
            self.activity.fail(id, e);
            return;
        }
        // A copy in the project, so the chat still shows it if the original moves.
        let kept = match self.project.as_ref().map(|p| p.root.join("photos")) {
            Some(dir) => {
                let to = unused_name(&dir, &name);
                match std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(from, &to)) {
                    Ok(_) => to,
                    Err(_) => from.to_path_buf(),
                }
            }
            None => from.to_path_buf(),
        };
        self.activity.record(
            ActivityKind::File,
            format!("Attached a photo: {name}"),
            vec![
                format!("Kept at {}", kept.display()),
                "It goes with your next message".to_string(),
            ],
        );
        self.photo = Some(kept);
        if self.project.is_some() {
            self.refresh_tree();
        }
    }

    fn add_source(&mut self, from: &std::path::Path) {
        let name = from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else {
            let id = self.activity.start(ActivityKind::File, "Add a source");
            self.activity
                .fail(id, "Open a project to add sources to it.");
            return;
        };
        match mnemo_core::sources::add(&root, from) {
            Ok(to) => {
                let kept = to
                    .strip_prefix(&root)
                    .unwrap_or(&to)
                    .to_string_lossy()
                    .into_owned();
                self.activity.record(
                    ActivityKind::File,
                    format!("Added a source: {name}"),
                    vec![
                        kept,
                        "Mnemo teaches from it and cites its pages".to_string(),
                    ],
                );
                self.expanded.insert(root.join(mnemo_core::sources::FOLDER));
                self.refresh_tree();
            }
            Err(e) => {
                let id = self
                    .activity
                    .start(ActivityKind::File, format!("Add {name}"));
                self.activity.fail(id, e.to_string());
            }
        }
    }

    /// After the reply to a plan request ([`mnemo_core::plan::request`]): keeps its
    /// lessons as the study plan, laid out over the days to the goal, and pulls reviews in
    /// to come back before the goal day.
    fn keep_plan(&mut self) {
        use mnemo_core::plan;
        let asked = self
            .conversation
            .messages
            .iter()
            .rev()
            .find(|m| m.speaker == Speaker::User)
            .and_then(|m| plan::read_request(&m.text));
        let Some((goal, date)) = asked else {
            return;
        };
        let Some(steps) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::plan_of(&m.text))
        else {
            return;
        };
        let Some(deadline) = plan::parse_date(&date) else {
            return;
        };
        let now = mnemo_core::chat_store::now_secs();
        self.plan = Some(plan::Plan::new(&goal, &date, deadline, &steps, now));
        self.plan_form = PlanForm::default();
        self.save_plan();
        self.save_checks();
        self.activity.record(
            ActivityKind::Brain,
            format!("Made a study plan: {goal}"),
            vec![format!("{} lessons by {date}", steps.len())],
        );
    }

    fn save_plan(&mut self) {
        let Some(p) = &self.plan else { return };
        if let Err(e) = p.save(&learner_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::Brain, "Save the study plan");
            self.activity.fail(id, e.to_string());
        }
    }

    /// After a study guide reply ([`slash::STUDY_GUIDE`]): saves it to the project's
    /// `notes/` as `study-guide-<chat title>.md` (replacing an older guide of the same chat)
    /// and says where under the reply.
    fn keep_study_guide(&mut self) {
        let asked = self
            .conversation
            .messages
            .iter()
            .rev()
            .find(|m| m.speaker == Speaker::User)
            .is_some_and(|m| slash::is_study_guide_request(&m.text));
        let Some(reply) = self
            .conversation
            .messages
            .last()
            .filter(|m| asked && m.speaker == Speaker::Mnemo)
            .map(|m| m.text.clone())
        else {
            return;
        };
        if reply.trim().is_empty() || reply.contains(chat::FAILED) {
            return;
        }
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else {
            return;
        };
        let title = self.conversation.title();
        let name = format!("study-guide-{}.md", file_slug(&title));
        let body = format!("# Study guide: {title}\n\n{}\n", reply.trim());
        let result = std::fs::create_dir_all(root.join("notes"))
            .and_then(|()| std::fs::write(root.join("notes").join(&name), body));
        let line = match result {
            Ok(()) => {
                self.activity.record(
                    ActivityKind::File,
                    "Saved a study guide".to_string(),
                    vec![title.clone(), format!("notes/{name}")],
                );
                format!("\n\n*Saved to notes/{name}.*")
            }
            Err(e) => format!("\n\n*Couldn't save it to notes: {e}*"),
        };
        if let Some(m) = self.conversation.messages.last_mut() {
            m.text.push_str(&line);
            if let Some(blocks) = self.chat_blocks.last_mut() {
                *blocks = chat::blocks(&m.text);
            }
        }
    }

    /// Teaches a hard card's idea another way: the card goes back in reviews (from the
    /// bottom of the ladder, a day later), and Mnemo is asked for a different explanation
    /// and a fresh check, in the chat open now.
    fn rescue(&mut self, i: usize) {
        if self.conversation.is_streaming() {
            return;
        }
        let Some(ask) = self.checks.cards.get(i).and_then(rescue_message) else {
            return;
        };
        let concept = self.checks.cards[i].concept.clone();
        if !self.checks.rescue(i, mnemo_core::chat_store::now_secs()) {
            return;
        }
        self.save_checks();
        self.leave_review();
        self.quiz_sure = None;
        self.activity.record(
            ActivityKind::Brain,
            format!("Teaching “{concept}” another way"),
            vec!["A hard card: back in reviews tomorrow.".to_string()],
        );
        self.ask(ask);
    }

    /// The learner reports a mistake in a check: it leaves reviews (its history is kept),
    /// Activity notes it, and a review showing it moves past it.
    fn report_check(&mut self, i: usize) {
        let Some(question) = self
            .checks
            .cards
            .get(i)
            .map(|c| c.check.question().to_string())
        else {
            return;
        };
        self.checks.flag(i, REPORTED);
        self.save_checks();
        self.activity.record(
            ActivityKind::Brain,
            "Reported a mistake in a quick check".to_string(),
            vec![question, "Taken out of reviews.".to_string()],
        );
        let now = mnemo_core::chat_store::now_secs();
        if let Some(r) = &mut self.review {
            if r.card() == Some(i) {
                let answered = r.answered();
                r.drop_card(i, &self.checks, now);
                if !answered {
                    self.quiz_sure = None;
                    self.blank_draft.clear();
                    self.check_hint = false;
                    self.order_draft.clear();
                    if r.first == 0 {
                        self.review = None;
                    } else if r.finished() {
                        let (title, detail) = review_summary(r, r.first);
                        self.activity.record(ActivityKind::Brain, title, detail);
                    }
                }
            }
        }
    }

    /// Asks Claude to mark the answer typed at the walk's current stop, when there is one and
    /// Claude is connected. The mark shows on the walk card when it arrives.
    fn mark_answer(&mut self) {
        let Some((key, _)) = &self.api_key else {
            return;
        };
        let Some((stop, title, image, lesson, answer)) = self.palace.answer_to_mark() else {
            return;
        };
        let request = mnemo_app::marking::request(&title, &image, &lesson, &answer);
        let rx = mnemo_app::marking::spawn(anthropic::Config::new(key.clone()), request);
        self.palace
            .set_mark(stop, mnemo_app::marking::Marking::Asking);
        self.marking = Some((stop, rx));
    }

    /// Plays `path` in the app at `place`, from `at` seconds. Without ffmpeg, opens it in
    /// the system's player instead. Reopening the same video keeps its full-window view.
    fn open_player(&mut self, place: PlayerPlace, path: &Path, label: String, at: f64, play: bool) {
        let full = self
            .player
            .as_ref()
            .is_some_and(|p| p.full && p.player.path() == path);
        // Stop the old one first, so two never sound at once. Nor does Mnemo talk over it.
        self.player = None;
        if let Some(t) = self.talk.as_ref().filter(|_| play) {
            t.interrupt();
        }
        let Some(ff) = video_jobs::ffmpeg() else {
            video_jobs::open(path);
            return;
        };
        match Player::open(&ff, path, at, play) {
            Ok(player) => {
                let mut p = Playing {
                    place,
                    label,
                    player,
                    image: None,
                    shown: 0,
                    drag: None,
                    full,
                };
                p.tick();
                self.player = Some(p);
            }
            Err(e) => {
                let id = self
                    .activity
                    .start(ActivityKind::File, format!("Play {}", file_name(path)));
                self.activity.fail(id, e);
                video_jobs::open(path);
            }
        }
    }

    /// Which video AI makes the videos (the default unless the learner chose another).
    pub fn video_ai(&self) -> VideoAi {
        VideoAi::from_key(&self.video_settings.model).unwrap_or_default()
    }

    /// Whether the learner agreed to the video AI's current price by making a video with
    /// it. Until then nothing paid starts on its own.
    pub fn video_price_agreed(&self) -> bool {
        let ai = self.video_ai();
        self.video_settings
            .is_approved(ai.model_id(), ai.price_per_second())
    }

    /// The monthly limit, if spending `dollars` more this month would pass it.
    pub fn video_over_cap(&self, dollars: f64) -> Option<f64> {
        let month = mnemo_core::video::month_of(std::time::SystemTime::now());
        if self.video_settings.fits_cap(&month, dollars) {
            None
        } else {
            self.video_settings.monthly_cap
        }
    }

    /// The estimated cost of this month's videos, in US dollars.
    pub fn video_spent_this_month(&self) -> f64 {
        self.video_settings
            .spent_in(&mnemo_core::video::month_of(std::time::SystemTime::now()))
    }

    /// Whether the learner asked to stop the clips of `board` still being made.
    pub fn video_cancelling(&self, board: &Storyboard) -> bool {
        self.video_cancels
            .get(&board.id())
            .is_some_and(|f| f.load(Ordering::Relaxed))
    }

    /// The scenes of `board` that "Make video" would start: those not ready or already
    /// being made.
    pub fn scenes_to_make(&self, board: &Storyboard) -> Vec<usize> {
        (0..board.scenes.len())
            .filter(|&s| {
                !matches!(
                    self.scene_state(board, s),
                    Some(
                        SceneState::Ready(_)
                            | SceneState::Waiting
                            | SceneState::Queued
                            | SceneState::Making(_)
                            | SceneState::Retrying { .. }
                    )
                )
            })
            .collect()
    }

    /// Where the chosen video AI's key is kept.
    fn video_keys(&self) -> KeyStore {
        KeyStore::for_service(settings_dir(&self.projects_dir), self.video_ai().service())
    }

    fn save_video_settings(&mut self) {
        if let Err(e) = self.video_settings.save(&settings_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::File, "Save video settings");
            self.activity.fail(id, e.to_string());
        }
    }

    fn videos_dir(&self) -> PathBuf {
        self.projects_dir
            .parent()
            .unwrap_or(&self.projects_dir)
            .join("Videos")
    }

    fn video_chat(&self) -> &str {
        self.chat_id.as_deref().unwrap_or("unsaved")
    }

    /// Where a scene's clip goes: `~/Mnemo/Videos/<chat>/<storyboard>-scene<n>.mp4`.
    fn clip_path(&self, board: &Storyboard, scene: usize) -> PathBuf {
        mnemo_core::video::clip_path(&self.videos_dir(), self.video_chat(), board, scene)
    }

    /// Every scene's clip and the joined video's file, for the open chat.
    fn video_files_for(&self, board: &Storyboard) -> (Vec<PathBuf>, PathBuf) {
        (
            (0..board.scenes.len())
                .map(|s| self.clip_path(board, s))
                .collect(),
            mnemo_core::video::video_path(&self.videos_dir(), self.video_chat(), board),
        )
    }

    /// The storyboard in message `i`, if it has one.
    fn board_in(&self, i: usize) -> Option<Storyboard> {
        self.conversation
            .messages
            .get(i)
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::video_board(&m.text))
            .map(|b| self.as_set(&b))
    }

    /// `board` as the learner's settings make it (spoken or music only). An 8-bit video is
    /// spoken only once a voice is on this computer, so one made before then is drawn again
    /// with the voice.
    pub fn as_set(&self, board: &Storyboard) -> Storyboard {
        Storyboard {
            narrated: self.video_settings.narration
                && (board.film.is_none() || self.film_reader().is_some()),
            ..board.clone()
        }
    }

    /// Who reads an 8-bit video's captions: the voice Mnemo talks with, if it is on this
    /// computer and speaks the learner's language.
    fn film_reader(&self) -> Option<video_jobs::Reader> {
        let dir = self.voice.voices_dir();
        let voice = self
            .project_voice()
            .filter(|v| v.installed(dir))
            .unwrap_or(self.voice.settings.speech);
        let language = self.voice.settings.language();
        let language = if language == mnemo_voice::Language::AUTO {
            "en"
        } else {
            language.code
        };
        (voice.installed(dir) && voice.speaks(language)).then(|| video_jobs::Reader {
            voice,
            voices_dir: dir.to_path_buf(),
            language: language.to_string(),
        })
    }

    /// Where an 8-bit video stands: from a job this session, else ready if its file is
    /// there, else `None`.
    pub fn film_state(&self, board: &Storyboard) -> Option<FilmState> {
        if let Some(f) = self.films.get(&board.id()) {
            return Some(f.clone());
        }
        let (_, out) = self.video_files_for(board);
        out.is_file().then_some(FilmState::Ready(out))
    }

    /// Starts drawing an 8-bit video, unless it is made or being made. It costs nothing, so
    /// there is no price to agree to.
    fn make_film(&mut self, board: &Storyboard) {
        if matches!(
            self.film_state(board),
            Some(FilmState::Making(_) | FilmState::Ready(_))
        ) {
            return;
        }
        let id = board.id();
        let reader = self.film_reader().filter(|_| board.narrated);
        let a = self
            .activity
            .start(ActivityKind::Tool, format!("Make video “{}”", board.title));
        self.activity.note(
            a,
            match &reader {
                Some(r) => format!(
                    "8-bit, drawn on this computer, free · voice: {}",
                    r.voice.name()
                ),
                None => "8-bit, drawn on this computer, free · captions and music".into(),
            },
        );
        self.video_activity.insert(id.clone(), a);
        self.films.insert(id.clone(), FilmState::Making(0));
        let (_, out) = self.video_files_for(board);
        let cancel = video_jobs::spawn_film(board, out, reader, self.video_tx.clone());
        self.video_cancels.insert(id, cancel);
    }

    /// Takes in how far an 8-bit video is, and closes its Activity entry when it is done.
    fn film_news(&mut self, board: String, state: FilmState) {
        if !matches!(state, FilmState::Making(_)) {
            self.video_cancels.remove(&board);
            if let Some(a) = self.video_activity.remove(&board) {
                match &state {
                    FilmState::Failed(e) => self.activity.fail(a, e.clone()),
                    FilmState::Ready(p) => {
                        self.activity.note(a, format!("Saved to {}", p.display()));
                        self.activity.finish(a);
                        self.video_drawn(&board);
                    }
                    _ => {
                        self.activity.note(a, "Cancelled by the user");
                        self.activity.finish(a);
                    }
                }
            }
        }
        self.films.insert(board, state);
    }

    /// The whole video (scenes joined): being joined or failed this session, else ready if
    /// its file is there, else `None`.
    pub fn full_video(&self, board: &Storyboard) -> Option<JoinState> {
        if let Some(j) = self.video_joins.get(&board.id()) {
            return Some(j.clone());
        }
        let (_, out) = self.video_files_for(board);
        out.is_file().then_some(JoinState::Ready(out))
    }

    /// Joins a storyboard's clips into one video in the background (nothing for a
    /// one-scene video: its clip is the video).
    fn start_join(&mut self, board: String, title: String, clips: Vec<PathBuf>, out: PathBuf) {
        if clips.len() < 2 || self.video_joins.get(&board) == Some(&JoinState::Joining) {
            return;
        }
        self.video_joins.insert(board.clone(), JoinState::Joining);
        let a = self
            .activity
            .start(ActivityKind::Tool, format!("Join video “{title}”"));
        self.activity
            .note(a, format!("{} scenes into {}", clips.len(), out.display()));
        self.video_join_activity.insert(board.clone(), a);
        video_jobs::spawn_join(board, clips, out, self.video_tx.clone());
    }

    /// Where a scene's clip stands: from a job this session, else ready if its file is
    /// there, else not started (`None`).
    pub fn scene_state(&self, board: &Storyboard, scene: usize) -> Option<SceneState> {
        if let Some(s) = self.video_states.get(&(board.id(), scene)) {
            return Some(s.clone());
        }
        let path = self.clip_path(board, scene);
        path.is_file().then_some(SceneState::Ready(path))
    }

    /// Starts making the video in message `i`: every scene that isn't ready or already
    /// being made. Without a key, opens the card's settings to connect one.
    fn make_video(&mut self, i: usize) {
        let Some(board) = self.board_in(i) else {
            return;
        };
        if board.film.is_some() {
            self.make_film(&board);
            return;
        }
        let Some((key, _)) = self.video_key.clone() else {
            self.video_connect = Some(i);
            return;
        };
        let id = board.id();
        let todo: Vec<(usize, PathBuf)> = self
            .scenes_to_make(&board)
            .into_iter()
            .map(|s| (s, self.clip_path(&board, s)))
            .collect();
        if todo.is_empty() {
            return;
        }
        let ai = self.video_ai();
        // Starting one is agreeing to the price shown on the card; count the estimate.
        let cost = ai.estimate(todo.len() as u32 * mnemo_core::video::SCENE_SECONDS);
        if let Some(cap) = self.video_over_cap(cost) {
            // The card says why; Activity keeps a record when it was an automatic start.
            let a = self
                .activity
                .start(ActivityKind::Tool, format!("Make video “{}”", board.title));
            self.activity.fail(
                a,
                format!("Not made: about ${cost:.2} would pass this month's ${cap:.2} video limit"),
            );
            return;
        }
        self.video_settings
            .approve(ai.model_id(), ai.price_per_second());
        self.video_settings.add_spend(
            &mnemo_core::video::month_of(std::time::SystemTime::now()),
            cost,
        );
        self.save_video_settings();
        for (s, _) in &todo {
            self.video_states
                .insert((id.clone(), *s), SceneState::Waiting);
        }
        let a = self
            .activity
            .start(ActivityKind::Tool, format!("Make video “{}”", board.title));
        self.activity.note(
            a,
            format!(
                "{} · {} scene{} · {}",
                board.subject,
                todo.len(),
                if todo.len() == 1 { "" } else { "s" },
                ai.label()
            ),
        );
        self.activity.note(
            a,
            format!(
                "About ${cost:.2} at ${:.2} a second (estimate)",
                ai.price_per_second()
            ),
        );
        // Keep the scenes alike: show the provider a still from a clip already made, or
        // make the first scene alone and show it to the rest.
        let made = (0..board.scenes.len())
            .filter(|s| !todo.iter().any(|(t, _)| t == s))
            .map(|s| self.clip_path(&board, s))
            .find(|p| p.is_file());
        let look = video_jobs::Look::choose(video_jobs::ffmpeg().is_some(), made, todo.len());
        self.activity.note(
            a,
            match &look {
                video_jobs::Look::Words if todo.len() > 1 => {
                    "Same look from the storyboard's words (no ffmpeg for a reference still)"
                        .to_string()
                }
                video_jobs::Look::Words => "One scene, from the storyboard's words".to_string(),
                video_jobs::Look::From(p) => format!(
                    "Same look: a still from {} goes with each scene",
                    p.file_name().unwrap_or_default().to_string_lossy()
                ),
                video_jobs::Look::FirstScene => format!(
                    "Same look: scene {} first, then a still from it goes with the others",
                    todo[0].0 + 1
                ),
            },
        );
        if look == video_jobs::Look::FirstScene {
            for (s, _) in &todo[1..] {
                self.video_states
                    .insert((id.clone(), *s), SceneState::Queued);
            }
        }
        let (clips, out) = self.video_files_for(&board);
        self.video_files
            .insert(id.clone(), (clips, out, board.title.clone()));
        self.video_joins.remove(&id);
        self.video_activity.insert(id, a);
        let cancel = video_jobs::spawn(ai, key, &board, todo, look, self.video_tx.clone());
        self.video_cancels.insert(board.id(), cancel);
    }

    /// Takes in what the video jobs reported, closes each video's Activity entry once all
    /// its scenes are done, and then joins the scenes into one video.
    fn collect_video_news(&mut self) {
        while let Ok(news) = self.video_rx.try_recv() {
            let u = match news {
                News::Scene(u) => u,
                News::Film { board, state } => {
                    self.film_news(board, state);
                    continue;
                }
                News::Joined { board, result } => {
                    let a = self.video_join_activity.remove(&board);
                    let state = match result {
                        Ok(path) => {
                            if let Some(a) = a {
                                self.activity.finish(a);
                            }
                            JoinState::Ready(path)
                        }
                        Err(e) => {
                            if let Some(a) = a {
                                self.activity.fail(a, e.clone());
                            }
                            JoinState::Failed(e)
                        }
                    };
                    self.video_joins.insert(board, state);
                    continue;
                }
            };
            if let Some(&a) = self.video_activity.get(&u.board) {
                match &u.state {
                    SceneState::Ready(p) => self
                        .activity
                        .note(a, format!("Scene {} saved to {}", u.scene + 1, p.display())),
                    SceneState::Blocked(_) | SceneState::Failed(_) => self
                        .activity
                        .note(a, format!("Scene {}: {}", u.scene + 1, u.state.label())),
                    _ => {}
                }
            }
            self.video_states.insert((u.board, u.scene), u.state);
        }
        let finished: Vec<String> = self
            .video_activity
            .keys()
            .filter(|b| !self.films.contains_key(*b))
            .filter(|b| {
                self.video_states
                    .iter()
                    .filter(|((id, _), _)| id == *b)
                    .all(|(_, s)| s.is_done())
            })
            .cloned()
            .collect();
        for b in finished {
            let Some(a) = self.video_activity.remove(&b) else {
                continue;
            };
            let cancelled = self
                .video_cancels
                .remove(&b)
                .is_some_and(|f| f.load(Ordering::Relaxed));
            let bad = self
                .video_states
                .iter()
                .filter(|((id, _), s)| *id == b && !s.is_ready() && **s != SceneState::Cancelled)
                .count();
            if cancelled && bad == 0 {
                // Stopped on purpose: not a failure, and nothing to join.
                self.activity.note(
                    a,
                    "Cancelled by the user (Gemini may still charge for work already done)",
                );
                self.activity.finish(a);
                self.video_files.remove(&b);
            } else if bad == 0 {
                self.activity.finish(a);
                if let Some((clips, out, title)) = self.video_files.remove(&b) {
                    if clips.iter().all(|c| c.is_file()) {
                        self.start_join(b, title, clips, out);
                    }
                }
            } else {
                self.activity.fail(
                    a,
                    format!("{bad} scene{} not made", if bad == 1 { "" } else { "s" }),
                );
            }
        }
    }

    /// Keeps the memory cards the finished reply made (its ```` ```cards ```` blocks) in the
    /// review deck, first due in an hour: by then answering one is remembering, not
    /// repeating the lesson still on screen. Cards the deck already has are left alone.
    fn keep_cards(&mut self) {
        let Some(reply) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
        else {
            return;
        };
        let sets = chat::card_sets(&reply.text);
        if sets.is_empty() {
            return;
        }
        self.save_chat();
        let now = chat_store::now_secs();
        let mut fronts = Vec::new();
        for set in sets {
            for card in set.cards {
                let front = card.front.clone();
                let added = self.checks.add_card(
                    card,
                    self.chat_id.clone(),
                    &set.concept,
                    now + mnemo_core::checks::RETRY_AFTER,
                    now,
                );
                if added.is_some() {
                    fronts.push(front);
                }
            }
        }
        if fronts.is_empty() {
            return;
        }
        self.save_checks();
        fronts.push("First review in an hour.".to_string());
        self.activity.record(
            ActivityKind::Brain,
            format!(
                "Made {} memory card{}",
                fronts.len() - 1,
                plural(fronts.len() - 1)
            ),
            fronts,
        );
    }

    /// Starts a review of the deck cards in `queue`.
    fn start_review(&mut self, queue: Vec<usize>, now: u64) {
        // The review card lives on the empty chat: started from Past chats, the cards
        // panel or the middle of a conversation, it gets a new chat (the old one is saved).
        self.history_open = false;
        self.cards_open = false;
        if !self.conversation.is_empty() {
            self.apply(Message::ChatNew);
        }
        self.review = Review::start(&self.checks, queue, now);
        self.quiz_sure = None;
        self.blank_draft.clear();
        self.check_hint = false;
        self.order_draft.clear();
    }

    /// The memory card form: typing, saving a new or edited card, deleting one.
    fn card_form_update(&mut self, m: cards::FormMsg) {
        use cards::FormMsg;
        let form = &mut self.card_form;
        match m {
            FormMsg::Front(v) => form.front = v,
            FormMsg::Back(v) => form.back = v,
            FormMsg::Hint(v) => form.hint = v,
            FormMsg::Pack(v) => form.pack = Some(v),
            FormMsg::Place(p) => form.place = p.0,
            FormMsg::Edit(i) => {
                if let Some(mnemo_core::checks::Check::Flash(f)) =
                    self.checks.cards.get(i).map(|c| &c.check)
                {
                    self.card_form = cards::Form::editing(i, f);
                }
                return;
            }
            FormMsg::Cancel => {
                self.card_form = Default::default();
                return;
            }
            FormMsg::Keep(i) => {
                let front = self
                    .checks
                    .cards
                    .get(i)
                    .map(|c| c.check.question().to_string());
                self.card_form = Default::default();
                if self.checks.keep_as_mine(i) {
                    self.save_checks();
                    self.activity.record(
                        ActivityKind::Brain,
                        "Kept a generated card as your own".to_string(),
                        front.into_iter().collect(),
                    );
                }
                return;
            }
            FormMsg::Delete(i) => {
                self.card_form = cards::Form {
                    deleting: Some(i),
                    ..Default::default()
                };
                return;
            }
            FormMsg::DeleteConfirm => {
                let Some(i) = form.deleting else {
                    return;
                };
                let front = self
                    .checks
                    .cards
                    .get(i)
                    .map(|c| c.check.question().to_string());
                self.card_form = Default::default();
                if self.checks.remove_card(i) {
                    if let Some(shown) = &self.card_pack {
                        if self.checks.in_pack(shown).is_empty() {
                            self.card_pack = None;
                        }
                    }
                    self.save_checks();
                    self.activity.record(
                        ActivityKind::Brain,
                        "Deleted a memory card".to_string(),
                        front.into_iter().collect(),
                    );
                }
                return;
            }
            FormMsg::Save => {
                // A new card goes in the pack being shown unless another was typed.
                let pack = form
                    .pack
                    .clone()
                    .or_else(|| self.card_pack.clone())
                    .unwrap_or_default();
                // A sentence with [bracketed] phrases and no back: one cloze card per phrase.
                let cloze = mnemo_core::flash::cloze(&form.front);
                if form.editing.is_none() && form.back.trim().is_empty() && !cloze.is_empty() {
                    let pack = self
                        .checks
                        .packs()
                        .into_iter()
                        .find(|p| mnemo_core::flash::same_pack(p, &pack))
                        .unwrap_or(pack);
                    let now = chat_store::now_secs();
                    let (hint, place) = (form.hint.clone(), form.place.clone());
                    let mut made = Vec::new();
                    for (front, back) in cloze {
                        let Some(card) =
                            mnemo_core::flash::Flash::new(&front, &back, &hint, place.clone())
                        else {
                            continue;
                        };
                        let card = card.in_pack(&pack).by_me();
                        if self.checks.add_card(card, None, "", now, now).is_some() {
                            made.push(front);
                        }
                    }
                    if made.is_empty() {
                        self.card_form.error =
                            Some("Cards with those fronts are already in your deck.".to_string());
                        return;
                    }
                    self.card_form = Default::default();
                    self.save_checks();
                    self.activity.record(
                        ActivityKind::Brain,
                        format!(
                            "Made {} cloze card{}",
                            made.len(),
                            if made.len() == 1 { "" } else { "s" }
                        ),
                        made,
                    );
                    return;
                }
                let Some(card) = mnemo_core::flash::Flash::new(
                    &form.front,
                    &form.back,
                    &form.hint,
                    form.place.clone(),
                ) else {
                    form.error = Some("A card needs a front and a back.".to_string());
                    return;
                };
                // Spelt as the pack already is, so "biology" joins "Biology".
                let pack = self
                    .checks
                    .packs()
                    .into_iter()
                    .find(|p| mnemo_core::flash::same_pack(p, &pack))
                    .unwrap_or(pack);
                // Written here, so the learner's own (an edit keeps who made the card).
                let card = card.in_pack(&pack).by_me();
                let front = card.front.clone();
                let now = chat_store::now_secs();
                let (saved, title) = match form.editing {
                    Some(i) => (self.checks.edit_card(i, card), "Edited a memory card"),
                    None => (
                        self.checks.add_card(card, None, "", now, now).is_some(),
                        "Made a memory card",
                    ),
                };
                if !saved {
                    self.card_form.error = Some("Another card already has that front.".to_string());
                    return;
                }
                self.card_form = Default::default();
                // A pack left empty (its last card moved out) is no longer shown.
                if let Some(shown) = &self.card_pack {
                    if self.checks.in_pack(shown).is_empty() {
                        self.card_pack = None;
                    }
                }
                self.save_checks();
                self.activity
                    .record(ActivityKind::Brain, title.to_string(), vec![front]);
                return;
            }
        }
        self.card_form.error = None;
    }

    fn save_checks(&mut self) {
        // With a study plan, reviews peak just before its goal day.
        if let Some(p) = &self.plan {
            self.checks
                .peak_by(p.deadline, mnemo_core::chat_store::now_secs());
        }
        self.write_daily_note();
        if let Err(e) = self.checks.save(&learner_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::Brain, "Save the quick checks");
            self.activity.fail(id, e.to_string());
        }
    }

    /// Before the answer to the check in the latest reply is counted: if that reply
    /// explained its idea (the usual lesson), the explanation sits on screen above the
    /// check, however long ago it was written, so the answer is not from memory. A reply
    /// that only asks (a refresher's question, a mixed practice) leaves the idea out of
    /// sight, and a right answer after a rest can prove it.
    fn check_in_sight(&mut self, concept: &str) {
        let messages = &self.conversation.messages;
        let Some(i) = messages.len().checked_sub(1) else {
            return;
        };
        if !chat::asks_only(messages, i) {
            self.concepts
                .explained(concept, mnemo_core::chat_store::now_secs());
        }
    }

    /// Notes evidence about a concept in what the learner knows, saves it, and records in
    /// Activity when its status changes.
    fn record_concept(
        &mut self,
        name: &str,
        chat: Option<String>,
        evidence: Option<mnemo_core::mastery::Evidence>,
    ) {
        use mnemo_core::mastery::Status;
        let before = self.concepts.get(name).map(|c| c.status());
        let now = mnemo_core::chat_store::now_secs();
        if !self.concepts.record(name, chat.as_deref(), evidence, now) {
            return;
        }
        if let Err(e) = self.concepts.save(&learner_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::Brain, "Save what you know");
            self.activity.fail(id, e.to_string());
        }
        let Some(c) = self.concepts.get(name) else {
            return;
        };
        let after = c.status();
        if before.is_some_and(|b| b != after) && matches!(after, Status::Solid | Status::Mastered) {
            if let Some(r) = self.review.as_mut() {
                let label = if after == Status::Mastered {
                    "mastered"
                } else {
                    "solid"
                };
                r.grown.retain(|(n, _)| !n.eq_ignore_ascii_case(&c.name));
                r.grown.push((c.name.clone(), label));
            }
        }
        if before.is_some_and(|b| b != after) && after != Status::Learning {
            // Landing is today's success; solid and mastered are earned on later days.
            let title = match after {
                Status::Landed => format!("“{}” landed", c.name),
                _ => format!("“{}” is now {}", c.name, after.label().to_lowercase()),
            };
            let mut lines = vec![c.summary()];
            lines.extend(c.next_step(now));
            self.activity.record(ActivityKind::Brain, title, lines);
        }
    }

    /// Records in Activity how a teach-back went (the finished reply's feedback block), and
    /// counts it in what the learner knows.
    /// Records how a wrap-up went (the finished reply's recall block): each idea's level
    /// as evidence, and one Activity line.
    fn record_recall(&mut self) {
        let Some(r) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::recall_of(&m.text))
        else {
            return;
        };
        self.activity.record(
            ActivityKind::Brain,
            format!(
                "Wrapped up: {} of {} recalled solidly",
                r.solid(),
                r.items.len()
            ),
            r.items
                .iter()
                .map(|i| format!("{}: {}", i.concept, i.level.label().to_lowercase()))
                .collect(),
        );
        // A wrap-up is written in the chat that taught its ideas, with their explanations
        // above it: good practice, but not proof that they were learnt.
        let now = mnemo_core::chat_store::now_secs();
        for item in &r.items {
            self.concepts.explained(&item.concept, now);
            self.record_concept(
                &item.concept,
                self.chat_id.clone(),
                Some(mnemo_core::mastery::Evidence::recall(item.level)),
            );
        }
    }

    /// Saves what the learner knows, noting a failure in Activity.
    fn save_concepts(&mut self) {
        if let Err(e) = self.concepts.save(&learner_dir(&self.projects_dir)) {
            let id = self
                .activity
                .start(ActivityKind::Brain, "Save what you know");
            self.activity.fail(id, e.to_string());
        }
    }

    /// Records how using an idea in a new situation went (the finished reply's
    /// ```` ```transfer ```` block): the try on the idea, and a proof of learning when the
    /// learner spotted and used it unaided. A try that fell short is no evidence against it.
    fn record_transfer(&mut self, asked: chat::OpenSituation, g: mnemo_core::transfer::Graded) {
        use mnemo_core::mastery::{BackLevel, Evidence};
        // The idea the problem was set on; the grading's name for it is the fallback.
        let name = asked
            .concept
            .filter(|c| self.concepts.get(c).is_some())
            .unwrap_or(g.concept);
        let used = mnemo_core::transfer::Use {
            at: mnemo_core::chat_store::now_secs(),
            situation: g.situation,
            level: g.level,
            hints: asked.hints,
        };
        self.activity.record(
            ActivityKind::Brain,
            format!("Used “{name}” somewhere new: {}", used.words()),
            vec![format!("Situation: {}", used.situation)],
        );
        let alone = used.alone();
        self.concepts.record_use(&name, used);
        if alone {
            self.record_concept(
                &name,
                None,
                Some(Evidence::Recall {
                    level: BackLevel::Solid,
                }),
            );
        }
        self.concepts
            .explained(&name, mnemo_core::chat_store::now_secs());
        self.save_concepts();
    }

    fn record_feedback(&mut self) {
        let Some(reply) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
        else {
            return;
        };
        let Some(f) = chat::feedback_of(&reply.text) else {
            return;
        };
        let concept = if f.concept.is_empty() {
            "an idea".to_string()
        } else {
            format!("“{}”", f.concept)
        };
        let mut lines = Vec::new();
        lines.extend(f.right.iter().map(|r| format!("Got: {r}")));
        lines.extend(f.missing.iter().map(|r| format!("Missing: {r}")));
        lines.extend(f.mixed_up.iter().map(|r| format!("Mixed up: {r}")));
        self.activity.record(
            ActivityKind::Brain,
            format!("Taught back {concept}: {}", f.level.label().to_lowercase()),
            lines,
        );
        let name = if f.concept.is_empty() {
            chat::teaching_notes(&self.conversation.messages)
                .last()
                .map(|n| n.concept.clone())
                .unwrap_or_default()
        } else {
            f.concept.clone()
        };
        // Written under an explanation (the reply before the learner's teach-back), it is
        // not from memory; written under a refresher's question, it is.
        let messages = &self.conversation.messages;
        if !messages
            .len()
            .checked_sub(3)
            .is_some_and(|under| chat::asks_only(messages, under))
        {
            self.concepts
                .explained(&name, mnemo_core::chat_store::now_secs());
        }
        self.record_concept(
            &name,
            self.chat_id.clone(),
            Some(mnemo_core::mastery::Evidence::teach_back(f.level)),
        );
    }

    /// Records how a step check went (the finished reply's ```` ```stepcheck ```` block):
    /// an Activity line, and a check for its idea on the first marking of a problem (right
    /// when solved, not right when a step was wrong) and on a solve after fixes (helped: the
    /// mistake and why were on screen). A step check under its lesson is in sight, as a
    /// quick check there is, so it lands the idea but is never proof of learning.
    fn record_steps(&mut self) {
        use mnemo_core::steps::Outcome;
        let messages = &self.conversation.messages;
        let Some(marking) = messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .and_then(|m| chat::marking_of(&m.text))
        else {
            return;
        };
        let Some((asked, steps)) = messages
            .len()
            .checked_sub(2)
            .and_then(|i| messages.get(i))
            .filter(|m| m.speaker == Speaker::User)
            .and_then(|m| mnemo_core::steps::read(&m.text))
        else {
            return;
        };
        let name = if marking.concept.is_empty() {
            asked.to_string()
        } else {
            marking.concept.clone()
        };
        let fixing = chat::step_tries(messages) > 1;
        let under = messages.len().saturating_sub(3);
        let in_sight = !chat::asks_only(messages, under);
        let (title, right) = match marking.outcome() {
            Outcome::Solved => (format!("Step check on “{name}”: solved"), Some(true)),
            Outcome::WrongAt(i) => (
                format!("Step check on “{name}”: step {} needs a fix", i + 1),
                (!fixing).then_some(false),
            ),
            Outcome::Unfinished => (format!("Step check on “{name}”: on track so far"), None),
        };
        let mut lines = vec![format!(
            "{} step{} written",
            steps.len(),
            if steps.len() == 1 { "" } else { "s" }
        )];
        if !marking.why.is_empty() {
            lines.push(format!("Why: {}", marking.why));
        }
        if !marking.next.is_empty() {
            lines.push(format!("Next: {}", marking.next));
        }
        self.activity.record(ActivityKind::Brain, title, lines);
        let Some(right) = right else {
            return;
        };
        if in_sight {
            self.concepts
                .explained(&name, mnemo_core::chat_store::now_secs());
        }
        self.record_concept(
            &name,
            self.chat_id.clone(),
            Some(mnemo_core::mastery::Evidence::Check {
                right,
                guessed: false,
                helped: right && fixing,
                sure: false,
            }),
        );
    }

    /// Counts, in the learner profile, how the previous way of explaining went, now that
    /// the finished reply says how the learner took it, and in what the learner knows how
    /// they took the concept; and notes a change of approach in Activity.
    fn learn_from_reply(&mut self) {
        let notes = chat::teaching_notes(&self.conversation.messages);
        // A problem from a new situation: only its grading counts. Hints on it say nothing
        // about how the idea was explained.
        let said = &self.conversation.messages;
        if let Some((reply, before)) = said.split_last() {
            if let Some(asked) = chat::open_situation(before) {
                if let Some(g) = chat::transfer_of(&reply.text) {
                    self.record_transfer(asked, g);
                }
                return;
            }
        }
        let Some(last) = notes.last() else {
            return;
        };
        // A teach-back's level is counted from its feedback block instead.
        let messages = &self.conversation.messages;
        let teach_back = messages
            .last()
            .is_some_and(|m| chat::feedback_of(&m.text).is_some());
        let reply = messages.len().saturating_sub(1);
        // The learner answering a refresher's question in their own words is recall from
        // memory, graded by this reply's signal; anything else is how they took the
        // explanation before it.
        let recalled = chat::recalled_for(messages, reply, &last.concept);
        let asks = chat::asks_only(messages, reply);
        self.record_concept(
            &last.concept,
            self.chat_id.clone(),
            if teach_back {
                None
            } else if recalled {
                mnemo_core::mastery::Evidence::recalled(last.learner)
            } else {
                mnemo_core::mastery::Evidence::taught(last.learner)
            },
        );
        // How the explanation before this reply went, for that idea across chats.
        let way = (notes.len() >= 2)
            .then(|| {
                let prev = &notes[notes.len() - 2];
                let outcome = mnemo_core::teaching::outcomes(&notes)[notes.len() - 2];
                mnemo_core::mastery::WayResult::from_outcome(outcome)
                    .map(|r| (prev.concept.clone(), prev.approach, r))
            })
            .flatten();
        let mut changed = false;
        // This reply put the idea in front of the learner, unless it only asked about it.
        if !asks {
            self.concepts
                .explained(&last.concept, mnemo_core::chat_store::now_secs());
            changed = true;
        }
        if let Some((concept, approach, result)) = way {
            changed |= self.concepts.record_way(
                &concept,
                approach,
                result,
                mnemo_core::chat_store::now_secs(),
            );
        }
        if !last.builds_on.is_empty() {
            self.concepts.set_builds_on(&last.concept, &last.builds_on);
            changed = true;
        }
        if let Some(subject) = &last.subject {
            changed |= self.concepts.set_subject(&last.concept, subject);
        }
        if changed {
            if let Err(e) = self.concepts.save(&learner_dir(&self.projects_dir)) {
                let id = self
                    .activity
                    .start(ActivityKind::Brain, "Save what you know");
                self.activity.fail(id, e.to_string());
            }
        }
        if self.learner.learn(&notes) {
            if let Err(e) = self.learner.save(&learner_dir(&self.projects_dir)) {
                let id = self
                    .activity
                    .start(ActivityKind::Brain, "Save the learner profile");
                self.activity.fail(id, e.to_string());
            }
        }
        if let Some(start) = last.start {
            self.activity.record(
                ActivityKind::Brain,
                format!("Lesson on “{}”: {}", last.concept, start.label()),
                vec!["Pitched by your answers before the lesson".to_string()],
            );
        }
        if last.learner != mnemo_core::teaching::Signal::New {
            let tries = mnemo_core::teaching::tries(&notes);
            if tries.len() > 1 {
                let lines = tries
                    .iter()
                    .map(|t| {
                        format!(
                            "{}: {}",
                            t.approach,
                            mnemo_core::teaching::outcome_words(t.outcome)
                        )
                    })
                    .collect();
                self.activity.record(
                    ActivityKind::Brain,
                    match (last.learner, tries.iter().rev().nth(1)) {
                        (mnemo_core::teaching::Signal::Understood, Some(prev)) => {
                            format!("“{}” landed {}", last.concept, prev.approach.label())
                        }
                        _ => format!(
                            "Explaining “{}” another way: {}",
                            last.concept,
                            last.approach.label()
                        ),
                    },
                    lines,
                );
            }
        }
    }

    /// Puts the objects a finished reply asked for (its ```` ```palace ```` blocks) in the
    /// memory palace, and records where they went in Activity.
    fn store_in_palace(&mut self) {
        let Some(reply) = self
            .conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
        else {
            return;
        };
        let lessons = chat::palace_lessons(&reply.text);
        if lessons.is_empty() {
            return;
        }
        // Save first so the items can point back to the chat they came from.
        self.save_chat();
        for lesson in lessons {
            let items: Vec<_> = lesson
                .items
                .into_iter()
                .map(|mut i| {
                    i.chat = self.chat_id.clone();
                    i
                })
                .collect();
            let lines: Vec<String> = items
                .iter()
                .map(|i| {
                    if i.image.is_empty() {
                        i.title.clone()
                    } else {
                        format!("{}: {}", i.title, i.image)
                    }
                })
                .collect();
            let placed = self.palace.add(&lesson.topic, items);
            let topic = placed
                .first()
                .and_then(|p| self.palace.palace.houses.get(p.house))
                .map_or_else(String::new, |h| h.topic.clone());
            let built = placed.iter().any(|p| p.new_house);
            self.activity.record(
                ActivityKind::Brain,
                format!(
                    "{} {} to the {topic} house",
                    if built {
                        "Built a house and added"
                    } else {
                        "Added"
                    },
                    match placed.len() {
                        1 => "1 object".to_string(),
                        n => format!("{n} objects"),
                    }
                ),
                lines,
            );
            if let Some(e) = &self.palace.error {
                let id = self
                    .activity
                    .start(ActivityKind::Brain, "Save the memory palace");
                self.activity.fail(id, e.clone());
            }
        }
    }

    /// Saves the open chat to `chats_dir` (nothing for an empty chat). A failure is shown in
    /// Activity; the chat itself carries on.
    fn save_chat(&mut self) {
        if self.conversation.is_empty() {
            return;
        }
        let id = match &self.chat_id {
            Some(id) => id.clone(),
            None => {
                let id = chat_store::new_id(&self.chats_dir);
                self.chat_id = Some(id.clone());
                self.chat_created = chat_store::now_secs();
                id
            }
        };
        let mut saved = SavedChat {
            id,
            created: self.chat_created,
            updated: 0,
            project: self.project.as_ref().map(|p| p.meta.name.clone()),
            title: self.chat_title.clone(),
            conversation: self.conversation.clone(),
        };
        match chat_store::save(&self.chats_dir, &mut saved) {
            Ok(_) => self.chat_history = chat_store::list(&self.chats_dir),
            Err(e) => {
                let id = self.activity.start(
                    ActivityKind::File,
                    format!("Save chat “{}”", self.conversation.title()),
                );
                self.activity.fail(id, e.to_string());
            }
        }
    }

    /// Replaces the open chat with a saved one.
    fn open_chat(&mut self, id: &str) {
        self.recap = None;
        self.recap_note = None;
        self.ready_check = None;
        self.roleplay = None;
        self.roleplay_setup = None;
        self.placement = None;
        self.end_stream(true);
        self.stop_research("Left for another chat");
        self.outbox.clear();
        self.teach_back = None;
        self.attempting = false;
        self.steps_for = None;
        self.history_open = false;
        self.cards_open = false;
        self.confirm_delete = None;
        match chat_store::load(&self.chats_dir, id) {
            Ok(saved) => {
                self.activity.record(
                    ActivityKind::File,
                    format!("Open chat “{}”", saved.conversation.title()),
                    vec![format!("{} messages", saved.conversation.messages.len())],
                );
                self.chat_blocks = saved
                    .conversation
                    .messages
                    .iter()
                    .map(|m| match m.speaker {
                        Speaker::User => Vec::new(),
                        Speaker::Mnemo => chat::blocks(&m.text),
                    })
                    .collect();
                self.conversation = saved.conversation;
                self.chat_title = saved.title;
                self.editing = None;
                let paper = self.papers.for_chat(&saved.id).map(|p| p.id.clone());
                self.set_paper(paper);
                self.chat_id = Some(saved.id);
                self.chat_created = saved.created;
                self.anim_clocks.clear();
                self.plots.clear();
                self.says.clear();
                self.plays.clear();
                self.revealed.clear();
                self.selecting = None;
                self.video_connect = None;
                self.close_chat_player();
            }
            Err(e) => {
                let a = self.activity.start(ActivityKind::File, "Open chat");
                self.activity.fail(a, e.to_string());
                self.chat_history = chat_store::list(&self.chats_dir);
            }
        }
    }

    fn rename_chat(&mut self, id: &str, draft: &str) {
        let title = chat_store::clean_title(draft);
        match chat_store::rename(&self.chats_dir, id, title.clone()) {
            Ok(()) => {
                if self.chat_id.as_deref() == Some(id) {
                    self.chat_title = title.clone();
                }
                self.activity.record(
                    ActivityKind::File,
                    match &title {
                        Some(t) => format!("Rename chat to “{t}”"),
                        None => "Reset a chat's title to its first question".into(),
                    },
                    vec![],
                );
            }
            Err(e) => {
                let a = self.activity.start(ActivityKind::File, "Rename chat");
                self.activity.fail(a, e.to_string());
            }
        }
        self.chat_history = chat_store::list(&self.chats_dir);
    }

    /// Replaces user message `i` with `text`, drops everything after it and asks again,
    /// like editing a message on claude.ai.
    fn resend_from(&mut self, i: usize, text: String) {
        if self
            .conversation
            .messages
            .get(i)
            .is_none_or(|m| m.speaker != Speaker::User)
        {
            return;
        }
        self.end_stream(true);
        // An edited message keeps the photo it was sent with.
        if let Some(p) = self.conversation.messages[i].images.first() {
            self.photo = Some(PathBuf::from(p));
        }
        let dropped = self.conversation.messages.len() - i;
        self.activity.record(
            ActivityKind::Thinking,
            format!("Edit message {} and ask again", i / 2 + 1),
            vec![format!(
                "{dropped} message{} replaced",
                if dropped == 1 { "" } else { "s" }
            )],
        );
        self.conversation.truncate(i);
        self.chat_blocks.truncate(i);
        self.anim_clocks.retain(|(m, _), _| *m < i);
        self.plots.retain(|(m, _), _| *m < i);
        self.says.retain(|(m, _), _| *m < i);
        self.plays.retain(|(m, _), _| *m < i);
        self.revealed.retain(|(m, _)| *m < i);
        self.hovered_message = None;
        self.ask(text);
    }

    fn delete_chat(&mut self, id: &str) {
        self.confirm_delete = None;
        let title = self
            .chat_history
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| "chat".to_string(), |c| c.title.clone());
        match chat_store::delete(&self.chats_dir, id) {
            Ok(()) => {
                self.activity
                    .record(ActivityKind::File, format!("Delete chat “{title}”"), vec![]);
                if self.chat_id.as_deref() == Some(id) {
                    // The open chat was deleted: start a fresh one.
                    self.end_stream(true);
                    self.outbox.clear();
                    self.chat_id = None;
                    self.chat_title = None;
                    self.editing = None;
                    self.conversation = Conversation::default();
                    self.chat_blocks.clear();
                    self.anim_clocks.clear();
                    self.plots.clear();
                    self.says.clear();
                    self.plays.clear();
                    self.says.clear();
                    self.plays.clear();
                    self.plots.clear();
                    self.says.clear();
                    self.plays.clear();
                    self.says.clear();
                    self.plays.clear();
                    self.revealed.clear();
                    self.selecting = None;
                    self.video_connect = None;
                    self.close_chat_player();
                }
            }
            Err(e) => {
                let a = self
                    .activity
                    .start(ActivityKind::File, format!("Delete chat “{title}”"));
                self.activity.fail(a, e.to_string());
            }
        }
        self.chat_history = chat_store::list(&self.chats_dir);
    }

    fn send_part_chat(&mut self) {
        let Some(i) = self.selected else { return };
        let draft = std::mem::take(&mut self.draft);
        if draft.trim().is_empty() {
            return;
        }
        let part = &self.scene.parts[i];
        let id = self.activity.start(
            ActivityKind::Thinking,
            format!("Answer about the {}", part.name.to_lowercase()),
        );
        self.activity.note(
            id,
            "Context: this part, its neighbours and its assembly step (not the main chat)",
        );
        self.activity
            .note(id, "No AI provider connected yet: placeholder reply");
        let thread = self.part_chats.entry(part.id.clone()).or_default();
        thread.push(ChatLine {
            from_user: true,
            text: draft,
        });
        thread.push(ChatLine {
            from_user: false,
            text: format!(
                "(No AI connected in this spike.) In the real app, a fast model would answer here \
                 using only what is known about the {} and its neighbours.",
                part.name
            ),
        });
        self.activity.finish(id);
    }

    fn view(&self) -> Element<'_, Message> {
        if let Some(p) = self.player.as_ref().filter(|p| p.full) {
            return container(chat::player_view(p, true))
                .padding(12)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_: &iced::Theme| container::Style {
                    background: Some(iced::Background::Color(Color::BLACK)),
                    ..container::Style::default()
                })
                .into();
        }
        let home = self.conversation.is_empty() && board::stage(self) == board::Stage::Lesson;
        let mut layout = Row::new().push(board::rail(self)).push(board::drawer(self));
        if home {
            layout = layout.push(
                container(chat::home(self))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(ui::page),
            );
        } else {
            layout = layout.push(container(board::view(self)).width(Length::Fill));
            if self.chat_open {
                layout = layout.push(chat::panel(self));
            }
        }
        if self.search_all.is_some() {
            return iced::widget::stack![layout, shortcuts::search(self)].into();
        }
        if self.shortcuts_open {
            return iced::widget::stack![layout, shortcuts::sheet()].into();
        }
        layout.into()
    }

    /// One tab in the strip above the main area, with an optional close button.
    fn tab<'a>(
        lead: Element<'a, Message>,
        label: String,
        active: bool,
        on_press: Message,
        close: Option<Message>,
        badge: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let mut content = row![
            lead,
            text(label)
                .size(13)
                .color(if active { TEXT } else { ui::MUTED })
                .wrapping(text::Wrapping::None)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Some(b) = badge {
            content = content.push(b);
        }
        if let Some(msg) = close {
            content = content.push(
                button(icon(&ui::CLOSE, 13.0, MUTED))
                    .padding(2)
                    .style(ui::icon_button)
                    .on_press(msg),
            );
        }
        button(content)
            .padding([6, 10])
            .style(ui::file_tab(active))
            .on_press(on_press)
            .into()
    }

    /// The 3D model, the palace, the editor or an open file, on the board.
    pub fn workspace(&self) -> Element<'_, Message> {
        container(
            column![
                self.top_bar(),
                container(self.main_area())
                    .width(Length::Fill)
                    .height(Length::Fill)
            ]
            .spacing(12)
            .padding([14, 20]),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(ui::stage)
        .into()
    }

    fn top_bar(&self) -> Element<'_, Message> {
        let chat_toggle = button(icon(&ui::CHAT, 18.0, ui::TEXT))
            .padding(8)
            .style(ui::quiet_button(!self.chat_open))
            .on_press(Message::ToggleChat);
        let mut tabs = Row::new().spacing(4).align_y(Alignment::Center);
        tabs = tabs.push(Self::tab(
            icon(&ui::CUBE, 15.0, ui::file_icon(Path::new("x.glb")).1),
            self.scene.name.clone(),
            self.active.is_none() && !self.editor_shown && !self.palace_shown,
            Message::ShowModel,
            None,
            None,
        ));
        tabs = tabs.push(Self::tab(
            icon(&ui::HOUSE, 15.0, ui::ACCENT_INK),
            "Memory palace".into(),
            self.active.is_none() && self.palace_shown,
            Message::ShowPalace,
            None,
            match self.palace.due_now() {
                0 => None,
                n => Some(ui::count_badge(n)),
            },
        ));
        if self.editor_open {
            tabs = tabs.push(Self::tab(
                icon(&ui::CUBE, 15.0, ui::ACCENT_INK),
                "Engine editor".into(),
                self.active.is_none() && self.editor_shown && !self.palace_shown,
                Message::ShowEditor,
                Some(Message::CloseEditor),
                None,
            ));
        }
        for (i, f) in self.opened.iter().enumerate() {
            let (handle, colour) = ui::file_icon(f.path());
            tabs = tabs.push(Self::tab(
                icon(handle, 15.0, colour),
                file_name(f.path()),
                self.active == Some(i),
                Message::ActivateTab(i),
                Some(Message::CloseTab(i)),
                None,
            ));
        }
        row![container(tabs).width(Length::Fill).clip(true), chat_toggle]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
    }

    /// "Project / notes / file.md" above an open file, the file name brightest.
    fn breadcrumb(&self, path: &Path) -> Element<'_, Message> {
        let mut parts: Vec<String> = Vec::new();
        match &self.project {
            Some(p) => {
                parts.push(p.meta.name.clone());
                if let Ok(rel) = path.strip_prefix(&p.root) {
                    parts.extend(rel.iter().map(|c| c.to_string_lossy().into_owned()));
                }
            }
            None => parts.push(file_name(path)),
        }
        let last = parts.len().saturating_sub(1);
        let mut r = Row::new().spacing(6).align_y(Alignment::Center);
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 {
                r = r.push(text("/").size(13).color(FAINT));
            }
            r = r.push(if i == last {
                text(part).size(13).color(TEXT).font(Font {
                    weight: Weight::Medium,
                    ..ui::BODY
                })
            } else {
                text(part).size(13).color(MUTED)
            });
        }
        container(r).padding([10, 16]).into()
    }

    fn main_area(&self) -> Element<'_, Message> {
        let Some(file) = self.active.and_then(|i| self.opened.get(i)) else {
            if self.palace_shown {
                return palace_view::view(self);
            }
            return match self.editor.as_ref().filter(|_| self.editor_shown) {
                Some(ed) => ed.view(),
                None => self.explorer(),
            };
        };
        let body: Element<'_, Message> = match file {
            OpenedFile::Text {
                lines, truncated, ..
            } => {
                let digits = lines.len().max(1).to_string().len() as f32;
                let gutter = digits * 8.0 + 8.0;
                let mut col = Column::new().spacing(3);
                for (n, line) in lines.iter().enumerate() {
                    let mut spans: Vec<Span<'_, (), Font>> = line
                        .iter()
                        .map(|c| {
                            span(c.text.as_str())
                                .color_maybe(c.color)
                                .font_maybe(c.font)
                        })
                        .collect();
                    if spans.is_empty() {
                        spans.push(span(" "));
                    }
                    col = col.push(
                        row![
                            text((n + 1).to_string())
                                .font(Font::MONOSPACE)
                                .size(13)
                                .color(FAINT)
                                .width(gutter)
                                .align_x(Alignment::End),
                            rich_text(spans)
                                .font(Font::MONOSPACE)
                                .size(13)
                                .color(TEXT)
                                .width(Length::Fill),
                        ]
                        .spacing(18),
                    );
                }
                if *truncated {
                    col = col.push(
                        text(format!(
                            "Only the first {} lines (up to 1 MB) are shown.",
                            lines.len()
                        ))
                        .size(12)
                        .color(MUTED),
                    );
                }
                scrollable(container(col).padding([12, 16]).width(Length::Fill))
                    .height(Length::Fill)
                    .into()
            }
            OpenedFile::Markdown { content, .. } => scrollable(
                container(
                    container(markdown::view_with(
                        content.items(),
                        chat::markdown_settings(),
                        &chat::PaperCode,
                    ))
                    .max_width(chat::READING_WIDTH),
                )
                .padding([12, 16])
                .width(Length::Fill),
            )
            .into(),
            OpenedFile::Image { handle, .. } => {
                container(image(handle.clone()).content_fit(iced::ContentFit::Contain))
                    .padding(16)
                    .center(Length::Fill)
                    .into()
            }
            OpenedFile::Other { path, .. }
                if self.player.as_ref().map(|p| &p.place)
                    == Some(&PlayerPlace::File(path.clone())) =>
            {
                let p = self.player.as_ref().expect("checked above");
                container(container(chat::player_view(p, false)).max_width(960))
                    .padding(16)
                    .center_x(Length::Fill)
                    .into()
            }
            OpenedFile::Other { path, kind, size } => {
                let what = match kind {
                    FileKind::Video => "Video",
                    FileKind::Audio => "Audio",
                    FileKind::Pdf => "PDF",
                    _ => "File",
                };
                let (handle, colour) = ui::file_icon(path);
                container(
                    column![
                        icon(handle, 40.0, colour),
                        text(file_name(path)).size(20),
                        text(format!("{what} · {}", format_size(*size)))
                            .size(14)
                            .color(MUTED),
                        if *kind == FileKind::Video {
                            Element::from(
                                row![
                                    button(text("Play").size(14).color(ui::ON_ACCENT))
                                        .padding([7, 16])
                                        .style(ui::round(ui::ACCENT, true))
                                        .on_press(Message::PlayerOpen(
                                            PlayerPlace::File(path.clone()),
                                            path.clone(),
                                            file_name(path).to_string(),
                                        )),
                                    button(text("Open in default app").size(14))
                                        .padding([7, 14])
                                        .style(ui::chip)
                                        .on_press(Message::OpenExternally(path.clone())),
                                ]
                                .spacing(8),
                            )
                        } else {
                            column![
                                text("Mnemo can't preview this kind of file yet.")
                                    .size(14)
                                    .color(MUTED),
                                button(text("Open in default app").size(14))
                                    .padding([7, 14])
                                    .style(ui::chip)
                                    .on_press(Message::OpenExternally(path.clone())),
                            ]
                            .spacing(10)
                            .align_x(Alignment::Center)
                            .into()
                        },
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .center(Length::Fill)
                .into()
            }
        };
        container(column![
            self.breadcrumb(file.path()),
            ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER),
            body
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(ui::editor_panel)
        .into()
    }

    fn explorer(&self) -> Element<'_, Message> {
        let viewer = shader(Viewer {
            scene: self.scene.clone(),
            scene_key: self.scene_key,
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            pose: Pose {
                explode: self.explode,
                distance: self.distance,
                crank_deg: self.engine.crank_deg,
                running: self.engine.running,
                cut: None,
            },
            cutaway: self.engine.cutaway && self.scene.has_cutaway(),
            // The part the caption talks about is outlined like a hovered part.
            hovered: self
                .hovered
                .or(self.captions.current().and_then(|c| c.part)),
            selected: self.selected,
            tints: engine_run::tints(&self.scene, &self.engine),
            track_pointer: false,
            frame_part: None,
            camera_move: None,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let controls = row![
            text("Explode").width(70),
            slider(0.0..=1.0, self.explode, Message::SetExplode)
                .step(0.001f32)
                .style(ui::slider),
            text(format!("{:>3.0}%", self.explode * 100.0)).width(48),
            button(text("Reset view").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::ResetView),
            button(text("Open editor").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::ShowEditor),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center);

        let hover_label = match self.hovered {
            Some(i) => format!("Hover: {}", self.scene.parts[i].name),
            None => "Drag to orbit • scroll to pull apart • Cmd/Ctrl+scroll to zoom • click a part"
                .into(),
        };
        let mut view = iced::widget::Stack::new()
            .push(Element::from(viewer).map(Message::Viewer))
            .width(Length::Fill)
            .height(Length::Fill);
        if let Some(c) = self.captions.current() {
            view = view.push(container(engine_captions::card(c)).padding(14));
        }
        let mut col = column![
            container(view).width(Length::Fill).height(Length::Fill),
            text(hover_label).size(13),
            controls
        ]
        .spacing(8);
        if let Some(panel) = engine_run::panel(self) {
            col = col.push(panel);
        }
        col.into()
    }
}

#[cfg(test)]
mod code_colour_tests {
    use super::*;

    /// Every Base16Ocean colour in real highlighted code maps to an ink colour from the
    /// theme: comments faint, keywords, strings and numbers each their own colour.
    #[test]
    fn code_is_highlighted_in_ink() {
        let src = "// a comment\nfn main() {\n    let s: String = \"hi\".to_string();\n    let n = 42;\n}\n";
        let lines = highlight(src, "rs");
        let colour_of = |needle: &str| {
            lines
                .iter()
                .flatten()
                .find(|c| c.text.contains(needle))
                .and_then(|c| c.color)
        };
        assert_eq!(colour_of("a comment"), Some(ui::FAINT));
        assert_eq!(colour_of("fn"), Some(ui::CODE_KEYWORD));
        assert_eq!(
            colour_of("\"hi\"").or(colour_of("hi")),
            Some(ui::CODE_STRING)
        );
        assert_eq!(colour_of("42"), Some(ui::CODE_NUMBER));
    }
}

#[cfg(test)]
mod photo_tests {
    use super::*;

    #[test]
    fn a_photo_gets_a_free_name_and_loads_for_claude() {
        let dir = std::env::temp_dir().join(format!("mnemo-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = unused_name(&dir, "q3.png");
        assert_eq!(first, dir.join("q3.png"));
        std::fs::write(&first, b"\x89PNG").unwrap();
        assert_eq!(unused_name(&dir, "q3.png"), dir.join("q3 2.png"));
        let paths = vec![
            first.to_string_lossy().into_owned(),
            dir.join("gone.png").to_string_lossy().into_owned(),
        ];
        let images = load_images(&paths);
        assert_eq!(images.len(), 1, "a missing file is left out");
        assert_eq!(images[0].media_type, "image/png");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    fn review(total: usize, at: usize, right: usize, helped: usize) -> Review {
        let blank = mnemo_core::blank::parse_block(
            r#"{"prompt": "The cam turns at ___ speed.", "answers": ["half"]}"#,
        )
        .unwrap();
        Review {
            queue: (0..total).collect(),
            at,
            first: total,
            check: mnemo_core::checks::Check::Blank(blank),
            fresh: false,
            picked: None,
            typed: None,
            ordered: None,
            sure: None,
            dont_know: false,
            hinted: false,
            turned: false,
            grade: None,
            what: "quick check",
            right,
            helped,
            relearnt: 0,
            hard: Vec::new(),
            grown: Vec::new(),
            hunch: None,
        }
    }

    #[test]
    fn a_hard_card_asks_for_another_way_with_its_answer() {
        use mnemo_core::checks::{Deck, Outcome};
        use mnemo_core::palace::DAY;
        let blank = mnemo_core::blank::parse_block(
            r#"{"prompt": "The cam turns at ___ speed.", "answers": ["half"]}"#,
        )
        .unwrap();
        let mut d = Deck::default();
        let i = d.add(
            mnemo_core::checks::Check::Blank(blank),
            None,
            "Cam speed",
            Outcome::Right,
            0,
        );
        assert_eq!(rescue_message(&d.cards[i]), None);
        for day in 1..=4 {
            d.record(i, Outcome::Missed, day * DAY);
        }
        let ask = rescue_message(&d.cards[i]).unwrap();
        assert!(ask.starts_with("I keep missing this in my reviews: “The cam turns at ___ speed.”"));
        assert!(ask.contains("(the answer is “half”)"));
        assert!(ask.contains("Teach “Cam speed” again, a different way"));
    }

    /// Finished, or left after the last answer, reads as a whole review; left earlier, it
    /// says how many are still due. Hinted rights are counted.
    #[test]
    fn review_summary_counts_what_was_done() {
        assert_eq!(
            review_summary(&review(1, 1, 1, 0), 1),
            (
                "Reviewed 1 quick check".to_string(),
                vec!["1 of 1 right".to_string()]
            )
        );
        assert_eq!(
            review_summary(&review(3, 2, 2, 1), 3),
            (
                "Reviewed 3 quick checks".to_string(),
                vec!["2 of 3 right".to_string(), "1 after a hint".to_string()]
            )
        );
        assert_eq!(
            review_summary(&review(3, 0, 1, 0), 1),
            (
                "Reviewed 1 of 3 quick checks".to_string(),
                vec![
                    "1 of 1 right".to_string(),
                    "Stopped part-way: 2 still due for next time".to_string()
                ]
            )
        );
    }

    /// A missed check comes back at the end of the review until it is right once, and at
    /// most three times in all; second tries are counted apart from the score.
    #[test]
    fn a_missed_check_comes_back_until_it_is_right() {
        let mut r = review(3, 0, 0, 0);
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 2, 0]);
        assert!(r.comes_back() && !r.retry());
        r.at = 1;
        r.count(true, false);
        r.at = 2;
        r.count(true, true);
        assert_eq!((r.right, r.helped, r.queue.len()), (2, 1, 4));
        assert!(!r.comes_back());
        // The second try: missed again, so once more; then it is left for later.
        r.at = 3;
        assert!(r.retry());
        assert_eq!(r.done(), 3, "every check has had its first try");
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 2, 0, 0]);
        r.at = 4;
        r.count(false, false);
        assert_eq!(r.queue.len(), 5, "asked three times at most");
        assert!(!r.comes_back());
        assert_eq!(
            (r.right, r.relearnt),
            (2, 0),
            "second tries don't change the score"
        );
        r.at = 5;
        assert!(r.finished());

        // Right on the second try: counted as relearnt, and not asked again.
        let mut r = review(2, 0, 0, 0);
        r.count(false, false);
        r.at = 1;
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 0, 1]);
        r.at = 2;
        r.count(true, false);
        r.at = 3;
        r.count(true, true);
        assert_eq!((r.right, r.helped, r.relearnt, r.queue.len()), (0, 0, 2, 4));
        assert_eq!(
            review_summary(&r, r.first),
            (
                "Reviewed 2 quick checks".to_string(),
                vec![
                    "0 of 2 right".to_string(),
                    "2 right on another try".to_string()
                ]
            )
        );
        // Left during the second tries, it still reads as a whole review.
        r.at = 2;
        assert_eq!(r.done(), 2);
    }

    /// A reported check leaves the review: shown and unanswered, it goes from the count
    /// and the next one shows; answered, only its later tries go.
    #[test]
    fn a_reported_check_leaves_the_review() {
        let deck = mnemo_core::checks::Deck::default();
        let mut r = review(3, 0, 0, 0);
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 2, 0]);
        r.at = 1;
        r.drop_card(1, &deck, 0);
        assert_eq!((r.queue.clone(), r.first, r.at), (vec![0, 2, 0], 2, 1));
        r.picked = Some(0);
        assert!(r.answered());
        r.at = 0;
        r.drop_card(0, &deck, 0);
        assert_eq!(
            (r.queue.clone(), r.first),
            (vec![0, 2], 2),
            "its retry goes"
        );
    }
}

#[cfg(test)]
mod outbox_tests {
    use super::*;

    fn q(text: &str) -> Queued {
        Queued {
            text: text.into(),
            teach_back: None,
            attempting: false,
            steps_for: None,
        }
    }

    #[test]
    fn sends_in_the_order_written() {
        let mut o = Outbox::default();
        o.push(q("a"));
        o.push(q("b"));
        assert_eq!(o.take_next(), Some(q("a")));
        assert_eq!(o.take_next(), Some(q("b")));
        assert_eq!(o.take_next(), None);
    }

    #[test]
    fn remove_takes_one_out() {
        let mut o = Outbox::default();
        o.push(q("a"));
        o.push(q("b"));
        assert_eq!(o.remove(5), None);
        assert_eq!(o.remove(0), Some(q("a")));
        assert_eq!(o.items, [q("b")]);
    }

    #[test]
    fn edit_keeps_the_composer_draft_in_its_place() {
        let mut o = Outbox::default();
        o.push(q("a"));
        o.push(q("b"));
        o.push(q("c"));
        // Empty composer: the item simply comes out.
        assert_eq!(o.edit(0, None), Some(q("a")));
        assert_eq!(o.items, [q("b"), q("c")]);
        // Something typed: it takes the edited item's turn, so nothing is lost.
        assert_eq!(o.edit(1, Some(q("draft"))), Some(q("c")));
        assert_eq!(o.items, [q("b"), q("draft")]);
        assert_eq!(o.edit(9, Some(q("x"))), None);
        assert_eq!(o.items.len(), 2);
    }
}
