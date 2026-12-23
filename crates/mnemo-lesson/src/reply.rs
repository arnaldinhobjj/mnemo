//! Reading a tutor's reply: the text, pictures, checks, cards and marks in it, and what a
//! learner's message answers. No window needed, so the Mac app and the web app share it.

use mnemo_core::blank::{self, Blank};
use mnemo_core::chat::{ChatMessage, Speaker};
use mnemo_core::diagnosis::{self, Diagnosis};
use mnemo_core::feedback::{self, Feedback};
use mnemo_core::mastery;
use mnemo_core::order::{self, Order};
use mnemo_core::palace::{self, Lesson};
use mnemo_core::quiz::{self, Quiz};
use mnemo_core::recall::{self, Recall};
use mnemo_core::steps::{self, Marking, Problem};
use mnemo_core::teaching::{self, Approach, Note};
use mnemo_core::transfer;
use mnemo_core::video::{self, Storyboard};

use crate::animations::{self, Animation, Segment};
use crate::scenes::Scene;

/// A piece of a message: Markdown, a teaching animation, or the objects a lesson
/// put in the memory palace.
#[derive(Debug, Clone)]
pub enum Block {
    Markdown(String),
    Animation(Animation),
    /// An animation covered until the learner predicts what it will show (or skips).
    Predict(Animation),
    /// A short animated scene the reply wrote for what it explains.
    Scene(Box<Scene>),
    /// A 3D model the reply made, which the learner turns, takes apart and runs.
    Model(Box<mnemo_3d::Model>),
    Palace(Lesson),
    /// A lesson's explainer video (its storyboard; the clips are made in the background).
    Video(Storyboard),
    /// How this reply teaches: shown as one small line ("Explained as a song").
    Teaching(Note),
    /// A check question answered with one click.
    Quiz(Quiz),
    /// A fill-in-the-blank check: the learner types the missing word.
    Blank(Blank),
    /// A "put these in order" check: the learner taps the steps into place.
    Order(Order),
    /// Feedback on the learner's own explanation (teaching it back).
    Feedback(Feedback),
    /// How well each idea was recalled when wrapping up.
    Recall(Recall),
    /// How using an idea in a new situation went.
    Transfer(transfer::Graded),
    /// Memory cards the reply made for later reviews.
    Cards(mnemo_core::flash::Set),
    /// The questions asked before a lesson, to find out what the learner already knows.
    Diagnose(Diagnosis),
    /// A problem to work out in the learner's own steps (step check).
    Problem(Problem),
    /// How the learner's steps went: the first wrong one and why.
    Marking(Marking),
    /// The lessons of a study plan, in order.
    Plan(Vec<String>),
    /// A graph: curves, points and sliders (also the learner's own graphing calculator).
    Plot(mnemo_core::plot::Plot),
    /// A phrase to say aloud, checked word by word.
    Say(mnemo_core::pronounce::Say),
    /// A short JavaScript program to run in the sandbox.
    Playground(String),
    /// A two-voice spoken recap of the lesson.
    Recap(mnemo_core::recap::Recap),
}

/// Parses a message's text into the blocks shown in the chat.
pub fn blocks(reply: &str) -> Vec<Block> {
    let mut out = Vec::new();
    for piece in split_palace(reply) {
        match piece {
            Err(lesson) => out.push(Block::Palace(lesson)),
            Ok(text) => {
                for piece in split_fence(text, VIDEO_FENCE, video::parse_block) {
                    match piece {
                        Err(board) => out.push(Block::Video(board)),
                        Ok(text) => text_blocks(text, &mut out),
                    }
                }
            }
        }
    }
    out
}

/// The teaching notes, quizzes, feedback, animations and Markdown in a piece of reply text.
fn text_blocks(text: &str, out: &mut Vec<Block>) {
    fenced(
        text,
        TEACHING_FENCE,
        teaching::parse_block,
        Block::Teaching,
        out,
        &|t, out| {
            fenced(
                t,
                QUIZ_FENCE,
                quiz::parse_block,
                Block::Quiz,
                out,
                &|t, out| {
                    fenced(
                        t,
                        BLANK_FENCE,
                        blank::parse_block,
                        Block::Blank,
                        out,
                        &|t, out| {
                            fenced(
                                t,
                                COMPLETE_FENCE,
                                blank::parse_complete,
                                Block::Blank,
                                out,
                                &rest_blocks,
                            )
                        },
                    )
                },
            )
        },
    );
}

/// Ordering checks, teach-back feedback, wrap-up grades, then animations and Markdown.
fn rest_blocks(text: &str, out: &mut Vec<Block>) {
    fenced(
        text,
        ORDER_FENCE,
        order::parse_block,
        Block::Order,
        out,
        &|t, out| {
            fenced(
                t,
                FEEDBACK_FENCE,
                feedback::parse_block,
                Block::Feedback,
                out,
                &|t, out| {
                    fenced(
                        t,
                        RECALL_FENCE,
                        recall::parse_block,
                        Block::Recall,
                        out,
                        &|t, out| {
                            fenced(
                                t,
                                CARDS_FENCE,
                                mnemo_core::flash::parse_block,
                                Block::Cards,
                                out,
                                &|t, out| {
                                    fenced(
                                        t,
                                        DIAGNOSE_FENCE,
                                        diagnosis::parse_block,
                                        Block::Diagnose,
                                        out,
                                        &transfer_blocks,
                                    )
                                },
                            )
                        },
                    )
                },
            )
        },
    );
}

/// Splits out one kind of fenced block, handing the text around them to `rest`.
fn fenced<T>(
    text: &str,
    fence: &str,
    parse: impl Fn(&str) -> Option<T>,
    wrap: fn(T) -> Block,
    out: &mut Vec<Block>,
    rest: &dyn Fn(&str, &mut Vec<Block>),
) {
    for piece in split_fence(text, fence, parse) {
        match piece {
            Err(found) => out.push(wrap(found)),
            Ok(text) => rest(text, out),
        }
    }
}

/// The grading of an idea used somewhere new, then step checks and the rest.
fn transfer_blocks(text: &str, out: &mut Vec<Block>) {
    fenced(
        text,
        TRANSFER_FENCE,
        transfer::parse_block,
        Block::Transfer,
        out,
        &step_blocks,
    );
}

/// Step check problems and their markings, then animations and Markdown.
fn step_blocks(text: &str, out: &mut Vec<Block>) {
    fenced(
        text,
        PROBLEM_FENCE,
        steps::parse_problem,
        Block::Problem,
        out,
        &|t, out| {
            fenced(
                t,
                STEPCHECK_FENCE,
                steps::parse_marking,
                Block::Marking,
                out,
                &|t, out| {
                    fenced(
                        t,
                        PLAN_FENCE,
                        mnemo_core::plan::parse_block,
                        Block::Plan,
                        out,
                        &|t, out| {
                            fenced(
                                t,
                                PLOT_FENCE,
                                mnemo_core::plot::parse_block,
                                Block::Plot,
                                out,
                                &|t, out| {
                                    fenced(
                                        t,
                                        SAY_FENCE,
                                        mnemo_core::pronounce::parse_block,
                                        Block::Say,
                                        out,
                                        &|t, out| {
                                            fenced(
                                                t,
                                                PLAYGROUND_FENCE,
                                                mnemo_core::playground::parse_block,
                                                Block::Playground,
                                                out,
                                                &|t, out| {
                                                    fenced(
                                                        t,
                                                        RECAP_FENCE,
                                                        mnemo_core::recap::parse_block,
                                                        Block::Recap,
                                                        out,
                                                        &plain_blocks,
                                                    )
                                                },
                                            )
                                        },
                                    )
                                },
                            )
                        },
                    )
                },
            )
        },
    );
}

/// Models the tutor made, then animations and Markdown.
fn plain_blocks(text: &str, out: &mut Vec<Block>) {
    fenced(
        text,
        MODEL_FENCE,
        |body| mnemo_3d::Model::parse(body).ok().map(Box::new),
        Block::Model,
        out,
        &moving_blocks,
    );
}

/// Animations and Markdown.
fn moving_blocks(text: &str, out: &mut Vec<Block>) {
    out.extend(animations::split(text).into_iter().map(|seg| match seg {
        Segment::Text(t) => Block::Markdown(keep_quote_lines(t)),
        Segment::Animation(a) => Block::Animation(a),
        Segment::Predict(a) => Block::Predict(a),
        Segment::Scene(sc) => Block::Scene(sc),
    }))
}

const PALACE_FENCE: &str = "```palace";
const VIDEO_FENCE: &str = "```video";
const TEACHING_FENCE: &str = "```teaching";
pub const QUIZ_FENCE: &str = "```quiz";
const FEEDBACK_FENCE: &str = "```feedback";
const RECALL_FENCE: &str = "```recall";
const TRANSFER_FENCE: &str = "```transfer";
const BLANK_FENCE: &str = "```blank";
const COMPLETE_FENCE: &str = "```complete";
const ORDER_FENCE: &str = "```order";
pub const CARDS_FENCE: &str = "```cards";
const PROBLEM_FENCE: &str = "```problem";
const STEPCHECK_FENCE: &str = "```stepcheck";
const PLAN_FENCE: &str = "```plan";
pub const PLOT_FENCE: &str = "```plot";
const MODEL_FENCE: &str = "```model";
const SAY_FENCE: &str = "```say";
pub const PLAYGROUND_FENCE: &str = "```playground";
const RECAP_FENCE: &str = "```recap";

/// `reply` with the JSON of its `n`th readable `plot` block (from 0) replaced by `json`.
pub fn replace_plot(reply: &str, n: usize, json: &str) -> Option<String> {
    let mut from = 0;
    let mut seen = 0;
    loop {
        let start = from + animations::find_fence(&reply[from..], PLOT_FENCE)?;
        let body = start + PLOT_FENCE.len();
        let close = body + reply.get(body..)?.find("\n```")?;
        if mnemo_core::plot::parse_block(&reply[body..close]).is_some() {
            if seen == n {
                return Some(format!("{}\n{json}{}", &reply[..body], &reply[close..]));
            }
            seen += 1;
        }
        from = close + 4;
    }
}

/// What `/graph` puts in the chat: a graph with nothing on it yet.
/// The reply that opens an empty code playground (`/code`), made without asking Claude.
pub fn playground_reply() -> String {
    format!(
        "Here's a playground for JavaScript. Press **Edit** to write your own, then **Run**; \
`console.log` prints a line.\n\n{PLAYGROUND_FENCE}\n{}\n```",
        "// Try changing this, then Run.\nconst squares = [1, 2, 3, 4].map((n) => n * n);\nconsole.log(squares);"
    )
}

pub fn graph_reply() -> String {
    format!(
        "Here's a graph to try functions on. Type one below it, such as `y = x^2 - 3`, and \
point at the graph to read off values.\n\n{PLOT_FENCE}\n{}\n```",
        r#"{"title": "Your graph", "functions": [], "x": [-10, 10]}"#
    )
}

/// The lessons of the study plan in a reply, if any.
pub fn plan_of(reply: &str) -> Option<Vec<String>> {
    split_fence(reply, PLAN_FENCE, mnemo_core::plan::parse_block)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// The last step check problem a reply sets, if any.
pub fn problem_of(reply: &str) -> Option<Problem> {
    split_fence(reply, PROBLEM_FENCE, steps::parse_problem)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// The marking of the learner's steps in a reply, if any.
pub fn marking_of(reply: &str) -> Option<Marking> {
    split_fence(reply, STEPCHECK_FENCE, steps::parse_marking)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// How many times the learner has sent steps on the latest problem in the chat: the
/// steps messages after the last reply that set one.
pub fn step_tries(messages: &[ChatMessage]) -> usize {
    let set = messages
        .iter()
        .rposition(|m| m.speaker == Speaker::Mnemo && problem_of(&m.text).is_some());
    let Some(set) = set else {
        return 0;
    };
    messages[set + 1..]
        .iter()
        .filter(|m| m.speaker == Speaker::User && steps::read(&m.text).is_some())
        .count()
}

/// The memory cards a finished reply made, to keep.
pub fn card_sets(reply: &str) -> Vec<mnemo_core::flash::Set> {
    blocks(reply)
        .into_iter()
        .filter_map(|b| match b {
            Block::Cards(set) => Some(set),
            _ => None,
        })
        .collect()
}

const DIAGNOSE_FENCE: &str = "```diagnose";

/// The questions a reply asks before a lesson, if any (the ones a "Before we start:"
/// message answers).
pub fn diagnosis_of(reply: &str) -> Option<Diagnosis> {
    split_fence(reply, DIAGNOSE_FENCE, diagnosis::parse_block)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// The last ordering check in a reply, if any (the one a "My order" message answers).
pub fn order_of(reply: &str) -> Option<Order> {
    blocks(reply)
        .into_iter()
        .filter_map(|b| match b {
            Block::Order(o) => Some(o),
            _ => None,
        })
        .next_back()
}

/// The last fill-in-the-blank check in a reply, if any (the one a "Filled in" message
/// answers).
pub fn blank_of(reply: &str) -> Option<Blank> {
    blocks(reply)
        .into_iter()
        .filter_map(|b| match b {
            Block::Blank(b) => Some(b),
            _ => None,
        })
        .next_back()
}

/// The grading of a wrap-up in a reply, if any.
pub fn recall_of(reply: &str) -> Option<Recall> {
    blocks(reply).into_iter().find_map(|b| match b {
        Block::Recall(r) => Some(r),
        _ => None,
    })
}

/// The grading of an idea used somewhere new in a reply, if any.
pub fn transfer_of(reply: &str) -> Option<transfer::Graded> {
    blocks(reply).into_iter().find_map(|b| match b {
        Block::Transfer(g) => Some(g),
        _ => None,
    })
}

/// Learner messages after which a problem from a new situation is no longer waited for: its
/// three hints, an answer, and a few questions about it.
pub const MAX_SITUATION_TURNS: usize = 7;

/// A new-situation problem in a chat ([`open_situation`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenSituation {
    /// The idea it was set on, as the teaching block of the reply that set it names it.
    pub concept: Option<String>,
    /// Hints taken on it so far.
    pub hints: usize,
}

/// The new-situation problem the learner is working on: asked for, and not graded yet.
/// Which idea it needs must stay off the screen until it is.
pub fn open_situation(messages: &[ChatMessage]) -> Option<OpenSituation> {
    let asked = messages
        .iter()
        .rposition(|m| m.speaker == Speaker::User && transfer::read(&m.text).is_some())?;
    let after = &messages[asked + 1..];
    // A grading that never came must not hold the chat's controls back for good.
    let said = after.iter().filter(|m| m.speaker == Speaker::User).count();
    if said > MAX_SITUATION_TURNS {
        return None;
    }
    let graded = after
        .iter()
        .any(|m| m.speaker == Speaker::Mnemo && !m.streaming && transfer_of(&m.text).is_some());
    (!graded).then(|| OpenSituation {
        concept: after
            .iter()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .find_map(|m| teaching_note(&m.text))
            .map(|n| n.concept),
        hints: after
            .iter()
            .filter(|m| m.speaker == Speaker::User && is_hint_step(&m.text))
            .count(),
    })
}

/// The last quiz in a reply, if any (the one a "My answer" message answers).
pub fn quiz_of(reply: &str) -> Option<Quiz> {
    let mut found = None;
    for b in blocks(reply) {
        if let Block::Quiz(q) = b {
            found = Some(q);
        }
    }
    found
}

/// The feedback on a teach-back in a reply, if any.
pub fn feedback_of(reply: &str) -> Option<Feedback> {
    blocks(reply).into_iter().find_map(|b| match b {
        Block::Feedback(f) => Some(f),
        _ => None,
    })
}

/// Keeps each line of a blockquote on its own line (a song's lyrics, a poem), which
/// Markdown would otherwise join into one paragraph: a hard break ends every quoted line
/// that is followed by another non-empty quoted line.
pub fn keep_quote_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let quoted = |l: &str| {
        let t = l.trim_start();
        t.starts_with('>') && !t.trim_start_matches('>').trim().is_empty()
    };
    let mut out = String::with_capacity(text.len() + 16);
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        let next_quoted = lines.get(i + 1).is_some_and(|n| quoted(n));
        if quoted(line) && next_quoted && !line.ends_with("  ") && !line.ends_with('\\') {
            out.push_str("  ");
        }
        if i + 1 < lines.len() {
            out.push('\n');
        }
    }
    out
}

/// The teaching note of each finished reply in a conversation, oldest first (the last
/// block of a reply, if it has several).
pub fn teaching_notes(messages: &[ChatMessage]) -> Vec<Note> {
    messages
        .iter()
        .filter(|m| m.speaker == Speaker::Mnemo && !m.streaming)
        .filter_map(|m| teaching_note(&m.text))
        .collect()
}

/// The teaching note of one reply. A reply that only asks what the learner already knows
/// teaches nothing yet, so it has none, whatever it holds.
pub fn teaching_note(reply: &str) -> Option<Note> {
    if diagnosis_of(reply).is_some() {
        return None;
    }
    split_fence(reply, TEACHING_FENCE, teaching::parse_block)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// A choice in the "Explain it another way" picker under the latest reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnotherWay {
    /// Let Mnemo choose.
    Any,
    Way(Approach),
    /// The way that made this idea land in an earlier chat.
    Worked(Approach),
}

/// How every "explain it another way" request starts.
pub const NOT_YET: &str = "I don't get it yet.";

impl AnotherWay {
    /// What the learner's message says when they pick it.
    pub fn request(self) -> String {
        match self {
            AnotherWay::Any => format!("{NOT_YET} Can you explain it another way?"),
            AnotherWay::Way(a) | AnotherWay::Worked(a) => {
                format!("{NOT_YET} Can you explain it {}?", a.label())
            }
        }
    }
}

impl std::fmt::Display for AnotherWay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnotherWay::Any => f.write_str("Your choice"),
            AnotherWay::Way(a) => write!(f, "{a}"),
            AnotherWay::Worked(a) => write!(f, "{a} · worked before"),
        }
    }
}

/// What the learner says with "I get it".
pub const GOT_IT: &str = "I get it now.";

/// The hint ladder for the question a reply ends with: a nudge, a narrower nudge, then the
/// worked answer. Each is an ordinary learner message.
pub const HINTS: [&str; 3] = [
    "Give me a hint, not the answer.",
    "Another hint, please. Still not the answer.",
    "Show me the answer, step by step.",
];

/// How a learner's try before the worked answer starts ([`attempt_message`]).
pub const ATTEMPT_PREFIX: &str = "My try: ";

/// What **Show me** sends with the learner's try: the try, then the request for the worked
/// answer against it. Trying first, however roughly, helps when the answer follows.
pub fn attempt_message(attempt: &str) -> String {
    format!(
        "{ATTEMPT_PREFIX}{}\n\nShow me the answer, step by step, against my try.",
        attempt.trim()
    )
}

/// What **I can't start** sends instead of a try.
pub const CANT_START: &str = "I can't start. Show me the answer, step by step.";

/// Whether a learner message is a step of the hint ladder: a hint request, a try with the
/// worked answer, or "I can't start".
pub fn is_hint_step(text: &str) -> bool {
    HINTS.contains(&text) || text == CANT_START || text.starts_with(ATTEMPT_PREFIX)
}

/// Whether a learner message answers a quick check (a pick, a filled blank or an order).
pub fn check_answer(text: &str) -> bool {
    [
        mnemo_core::quiz::ANSWER_PREFIX,
        mnemo_core::blank::ANSWER_PREFIX,
        mnemo_core::order::ANSWER_PREFIX,
        steps::HEADING,
    ]
    .iter()
    .any(|p| text.starts_with(p))
}

/// Whether the reply at `i` only asks about its idea, without putting the idea itself in
/// front of the learner: the reply to a refresher, a wrap-up or a mixed-practice request,
/// the next check of a mixed practice, and a check the learner asked for when the reply
/// before it only asked too. An answer to such a reply comes from memory, so after a rest
/// it can prove the idea was learnt (`mastery::LATER`); an answer under an explanation
/// only shows what is still in mind.
pub fn asks_only(messages: &[ChatMessage], i: usize) -> bool {
    let practice = messages
        .first()
        .is_some_and(|m| mnemo_core::practice::read(&m.text).is_some());
    let mut i = i;
    loop {
        let Some(asked) = i
            .checked_sub(1)
            .and_then(|k| messages.get(k))
            .filter(|m| m.speaker == Speaker::User)
        else {
            return false;
        };
        let t = asked.text.as_str();
        if mastery::read_refresher(t).is_some()
            || mnemo_core::recall::read(t).is_some()
            || mnemo_core::practice::read(t).is_some()
            || transfer::read(t).is_some()
            || (practice && check_answer(t))
        {
            return true;
        }
        // A check asked for adds nothing to the screen: it is as the reply before it was.
        if !is_check_request(t) || i < 2 {
            return false;
        }
        i -= 2;
    }
}

/// Whether a learner message is in their own words, not one a button sends (a check's
/// answer, a hint request, "I get it", "explain it another way", a request for a check, or
/// a headed request such as a teach-back).
pub fn own_words(text: &str) -> bool {
    let t = text.trim();
    !(t.is_empty()
        || mnemo_core::chat::headed(t)
        || check_answer(t)
        || HINTS.contains(&t)
        || t == GOT_IT
        || diagnosis::skipped(t)
        || t.starts_with(NOT_YET)
        || is_check_request(t))
}

/// Whether the reply at `i` answers the learner recalling `concept` from memory: their
/// own words, in answer to the question a refresher on that concept opened with. How well
/// they recalled it is the reply's teaching signal.
pub fn recalled_for(messages: &[ChatMessage], i: usize, concept: &str) -> bool {
    let user = |k: Option<usize>| {
        k.and_then(|k| messages.get(k))
            .filter(|m| m.speaker == Speaker::User)
    };
    let answered = user(i.checked_sub(1)).is_some_and(|m| own_words(&m.text));
    let refreshed = user(i.checked_sub(3)).is_some_and(|m| {
        mastery::read_refresher(&m.text)
            .is_some_and(|(c, _)| c.trim().eq_ignore_ascii_case(concept.trim()))
    });
    answered && refreshed
}

/// How many steps of the hint ladder the learner has already used on the current question:
/// the hint requests since their last other message.
pub fn hint_step(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .rev()
        .filter(|m| m.speaker == Speaker::User)
        .take_while(|m| is_hint_step(&m.text))
        .count()
}

/// Whether the last reply graded an answer and has nothing more to ask: a new situation,
/// or a teach-back or wrap-up that was right. A hint then would be for no question, and
/// asking for one would count against an idea just shown to be known.
pub fn graded_last(messages: &[ChatMessage]) -> bool {
    messages
        .last()
        .filter(|m| m.speaker == Speaker::Mnemo)
        .is_some_and(|m| {
            transfer_of(&m.text).is_some()
                || feedback_of(&m.text)
                    .is_some_and(|f| f.level == mnemo_core::feedback::Level::Solid)
                || recall_of(&m.text).is_some_and(|r| r.solid() == r.items.len())
        })
}

/// Splits reply text at its ```` ```palace ```` blocks: text pieces, and the lessons the
/// blocks hold. A block still streaming in is hidden; one that isn't valid is dropped.
pub fn split_palace(reply: &str) -> Vec<Result<&str, Lesson>> {
    split_fence(reply, PALACE_FENCE, palace::parse_block)
}

/// Splits reply text at its `fence` blocks: text pieces, and what `parse` makes of each
/// block's body.
pub fn split_fence<'a, T>(
    reply: &'a str,
    fence: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Vec<Result<&'a str, T>> {
    let mut out = Vec::new();
    let mut rest = reply;
    loop {
        let Some(start) = animations::find_fence(rest, fence) else {
            if !rest.trim().is_empty() {
                out.push(Ok(rest));
            }
            return out;
        };
        if !rest[..start].trim().is_empty() {
            out.push(Ok(&rest[..start]));
        }
        let body = start + fence.len();
        let Some(close) = rest.get(body..).and_then(|b| b.find("\n```")) else {
            return out;
        };
        if let Some(found) = parse(&rest[body..body + close]) {
            out.push(Err(found));
        }
        rest = &rest[body + close + 4..];
    }
}

/// The memory-palace lessons in a finished reply, to store.
pub fn palace_lessons(reply: &str) -> Vec<Lesson> {
    split_palace(reply)
        .into_iter()
        .filter_map(Result::err)
        .collect()
}

/// The explainer video a finished reply asks for, if any.
pub fn video_board(reply: &str) -> Option<Storyboard> {
    split_palace(reply)
        .into_iter()
        .filter_map(Result::ok)
        .flat_map(|t| split_fence(t, VIDEO_FENCE, video::parse_block))
        .find_map(Result::err)
}

/// Starts the note added to a reply that failed before any of it came.
pub const FAILED: &str = "**Couldn't get a reply.** ";
/// Starts the note added to a reply that failed partway.
pub const CUT_OFF: &str = "**This reply was cut off.** ";
pub const PLACEHOLDER: &str = "**No AI is connected yet**";

/// The part of a saved reply that the model wrote, to send back as history: placeholder
/// replies and failure notes are the app's own words, so they are left out.
pub fn model_text(reply: &str) -> &str {
    if reply.starts_with(PLACEHOLDER) || reply.starts_with(FAILED) {
        return "";
    }
    match failure_at(reply) {
        Some(i) => &reply[..i],
        None => reply,
    }
}

/// Where the note on a reply that failed partway starts, if there is one.
pub fn failure_at(reply: &str) -> Option<usize> {
    [CUT_OFF, FAILED]
        .iter()
        .filter_map(|note| reply.find(&format!("\n\n{note}")))
        .min()
}

/// What to add to `reply` when it fails with `message`. A block the reply was cut off in is
/// closed first: an open one hides everything after it, the note included.
pub fn failure_note(reply: &str, message: &str) -> String {
    if reply.trim().is_empty() {
        return format!("{FAILED}{message}");
    }
    let fences = reply
        .lines()
        .filter(|l| l.trim_start().starts_with("```"))
        .count();
    format!(
        "{}\n\n{CUT_OFF}{message} Ask again to get all of it.",
        if fences % 2 == 1 { "\n```" } else { "" }
    )
}

/// Whether a reply never finished (it failed partway, or the learner stopped it), so
/// nothing it made was saved.
pub fn cut_off(m: &ChatMessage) -> bool {
    m.stopped || failure_at(&m.text).is_some()
}

/// What the learner asks for to get a check of one kind on `concept`.
pub fn check_request(kind: &str, concept: &str) -> String {
    match kind {
        "blank" => format!("Give me a fill-in-the-blank on “{concept}”."),
        "order" => format!("Ask me to put the steps of “{concept}” in order."),
        "problem" => format!("Give me a problem on “{concept}” to work out step by step."),
        _ => format!("Give me a quick check on “{concept}”."),
    }
}

/// Whether a learner message is one of [`check_request`]'s: it asks to be checked, not
/// taught, so the reply puts nothing in front of the learner but the question.
pub fn is_check_request(text: &str) -> bool {
    ["quiz", "blank", "order", "problem"].iter().any(|kind| {
        let whole = check_request(kind, "\u{0}");
        let (before, after) = whole.split_once('\u{0}').unwrap_or((&whole, ""));
        text.len() > before.len() + after.len() && text.starts_with(before) && text.ends_with(after)
    })
}
