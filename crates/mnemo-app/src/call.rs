//! What goes on beside a spoken conversation: videos written and drawn in the background
//! while the talk carries on, and steering them by voice.
//!
//! While talking, the tutor doesn't write a video itself: it leaves an order (a `video`
//! block with one `order:` line). [`App::take_order`] sends the order to the chat's AI as
//! a request of its own, so the learner can go on talking, and ask for another. What comes
//! back takes the order's place in its message and is made like any other video. When it is
//! ready, Mnemo says so in the next quiet moment.
//!
//! `mnemo_app::talk` hears "play the video", "pause" and someone talking over it; what to
//! do about that is here.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use mnemo_app::talk::{Video, VideoAsk};
use mnemo_app::team;
use mnemo_app::video_jobs::{FilmState, JoinState};
use mnemo_core::activity::ActivityKind;
use mnemo_core::chat::Speaker;
use mnemo_core::chat_store;
use mnemo_llm::anthropic;

use crate::chat::{self, ReplyBlock};
use crate::{tutor, App, PlayerPlace};

/// Quiet for this long, Mnemo says that a video is ready; longer after a question, which
/// the learner may be thinking about.
const LULL: Duration = Duration::from_millis(900);
const LULL_AFTER_QUESTION: Duration = Duration::from_secs(5);

/// How far "rewind the video" goes, and how much is played again after a question.
const BACK: f64 = 8.0;
const AGAIN: f64 = 2.0;

/// The videos of a conversation, beyond what [`App`] keeps for every video.
#[derive(Default)]
pub struct Videos {
    /// Being written by an AI.
    orders: Vec<Order>,
    /// Orders that came to nothing: the chat, the message and why.
    failed: Vec<(String, usize, String)>,
    /// Titles that are ready and not yet mentioned.
    news: Vec<String>,
    /// Ordered in this session, for which "ready" is news.
    ordered: Vec<String>,
    /// The video the learner stopped to ask something.
    left: Option<Left>,
    /// It stays on the board, held, until the answer brings a picture of its own.
    held: bool,
}

struct Order {
    chat: String,
    msg: usize,
    events: mpsc::Receiver<team::Event>,
    cancel: Arc<AtomicBool>,
    text: String,
    activity: u64,
    spent: Vec<anthropic::Usage>,
}

/// A video stopped part way.
struct Left {
    chat: String,
    msg: usize,
    path: PathBuf,
    title: String,
    at: f64,
}

impl App {
    /// Orders are being written.
    pub fn writing_videos(&self) -> bool {
        !self.call.orders.is_empty()
    }

    fn open_chat_id(&self) -> &str {
        self.chat_id.as_deref().unwrap_or_default()
    }

    /// The video ordered in message `msg` of the open chat is being written.
    pub fn writing_video(&self, msg: usize) -> bool {
        let chat = self.open_chat_id();
        self.call
            .orders
            .iter()
            .any(|o| o.chat == chat && o.msg == msg)
    }

    /// Why the order in message `msg` came to nothing.
    pub fn video_order_error(&self, msg: usize) -> Option<&str> {
        let chat = self.open_chat_id();
        self.call
            .failed
            .iter()
            .find(|(c, m, _)| c == chat && *m == msg)
            .map(|(_, _, e)| e.as_str())
    }

    fn order_in(&self, msg: usize) -> Option<String> {
        self.chat_blocks.get(msg)?.iter().find_map(|b| match b {
            ReplyBlock::VideoOrder(about) => Some(about.clone()),
            _ => None,
        })
    }

    /// As the reply is written: an order in it is taken at once, before the learner
    /// interrupts. Only when videos are made by themselves, or the learner asked for one.
    pub fn take_new_order(&mut self) {
        let Some(msg) = self.conversation.messages.len().checked_sub(1) else {
            return;
        };
        if self.order_in(msg).is_none()
            || self.writing_video(msg)
            || self.video_order_error(msg).is_some()
        {
            return;
        }
        let asked = msg
            .checked_sub(1)
            .and_then(|i| self.conversation.messages.get(i))
            .is_some_and(|m| m.speaker == Speaker::User && m.text.to_lowercase().contains("video"));
        if self.video_settings.automatic || asked {
            self.take_order(msg);
        }
    }

    /// Has the video ordered in message `msg` written, in the background.
    pub fn take_order(&mut self, msg: usize) {
        let Some(about) = self.order_in(msg) else {
            return;
        };
        if self.writing_video(msg) {
            return;
        }
        let chat = self.open_chat_id().to_string();
        self.call.failed.retain(|(c, m, _)| *c != chat || *m != msg);
        let mut title: String = about.chars().take(60).collect();
        if title.len() < about.len() {
            title.push('…');
        }
        let activity = self
            .activity
            .start(ActivityKind::Tool, format!("Write a video: {title}"));
        let seat = self.seat(mnemo_core::team::Ai::Chat);
        let refused = if self.claude_capped() {
            Some("This month's limit for Claude is reached, so the video wasn't written.")
        } else if seat.is_none() {
            Some("Connect Claude to have the video written.")
        } else {
            None
        };
        let (Some(seat), None) = (seat, refused) else {
            let why = refused.unwrap_or_default().to_string();
            self.activity.fail(activity, why.clone());
            self.call.failed.push((chat, msg, why));
            return;
        };
        self.activity.note(
            activity,
            format!("Written by {} while you go on talking", seat.label),
        );
        let lesson = self
            .conversation
            .messages
            .get(msg)
            .map(|m| words_of(chat::model_text(&m.text)))
            .unwrap_or_default();
        let request = anthropic::Request {
            model: seat.model,
            // The same instructions as the conversation's, so Claude reads them from its
            // cache.
            system: tutor::system_prompt(self.video_settings.maker),
            context: String::new(),
            turns: vec![anthropic::Turn {
                role: anthropic::Role::User,
                text: tutor::video_request(&about, &lesson),
                images: Vec::new(),
            }],
            effort: anthropic::Effort::Medium,
            max_tokens: 32_000,
            web_search: None,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.call.orders.push(Order {
            chat,
            msg,
            events: team::direct(seat, request, cancel.clone()),
            cancel,
            text: String::new(),
            activity,
            spent: Vec::new(),
        });
    }

    /// Stops writing the video ordered in message `msg`.
    pub fn cancel_order(&mut self, msg: usize) {
        let chat = self.open_chat_id().to_string();
        let Some(i) = self
            .call
            .orders
            .iter()
            .position(|o| o.chat == chat && o.msg == msg)
        else {
            return;
        };
        let o = self.call.orders.remove(i);
        o.cancel.store(true, Ordering::Relaxed);
        self.activity.note(o.activity, "Cancelled by the user");
        self.activity.finish(o.activity);
        // Not started again by itself.
        self.call.failed.push((chat, msg, "Cancelled".into()));
    }

    /// Takes in what the orders' writers sent.
    pub fn collect_orders(&mut self) {
        let mut orders = std::mem::take(&mut self.call.orders);
        let mut left = Vec::new();
        for mut o in orders.drain(..) {
            let mut end: Option<Result<(), String>> = None;
            loop {
                match o.events.try_recv() {
                    Ok(team::Event::Reply(e)) => match e {
                        anthropic::Event::Text(t) => o.text.push_str(&t),
                        anthropic::Event::Usage(u) => {
                            self.note_cost(&u);
                            o.spent.push(u);
                        }
                        anthropic::Event::Done { .. } => end = Some(Ok(())),
                        anthropic::Event::Failed(e) => end = Some(Err(e)),
                        _ => {}
                    },
                    Ok(_) => {}
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        end.get_or_insert(Err("The video stopped being written.".into()));
                        break;
                    }
                }
            }
            match end {
                None => left.push(o),
                Some(end) => self.order_done(o, end),
            }
        }
        // `take_order` may not have run meanwhile, but keep whatever is there.
        self.call.orders.extend(left);
    }

    fn order_done(&mut self, o: Order, end: Result<(), String>) {
        if let Some(line) = chat::spent_line(&o.spent) {
            self.activity.note(o.activity, line);
        }
        let film = end.and_then(|()| {
            chat::written_video(&o.text)
                .ok_or_else(|| "What came back wasn't a video Mnemo can draw.".to_string())
        });
        let done = film.and_then(|film| self.keep_video(&o, &film));
        match done {
            Ok(()) => self.activity.finish(o.activity),
            Err(e) => {
                self.activity.fail(o.activity, e.clone());
                self.call.failed.push((o.chat, o.msg, e));
            }
        }
    }

    /// Puts the written video in its order's place, in the open chat or a saved one, and
    /// starts making it when the chat is open.
    fn keep_video(&mut self, o: &Order, film: &str) -> Result<(), String> {
        const GONE: &str = "The message that asked for it is gone.";
        if self.chat_id.as_deref() != Some(o.chat.as_str()) {
            let mut saved =
                chat_store::load(&self.chats_dir, &o.chat).map_err(|_| GONE.to_string())?;
            let m = saved.conversation.messages.get_mut(o.msg).ok_or(GONE)?;
            m.text = chat::fill_order(&m.text, film).ok_or(GONE)?;
            chat_store::save(&self.chats_dir, &mut saved).map_err(|e| e.to_string())?;
            return Ok(());
        }
        let m = self.conversation.messages.get_mut(o.msg).ok_or(GONE)?;
        m.text = chat::fill_order(&m.text, film).ok_or(GONE)?;
        let blocks = chat::blocks(&m.text);
        if let Some(b) = self.chat_blocks.get_mut(o.msg) {
            *b = blocks;
        }
        self.save_chat();
        if let Some(board) = self.board_in(o.msg) {
            self.call.ordered.push(board.id());
            // A drawn one is free; a paid one waits for the learner to agree to its price.
            if board.film.is_some() || (self.video_key.is_some() && self.video_price_agreed()) {
                self.make_video(o.msg);
            }
        }
        Ok(())
    }

    /// The newest video of the chat that can be watched: its message, file and title.
    fn video_to_watch(&self) -> Option<(usize, PathBuf, String)> {
        let mut all = self.chat_blocks.iter().enumerate().rev();
        all.find_map(|(i, blocks)| {
            blocks.iter().find_map(|b| match b {
                ReplyBlock::Video(board) => {
                    let board = self.as_set(board);
                    let path = match self.film_state(&board) {
                        _ if board.film.is_none() => match self.full_video(&board)? {
                            JoinState::Ready(p) => p,
                            _ => return None,
                        },
                        Some(FilmState::Ready(p)) => p,
                        _ => return None,
                    };
                    Some((i, path, board.title))
                }
                _ => None,
            })
        })
    }

    /// Which of the chat's videos there are, and how each stands, for the tutor.
    fn videos_now(&self) -> Vec<(String, &'static str)> {
        let mut out = Vec::new();
        for (i, blocks) in self.chat_blocks.iter().enumerate() {
            for b in blocks {
                match b {
                    ReplyBlock::Video(board) => {
                        let set = self.as_set(board);
                        let how = match self.film_state(&set) {
                            Some(FilmState::Ready(_)) => "ready to watch",
                            Some(FilmState::Making(_)) => "being drawn now",
                            _ if board.film.is_none() => "on its card",
                            _ => "not made",
                        };
                        out.push((board.title.clone(), how));
                    }
                    ReplyBlock::VideoOrder(about) if self.writing_video(i) => {
                        out.push((about.clone(), "being written now"));
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// What the tutor is told about videos during a spoken conversation.
    pub fn videos_context(&self) -> String {
        let stopped = self
            .call
            .left
            .as_ref()
            .filter(|l| l.chat == self.open_chat_id())
            .map(|l| (l.title.as_str(), l.at));
        tutor::videos_on_a_call(&self.videos_now(), stopped)
    }

    /// The learner stopped a video to say something: remember where, before the board goes
    /// to the answer.
    pub fn leave_video(&mut self) {
        let chat = self.open_chat_id().to_string();
        let Some(p) = &self.player else { return };
        let PlayerPlace::Chat(msg) = p.place else {
            return;
        };
        self.call.left = (!p.player.ended()).then(|| Left {
            chat,
            msg,
            path: p.player.path().to_path_buf(),
            title: p.label.clone(),
            at: p.player.position(),
        });
    }

    /// Sends what the learner said to the tutor. A video they stopped for it stays on the
    /// board, because "what is that?" is about what they see.
    pub fn ask_over_video(&mut self, question: String) {
        self.leave_video();
        let held = self
            .player
            .take_if(|p| matches!(p.place, PlayerPlace::Chat(_)) && !p.player.ended());
        self.begin(question);
        self.call.held = held.is_some();
        if held.is_some() {
            self.player = held;
            self.hold_video(true);
        }
    }

    /// The answer to a question about a held video has a picture: that goes on the board.
    fn give_way(&mut self) {
        if !self.call.held {
            return;
        }
        let on = self.player.as_ref().and_then(|p| match p.place {
            PlayerPlace::Chat(m) if !p.player.is_playing() => Some(m),
            _ => None,
        });
        let Some(video) = on else {
            // Closed, or going again.
            self.call.held = false;
            return;
        };
        let answer = self.chat_blocks.len().saturating_sub(1);
        if answer > video
            && crate::board::pictures(self)
                .iter()
                .any(|(m, _)| *m == answer)
        {
            self.close_chat_player();
            self.call.held = false;
        }
    }

    /// The learner talks over the video: hold it. Or it was nothing: go on.
    pub fn hold_video(&mut self, hold: bool) {
        if let Some(p) = &mut self.player {
            if hold {
                p.player.pause();
            } else {
                p.player.play();
            }
        }
    }

    /// Play was pressed on a paused video: it goes on, and Mnemo doesn't talk over it.
    pub fn play_on(&mut self) {
        if let Some(t) = &self.talk {
            t.interrupt();
        }
        self.call.left = None;
        self.hold_video(false);
    }

    /// Does what the learner said about the video.
    pub fn steer_video(&mut self, ask: VideoAsk) {
        let open = self
            .player
            .as_ref()
            .filter(|p| matches!(p.place, PlayerPlace::Chat(_)))
            .map(|p| p.player.ended());
        match ask {
            VideoAsk::Play => {
                if open == Some(false) {
                    self.hold_video(false);
                    // After an answer, a little is played again.
                    if self.call.left.take().is_some() {
                        self.skip_player(-AGAIN);
                    }
                } else if let Some(l) = self
                    .call
                    .left
                    .take()
                    .filter(|l| Some(l.chat.as_str()) == self.chat_id.as_deref())
                {
                    let at = (l.at - AGAIN).max(0.0);
                    self.show_lesson();
                    self.open_player(PlayerPlace::Chat(l.msg), &l.path, l.title, at, true);
                } else if let Some((i, path, title)) = self.video_to_watch() {
                    self.show_lesson();
                    self.open_player(PlayerPlace::Chat(i), &path, title, 0.0, true);
                }
            }
            VideoAsk::Pause => self.hold_video(true),
            VideoAsk::Back => {
                self.hold_video(false);
                self.skip_player(-BACK);
            }
            VideoAsk::Close => {
                self.close_chat_player();
                self.call.left = None;
            }
        }
        self.tell_video();
    }

    /// Videos play on the board, so it must show the lesson.
    fn show_lesson(&mut self) {
        self.workspace_open = false;
        self.cards_open = false;
        self.map_open = false;
        self.occlude = None;
    }

    /// Keeps the conversation up to date on the video.
    fn tell_video(&self) {
        let Some(t) = &self.talk else { return };
        let open = self
            .player
            .as_ref()
            .filter(|p| matches!(p.place, PlayerPlace::Chat(_)) && !p.player.ended());
        t.set_video(match open {
            Some(p) if p.player.is_playing() => Video::Playing,
            Some(_) => Video::Paused,
            None if self
                .call
                .left
                .as_ref()
                .is_some_and(|l| l.chat == self.open_chat_id())
                || self.video_to_watch().is_some() =>
            {
                Video::Ready
            }
            None => Video::None,
        });
    }

    /// A drawn video is finished: news, if it was ordered while talking.
    pub fn video_drawn(&mut self, board: &str) {
        let title = self.chat_blocks.iter().flatten().find_map(|b| match b {
            ReplyBlock::Video(v) => {
                let set = self.as_set(v);
                (set.id() == board).then_some(set.title)
            }
            _ => None,
        });
        let Some(i) = self.call.ordered.iter().position(|b| b == board) else {
            return;
        };
        self.call.ordered.remove(i);
        self.call.news.extend(title.filter(|_| self.talk.is_some()));
    }

    /// A step of the conversation's videos: says that one is ready once it is quiet.
    pub fn call_step(&mut self) {
        self.give_way();
        self.tell_video();
        // One they found by themselves is no news.
        if let Some(p) = &self.player {
            self.call
                .news
                .retain(|title| !p.label.starts_with(title.as_str()));
        }
        let Some(t) = &mut self.talk else {
            self.call.news.clear();
            return;
        };
        let quiet = t.quiet_for();
        let Some(title) = self.call.news.first() else {
            return;
        };
        let lull = if t.asked() { LULL_AFTER_QUESTION } else { LULL };
        if quiet < lull || self.stream.is_some() {
            return;
        }
        let line = ready_line(title);
        if t.announce(&line) {
            self.call.news.remove(0);
            if let Some((_, n)) = &mut self.narration {
                n.add_line(&line);
            }
        }
    }
}

/// What Mnemo says when a video is ready.
fn ready_line(title: &str) -> String {
    let title = title.trim_end_matches(['.', '!', '?']);
    format!("Your video is ready: {title}. Do you want to watch it now?")
}

/// A reply's words without its blocks.
fn words_of(reply: &str) -> String {
    let mut s = mnemo_voice::sentences::Sentences::new();
    let mut lines = s.push(reply);
    lines.extend(s.finish());
    lines.join(" ")
}
