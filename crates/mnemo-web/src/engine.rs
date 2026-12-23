//! One learner's Mnemo, without a window, a disk or a network. It follows what the Mac app's
//! `App` does around a lesson (`mnemo-app/src/main.rs`): how an answer is counted, what a
//! finished reply leaves behind, and how a review goes.

use std::collections::{BTreeMap, BTreeSet};

use mnemo_core::chat::{Conversation, Speaker};
use mnemo_core::chat_store::{now_secs, SavedChat};
use mnemo_core::checks::{Check, Deck, Outcome, RETRY_AFTER};
use mnemo_core::flash::Flash;
use mnemo_core::mastery::{BackLevel, Concepts, Evidence, Status, WayResult};
use mnemo_core::palace::{Grade, Palace};
use mnemo_core::quiz::{self, Sure};
use mnemo_core::sentences::Sentences;
use mnemo_core::spend::Spending;
use mnemo_core::teaching::{self, Learner, Signal};
use mnemo_core::{diagnosis, mastery, steps, transfer, Depth};
use mnemo_lesson::interruption::Interruption;
use mnemo_lesson::reply::{self, Block};
use mnemo_lesson::review::{came_back_words, put_right_words, Review};
use mnemo_lesson::{marks, tutor};
use mnemo_llm::anthropic::{self, Event, Feed};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Told to the tutor with every request, so it doesn't offer what only the Mac app has.
const IN_A_BROWSER: &str = "The learner is using Mnemo in a web browser. There are no \
projects, files, sources or explainer videos here: never write a video block.";

/// Most times a request is sent before giving up, as `Retry::chat` does on the Mac.
const TRIES: u32 = 4;
/// The first wait before asking a busy Claude again, in milliseconds; it doubles.
const FIRST_WAIT: u64 = 2000;
const LONGEST_WAIT: u64 = 32_000;

/// The learner's choices that the engine needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub depth: Depth,
    /// `opus`, `sonnet` or `haiku`.
    pub model: String,
    /// Guide me: questions and hints until the learner has tried.
    pub guide: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            depth: Depth::default(),
            model: "opus".into(),
            guide: false,
        }
    }
}

impl Settings {
    pub fn claude(&self) -> anthropic::Model {
        match self.model.as_str() {
            "sonnet" => anthropic::Model::Sonnet,
            "haiku" => anthropic::Model::Haiku,
            _ => anthropic::Model::Opus,
        }
    }
}

/// How a message is being asked.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Manner {
    /// Out loud: the reply is written for the ear.
    pub spoken: bool,
    /// The learner broke in: the reply's sentences, the one being said, and how much of it
    /// had been heard (0 to 1).
    pub cut: Option<(Vec<String>, usize, f32)>,
}

/// A reply on its way.
struct Asked {
    feed: Feed,
    tries: u32,
    thinking: bool,
    lines: Sentences,
}

#[derive(Default)]
pub struct Engine {
    pub settings: Settings,
    pub conversation: Conversation,
    pub chat_id: Option<String>,
    chat_created: u64,
    pub chat_title: Option<String>,
    pub chats: BTreeMap<String, SavedChat>,
    pub checks: Deck,
    pub concepts: Concepts,
    pub learner: Learner,
    pub palace: Palace,
    pub spending: Spending,
    pub review: Option<Review>,
    asked: Option<Asked>,
    /// What changed since the page last saved: names as [`Engine::saved`] takes them.
    dirty: BTreeSet<String>,
    /// Short notes on what just happened ("Made 3 memory cards"), for the page to show.
    news: Vec<String>,
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn this_month() -> String {
    mnemo_core::video::month_of(web_time::SystemTime::now())
}

impl Engine {
    // ---- What is kept -------------------------------------------------------------------

    /// Opens what the page saved: each thing's name and its JSON. Something that can't be
    /// read is left out and named in the answer, so the page keeps its copy.
    pub fn open(saved: &BTreeMap<String, String>) -> (Engine, Vec<String>) {
        fn read<T: serde::de::DeserializeOwned>(
            into: &mut T,
            name: &str,
            text: &str,
            bad: &mut Vec<String>,
        ) {
            match serde_json::from_str(text) {
                Ok(v) => *into = v,
                Err(_) => bad.push(name.to_string()),
            }
        }
        let (mut e, mut bad) = (Engine::default(), Vec::new());
        for (name, text) in saved {
            match name.as_str() {
                "settings" => read(&mut e.settings, name, text, &mut bad),
                "checks" => read(&mut e.checks, name, text, &mut bad),
                "concepts" => read(&mut e.concepts, name, text, &mut bad),
                "learner" => read(&mut e.learner, name, text, &mut bad),
                "palace" => read(&mut e.palace, name, text, &mut bad),
                "spending" => read(&mut e.spending, name, text, &mut bad),
                n if n.starts_with("chat/") => match serde_json::from_str::<SavedChat>(text) {
                    Ok(c) => {
                        e.chats.insert(c.id.clone(), c);
                    }
                    Err(_) => bad.push(name.clone()),
                },
                _ => {}
            }
        }
        (e, bad)
    }

    /// What changed since the last call: each name with its JSON, or null to delete it.
    pub fn take_changes(&mut self) -> Value {
        let names = std::mem::take(&mut self.dirty);
        let mut out = serde_json::Map::new();
        for name in names {
            let text = match name.as_str() {
                "settings" => serde_json::to_string(&self.settings),
                "checks" => serde_json::to_string(&self.checks),
                "concepts" => serde_json::to_string(&self.concepts),
                "learner" => serde_json::to_string(&self.learner),
                "palace" => serde_json::to_string(&self.palace),
                "spending" => serde_json::to_string(&self.spending),
                n => match n.strip_prefix("chat/").and_then(|id| self.chats.get(id)) {
                    Some(c) => serde_json::to_string(c),
                    None => {
                        out.insert(name, Value::Null);
                        continue;
                    }
                },
            };
            if let Ok(text) = text {
                out.insert(name, Value::String(text));
            }
        }
        Value::Object(out)
    }

    pub fn take_news(&mut self) -> Vec<String> {
        std::mem::take(&mut self.news)
    }

    fn changed(&mut self, name: &str) {
        self.dirty.insert(name.to_string());
    }

    pub fn set(&mut self, s: Settings) {
        self.settings = s;
        self.changed("settings");
    }

    pub fn set_cap(&mut self, dollars: Option<f64>) {
        self.spending.monthly_cap = dollars.filter(|d| d.is_finite() && *d > 0.0);
        self.changed("spending");
    }

    // ---- Chats --------------------------------------------------------------------------

    fn save_chat(&mut self) {
        if self.conversation.is_empty() {
            return;
        }
        let now = now_secs();
        let id = match &self.chat_id {
            Some(id) => id.clone(),
            None => {
                let mut n = now * 1000;
                while self.chats.contains_key(&n.to_string()) {
                    n += 1;
                }
                self.chat_created = now;
                self.chat_id = Some(n.to_string());
                n.to_string()
            }
        };
        let mut conversation = self.conversation.clone();
        // A reply still streaming is saved as stopped, so a chat reopened after the page
        // closed is never stuck.
        for m in conversation.messages.iter_mut().filter(|m| m.streaming) {
            m.streaming = false;
            m.stopped = true;
        }
        self.changed(&format!("chat/{id}"));
        self.chats.insert(
            id.clone(),
            SavedChat {
                id,
                created: self.chat_created,
                updated: now,
                project: None,
                title: self.chat_title.clone(),
                conversation,
            },
        );
    }

    pub fn new_chat(&mut self) {
        self.stop();
        self.conversation = Conversation::default();
        self.chat_id = None;
        self.chat_title = None;
        self.chat_created = 0;
        self.review = None;
    }

    pub fn open_chat(&mut self, id: &str) -> bool {
        let Some(c) = self.chats.get(id).cloned() else {
            return false;
        };
        self.new_chat();
        self.conversation = c.conversation;
        self.chat_id = Some(c.id);
        self.chat_title = c.title;
        self.chat_created = c.created;
        true
    }

    pub fn rename_chat(&mut self, id: &str, title: &str) {
        let title = mnemo_core::chat_store::clean_title(title);
        if let Some(c) = self.chats.get_mut(id) {
            c.title = title.clone();
            self.changed(&format!("chat/{id}"));
            if self.chat_id.as_deref() == Some(id) {
                self.chat_title = title;
            }
        }
    }

    pub fn delete_chat(&mut self, id: &str) {
        if self.chat_id.as_deref() == Some(id) {
            self.new_chat();
        }
        if self.chats.remove(id).is_some() {
            self.changed(&format!("chat/{id}"));
        }
    }

    // ---- Asking -------------------------------------------------------------------------

    /// Whether the monthly limit is reached, in words.
    pub fn capped(&self) -> Option<String> {
        match self.spending.standing(&this_month()) {
            mnemo_core::spend::Standing::Reached(spent, cap) => Some(format!(
                "This month's Claude spending (${spent:.2}) has reached your ${cap:.0} limit, so \
nothing more is sent until next month. You can raise the limit in You."
            )),
            _ => None,
        }
    }

    pub fn spent_this_month(&self) -> f64 {
        self.spending.spent_in(&this_month())
    }

    /// Sends the learner's message: counts it if it answers a check, and returns the
    /// request for the page to send (without the key).
    pub fn ask(&mut self, question: &str, manner: Manner) -> Result<Value, String> {
        let question = question.trim().to_string();
        if question.is_empty() {
            return Err("Type or say something first.".into());
        }
        if let Some(why) = self.capped() {
            return Err(why);
        }
        self.stop();
        self.review = None;
        if let Some((concept, _)) = mastery::read_refresher(&question) {
            let concept = concept.to_string();
            self.record_concept(&concept, None, None);
        }
        let mut quiz_note = self.record_quiz(&question);
        if quiz_note.is_empty() {
            quiz_note = self.record_blank(&question);
        }
        if quiz_note.is_empty() {
            quiz_note = self.record_order(&question);
        }
        if quiz_note.is_empty() {
            quiz_note = self.diagnosis_note(&question);
        }
        if diagnosis::applies(self.settings.depth, self.conversation.is_empty())
            && reply::own_words(&question)
        {
            quiz_note = diagnosis::context(
                self.settings.depth,
                &self.concepts.subjects(),
                !self.concepts.concepts.is_empty(),
            );
        }
        let now = now_secs();
        let situation = if transfer::read(&question).is_some() {
            transfer::context(transfer::ready(&self.concepts, now).first().copied())
        } else {
            String::new()
        };
        self.conversation.push_user(question.clone());
        let request = self.request(&question, &manner, quiz_note, situation);
        self.conversation.start_reply();
        self.asked = Some(Asked {
            feed: Feed::default(),
            tries: 1,
            thinking: false,
            lines: Sentences::new(),
        });
        self.save_chat();
        Ok(request)
    }

    /// Replaces the learner's message `i`, drops what follows and asks again.
    pub fn ask_again(&mut self, i: usize, text: &str, manner: Manner) -> Result<Value, String> {
        let theirs = |m: &mnemo_core::chat::ChatMessage| m.speaker == Speaker::User;
        if !self.conversation.messages.get(i).is_some_and(theirs) {
            return Err("That message can't be changed.".into());
        }
        if let Some(why) = self.capped() {
            return Err(why);
        }
        self.stop();
        self.conversation.truncate(i);
        self.ask(text, manner)
    }

    fn request(
        &self,
        question: &str,
        manner: &Manner,
        quiz_note: String,
        situation: String,
    ) -> Value {
        let now = now_secs();
        let messages = &self.conversation.messages;
        let turns = messages
            .iter()
            .map(|m| match m.speaker {
                Speaker::User => anthropic::Turn::new(anthropic::Role::User, m.text.clone()),
                Speaker::Mnemo => anthropic::Turn::new(
                    anthropic::Role::Assistant,
                    reply::model_text(&m.text).to_string(),
                ),
            })
            .collect();
        let notes = reply::teaching_notes(messages);
        let concept = notes.last().map(|n| n.concept.as_str());
        let past = concept.map(|c| self.concepts.past(c)).unwrap_or_default();
        let teaching = [
            IN_A_BROWSER.to_string(),
            quiz_note,
            situation,
            self.concepts.mixups_context(concept, question, now),
            teaching::context_with(&notes, &self.learner, &past),
            self.concepts.context(now),
            if self.settings.guide {
                tutor::GUIDE_ME.to_string()
            } else {
                String::new()
            },
            match (&manner.cut, manner.spoken) {
                (Some((lines, at, heard)), true) => format!(
                    "{}\n\n{}",
                    tutor::SPOKEN,
                    Interruption::at(lines, *at, *heard).context()
                ),
                (_, true) => tutor::SPOKEN.to_string(),
                _ => String::new(),
            },
            concept
                .map(|c| self.concepts.foundations_context(c))
                .unwrap_or_default(),
            concept
                .or_else(|| mastery::read_refresher(question).map(|(c, _)| c))
                .map(|c| self.concepts.ways_context(c))
                .unwrap_or_default(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        // The last 3D model shown in this chat is what is "on screen".
        let model = messages
            .iter()
            .rev()
            .filter(|m| m.speaker == Speaker::Mnemo && m.text.contains("```model"))
            .flat_map(|m| reply::blocks(&m.text))
            .find_map(|b| match b {
                Block::Model(m) => Some(m),
                _ => None,
            });
        let model_ai = self.settings.claude();
        let request = anthropic::Request {
            model: model_ai,
            system: tutor::system_prompt(),
            context: tutor::context(&tutor::Context {
                depth: self.settings.depth,
                scene: model.as_ref().map_or("none", |m| m.title.as_str()),
                parts: model
                    .iter()
                    .flat_map(|m| m.spec.parts.iter().map(|p| p.name.as_str()))
                    .collect(),
                selected: None,
                project: None,
                teaching,
            }),
            turns,
            effort: tutor::effort(self.settings.depth),
            max_tokens: 64_000,
            web_search: None,
        };
        let mut headers = json!({
            "content-type": "application/json",
            "anthropic-version": anthropic::API_VERSION,
        });
        if model_ai.has_fallbacks() {
            headers["anthropic-beta"] = json!(anthropic::FALLBACK_BETA);
        }
        json!({
            "path": "/v1/messages",
            "headers": headers,
            "body": anthropic::body(&request).to_string(),
        })
    }

    /// Takes the next bytes of the reply. Returns the sentences it completed, whether
    /// Claude is still thinking, and whether the reply is over.
    pub fn feed(&mut self, bytes: &[u8]) -> Value {
        let Some(asked) = &mut self.asked else {
            return json!({ "over": true, "lines": [] });
        };
        let mut events = Vec::new();
        let over = asked.feed.push(bytes, &mut |e| events.push(e));
        let lines = self.take_events(events);
        let thinking = self.asked.as_ref().is_some_and(|a| a.thinking);
        json!({ "over": over, "thinking": thinking, "lines": lines })
    }

    fn take_events(&mut self, events: Vec<Event>) -> Vec<String> {
        let mut text = String::new();
        for e in events {
            match e {
                Event::Thinking => {
                    if let Some(a) = &mut self.asked {
                        a.thinking = true;
                    }
                }
                Event::Text(t) => {
                    if let Some(a) = &mut self.asked {
                        a.thinking = false;
                    }
                    text.push_str(&t);
                }
                Event::Usage(u) => {
                    if let Some(cost) = u.cost().filter(|c| *c > 0.0) {
                        self.spending.add(&this_month(), cost);
                        self.changed("spending");
                    }
                }
                Event::Done { stop_reason } => match stop_reason.as_str() {
                    "refusal" => text.push_str(
                        "\n\n*Claude declined to answer this one. Try asking it another way.*",
                    ),
                    "max_tokens" => text.push_str("\n\n*The answer hit the length limit.*"),
                    _ => {}
                },
                _ => {}
            }
        }
        self.conversation.append(&text);
        match &mut self.asked {
            Some(a) => a.lines.push(&text),
            None => Vec::new(),
        }
    }

    /// The body ended. A complete reply is learnt from; a busy Claude is asked again
    /// (`retry`, in milliseconds); anything else is written under the reply.
    pub fn end(&mut self) -> Value {
        let Some(asked) = &mut self.asked else {
            return json!({});
        };
        let mut events = Vec::new();
        let stopped = asked.feed.end(&mut |e| events.push(e));
        let mut lines = self.take_events(events);
        match stopped {
            None => {
                if let Some(a) = &mut self.asked {
                    lines.extend(a.lines.finish());
                }
                self.finish();
                json!({ "done": true, "lines": lines })
            }
            Some(s) => self.failed(&s.message, s.passing, None),
        }
    }

    /// The server answered with an error status.
    pub fn refused(&mut self, status: u16, body: &str, retry_after: Option<u64>) -> Value {
        self.failed(
            &anthropic::http_error(status, body),
            anthropic::passing_status(status),
            retry_after,
        )
    }

    /// The server couldn't be reached at all.
    pub fn unreachable(&mut self) -> Value {
        self.failed(
            "Couldn't reach Claude. Check your internet connection.",
            true,
            None,
        )
    }

    fn failed(&mut self, message: &str, passing: bool, retry_after: Option<u64>) -> Value {
        let Some(asked) = &mut self.asked else {
            return json!({});
        };
        if passing && asked.tries < TRIES {
            let wait = retry_after.map_or(FIRST_WAIT << (asked.tries - 1), |s| s * 1000);
            asked.tries += 1;
            asked.feed = Feed::default();
            asked.thinking = false;
            let wait = wait.min(LONGEST_WAIT);
            return json!({
                "retry": wait,
                "line": format!(
                    "Claude is busy right now. Trying again in {} s (try {} of {TRIES})…",
                    wait.div_ceil(1000).max(1),
                    asked.tries
                ),
            });
        }
        let so_far = self.conversation.messages.last().map_or("", |m| &m.text);
        let note = reply::failure_note(so_far, message);
        self.conversation.append(&note);
        self.asked = None;
        self.conversation.end_reply(false);
        self.save_chat();
        json!({ "failed": message })
    }

    pub fn thinking(&self) -> bool {
        self.asked.as_ref().is_some_and(|a| a.thinking)
    }

    /// Stops the reply in progress, keeping what was written.
    pub fn stop(&mut self) {
        if self.asked.take().is_some() {
            self.conversation.end_reply(true);
            self.save_chat();
        }
    }

    /// The whole reply is here: keep what it asked to keep and count what it says.
    fn finish(&mut self) {
        self.asked = None;
        self.conversation.end_reply(false);
        self.save_chat();
        self.store_in_palace();
        self.keep_cards();
        self.learn_from_reply();
        self.record_feedback();
        self.record_recall();
        self.record_steps();
    }

    fn last_reply(&self) -> &str {
        self.conversation
            .messages
            .last()
            .filter(|m| m.speaker == Speaker::Mnemo)
            .map_or("", |m| &m.text)
    }

    fn last_concept(&self) -> String {
        reply::teaching_notes(&self.conversation.messages)
            .last()
            .map(|n| n.concept.clone())
            .unwrap_or_default()
    }

    // ---- Answers to the open check ------------------------------------------------------

    fn record_quiz(&mut self, question: &str) -> String {
        let Some(q) = reply::quiz_of(self.last_reply()) else {
            return String::new();
        };
        if quiz::dont_know(question) {
            let note = format!(
                "The learner said they don't know the answer to the quick check \"{}\" yet (it \
is \"{}\"). That is honest, not a mistake: teach the idea briefly as new, a different \
way from before, then check it again in a new form.",
                q.question, q.options[q.answer].text
            );
            self.keep_check(Check::Choice(q), false, false, None);
            return note;
        }
        let Some(k) = q.chosen(question) else {
            return String::new();
        };
        let right = q.is_right(k);
        let sure = quiz::confidence(question);
        let ruled = quiz::ruled_out(question);
        let mut note = marks::quiz_note(&q, k, sure, ruled);
        let missed = (!right).then(|| (q.question.clone(), q.options[k].clone()));
        self.keep_check(Check::Choice(q), right, ruled > 0, sure);
        let concept = self.last_concept();
        if let (Some((asked, option)), false) = (missed, concept.is_empty()) {
            let now = now_secs();
            if let Some(m) = self.concepts.mixed_up(
                &concept,
                &asked,
                (&option.text, &option.why),
                sure == Some(Sure::Sure),
                now,
            ) {
                note.push_str(&format!(
                    " They held this same mix-up before ({}): say kindly that old hunches \
come back, and set the two ideas side by side.",
                    mastery::ago(m.last, now)
                ));
            }
            self.changed("concepts");
        }
        note
    }

    fn record_blank(&mut self, question: &str) -> String {
        use mnemo_core::blank::{Blank, Grade as Typed};
        let Some(b) = reply::blank_of(self.last_reply()) else {
            return String::new();
        };
        let Some(typed) = Blank::typed(question) else {
            return String::new();
        };
        let grade = typed.map_or(Typed::DontKnow, |t| b.grade(t));
        let hinted = typed.is_some() && Blank::hinted(question);
        let note = marks::blank_note(&b, typed, hinted);
        self.keep_check(Check::Blank(b), grade.counts(), hinted, None);
        note
    }

    fn record_order(&mut self, question: &str) -> String {
        use mnemo_core::order::Order;
        let Some(o) = reply::order_of(self.last_reply()) else {
            return String::new();
        };
        let Some(given) = o.read(question) else {
            return String::new();
        };
        let (right, hinted) = (o.is_right(&given), Order::hinted(question));
        let note = marks::order_note(&o, &given, hinted);
        self.keep_check(Check::Order(o), right, hinted, None);
        note
    }

    fn diagnosis_note(&self, question: &str) -> String {
        let Some(d) = reply::diagnosis_of(self.last_reply()) else {
            return String::new();
        };
        if diagnosis::skipped(question) {
            return diagnosis::skip_note();
        }
        d.read(question).map_or(String::new(), |p| d.note(&p))
    }

    /// Keeps an answered check for reviews, and counts it for the reply's idea.
    fn keep_check(&mut self, check: Check, right: bool, helped: bool, sure: Option<Sure>) {
        let concept = self.last_concept();
        self.save_chat();
        self.checks.add(
            check,
            self.chat_id.clone(),
            &concept,
            Outcome::of(right, helped),
            now_secs(),
        );
        self.changed("checks");
        self.check_in_sight(&concept);
        self.record_concept(
            &concept,
            self.chat_id.clone(),
            Some(Evidence::Check {
                right,
                guessed: sure == Some(Sure::Guessing),
                helped,
                sure: sure == Some(Sure::Sure),
            }),
        );
    }

    /// A check asked under its own explanation is not answered from memory.
    fn check_in_sight(&mut self, concept: &str) {
        let messages = &self.conversation.messages;
        if let Some(i) = messages.len().checked_sub(1) {
            if !reply::asks_only(messages, i) {
                self.concepts.explained(concept, now_secs());
            }
        }
    }

    fn record_concept(&mut self, name: &str, chat: Option<String>, evidence: Option<Evidence>) {
        let before = self.concepts.get(name).map(|c| c.status());
        if !self
            .concepts
            .record(name, chat.as_deref(), evidence, now_secs())
        {
            return;
        }
        self.changed("concepts");
        let Some(c) = self.concepts.get(name) else {
            return;
        };
        let after = c.status();
        if before.is_none_or(|b| b == after) {
            return;
        }
        if matches!(after, Status::Solid | Status::Mastered) {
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
        match after {
            Status::Learning | Status::Shaky => {}
            Status::Landed => self.news.push(format!("“{}” landed", c.name)),
            _ => self.news.push(format!(
                "“{}” is now {}",
                c.name,
                after.label().to_lowercase()
            )),
        }
    }

    // ---- What a finished reply leaves ---------------------------------------------------

    fn store_in_palace(&mut self) {
        for lesson in reply::palace_lessons(self.last_reply()) {
            let mut house = None;
            let n = lesson.items.len();
            for mut item in lesson.items {
                item.chat = self.chat_id.clone();
                house = Some(self.palace.add(&lesson.topic, item).house);
            }
            self.changed("palace");
            if let Some(h) = house.and_then(|h| self.palace.houses.get(h)) {
                self.news.push(format!(
                    "Added {n} object{} to the {} house",
                    plural(n),
                    h.topic
                ));
            }
        }
    }

    fn keep_cards(&mut self) {
        let now = now_secs();
        let mut made = 0;
        for set in reply::card_sets(self.last_reply()) {
            for card in set.cards {
                let chat = self.chat_id.clone();
                let due = now + RETRY_AFTER;
                made += usize::from(
                    self.checks
                        .add_card(card, chat, &set.concept, due, now)
                        .is_some(),
                );
            }
        }
        if made > 0 {
            self.changed("checks");
            self.news.push(format!(
                "Made {made} memory card{}. First review in an hour.",
                plural(made)
            ));
        }
    }

    fn record_recall(&mut self) {
        let Some(r) = reply::recall_of(self.last_reply()) else {
            return;
        };
        for item in &r.items {
            self.concepts.explained(&item.concept, now_secs());
            self.record_concept(
                &item.concept,
                self.chat_id.clone(),
                Some(Evidence::recall(item.level)),
            );
        }
    }

    fn record_transfer(&mut self, asked: reply::OpenSituation, g: transfer::Graded) {
        let name = asked
            .concept
            .filter(|c| self.concepts.get(c).is_some())
            .unwrap_or(g.concept);
        let used = transfer::Use {
            at: now_secs(),
            situation: g.situation,
            level: g.level,
            hints: asked.hints,
        };
        let alone = used.alone();
        self.concepts.record_use(&name, used);
        if alone {
            let level = BackLevel::Solid;
            self.record_concept(&name, None, Some(Evidence::Recall { level }));
        }
        self.concepts.explained(&name, now_secs());
        self.changed("concepts");
    }

    fn record_feedback(&mut self) {
        let Some(f) = reply::feedback_of(self.last_reply()) else {
            return;
        };
        let name = if f.concept.is_empty() {
            self.last_concept()
        } else {
            f.concept
        };
        let messages = &self.conversation.messages;
        let from_memory = messages
            .len()
            .checked_sub(3)
            .is_some_and(|under| reply::asks_only(messages, under));
        if !from_memory {
            self.concepts.explained(&name, now_secs());
        }
        self.record_concept(
            &name,
            self.chat_id.clone(),
            Some(Evidence::teach_back(f.level)),
        );
    }

    fn record_steps(&mut self) {
        let messages = &self.conversation.messages;
        let Some(marking) = reply::marking_of(self.last_reply()) else {
            return;
        };
        let Some((asked, _)) = messages
            .len()
            .checked_sub(2)
            .and_then(|i| messages.get(i))
            .filter(|m| m.speaker == Speaker::User)
            .and_then(|m| steps::read(&m.text))
        else {
            return;
        };
        let name = if marking.concept.is_empty() {
            asked.to_string()
        } else {
            marking.concept.clone()
        };
        let fixing = reply::step_tries(messages) > 1;
        let in_sight = !reply::asks_only(messages, messages.len().saturating_sub(3));
        let right = match marking.outcome() {
            steps::Outcome::Solved => true,
            steps::Outcome::WrongAt(_) if !fixing => false,
            _ => return,
        };
        if in_sight {
            self.concepts.explained(&name, now_secs());
        }
        self.record_concept(
            &name,
            self.chat_id.clone(),
            Some(Evidence::Check {
                right,
                guessed: false,
                helped: right && fixing,
                sure: false,
            }),
        );
    }

    fn learn_from_reply(&mut self) {
        if let Some((reply, before)) = self.conversation.messages.split_last() {
            if let Some(asked) = reply::open_situation(before) {
                if let Some(g) = reply::transfer_of(&reply.text) {
                    self.record_transfer(asked, g);
                }
                return;
            }
        }
        let messages = &self.conversation.messages;
        let notes = reply::teaching_notes(messages);
        let Some(last) = notes.last() else {
            return;
        };
        let at = messages.len().saturating_sub(1);
        let teach_back = reply::feedback_of(self.last_reply()).is_some();
        let recalled = reply::recalled_for(messages, at, &last.concept);
        let asks = reply::asks_only(messages, at);
        self.record_concept(
            &last.concept,
            self.chat_id.clone(),
            if teach_back {
                None
            } else if recalled {
                Evidence::recalled(last.learner)
            } else {
                Evidence::taught(last.learner)
            },
        );
        let now = now_secs();
        if !asks {
            self.concepts.explained(&last.concept, now);
        }
        if let Some(k) = notes.len().checked_sub(2) {
            if let Some(result) = WayResult::from_outcome(teaching::outcomes(&notes)[k]) {
                self.concepts
                    .record_way(&notes[k].concept, notes[k].approach, result, now);
            }
        }
        if !last.builds_on.is_empty() {
            self.concepts.set_builds_on(&last.concept, &last.builds_on);
        }
        if let Some(subject) = &last.subject {
            self.concepts.set_subject(&last.concept, subject);
        }
        self.changed("concepts");
        if self.learner.learn(&notes) {
            self.changed("learner");
        }
    }

    /// The idea to offer **Teach it back** for: it has just landed and nothing else waits
    /// for an answer.
    pub fn teach_back_offer(&self) -> Option<String> {
        let messages = &self.conversation.messages;
        let last = messages.last().filter(|m| !m.streaming && !m.stopped)?;
        let note = reply::teaching_note(self.last_reply())?;
        let same = |c: &str| c.trim().eq_ignore_ascii_case(note.concept.trim());
        let busy = self.check_open()
            || reply::feedback_of(&last.text).is_some()
            || reply::recall_of(&last.text).is_some()
            || reply::transfer_of(&last.text).is_some()
            || reply::marking_of(&last.text).is_some_and(|m| !m.solved);
        let taught_here = messages.iter().any(|m| {
            m.speaker == Speaker::User
                && mnemo_core::feedback::read(&m.text).is_some_and(|(c, _)| same(c))
        });
        let solid = self
            .concepts
            .get(&note.concept)
            .and_then(|c| c.taught_back())
            == Some(BackLevel::Solid);
        (note.learner == Signal::Understood && !busy && !taught_here && !solid)
            .then(|| note.concept.clone())
    }

    /// Whether the last reply ends with a check or a problem waiting for its answer.
    pub fn check_open(&self) -> bool {
        let r = self.last_reply();
        reply::quiz_of(r).is_some()
            || reply::blank_of(r).is_some()
            || reply::order_of(r).is_some()
            || reply::problem_of(r).is_some()
    }

    // ---- Reviews ------------------------------------------------------------------------

    /// Starts a review of what is due, of a whole pack, or of what is due in one pack.
    pub fn review_start(&mut self, pack: Option<&str>) -> bool {
        let now = now_secs();
        let limit = mnemo_core::checks::REVIEW_LIMIT;
        let queue = match pack {
            Some(p) => self.checks.due_in_pack(p, now, limit),
            None => self.checks.due(now, limit),
        };
        self.review = Review::start(&self.checks, queue, now);
        self.review.is_some()
    }

    pub fn review_answer(&mut self, a: Answer) {
        let Some(r) = &mut self.review else { return };
        if r.answered() || r.finished() {
            return;
        }
        match (&r.check, a) {
            (Check::Choice(q), Answer::Pick { k, sure }) if k < q.options.len() => {
                r.picked = Some(k);
                r.sure = sure.map(|s| if s { Sure::Sure } else { Sure::Guessing });
            }
            (Check::Choice(_), Answer::DontKnow) => r.dont_know = true,
            (Check::Blank(_), Answer::Typed(t)) => r.typed = Some(Some(t)),
            (Check::Blank(_), Answer::DontKnow) => r.typed = Some(None),
            (Check::Order(o), Answer::Ordered(k)) if k.len() == o.steps.len() => {
                r.ordered = Some(k)
            }
            (Check::Flash(_), Answer::Grade(g)) => {
                r.turned = true;
                r.grade = Some(g);
            }
            _ => return,
        }
        self.count_review_answer();
    }

    fn count_review_answer(&mut self) {
        let now = now_secs();
        let Some(r) = &mut self.review else { return };
        let (right, sure, hinted) = (r.was_right(), r.sure, r.helped());
        r.count(right, hinted);
        let Some(card) = r.card() else { return };
        let flash = r.check.is_flash();
        if self.checks.record(card, Outcome::of(right, hinted), now) {
            r.hard.push(card);
            r.drop_card(card, &self.checks, now);
        }
        self.changed("checks");
        if flash {
            return;
        }
        let Some(c) = self.checks.cards.get(card) else {
            return;
        };
        let (concept, chat) = (c.concept.clone(), c.chat.clone());
        let asked = c.check.question().to_string();
        let unaided = right && !hinted && sure != Some(Sure::Guessing);
        if let Some(r) = &mut self.review {
            r.hunch = match (&r.check, r.picked) {
                _ if unaided => self
                    .concepts
                    .put_right(&concept, &asked, now)
                    .map(|m| put_right_words(&m)),
                (Check::Choice(q), Some(k)) if !q.is_right(k) => self
                    .concepts
                    .mixed_up(
                        &concept,
                        &asked,
                        (&q.options[k].text, &q.options[k].why),
                        sure == Some(Sure::Sure),
                        now,
                    )
                    .map(|m| came_back_words(&m, &q.options[q.answer].text, now)),
                _ => None,
            };
        }
        self.record_concept(
            &concept,
            chat,
            Some(Evidence::Check {
                right,
                guessed: sure == Some(Sure::Guessing),
                helped: hinted,
                sure: sure == Some(Sure::Sure),
            }),
        );
    }

    pub fn review_hint(&mut self) {
        if let Some(r) = self.review.as_mut().filter(|r| !r.answered()) {
            r.hinted = true;
        }
    }

    pub fn review_turn(&mut self) {
        if let Some(r) = &mut self.review {
            r.turned = true;
        }
    }

    pub fn review_next(&mut self) {
        if let Some(r) = self.review.as_mut().filter(|r| r.answered()) {
            r.next(&self.checks, now_secs());
        }
    }

    /// Takes a check with a mistake in it out of reviews.
    pub fn report(&mut self, i: usize) {
        self.checks.flag(i, mnemo_lesson::review::REPORTED);
        self.changed("checks");
        let now = now_secs();
        if let Some(r) = self.review.as_mut().filter(|r| r.card() == Some(i)) {
            r.drop_card(i, &self.checks, now);
            if r.first == 0 {
                self.review = None;
            }
        }
    }

    /// What to ask to be taught a hard card another way; it goes back in reviews.
    pub fn rescue(&mut self, i: usize) -> Option<String> {
        let ask = self
            .checks
            .cards
            .get(i)
            .and_then(mnemo_lesson::review::rescue_message)?;
        self.checks.rescue(i, now_secs()).then(|| {
            self.changed("checks");
            ask
        })
    }

    // ---- Memory cards -------------------------------------------------------------------

    pub fn card_save(&mut self, i: Option<usize>, card: &CardDraft) -> Result<(), String> {
        // A reworded card keeps its stop in the palace.
        let place = i
            .and_then(|i| self.checks.cards.get(i))
            .and_then(|c| match &c.check {
                Check::Flash(f) => f.place.clone(),
                _ => None,
            });
        let flash = Flash::new(&card.front, &card.back, &card.hint, place)
            .ok_or("A card needs both a front and a back.")?
            .in_pack(&card.pack)
            .by_me();
        let now = now_secs();
        let kept = match i {
            Some(i) => self.checks.edit_card(i, flash),
            None => self.checks.add_card(flash, None, "", now, now).is_some(),
        };
        if !kept {
            return Err("There is already a card with that front.".into());
        }
        self.changed("checks");
        Ok(())
    }

    pub fn card_delete(&mut self, i: usize) {
        if self.checks.remove_card(i) {
            // The review's queue points into the deck.
            self.review = None;
            self.changed("checks");
        }
    }

    // ---- The memory palace --------------------------------------------------------------

    pub fn palace_grade(&mut self, house: usize, item: usize, g: Grade) {
        if self.palace.record_recall(house, item, g) {
            self.changed("palace");
        }
    }

    pub fn palace_remove(&mut self, house: usize, item: usize) {
        if self.palace.remove(house, item).is_some() {
            self.changed("palace");
        }
    }
}

/// An answer in a review.
#[derive(Debug, Clone)]
pub enum Answer {
    Pick { k: usize, sure: Option<bool> },
    Typed(String),
    Ordered(Vec<usize>),
    Grade(Grade),
    DontKnow,
}

/// What the card form holds.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CardDraft {
    pub front: String,
    pub back: String,
    pub hint: String,
    pub pack: String,
}
