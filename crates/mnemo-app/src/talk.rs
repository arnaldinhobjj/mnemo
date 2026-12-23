//! Talking with Mnemo out loud: the microphone stays open, Silero hears when the learner
//! stops, Whisper writes down what they said (sent as their message), and the reply is
//! read aloud sentence by sentence while Claude is still writing it.
//!
//! Three threads do the work, so nothing waits on the window:
//! - **listen**: drains the microphone every [`STEP`], runs the voice activity detector
//!   and the talking-over rule ([`BargeIn`]), and transcribes each turn;
//! - **speak**: loads the voice once, then turns each sentence into sound;
//! - **play**: the speakers ([`Player`]), fed from a queue that an interruption empties.
//!
//! **Breaking in is normal.** When the learner talks over Mnemo the voice stops at once and
//! waits, and [`mnemo_voice::intent`] decides what they meant: after "mm" it carries on from
//! the sentence it was in, after "hold on" it stays quiet, and a question ends the reply
//! ([`Event::Interrupted`], then [`Event::Said`]). What they had heard by then is kept as an
//! [`Interruption`] for the tutor. **Patience**: how long a pause ends a turn depends on
//! what is going on ([`Patience`]).
//!
//! [`Talk::poll`] hands what happened to `main.rs` as [`Event`]s, and [`Talk::moments`] the
//! finer steps of the voice (each sentence's real start and end), which
//! [`crate::narration`] follows. `main.rs` feeds the streaming reply in with
//! [`Talk::follow`].
//!
//! **Like a call.** What the app plays is taken out of what the microphone hears
//! ([`mnemo_voice::echo`]), so it works through a laptop's speakers. The words so far are
//! written down while the learner speaks ([`Talk::hearing_words`]) and again at every
//! breath, so that a turn is usually already written down when its pause is over. The
//! microphone can be muted ([`Talk::set_muted`]).
//!
//! **Videos.** The app says which video there is ([`Talk::set_video`]): "play the video"
//! and "pause" steer it ([`Event::Video`]), and speaking over one stops it like speaking
//! over Mnemo does ([`Event::OverVideo`]). [`Talk::announce`] says something of the app's own
//! between two turns.
//!
//! `MNEMO_VOICE_MOCK="some text"` stands in for the microphone (a container has none): the
//! learner "says" that text once, a few seconds after the conversation starts. Several
//! turns are separated by `|`: each is said once Mnemo has finished speaking, and one that
//! starts with `!` breaks in while Mnemo is speaking or a video plays (`Why does the Moon have
//! phases?|!wait, what lights it?|go on`). The voice is real when it is set up; when it
//! can't load (a stand-in file), each sentence is silence as long as it would take to say.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use mnemo_voice::echo::{Echo, Speakers, Tap};
use mnemo_voice::intent::{
    agrees, ends_mid_thought, intent, is_ready, offers_video, video_ask, Intent,
};
use mnemo_voice::listen::{self, BargeIn, Standing, Turns, Utterance};
use mnemo_voice::sentences::Sentences;
use mnemo_voice::speech::{Audio, Pace, Speaker, SpeechVoice, VAD_FILE};
use mnemo_voice::{Engine, Language, Tongue};

pub use mnemo_voice::intent::VideoAsk;
pub use mnemo_voice::listen::Patience;

use crate::voice::Recording;

/// How often the listener takes what the microphone heard.
const STEP: Duration = Duration::from_millis(30);

/// The shortest turn worth writing down: shorter is a click or a breath.
const SHORTEST: usize = mnemo_voice::RATE as usize / 5;

/// After this long without a word following a question, the app may offer to say it again
/// or give a hint ([`Moment::Unanswered`]).
pub const UNANSWERED: Duration = Duration::from_secs(30);

/// Asked to repeat this soon into a sentence, the learner means the one before.
const JUST_STARTED: Duration = Duration::from_millis(1200);

/// The voice stopped for a sound that turned out to be nothing: it carries on after this
/// long.
const FALSE_ALARM: Duration = Duration::from_millis(1200);

/// How often the words so far are written down while the learner speaks.
const LIVE_EVERY: Duration = Duration::from_millis(1100);

/// Writing the words so far down takes longer than this: the computer is too slow for it,
/// and it would hold up the turn itself.
const LIVE_TOO_SLOW: Duration = Duration::from_millis(1200);

/// The most recent sound written down for the words so far.
const LIVE_WINDOW: usize = 20 * mnemo_voice::RATE as usize;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the conversation is doing, for the line above the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The voice is loading.
    Starting,
    /// Waiting for the learner to speak.
    Listening,
    /// The learner is speaking.
    Hearing,
    /// Whisper is writing down what they said.
    WritingDown,
    /// Their words were sent; the reply hasn't started being spoken.
    Thinking,
    /// Mnemo is speaking.
    Speaking,
}

/// Something that happened, for `main.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The learner finished a turn: what they said, roughly when they stopped and how long
    /// Whisper took.
    Said {
        text: String,
        stopped: Instant,
        whisper: Duration,
    },
    /// The learner talked over Mnemo, which stopped.
    Interrupted,
    /// The learner started talking over the video that is playing: hold it.
    OverVideo,
    /// It was nothing ("mm", a cough): the video goes on.
    VideoGoesOn,
    /// The learner steered the video ("play the video", "pause").
    Video(VideoAsk),
    /// Mnemo's voice started (first sound of a reply).
    Spoke(Instant),
    /// Something went wrong; the conversation goes on if it can.
    Problem(String),
    /// The microphone or the voice can't work: the conversation is over.
    Ended(String),
}

/// A finer step of the voice, for the caption, the picture and the character
/// ([`Talk::moments`]). Lines are counted within the reply, from 0.
#[derive(Debug, Clone, PartialEq)]
pub enum Moment {
    /// A sentence started playing; `lasts` is how long all of it takes. A sentence said
    /// again starts again.
    Started {
        line: usize,
        at: Instant,
        lasts: Duration,
    },
    /// A sentence was said to its end.
    Ended { line: usize, at: Instant },
    /// The voice stopped where it was and waits.
    Paused { at: Instant },
    /// It carries on, from the start of the sentence it was in.
    Resumed { at: Instant },
    /// The learner said something small ("mm"); Mnemo carries on.
    Nodded,
    /// How quickly Mnemo talks changed ("slower").
    Pace(Pace),
    /// The whole reply was said.
    Finished { at: Instant },
    /// The reply was cut short: the learner broke in, or pressed Skip.
    Stopped { at: Instant },
    /// Mnemo asked something and the learner has said nothing for [`UNANSWERED`]. Once for
    /// each question.
    Unanswered,
}

/// The sentence being said ([`Talk::saying`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Saying {
    /// Its place within the reply, from 0.
    pub line: usize,
    pub text: String,
    /// When it started playing.
    pub started: Instant,
    /// How much of it has been said, 0 to 1.
    pub heard: f32,
    /// How long all of it takes.
    pub lasts: Duration,
}

/// Where Mnemo was when the learner broke in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Interruption {
    /// What was said aloud, up to the word it had reached.
    pub said: String,
    /// What was written and not said.
    pub unsaid: String,
    /// The sentence it was in, from 0.
    pub at_line: usize,
}

/// The lesson's video, as far as the conversation needs to know it ([`Talk::set_video`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Video {
    #[default]
    None,
    /// One is there to be watched.
    Ready,
    Playing,
    /// Stopped part way.
    Paused,
}

/// The most words of what was said, and of what wasn't, told to the tutor.
const QUOTED: usize = 40;

impl Interruption {
    /// `lines` stopped in line `at_line`, of which `heard` (0 to 1) had been said.
    pub fn at(lines: &[String], at_line: usize, heard: f32) -> Interruption {
        let at_line = at_line.min(lines.len());
        let mut said: Vec<&str> = lines[..at_line].iter().map(String::as_str).collect();
        let mut unsaid: Vec<&str> = Vec::new();
        let (first, rest);
        if let Some(line) = lines.get(at_line) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let k = (words.len() as f32 * heard.clamp(0.0, 1.0)).floor() as usize;
            first = words[..k.min(words.len())].join(" ");
            rest = words[k.min(words.len())..].join(" ");
            said.push(&first);
            unsaid.push(&rest);
            unsaid.extend(lines[at_line + 1..].iter().map(String::as_str));
        }
        let join = |parts: Vec<&str>| {
            let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
            parts.join(" ")
        };
        Interruption {
            said: join(said),
            unsaid: join(unsaid),
            at_line,
        }
    }

    /// One or two sentences for the tutor, beside the learner's message.
    pub fn context(&self) -> String {
        let words: Vec<&str> = self.said.split_whitespace().collect();
        let mut out = if words.is_empty() {
            "The learner broke in before you had said any of your last reply aloud.".to_string()
        } else {
            let from = words.len().saturating_sub(QUOTED);
            let dots = if from > 0 { "…" } else { "" };
            format!(
                "The learner broke in while you were speaking; the last they heard was \
                 “{dots}{}”.",
                words[from..].join(" ")
            )
        };
        let left: Vec<&str> = self.unsaid.split_whitespace().collect();
        out.push_str(" Answer what they just said first, briefly, and then offer to ");
        if left.is_empty() {
            out.push_str("go on.");
        } else {
            let dots = if left.len() > QUOTED { "…" } else { "" };
            out.push_str(&format!(
                "pick up at the point you had reached, which they have not heard: “{}{dots}”.",
                left[..left.len().min(QUOTED)].join(" ")
            ));
        }
        out
    }
}

/// The reply being said, shared by the threads.
#[derive(Default)]
struct Reply {
    lines: Vec<String>,
    /// All of its lines are here.
    complete: bool,
    /// It was cut short: nothing more of it is said, unless the learner asks for it again.
    dropped: bool,
    /// Something was said since [`Moment::Finished`] was last told.
    unfinished: bool,
    /// The app says it waits for an answer ([`Talk::expect_answer`]).
    expects: bool,
    /// The offer to help with the question was made (or the learner asked for time).
    offered: bool,
}

impl Reply {
    /// It ends by asking the learner something (perhaps with a word of encouragement
    /// after the question).
    fn asks(&self) -> bool {
        self.expects
            || (self.complete
                && !self.dropped
                && self
                    .lines
                    .iter()
                    .rev()
                    .take(2)
                    .any(|l| l.trim_end_matches(['"', '”', ')', '’']).ends_with('?')))
    }
}

/// What the threads share with the app.
struct Shared {
    stop: AtomicBool,
    /// The learner is speaking (the detector hears speech).
    hearing: AtomicBool,
    writing_down: AtomicBool,
    /// The voice is loaded.
    ready: AtomicBool,
    /// The microphone's level, 0 to 1, as `f32` bits.
    level: AtomicU32,
    /// Bumped by an interruption: sentences of an older generation are dropped.
    generation: AtomicU64,
    /// Sentences sent to the speaker and not yet played or dropped.
    queued: AtomicUsize,
    player: Player,
    /// Sentences on their way to the voice: the generation, the line and its words.
    say: mpsc::Sender<(u64, usize, String)>,
    /// Lock it before the player's queue, never after.
    reply: Mutex<Reply>,
    interruption: Mutex<Option<Interruption>>,
    moments: Mutex<Vec<Moment>>,
    pace: Mutex<Pace>,
    patience: Mutex<Patience>,
    /// The learner asked for quiet (or pressed Pause), so a small sound doesn't end it.
    asked_to_wait: AtomicBool,
    /// The learner pressed "I'm done".
    done: AtomicBool,
    /// The pause that ended the last turn, as `f32` bits.
    waited: AtomicU32,
    /// The voice couldn't load and silence stands in for it.
    stand_in: AtomicBool,
    /// The language Mnemo speaks in (a Whisper code): the one set for voice input, or the
    /// one Whisper last heard the learner use when it is left to detect.
    spoken: Mutex<&'static str>,
    /// What the app plays, to take it out of what the microphone hears.
    speakers: Arc<Speakers>,
    /// The microphone hears nothing until it is lifted.
    muted: AtomicBool,
    /// The learner's words so far, while they speak.
    words: Mutex<String>,
    video: Mutex<Video>,
    /// The video was held because the learner spoke, and it isn't clear yet what they want.
    video_held: AtomicBool,
}

impl Shared {
    /// Mnemo has something to say, playing or about to.
    fn speaking(&self) -> bool {
        self.player.busy() || self.queued.load(Ordering::Relaxed) > 0
    }

    /// The voice can be heard right now, or is about to be.
    fn talking(&self) -> bool {
        !self.player.paused() && self.speaking()
    }

    /// There is a reply under way: being said, paused, or still being written.
    fn active(&self) -> bool {
        let r = lock(&self.reply);
        !r.dropped && (self.speaking() || (!r.lines.is_empty() && !r.complete))
    }

    fn tell(&self, m: Moment) {
        let mut all = lock(&self.moments);
        all.push(m);
        // Nobody may be asking for them.
        let extra = all.len().saturating_sub(256);
        all.drain(..extra);
    }

    fn video_playing(&self) -> bool {
        *lock(&self.video) == Video::Playing
    }

    /// The learner speaks over whatever is sounding: the voice, or else the video.
    fn hold(&self, tx: &mpsc::Sender<Event>) {
        // Not the rest of a reply that was cut short: pausing that would hold the next one.
        if self.talking() && self.active() {
            self.pause(false);
        }
        if self.video_playing() && !self.video_held.swap(true, Ordering::Relaxed) {
            let _ = tx.send(Event::OverVideo);
        }
    }

    /// Nothing came of it: whatever was held goes on, unless the learner asked for quiet.
    fn let_go(&self, tx: &mpsc::Sender<Event>) {
        if !self.asked_to_wait.load(Ordering::Relaxed) {
            self.resume();
        }
        if self.video_held.swap(false, Ordering::Relaxed) {
            let _ = tx.send(Event::VideoGoesOn);
        }
    }

    /// Whether `text` steers what is going on rather than being for the tutor.
    fn steers(&self, text: &str) -> bool {
        let video = *lock(&self.video);
        (self.active() || self.watching(video)) && intent(text, true) != Intent::Say
            || video != Video::None && video_ask(text).is_some()
    }

    /// The learner has a video open, playing or held by their voice.
    fn watching(&self, video: Video) -> bool {
        video == Video::Playing || video == Video::Paused && self.video_held.load(Ordering::Relaxed)
    }

    /// The learner said `text` about the video, or over it. True when that was all.
    fn heard_for_video(&self, tx: &mpsc::Sender<Event>, text: &str) -> bool {
        let video = *lock(&self.video);
        if video == Video::None {
            return false;
        }
        let ask = video_ask(text).or_else(|| {
            // Yes to "do you want to watch it now?", said over its end or after it.
            if video != Video::Playing
                && (!self.active() || self.at_a_question())
                && lock(&self.reply)
                    .lines
                    .last()
                    .is_some_and(|l| offers_video(l))
                && agrees(text)
            {
                return Some(VideoAsk::Play);
            }
            if self.active() || video == Video::Ready {
                return None;
            }
            match intent(text, true) {
                Intent::Pause => Some(VideoAsk::Pause),
                Intent::Resume => Some(VideoAsk::Play),
                Intent::Repeat => Some(VideoAsk::Back),
                _ => None,
            }
        });
        if let Some(ask) = ask {
            self.video_held.store(false, Ordering::Relaxed);
            if matches!(ask, VideoAsk::Play | VideoAsk::Back) {
                if self.cut_short() {
                    let _ = tx.send(Event::Interrupted);
                }
            } else if !self.asked_to_wait.load(Ordering::Relaxed) {
                // The voice was only held to hear this.
                self.resume();
            }
            let _ = tx.send(Event::Video(ask));
            return true;
        }
        if self.watching(video) && !self.active() && intent(text, true) == Intent::Listening {
            self.let_go(tx);
            return true;
        }
        // For the tutor: the video stays held until the learner goes on with it.
        self.video_held.store(false, Ordering::Relaxed);
        false
    }

    /// Stops the voice where it is. `wait`: until the learner says so, not just until it is
    /// clear what they said.
    fn pause(&self, wait: bool) {
        if wait {
            self.asked_to_wait.store(true, Ordering::Relaxed);
        }
        if !self.player.set_paused(true) {
            self.tell(Moment::Paused { at: Instant::now() });
        }
    }

    /// Carries on from the start of the sentence it was in.
    fn resume(&self) {
        self.asked_to_wait.store(false, Ordering::Relaxed);
        if self.player.set_paused(false) {
            self.tell(Moment::Resumed { at: Instant::now() });
        }
    }

    /// Empties the voice's queue.
    fn hush(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.player.clear();
        self.asked_to_wait.store(false, Ordering::Relaxed);
    }

    /// Ends the reply where it is, keeping what was said and what wasn't. False when there
    /// was nothing to end.
    fn cut_short(&self) -> bool {
        let active = self.active();
        let mut r = lock(&self.reply);
        if active && !r.lines.is_empty() {
            let (line, heard) = self.player.position();
            // The last words of the last line are as good as said.
            let at_the_end = r.complete && line + 1 >= r.lines.len() && heard > 0.7;
            if !at_the_end {
                *lock(&self.interruption) = Some(Interruption::at(&r.lines, line, heard));
            }
        }
        r.dropped = true;
        r.unfinished = false;
        self.hush();
        drop(r);
        if active {
            self.tell(Moment::Stopped { at: Instant::now() });
        }
        active
    }

    fn send(&self, line: usize, text: &str) {
        let generation = self.generation.load(Ordering::Relaxed);
        self.queued.fetch_add(1, Ordering::Relaxed);
        if self.say.send((generation, line, text.to_string())).is_err() {
            self.queued.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Says the reply again from `line` on. False when there is no such line.
    fn say_from(&self, line: usize) -> bool {
        let mut r = lock(&self.reply);
        if line >= r.lines.len() {
            return false;
        }
        if r.dropped {
            // Whatever was still being written was stopped with it.
            r.complete = true;
        }
        r.dropped = false;
        r.unfinished = true;
        self.hush();
        self.player.expect(line);
        for (i, text) in r.lines.iter().enumerate().skip(line) {
            self.send(i, text);
        }
        true
    }

    /// Repeats the sentence being said, or the last one said.
    fn repeat(&self) -> bool {
        let (line, _) = self.player.position();
        let begun = self.player.current().map(|c| c.played);
        let line = match begun {
            Some(played) if played > JUST_STARTED => line,
            _ => line.saturating_sub(1),
        };
        self.say_from(line)
    }

    /// Changes how quickly Mnemo talks, from the sentence it is in.
    fn set_pace(&self, pace: Pace) {
        let old = std::mem::replace(&mut *lock(&self.pace), pace);
        if old == pace {
            return;
        }
        self.tell(Moment::Pace(pace));
        if self.active() {
            let (line, _) = self.player.position();
            let paused = self.player.paused();
            let waiting = self.asked_to_wait.load(Ordering::Relaxed);
            // What is ready to play was made at the old pace.
            if self.say_from(line) && paused {
                self.asked_to_wait.store(waiting, Ordering::Relaxed);
                self.player.set_paused(true);
            }
        }
    }

    /// The learner said `text`: steers the voice, or passes it on. `true` when it went on
    /// to the tutor.
    fn heard(&self, tx: &mpsc::Sender<Event>, said: Said) -> bool {
        if self.heard_for_video(tx, &said.text) {
            return false;
        }
        let active = self.active();
        let mut meant = intent(&said.text, active);
        // Over the end of a question, "yes" and "faster" are the answer.
        if active
            && matches!(
                meant,
                Intent::Listening | Intent::Slower | Intent::Faster | Intent::Resume
            )
            && !self.player.paused_by(&self.asked_to_wait)
            && self.at_a_question()
        {
            meant = intent(&said.text, false);
        }
        match meant {
            Intent::Listening => {
                if !active {
                    return false;
                }
                if self.asked_to_wait.load(Ordering::Relaxed) {
                    if is_ready(&said.text) {
                        self.resume();
                    }
                    return false;
                }
                if !said.text.trim().is_empty() {
                    self.tell(Moment::Nodded);
                }
                self.resume();
            }
            Intent::Pause => {
                lock(&self.reply).offered = true;
                if active {
                    self.pause(true);
                }
            }
            Intent::Resume => self.resume(),
            Intent::Repeat => {
                if !self.repeat() {
                    return self.pass_on(tx, said);
                }
            }
            Intent::Slower | Intent::Faster => {
                let pace = *lock(&self.pace);
                self.set_pace(if meant == Intent::Slower {
                    pace.slower()
                } else {
                    pace.faster()
                });
                self.resume();
            }
            Intent::Say => return self.pass_on(tx, said),
        }
        false
    }

    /// The sentence being said is a question that ends the reply.
    fn at_a_question(&self) -> bool {
        let r = lock(&self.reply);
        r.complete && r.asks() && self.player.position().0 + 1 >= r.lines.len()
    }

    fn pass_on(&self, tx: &mpsc::Sender<Event>, said: Said) -> bool {
        // A question over the video: it stays stopped while Mnemo answers.
        self.video_held.store(false, Ordering::Relaxed);
        if self.cut_short() {
            let _ = tx.send(Event::Interrupted);
        }
        let _ = tx.send(Event::Said {
            text: said.text,
            stopped: said.stopped,
            whisper: said.whisper,
        });
        true
    }
}

/// A turn Whisper wrote down.
struct Said {
    text: String,
    stopped: Instant,
    whisper: Duration,
}

/// A spoken conversation under way.
pub struct Talk {
    shared: Arc<Shared>,
    events: mpsc::Receiver<Event>,
    sentences: Sentences,
    /// The reply being read aloud: its place in the conversation and how much of its text
    /// has been taken.
    following: Option<(usize, usize)>,
    /// The learner's words were sent and the reply hasn't finished being spoken.
    pub awaiting: bool,
    /// The voice speaking.
    pub voice: SpeechVoice,
    /// When the learner's last turn ended and Whisper finished, for the latency note.
    pub turn: Option<(Instant, Duration)>,
    /// Since when it has been quiet after a question.
    quiet_since: Option<Instant>,
    /// Since when nobody has been saying anything ([`Talk::quiet_for`]).
    silent_since: Option<Instant>,
    started: Instant,
}

/// What a conversation needs from voice input's settings.
pub struct Setup {
    pub voice: SpeechVoice,
    pub voices_dir: PathBuf,
    pub whisper: Arc<Engine>,
    pub whisper_model: PathBuf,
    pub language: Language,
    /// `MNEMO_VOICE_MOCK`'s text, standing in for the microphone.
    pub mock: Option<String>,
    /// Where the app's sound goes ([`Speakers::shared`]).
    pub speakers: Arc<Speakers>,
}

impl Talk {
    /// Opens the microphone and the speakers and starts loading the voice.
    pub fn start(setup: Setup) -> Result<Talk, String> {
        Talk::open(setup, None)
    }

    /// Starts with `ears` in place of the microphone and Whisper, for tests.
    fn open(setup: Setup, ears: Option<Ears>) -> Result<Talk, String> {
        let (say, sentences_rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            hearing: AtomicBool::new(false),
            writing_down: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            level: AtomicU32::new(0),
            generation: AtomicU64::new(0),
            queued: AtomicUsize::new(0),
            player: Player::on(&setup.speakers),
            say,
            reply: Mutex::default(),
            interruption: Mutex::default(),
            moments: Mutex::default(),
            pace: Mutex::default(),
            patience: Mutex::default(),
            asked_to_wait: AtomicBool::new(false),
            done: AtomicBool::new(false),
            waited: AtomicU32::new(Patience::default().pause.to_bits()),
            stand_in: AtomicBool::new(false),
            spoken: Mutex::new(if setup.language == Language::AUTO {
                "en"
            } else {
                setup.language.code
            }),
            speakers: setup.speakers.clone(),
            muted: AtomicBool::new(false),
            words: Mutex::default(),
            video: Mutex::default(),
            video_held: AtomicBool::new(false),
        });
        let (events_tx, events) = mpsc::channel();

        let turns = if setup.mock.is_some() {
            None
        } else {
            Some(Turns::new(&setup.voices_dir.join(VAD_FILE))?)
        };
        {
            let (shared, tx) = (shared.clone(), events_tx.clone());
            let Setup {
                whisper,
                whisper_model,
                language,
                mock,
                ..
            } = &setup;
            let (whisper, model, language, mock) = (
                whisper.clone(),
                whisper_model.clone(),
                *language,
                mock.clone(),
            );
            std::thread::Builder::new()
                .name("talk-listen".into())
                .spawn(move || match (mock, turns) {
                    (Some(text), _) => listen_mock(&shared, &tx, &mock_turns(&text)),
                    (None, Some(turns)) => {
                        let ears = ears.unwrap_or_else(|| microphone(whisper, model, language));
                        listen(&shared, &tx, turns, ears)
                    }
                    (None, None) => {}
                })
                .map_err(|e| e.to_string())?;
        }
        {
            let shared = shared.clone();
            let (voice, dir, mock) = (setup.voice, setup.voices_dir.clone(), setup.mock.is_some());
            std::thread::Builder::new()
                .name("talk-speak".into())
                .spawn(move || speak(&shared, &events_tx, sentences_rx, voice, &dir, mock))
                .map_err(|e| e.to_string())?;
        }
        Ok(Talk {
            shared,
            events,
            sentences: Sentences::new(),
            following: None,
            awaiting: false,
            voice: setup.voice,
            turn: None,
            quiet_since: None,
            silent_since: None,
            started: Instant::now(),
        })
    }

    /// Ends the conversation: the microphone closes and the voice stops.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.cut_short();
        self.shared.player.close();
    }

    /// Stops what Mnemo is saying for good (the learner pressed Skip, typed a message or
    /// asked about something on the board). What was said is kept for
    /// [`Talk::take_interruption`].
    pub fn interrupt(&self) {
        self.shared.cut_short();
    }

    /// Where the learner broke in, if they did since the last call. Take it when building
    /// the next request and pass [`Interruption::context`] to the tutor.
    pub fn take_interruption(&self) -> Option<Interruption> {
        lock(&self.shared.interruption).take()
    }

    /// Stops the voice where it is until [`Talk::resume`].
    pub fn pause(&self) {
        if self.shared.active() {
            self.shared.pause(true);
        }
    }

    /// Carries on after a pause, from the start of the sentence it was in.
    pub fn resume(&self) {
        self.shared.resume();
    }

    /// The voice was stopped part way, by the learner's words or by [`Talk::pause`].
    pub fn paused(&self) -> bool {
        self.shared.player.paused()
    }

    /// Says the last sentence again (or the one before, when this one has only just
    /// started), and goes on from there. False when nothing was said yet.
    pub fn say_again(&self) -> bool {
        self.shared.repeat()
    }

    /// Goes to a sentence of the reply and carries on from there (Next, Back).
    pub fn go_to(&self, line: usize) -> bool {
        self.shared.say_from(line)
    }

    /// How quickly Mnemo talks.
    pub fn pace(&self) -> Pace {
        *lock(&self.shared.pace)
    }

    /// Sets how quickly Mnemo talks, from the sentence it is in.
    pub fn set_pace(&self, pace: Pace) {
        self.shared.set_pace(pace);
    }

    /// How long a pause ends the learner's turn, in each situation.
    pub fn set_patience(&self, patience: Patience) {
        *lock(&self.shared.patience) = patience;
    }

    /// The pause that ended the learner's last turn, for the latency note.
    pub fn waited(&self) -> Duration {
        Duration::from_secs_f32(f32::from_bits(self.shared.waited.load(Ordering::Relaxed)))
    }

    /// Ends the learner's turn at once, without waiting for a pause ("I'm done").
    pub fn done(&self) {
        self.shared.done.store(true, Ordering::Relaxed);
    }

    /// How long the conversation has been going.
    pub fn lasted(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn muted(&self) -> bool {
        self.shared.muted.load(Ordering::Relaxed)
    }

    /// Closes the learner's microphone without ending the conversation, or opens it again.
    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    /// The learner's words so far, while they speak (a rough draft: the finished turn can
    /// differ).
    pub fn hearing_words(&self) -> Option<String> {
        let s = &self.shared;
        let listening = s.hearing.load(Ordering::Relaxed) || s.writing_down.load(Ordering::Relaxed);
        let words = lock(&s.words);
        let words = words.trim_end_matches([',', '.', '…', ' ', '-']);
        (listening && !words.is_empty()).then(|| match words.ends_with(['?', '!']) {
            true => words.to_string(),
            false => format!("{words}…"),
        })
    }

    /// Tells the conversation about the lesson's video, whenever that may have changed.
    pub fn set_video(&self, video: Video) {
        *lock(&self.shared.video) = video;
        if video == Video::None {
            self.shared.video_held.store(false, Ordering::Relaxed);
        }
    }

    /// Nobody is saying anything and no answer is on its way: for how long.
    pub fn quiet_for(&mut self) -> Duration {
        let s = &self.shared;
        let quiet = s.ready.load(Ordering::Relaxed)
            && !self.awaiting
            && self.following.is_none()
            && !s.active()
            && !s.player.paused()
            && !s.video_playing()
            && !s.hearing.load(Ordering::Relaxed)
            && !s.writing_down.load(Ordering::Relaxed);
        if !quiet {
            self.silent_since = None;
            return Duration::ZERO;
        }
        self.silent_since.get_or_insert_with(Instant::now).elapsed()
    }

    /// The last reply ends with a question the learner hasn't answered.
    pub fn asked(&self) -> bool {
        lock(&self.shared.reply).asks()
    }

    /// Says something of the app's own in a quiet moment ("Your video is ready"), as one
    /// more line of the last reply: a question it ended with is still open. False when
    /// the moment isn't quiet.
    pub fn announce(&self, text: &str) -> bool {
        if self.shared.active() || self.following.is_some() {
            return false;
        }
        let mut r = lock(&self.shared.reply);
        if r.dropped {
            // What was cut short stays unsaid.
            *r = Reply::default();
        }
        r.complete = true;
        r.unfinished = true;
        let line = r.lines.len();
        r.lines.push(text.to_string());
        self.shared.player.expect(line);
        self.shared.send(line, text);
        true
    }

    /// Mnemo waits for an answer that its words don't show (a quick check is open), so the
    /// learner gets the longer pause. The next reply starts without it.
    pub fn expect_answer(&self, expects: bool) {
        lock(&self.shared.reply).expects = expects;
    }

    /// The sentence being said right now, or held in the middle by a pause.
    pub fn saying(&self) -> Option<Saying> {
        let now = self.shared.player.current()?;
        let text = lock(&self.shared.reply).lines.get(now.line)?.clone();
        Some(Saying {
            line: now.line,
            text,
            started: now.started,
            heard: now.played.as_secs_f32() / now.lasts.as_secs_f32().max(0.001),
            lasts: now.lasts,
        })
    }

    /// The sentences of the reply so far, as they are said.
    pub fn lines(&self) -> Vec<String> {
        lock(&self.shared.reply).lines.clone()
    }

    /// How loud Mnemo's voice is right now, 0 to 1, for the character's mouth. A stand-in
    /// voice moves the mouth too.
    pub fn voice_level(&self) -> f32 {
        if self.shared.stand_in.load(Ordering::Relaxed) {
            return match self.shared.player.current() {
                Some(now) if !self.paused() => {
                    let t = now.played.as_secs_f32();
                    // About four syllables a second.
                    (0.15 + 0.7 * (t * 12.5).sin().abs()).min(1.0)
                }
                _ => 0.0,
            };
        }
        // Speech is around 0.05 to 0.2.
        (self.shared.player.level_over(MOUTH) * 5.0).min(1.0)
    }

    /// The finer steps of the voice since the last call, in order.
    pub fn moments(&mut self) -> Vec<Moment> {
        let mut out = std::mem::take(&mut *lock(&self.shared.moments));
        out.extend(self.shared.player.take_moments());
        // Two sources, one order.
        out.sort_by_key(|m| match m {
            Moment::Started { at, .. }
            | Moment::Ended { at, .. }
            | Moment::Paused { at }
            | Moment::Resumed { at }
            | Moment::Finished { at }
            | Moment::Stopped { at } => Some(*at),
            _ => None,
        });
        let speaking = self.shared.speaking();
        {
            let mut r = lock(&self.shared.reply);
            if r.unfinished && r.complete && !speaking && !r.dropped {
                r.unfinished = false;
                out.push(Moment::Finished { at: Instant::now() });
            }
        }
        if self.unanswered(Instant::now()) {
            out.push(Moment::Unanswered);
        }
        out
    }

    /// Whether a question has now gone unanswered for [`UNANSWERED`].
    fn unanswered(&mut self, now: Instant) -> bool {
        let waiting = !self.shared.speaking()
            && self.following.is_none()
            && !self.shared.hearing.load(Ordering::Relaxed)
            && !self.shared.writing_down.load(Ordering::Relaxed);
        let mut r = lock(&self.shared.reply);
        if !waiting || r.dropped || r.offered || !r.complete || !r.asks() {
            self.quiet_since = None;
            return false;
        }
        let since = *self.quiet_since.get_or_insert(now);
        if now.saturating_duration_since(since) < UNANSWERED {
            return false;
        }
        r.offered = true;
        true
    }

    pub fn phase(&self) -> Phase {
        let s = &self.shared;
        if !s.ready.load(Ordering::Relaxed) {
            Phase::Starting
        } else if s.writing_down.load(Ordering::Relaxed) {
            Phase::WritingDown
        } else if s.talking() {
            Phase::Speaking
        } else if s.hearing.load(Ordering::Relaxed) {
            Phase::Hearing
        } else if s.speaking() {
            // Paused in the middle of a reply.
            Phase::Listening
        } else if self.awaiting {
            Phase::Thinking
        } else {
            Phase::Listening
        }
    }

    /// How loud the microphone is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// Read aloud the reply at `index` in the conversation, from its start.
    pub fn read_reply(&mut self, index: usize) {
        self.sentences = Sentences::new();
        self.following = Some((index, 0));
        *lock(&self.shared.interruption) = None;
        let mut r = lock(&self.shared.reply);
        *r = Reply::default();
        self.shared.hush();
        self.shared.player.expect(0);
    }

    /// The reply being read aloud, if any.
    pub fn following(&self) -> Option<usize> {
        self.following.map(|(i, _)| i)
    }

    /// Stop reading the reply (it was stopped).
    pub fn forget_reply(&mut self) {
        self.following = None;
        self.sentences = Sentences::new();
        // No more of it is coming.
        lock(&self.shared.reply).complete = true;
    }

    /// Takes the reply's text so far (`text`, the whole of it; `done` once it is
    /// complete) and speaks the sentences it finished.
    pub fn follow(&mut self, text: &str, done: bool) {
        let Some((index, taken)) = self.following else {
            return;
        };
        let new = text.get(taken..).unwrap_or_default();
        let mut said = self.sentences.push(new);
        if done {
            said.extend(self.sentences.finish());
            self.following = None;
        } else {
            self.following = Some((index, text.len()));
        }
        let mut r = lock(&self.shared.reply);
        for sentence in said {
            if !r.dropped {
                self.shared.send(r.lines.len(), &sentence);
                r.unfinished = true;
            }
            r.lines.push(sentence);
        }
        if done {
            r.complete = true;
        }
    }

    /// Mnemo is saying something, or about to.
    pub fn speaking(&self) -> bool {
        self.shared.speaking()
    }

    /// What happened since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut out: Vec<Event> = self.events.try_iter().collect();
        if let Some(at) = self.shared.player.take_started() {
            out.push(Event::Spoke(at));
        }
        if self.awaiting && self.following.is_none() && !self.shared.speaking() {
            self.awaiting = false;
        }
        out
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Where the learner's voice comes from and what writes it down.
struct Ears {
    /// What was heard since the last call, 16 kHz mono.
    hear: Box<dyn FnMut() -> Result<Vec<f32>, String> + Send>,
    /// A turn's words and the language they are in.
    write: WriteDown,
}

type Written = Result<(String, Option<&'static str>), String>;
type WriteDown = Box<dyn FnMut(&[f32]) -> Written + Send>;

/// A stretch of sound to write down: where it starts and ends, as the detector counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: u64,
    end: u64,
    /// Only the words so far, for the screen.
    live: bool,
}

/// Whisper on its own thread, so that listening goes on while it works. One stretch of
/// sound at a time.
struct Writer {
    jobs: mpsc::Sender<(Span, Vec<f32>)>,
    done: mpsc::Receiver<(Span, Written, Duration)>,
    busy: Option<Span>,
}

impl Writer {
    fn start(mut write: WriteDown) -> Result<Writer, std::io::Error> {
        let (jobs, todo) = mpsc::channel::<(Span, Vec<f32>)>();
        let (tell, done) = mpsc::channel();
        std::thread::Builder::new()
            .name("talk-write".into())
            .spawn(move || {
                for (span, samples) in todo {
                    let started = Instant::now();
                    let result = write(&samples);
                    if tell.send((span, result, started.elapsed())).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Writer {
            jobs,
            done,
            busy: None,
        })
    }

    fn give(&mut self, span: Span, samples: Vec<f32>) {
        if self.jobs.send((span, samples)).is_ok() {
            self.busy = Some(span);
        }
    }

    /// What it finished since the last call.
    fn finished(&mut self) -> Option<(Span, Written, Duration)> {
        let got = self.done.try_recv().ok()?;
        self.busy = None;
        Some(got)
    }

    /// Writes `turn` down and waits for it, along with what it is busy with.
    fn wait_for(&mut self, turn: &Utterance) -> Written {
        let span = Span::of(turn);
        if self.busy != Some(span) {
            let before = self.busy;
            self.give(span, turn.samples.clone());
            if before.is_some() {
                let _ = self.done.recv();
            }
        }
        self.busy = None;
        match self.done.recv() {
            Ok((_, result, _)) => result,
            Err(_) => Err("Whisper stopped working. Start the conversation again.".into()),
        }
    }
}

impl Span {
    fn of(turn: &Utterance) -> Span {
        Span {
            start: turn.start,
            end: turn.end(),
            live: false,
        }
    }
}

/// `turn` without what was heard before `from` (Mnemo's own voice), if that leaves enough
/// to write down.
fn after(turn: Utterance, from: u64) -> Option<Utterance> {
    if turn.end() <= from {
        return None;
    }
    let skip = (from.saturating_sub(turn.start) as usize).min(turn.samples.len());
    (turn.samples.len() - skip >= SHORTEST).then(|| Utterance {
        start: turn.start + skip as u64,
        samples: turn.samples[skip..].to_vec(),
    })
}

/// The real microphone, with Whisper to write down what it hears.
fn microphone(whisper: Arc<Engine>, model: PathBuf, language: Language) -> Ears {
    let mic = Recording::start(None);
    // Whisper loads while the learner thinks of what to say.
    let _ = whisper.warm(&model);
    let mut tongue = Tongue::default();
    Ears {
        hear: Box::new(move || match mic.error() {
            Some(e) => Err(e),
            None => Ok(mic.drain()),
        }),
        write: Box::new(move |samples| whisper.hear_turn(&model, samples, language, &mut tongue)),
    }
}

/// The listening thread with a real microphone.
fn listen(shared: &Shared, tx: &mpsc::Sender<Event>, mut turns: Turns, mut ears: Ears) {
    let mut writer = match Writer::start(ears.write) {
        Ok(w) => w,
        Err(e) => {
            let _ = tx.send(Event::Ended(e.to_string()));
            return;
        }
    };
    let mut barge = BargeIn::default();
    // What the app plays, and how loud that was lately.
    let speakers = shared.speakers.listen();
    let mut echo = Echo::new();
    let mut played: VecDeque<(Instant, f32)> = VecDeque::new();
    // Speech ending before this sample (counted as the detector counts) is Mnemo's own
    // voice coming back through the microphone, not the learner.
    let mut accept_from = 0u64;
    // The voice was stopped for something the learner said, and when.
    let mut talked_over: Option<Instant> = None;
    // A turn that seemed to stop in the middle of a thought: where it ended and what
    // Whisper made of it, in case they add nothing.
    let mut held: Option<(u64, Heard)> = None;
    // The turn as it stood at the last breath, written down ahead of its end.
    let mut draft: Option<(Span, Written)> = None;
    let mut last_live = Instant::now();
    let mut live = true;
    while !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(STEP);
        let heard = match (ears.hear)() {
            Ok(heard) => heard,
            Err(e) => {
                let _ = tx.send(Event::Ended(e));
                return;
            }
        };
        let out = speakers.take(heard.len());
        let now = Instant::now();
        played.push_back((now, listen::rms(&out)));
        played.retain(|(at, _)| now - *at <= LEVEL_HOLD);
        let mut heard = echo.clean(&heard, &out);
        if shared.muted.load(Ordering::Relaxed) {
            heard.fill(0.0);
        }
        let pause = lock(&shared.patience).wait(Standing {
            asked: !shared.talking() && lock(&shared.reply).asks(),
            mid_thought: held.is_some(),
            breaking_in: talked_over.is_some(),
        });
        turns.set_pause(pause);
        let level = listen::rms(&heard);
        shared.level.store(level.to_bits(), Ordering::Relaxed);
        let mut done = turns.accept(&heard);
        let told = shared.done.swap(false, Ordering::Relaxed);
        if told {
            done.extend(turns.finish());
        }
        let speech = turns.speaking();
        let dt = heard.len() as f32 / mnemo_voice::RATE as f32;
        let sounding = shared.talking() || shared.video_playing();
        // Between two halves of a turn they are still being heard.
        shared
            .hearing
            .store((speech || turns.open()) && !sounding, Ordering::Relaxed);
        if sounding {
            // Between its words too: there is no echo then, so any voice is the learner's.
            let playback = played
                .iter()
                .fold(shared.player.level(), |m, (_, l)| m.max(*l))
                .max(0.001);
            if barge.step(level, playback, speech, dt) && talked_over.is_none() {
                talked_over = Some(Instant::now());
                // What they said decides whether it carries on.
                shared.hold(tx);
                // They started before it was sure, and softly.
                let back = (barge.since() + 0.3) * mnemo_voice::RATE as f32;
                accept_from = turns.now().saturating_sub(back as u64);
            } else if talked_over.is_none() {
                accept_from = turns.now() + mnemo_voice::RATE as u64 * 3 / 10;
            }
            turns.forget_before(accept_from);
        }
        while let Some((span, result, took)) = writer.finished() {
            if span.live && took > LIVE_TOO_SLOW {
                live = false;
            }
            if let (Ok((text, _)), true) = (&result, turns.open()) {
                if !text.trim().is_empty() {
                    *lock(&shared.words) = text.trim().to_string();
                }
            }
            if !span.live {
                draft = Some((span, result));
            }
        }
        if writer.busy.is_none() && done.is_empty() && turns.open() && !sounding {
            if !speech {
                // A breath, which may be the end: have it written down by then.
                let turn = turns.so_far().and_then(|t| after(t, accept_from));
                if let Some(turn) = turn {
                    let span = Span::of(&turn);
                    if draft.as_ref().is_none_or(|(s, _)| *s != span) {
                        writer.give(span, turn.samples);
                    }
                }
            } else if live && last_live.elapsed() > LIVE_EVERY {
                last_live = Instant::now();
                if let Some(turn) = turns.up_to_now().and_then(|t| after(t, accept_from)) {
                    let skip = turn.samples.len().saturating_sub(LIVE_WINDOW);
                    let span = Span {
                        live: true,
                        ..Span::of(&turn)
                    };
                    writer.give(span, turn.samples[skip..].to_vec());
                }
            }
        }
        for turn in done {
            // The turn as it stands from here on, without Mnemo's own voice before it.
            let Some(turn) = after(turn, accept_from) else {
                continue;
            };
            let quiet = turns.now().saturating_sub(turn.end()) as f32 / mnemo_voice::RATE as f32;
            let stopped = Instant::now()
                .checked_sub(Duration::from_secs_f32(quiet))
                .unwrap_or_else(Instant::now);
            let (heard, waited_already) = match held.take() {
                Some((end, heard)) if end == turn.end() => (heard, true),
                _ => {
                    let started = Instant::now();
                    let result = match draft.take() {
                        Some((span, result)) if span == Span::of(&turn) => result,
                        _ => {
                            shared.writing_down.store(true, Ordering::Relaxed);
                            let result = writer.wait_for(&turn);
                            shared.writing_down.store(false, Ordering::Relaxed);
                            result
                        }
                    };
                    // Only the wait counts: a turn written down in its pause took none.
                    let took = started.elapsed();
                    match result {
                        Ok((text, spoken)) => (Heard { text, spoken, took }, false),
                        Err(e) => {
                            let _ = tx.send(Event::Problem(e));
                            continue;
                        }
                    }
                }
            };
            // "I'm done" pressed while Whisper worked counts too.
            let told = told || shared.done.swap(false, Ordering::Relaxed);
            // "Um" or "so" over Mnemo's voice is a small sound, not the start of a turn.
            let steers = shared.steers(&heard.text);
            if !told && !waited_already && !steers && ends_mid_thought(&heard.text) {
                held = Some((turn.end(), heard));
                turns.reopen(turn);
                continue;
            }
            shared.waited.store(quiet.to_bits(), Ordering::Relaxed);
            talked_over = None;
            lock(&shared.words).clear();
            if heard.text.trim().is_empty() {
                // Nothing said: a voice stopped for it carries on.
                shared.let_go(tx);
                continue;
            }
            if let Some(code) = heard.spoken {
                *lock(&shared.spoken) = code;
            }
            shared.heard(
                tx,
                Said {
                    text: heard.text,
                    stopped,
                    whisper: heard.took,
                },
            );
        }
        if !turns.open() {
            held = None;
            draft = None;
            lock(&shared.words).clear();
        }
        if talked_over.is_some_and(|at| at.elapsed() > FALSE_ALARM) && !turns.open() {
            // A cough or a knock: no words came of it.
            talked_over = None;
            shared.let_go(tx);
        }
    }
}

/// What Whisper made of a turn.
struct Heard {
    text: String,
    spoken: Option<&'static str>,
    took: Duration,
}

/// One turn of `MNEMO_VOICE_MOCK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MockTurn {
    pub text: String,
    /// Said while Mnemo is speaking.
    pub breaks_in: bool,
}

/// `MNEMO_VOICE_MOCK`'s turns: `first|!said over Mnemo|third`.
pub(crate) fn mock_turns(text: &str) -> Vec<MockTurn> {
    text.split('|')
        .map(str::trim)
        .map(|t| match t.strip_prefix('!') {
            Some(rest) => MockTurn {
                text: rest.trim().to_string(),
                breaks_in: true,
            },
            None => MockTurn {
                text: t.to_string(),
                breaks_in: false,
            },
        })
        .filter(|t| !t.text.is_empty())
        .collect()
}

/// The listening thread standing in for a microphone: the learner says each turn, the
/// first after a moment, the others when Mnemo has finished speaking (or after a turn that
/// gets no reply) or, breaking in, while it speaks.
fn listen_mock(shared: &Shared, tx: &mpsc::Sender<Event>, turns: &[MockTurn]) {
    let stopping = || shared.stop.load(Ordering::Relaxed);
    let idle = || {
        std::thread::sleep(STEP);
        shared.level.store(0.01f32.to_bits(), Ordering::Relaxed);
    };
    let mut replies = false;
    for (k, turn) in turns.iter().enumerate() {
        // Wait for the moment to speak.
        let start = Instant::now();
        let mut since: Option<Instant> = None;
        let mut spoken = false;
        while !stopping() {
            idle();
            let watching = shared.video_playing();
            let talking = shared.talking() || watching;
            spoken |= talking;
            let (now, wait) = if turn.breaks_in {
                (
                    watching || talking && shared.player.current().is_some(),
                    1.2,
                )
            } else {
                // With no reply to wait for (it failed), it speaks up anyway.
                let held = shared.player.paused();
                let gone_quiet = !talking && (held || !shared.active());
                let ready = !replies || held || spoken || start.elapsed().as_secs() > 30;
                // It asks for a video once there is one, and has been told so.
                let watch = video_ask(&turn.text) == Some(VideoAsk::Play);
                let there = !watch || *lock(&shared.video) != Video::None;
                (gone_quiet && ready && there, if watch { 7.0 } else { 1.5 })
            };
            if !now {
                // (The first turn comes at its time whatever Mnemo is doing.)
                if k > 0 || turn.breaks_in {
                    since = None;
                    continue;
                }
            }
            if since
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f32()
                >= wait
            {
                break;
            }
        }
        while !stopping() && shared.muted.load(Ordering::Relaxed) {
            idle();
        }
        let words: Vec<&str> = turn.text.split_whitespace().collect();
        let (speak, write) = if turn.breaks_in {
            shared.hold(tx);
            (0.8, 0.4)
        } else {
            (1.5, 0.6)
        };
        let started = Instant::now();
        shared.done.store(false, Ordering::Relaxed);
        while !stopping() {
            std::thread::sleep(STEP);
            let t = started.elapsed().as_secs_f32();
            let hearing = t < speak && !shared.done.swap(false, Ordering::Relaxed);
            shared.hearing.store(hearing, Ordering::Relaxed);
            let n = (words.len() as f32 * (t / speak).min(1.0)) as usize;
            *lock(&shared.words) = words[..n].join(" ");
            let level = if hearing {
                0.2 + 0.15 * (t * 9.0).sin().abs()
            } else {
                0.01
            };
            shared.level.store(level.to_bits(), Ordering::Relaxed);
            if !hearing {
                break;
            }
        }
        let stopped = Instant::now();
        shared.writing_down.store(true, Ordering::Relaxed);
        while !stopping() && stopped.elapsed().as_secs_f32() < write {
            idle();
        }
        shared.writing_down.store(false, Ordering::Relaxed);
        lock(&shared.words).clear();
        if stopping() {
            return;
        }
        replies = shared.heard(
            tx,
            Said {
                text: turn.text.clone(),
                stopped,
                whisper: Duration::from_secs_f32(write),
            },
        );
    }
    while !stopping() {
        idle();
    }
}

/// The speaking thread: loads the voice, then says each sentence of the current
/// generation.
fn speak(
    shared: &Shared,
    tx: &mpsc::Sender<Event>,
    sentences: mpsc::Receiver<(u64, usize, String)>,
    voice: SpeechVoice,
    dir: &Path,
    mock: bool,
) {
    let speaker = match Speaker::load(voice, dir) {
        Ok(s) => Some(s),
        Err(_) if mock => {
            shared.stand_in.store(true, Ordering::Relaxed);
            None
        }
        Err(e) => {
            let _ = tx.send(Event::Ended(e));
            return;
        }
    };
    shared.ready.store(true, Ordering::Relaxed);
    while !shared.stop.load(Ordering::Relaxed) {
        // The sender lives as long as this thread does, so look up now and then.
        let (generation, line, text) = match sentences.recv_timeout(Duration::from_millis(200)) {
            Ok(next) => next,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if generation == shared.generation.load(Ordering::Relaxed) {
            let language = *lock(&shared.spoken);
            let pace = *lock(&shared.pace);
            let audio = match &speaker {
                Some(s) => s.say_at(&text, language, pace),
                None => Ok(silence_at(&text, pace)),
            };
            match audio {
                Ok(audio) => {
                    // Holding the reply, so an interruption can't slip in between.
                    let _reply = lock(&shared.reply);
                    if generation == shared.generation.load(Ordering::Relaxed) {
                        shared.player.push_line(line, &audio);
                    }
                }
                Err(e) => {
                    let _ = tx.send(Event::Problem(e));
                }
            }
        }
        shared.queued.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Stand-in sound for a sentence: silence as long as saying it would take (about
/// three words a second).
pub(crate) fn silence_for(text: &str) -> Audio {
    let words = text.split_whitespace().count().max(1);
    Audio {
        samples: vec![0.0; words * 22_050 / 3],
        rate: 22_050,
    }
}

/// As [`silence_for`], at `pace`.
fn silence_at(text: &str, pace: Pace) -> Audio {
    let mut audio = silence_for(text);
    let n = (audio.samples.len() as f32 / pace.times()) as usize;
    audio.samples.resize(n.max(1), 0.0);
    audio
}

/// One sentence's sound in the queue.
struct Clip {
    line: usize,
    /// The whole sentence, to go back to its start.
    samples: Vec<f32>,
    /// How many of them have played.
    played: usize,
    started: Option<Instant>,
}

/// The sentence the speakers are in.
struct Current {
    line: usize,
    started: Instant,
    played: Duration,
    lasts: Duration,
}

/// The sound waiting to play, at the output's rate.
#[derive(Default)]
struct Queue {
    samples: VecDeque<f32>,
    /// The output's sample rate (0 until it is open).
    rate: u32,
    /// Recent levels of what played, with when, for the echo rule.
    levels: VecDeque<(Instant, f32)>,
    /// Sound started after silence, and when: taken by [`Player::take_started`].
    started: Option<Instant>,
    closed: bool,
    /// Whose sound the first of `samples` are, in order. Sound pushed without a line
    /// comes with none.
    clips: VecDeque<Clip>,
    /// The sentence to be said next, or being said.
    next: usize,
    /// Nothing plays until it is lifted.
    paused: bool,
    /// Each sentence's start and end, taken by [`Player::take_moments`].
    moments: Vec<Moment>,
}

impl Queue {
    fn duration(&self, samples: usize) -> Duration {
        Duration::from_secs_f64(samples as f64 / self.rate.max(1) as f64)
    }
}

/// The speakers: a queue of sound and the thread that plays it. Without an output device
/// (a container), a clock takes the sound away at the speed it would play, so everything
/// else behaves the same.
pub struct Player {
    queue: Arc<Mutex<Queue>>,
}

/// How long the playback level is held, to cover the echo's delay to the microphone.
const LEVEL_HOLD: Duration = Duration::from_millis(250);

/// How far back the character's mouth looks.
const MOUTH: Duration = Duration::from_millis(60);

impl Player {
    pub(crate) fn start() -> Player {
        Player::on(&Speakers::shared())
    }

    fn on(speakers: &Arc<Speakers>) -> Player {
        let queue = Arc::new(Mutex::new(Queue::default()));
        let (q, speakers) = (queue.clone(), speakers.clone());
        let _ =
            std::thread::Builder::new()
                .name("talk-play".into())
                .spawn(move || match open_output(q.clone(), &speakers) {
                    Ok(_stream) => {
                        while !lock(&q).closed {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                    Err(_) => play_by_clock(&q, speakers.tap(CLOCK_RATE, 1)),
                });
        Player { queue }
    }

    /// Adds `audio` to what is to be played.
    pub(crate) fn push(&self, audio: &Audio) {
        let mut q = lock(&self.queue);
        // Wait for the output to say its rate (it opens at once; a clock uses 22.05 kHz).
        let rate = if q.rate == 0 { audio.rate } else { q.rate };
        let resampled = resample(&audio.samples, audio.rate, rate);
        q.samples.extend(resampled);
    }

    /// Adds a sentence of a reply.
    fn push_line(&self, line: usize, audio: &Audio) {
        let mut q = lock(&self.queue);
        let rate = if q.rate == 0 { audio.rate } else { q.rate };
        let samples = resample(&audio.samples, audio.rate, rate);
        if samples.is_empty() {
            return;
        }
        q.samples.extend(&samples);
        q.clips.push_back(Clip {
            line,
            samples,
            played: 0,
            started: None,
        });
    }

    /// Stops at once and forgets everything queued.
    fn clear(&self) {
        let mut q = lock(&self.queue);
        q.samples.clear();
        q.levels.clear();
        q.clips.clear();
        q.paused = false;
    }

    /// The sentence that will be pushed next.
    fn expect(&self, line: usize) {
        lock(&self.queue).next = line;
    }

    /// Holds the sound where it is, or lets it go on from the start of the sentence it was
    /// in. Returns whether it was held before.
    fn set_paused(&self, paused: bool) -> bool {
        let mut q = lock(&self.queue);
        let was = std::mem::replace(&mut q.paused, paused);
        if was && !paused {
            let q = &mut *q;
            if let Some(clip) = q.clips.front_mut() {
                for s in clip.samples[..clip.played].iter().rev() {
                    q.samples.push_front(*s);
                }
                clip.played = 0;
                clip.started = None;
            }
        }
        was
    }

    fn paused(&self) -> bool {
        lock(&self.queue).paused
    }

    /// Held because the learner asked for it (`asked`).
    fn paused_by(&self, asked: &AtomicBool) -> bool {
        self.paused() && asked.load(Ordering::Relaxed)
    }

    /// The sentence reached and how much of it was said, 0 to 1.
    fn position(&self) -> (usize, f32) {
        let q = lock(&self.queue);
        let heard = match q.clips.front() {
            Some(c) => c.played as f32 / c.samples.len() as f32,
            None => 0.0,
        };
        (q.next, heard)
    }

    /// The sentence being said, if one has started.
    fn current(&self) -> Option<Current> {
        let q = lock(&self.queue);
        let clip = q.clips.front()?;
        Some(Current {
            line: clip.line,
            started: clip.started?,
            played: q.duration(clip.played),
            lasts: q.duration(clip.samples.len()),
        })
    }

    fn take_moments(&self) -> Vec<Moment> {
        std::mem::take(&mut lock(&self.queue).moments)
    }

    pub(crate) fn close(&self) {
        let mut q = lock(&self.queue);
        q.samples.clear();
        q.clips.clear();
        q.closed = true;
    }

    pub(crate) fn busy(&self) -> bool {
        !lock(&self.queue).samples.is_empty()
    }

    /// How loud the playback has been over the last [`LEVEL_HOLD`] (0 when silent).
    fn level(&self) -> f32 {
        self.level_over(LEVEL_HOLD)
    }

    /// How loud the playback has been for `hold`; at least its latest moment, since the
    /// speakers may ask for sound less often than that.
    fn level_over(&self, hold: Duration) -> f32 {
        let q = lock(&self.queue);
        let now = Instant::now();
        q.levels
            .iter()
            .rev()
            .enumerate()
            .filter(|(k, (at, _))| {
                let age = now.saturating_duration_since(*at);
                age <= hold || (*k == 0 && age <= LEVEL_HOLD)
            })
            .fold(0.0, |m, (_, (_, l))| m.max(*l))
    }

    fn take_started(&self) -> Option<Instant> {
        lock(&self.queue).started.take()
    }
}

/// Takes `n` samples (or silence) off the queue, noting the level and a start after
/// silence.
fn take(q: &mut Queue, n: usize) -> impl Iterator<Item = f32> {
    let k = if q.paused { 0 } else { n.min(q.samples.len()) };
    let out: Vec<f32> = q.samples.drain(..k).collect();
    play_clips(q, k);
    if k > 0 {
        let now = Instant::now();
        if q.levels.is_empty() {
            q.started = Some(now);
        }
        q.levels.push_back((now, listen::rms(&out)));
        while q
            .levels
            .front()
            .is_some_and(|(at, _)| now - *at > LEVEL_HOLD)
        {
            q.levels.pop_front();
        }
    } else {
        // Silence: the next sound is a new start.
        q.levels.clear();
    }
    out.into_iter().chain(std::iter::repeat_n(0.0, n - k))
}

/// Notes that the next `k` samples played: which sentences started and ended with them.
fn play_clips(q: &mut Queue, mut k: usize) {
    let now = Instant::now();
    let mut before = 0;
    while k > 0 {
        let rate = q.rate;
        let Some(clip) = q.clips.front_mut() else {
            return;
        };
        let after = |n: usize| now + Duration::from_secs_f64(n as f64 / rate.max(1) as f64);
        if clip.started.is_none() {
            let at = after(before);
            clip.started = Some(at);
            q.next = clip.line;
            let (line, whole) = (clip.line, clip.samples.len());
            q.moments.push(Moment::Started {
                line,
                at,
                lasts: Duration::from_secs_f64(whole as f64 / rate.max(1) as f64),
            });
        }
        let step = k.min(clip.samples.len() - clip.played);
        clip.played += step;
        before += step;
        k -= step;
        if clip.played == clip.samples.len() {
            let line = clip.line;
            q.moments.push(Moment::Ended {
                line,
                at: after(before),
            });
            q.next = line + 1;
            q.clips.pop_front();
        }
    }
    // Nobody may be asking for them.
    let extra = q.moments.len().saturating_sub(256);
    q.moments.drain(..extra);
}

/// The rate sound is taken away at without speakers.
const CLOCK_RATE: u32 = 22_050;

/// Without speakers, takes sound away in real time.
fn play_by_clock(queue: &Mutex<Queue>, mut tap: Tap) {
    lock(queue).rate = CLOCK_RATE;
    let step = Duration::from_millis(20);
    let (start, mut taken) = (Instant::now(), 0);
    loop {
        std::thread::sleep(step);
        let due = (start.elapsed().as_secs_f64() * CLOCK_RATE as f64) as usize;
        let sound: Vec<f32> = {
            let mut q = lock(queue);
            if q.closed {
                return;
            }
            take(&mut q, due - taken).collect()
        };
        taken = due;
        tap.played(&sound);
    }
}

/// Opens the default output device, playing from `queue`.
fn open_output(queue: Arc<Mutex<Queue>>, speakers: &Arc<Speakers>) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("No speakers were found.")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    lock(&queue).rate = config.sample_rate.0;
    let channels = config.channels.max(1) as usize;
    let tap = speakers.tap(config.sample_rate.0, 1);
    fn build<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        queue: Arc<Mutex<Queue>>,
        channels: usize,
        mut tap: Tap,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample + cpal::FromSample<f32>,
    {
        use cpal::traits::DeviceTrait;
        device.build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                let frames = out.len() / channels;
                let sound: Vec<f32> = take(&mut lock(&queue), frames)
                    .map(|s| s.clamp(-1.0, 1.0))
                    .collect();
                for (frame, s) in out.chunks_mut(channels).zip(&sound) {
                    for o in frame {
                        *o = T::from_sample(*s);
                    }
                }
                tap.played(&sound);
            },
            |_| {},
            None,
        )
    }
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, queue, channels, tap),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, queue, channels, tap),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, queue, channels, tap),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, queue, channels, tap),
        other => return Err(format!("The speakers' format ({other:?}) isn't supported.")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// `samples` at `from` Hz as `to` Hz, by straight lines between samples (speech from the
/// voices is already smooth, so this is enough).
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || from == 0 || to == 0 || samples.is_empty() {
        return samples.to_vec();
    }
    let step = from as f64 / to as f64;
    let n = ((samples.len() as f64) / step).floor() as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let a = x.floor() as usize;
            let b = (a + 1).min(samples.len() - 1);
            let t = (x - a as f64) as f32;
            samples[a] * (1.0 - t) + samples[b] * t
        })
        .collect()
}

/// "1.4 s" for the latency note.
pub fn seconds(d: Duration) -> String {
    format!("{:.1} s", d.as_secs_f32())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str, mock: &str) -> Setup {
        let dir = std::env::temp_dir().join(format!("mnemo-talk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Setup {
            voice: SpeechVoice::Female1,
            voices_dir: dir.clone(),
            whisper: Arc::new(Engine::new()),
            whisper_model: dir.join("ggml-base.bin"),
            language: Language::AUTO,
            mock: Some(mock.to_string()),
            speakers: Arc::default(),
        }
    }

    fn wait_for(talk: &mut Talk, what: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut seen = Vec::new();
        for _ in 0..600 {
            let events = talk.poll();
            let found = events.iter().any(&what);
            seen.extend(events);
            if found {
                return seen;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never happened; saw {seen:?}");
    }

    #[test]
    fn a_turn_is_heard_then_the_reply_is_spoken_sentence_by_sentence() {
        let mut talk = Talk::start(setup("turn", "How does a cam work?")).unwrap();
        let events = wait_for(&mut talk, |e| matches!(e, Event::Said { .. }));
        let Some(Event::Said { text, .. }) =
            events.iter().find(|e| matches!(e, Event::Said { .. }))
        else {
            unreachable!()
        };
        assert_eq!(text, "How does a cam work?");
        assert_eq!(talk.phase(), Phase::Listening);
        talk.awaiting = true;
        assert_eq!(talk.phase(), Phase::Thinking);

        // The reply streams in; the first sentence is spoken before the rest arrives.
        talk.read_reply(1);
        talk.follow("A cam is an egg-shaped wheel. As it", false);
        wait_for(&mut talk, |e| matches!(e, Event::Spoke(_)));
        assert_eq!(talk.phase(), Phase::Speaking);
        talk.follow(
            "A cam is an egg-shaped wheel. As it turns, it pushes the valve.\n```quiz\n{}\n```",
            true,
        );
        assert_eq!(talk.following(), None);
        // Stand-in speech: silence as long as the words; then it listens again.
        for _ in 0..600 {
            talk.poll();
            if !talk.speaking() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!talk.speaking());
        talk.poll();
        assert!(!talk.awaiting);
        assert_eq!(talk.phase(), Phase::Listening);
    }

    #[test]
    fn an_interruption_drops_what_was_still_to_be_said() {
        let mut talk = Talk::start(setup("interrupt", "x")).unwrap();
        while talk.phase() == Phase::Starting {
            std::thread::sleep(Duration::from_millis(10));
        }
        talk.read_reply(1);
        talk.follow(
            "One sentence here. Two sentences here. Three here. Four. ",
            false,
        );
        wait_for(&mut talk, |e| matches!(e, Event::Spoke(_)));
        talk.interrupt();
        talk.forget_reply();
        // What was queued drains without playing.
        for _ in 0..300 {
            if !talk.speaking() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!talk.speaking());
        talk.follow("Five.", true);
        assert!(!talk.speaking(), "a forgotten reply isn't read");
    }

    #[test]
    fn resampling_keeps_length_and_shape() {
        let tone: Vec<f32> = (0..22_050)
            .map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / 22_050.0).sin())
            .collect();
        let out = resample(&tone, 22_050, 48_000);
        assert_eq!(out.len(), 48_000);
        let crossings = out.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!((430..=450).contains(&crossings), "{crossings}");
        assert_eq!(resample(&[0.1, 0.2], 16_000, 16_000), vec![0.1, 0.2]);
        assert!(resample(&[], 22_050, 48_000).is_empty());
    }

    #[test]
    fn the_queue_notes_levels_and_starts() {
        let mut q = Queue {
            rate: 100,
            ..Queue::default()
        };
        assert_eq!(take(&mut q, 4).collect::<Vec<_>>(), vec![0.0; 4]);
        q.samples.extend([0.5, -0.5, 0.5]);
        let out: Vec<f32> = take(&mut q, 4).collect();
        assert_eq!(out, vec![0.5, -0.5, 0.5, 0.0]);
        assert!(q.started.is_some());
        assert!((q.levels.back().unwrap().1 - 0.5).abs() < 1e-6);
    }

    /// A conversation where nobody speaks unless the test does ([`hears`]).
    fn quiet(name: &str) -> Talk {
        let talk = Talk::start(setup(name, "|")).unwrap();
        while talk.phase() == Phase::Starting {
            std::thread::sleep(Duration::from_millis(5));
        }
        talk
    }

    /// Whisper wrote `text`; what went to the app.
    fn hears(talk: &Talk, text: &str) -> Vec<Event> {
        let (tx, rx) = mpsc::channel();
        talk.shared.heard(
            &tx,
            Said {
                text: text.into(),
                stopped: Instant::now(),
                whisper: Duration::ZERO,
            },
        );
        rx.try_iter().collect()
    }

    #[track_caller]
    fn until(talk: &Talk, what: impl Fn(&Talk) -> bool) {
        for _ in 0..1500 {
            if what(talk) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never happened: {:?}", talk.saying());
    }

    fn in_line(line: usize) -> impl Fn(&Talk) -> bool {
        move |t| t.saying().is_some_and(|s| s.line == line)
    }

    const REPLY: &str = "The Sun lights it. We see one half. That is a phase. It goes round.";

    #[test]
    fn a_small_sound_stops_the_voice_and_it_carries_on_from_its_sentence() {
        let mut talk = quiet("mm");
        talk.read_reply(1);
        talk.follow(REPLY, true);
        until(&talk, in_line(1));
        std::thread::sleep(Duration::from_millis(300));
        talk.shared.pause(false);
        assert!(talk.paused());
        assert_eq!(talk.phase(), Phase::Listening);
        let held = talk.saying().unwrap();
        assert!(held.heard > 0.1, "{held:?}");
        assert_eq!(held.text, "We see one half.");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(talk.saying().unwrap(), held, "it waits where it was");
        talk.moments();
        assert_eq!(hears(&talk, "Mm-hmm."), vec![]);
        assert!(!talk.paused());
        until(&talk, in_line(1));
        assert!(talk.saying().unwrap().heard < held.heard, "from its start");
        let moments = talk.moments();
        assert!(moments.contains(&Moment::Nodded), "{moments:?}");
        assert!(moments.iter().any(|m| matches!(m, Moment::Resumed { .. })));
        assert_eq!(talk.take_interruption(), None);
        until(&talk, in_line(3));
    }

    #[test]
    fn a_question_ends_the_reply_and_keeps_what_was_heard() {
        let mut talk = quiet("question");
        talk.read_reply(1);
        talk.follow(REPLY, true);
        until(&talk, |t| {
            t.saying().is_some_and(|s| s.line == 1 && s.heard > 0.55)
        });
        talk.shared.pause(false);
        let events = hears(&talk, "Wait, what lights it?");
        assert_eq!(events[0], Event::Interrupted);
        assert!(matches!(&events[1], Event::Said { text, .. } if text == "Wait, what lights it?"));
        assert!(!talk.speaking());
        // The app stops the old reply again as it sends the question: nothing is lost.
        talk.interrupt();
        let i = talk.take_interruption().unwrap();
        assert_eq!(i.at_line, 1);
        assert!(i.said.starts_with("The Sun lights it. We see"), "{i:?}");
        assert!(i.unsaid.ends_with("That is a phase. It goes round."));
        assert_eq!(talk.take_interruption(), None);
        assert!(talk
            .moments()
            .iter()
            .any(|m| matches!(m, Moment::Stopped { .. })));
    }

    #[test]
    fn wait_then_go_on_and_say_that_again() {
        let mut talk = quiet("wait");
        talk.read_reply(1);
        talk.follow(REPLY, true);
        until(&talk, in_line(1));
        assert!(hears(&talk, "Hold on.").is_empty());
        assert!(talk.paused());
        assert!(hears(&talk, "mm").is_empty());
        assert!(talk.paused(), "a sound doesn't end a wait");
        assert!(hears(&talk, "Go on.").is_empty());
        assert!(!talk.paused());
        until(&talk, |t| {
            t.saying().is_some_and(|s| s.line == 2 && s.heard < 0.5)
        });
        assert!(hears(&talk, "Say that again.").is_empty());
        until(&talk, in_line(1));
        talk.go_to(3);
        until(&talk, in_line(3));
        until(&talk, |t| !t.speaking());
        assert!(talk
            .moments()
            .iter()
            .any(|m| matches!(m, Moment::Finished { .. })));
        // It is over: the last line can still be heard again, and "go on" is a message.
        assert!(matches!(&hears(&talk, "Go on.")[..], [Event::Said { .. }]));
        assert!(hears(&talk, "Can you repeat that?").is_empty());
        until(&talk, in_line(3));
    }

    #[test]
    fn slower_starts_the_sentence_again_at_the_new_pace() {
        let mut talk = quiet("slower");
        talk.read_reply(1);
        talk.follow(REPLY, true);
        until(&talk, in_line(1));
        let before = talk.saying().unwrap().lasts;
        talk.shared.pause(false);
        assert!(hears(&talk, "Slow down, please.").is_empty());
        assert_eq!(talk.pace(), Pace::Slower);
        assert!(!talk.paused());
        until(&talk, in_line(1));
        assert!(talk.saying().unwrap().lasts > before);
        // From the settings while paused, it stays paused.
        talk.pause();
        talk.set_pace(Pace::Faster);
        assert!(talk.paused());
        std::thread::sleep(Duration::from_millis(100));
        assert!(talk.saying().is_none());
        talk.resume();
        until(&talk, in_line(1));
        assert!(talk.saying().unwrap().lasts < before);
    }

    #[test]
    fn an_answer_over_the_end_of_a_question_is_an_answer() {
        let mut talk = quiet("answer");
        talk.read_reply(1);
        talk.follow(
            "The wheel turns. Does the small one turn slower or faster?",
            true,
        );
        until(&talk, in_line(0));
        assert!(hears(&talk, "Yeah.").is_empty());
        until(&talk, |t| {
            t.saying().is_some_and(|s| s.line == 1 && s.heard > 0.75)
        });
        let events = hears(&talk, "Faster.");
        assert!(
            matches!(events.last(), Some(Event::Said { .. })),
            "{events:?}"
        );
        assert_eq!(talk.pace(), Pace::Normal);
        assert_eq!(talk.take_interruption(), None, "it had been said");
    }

    #[test]
    fn a_question_left_unanswered_is_offered_help_once() {
        let mut talk = quiet("unanswered");
        talk.read_reply(1);
        talk.follow("So it turns. Why?", true);
        assert!(
            !talk.unanswered(Instant::now() + UNANSWERED * 2),
            "still talking"
        );
        until(&talk, |t| !t.speaking());
        let now = Instant::now();
        assert!(!talk.unanswered(now));
        assert!(!talk.unanswered(now + UNANSWERED / 2));
        // They start to speak, and stop: the wait starts over.
        talk.shared.hearing.store(true, Ordering::Relaxed);
        assert!(!talk.unanswered(now + UNANSWERED));
        // (The listener may clear it again; the test's own store is enough here.)
        talk.shared.hearing.store(false, Ordering::Relaxed);
        let later = now + UNANSWERED;
        assert!(!talk.unanswered(later));
        assert!(talk.unanswered(later + UNANSWERED));
        assert!(!talk.unanswered(later + UNANSWERED * 9), "only once");
        assert!(talk.say_again());
        until(&talk, |t| !t.speaking());
        assert!(!talk.unanswered(later + UNANSWERED * 20));
        assert!(!talk.unanswered(later + UNANSWERED * 40));
        // A reply that asks nothing never does it.
        talk.read_reply(2);
        talk.follow("It turns.", true);
        until(&talk, |t| !t.speaking());
        assert!(!talk.unanswered(later));
        assert!(!talk.unanswered(later + UNANSWERED * 2));
        // Nor one where they asked for time to think.
        talk.read_reply(3);
        talk.follow("Why?", true);
        until(&talk, |t| !t.speaking());
        assert!(hears(&talk, "Let me think.").is_empty());
        assert!(!talk.unanswered(later));
        assert!(!talk.unanswered(later + UNANSWERED * 2));
    }

    #[test]
    fn the_tutor_is_told_what_was_heard() {
        let lines: Vec<String> = ["One two three four.", "Five six seven eight.", "Nine."]
            .map(String::from)
            .to_vec();
        let i = Interruption::at(&lines, 1, 0.5);
        assert_eq!(
            i,
            Interruption {
                said: "One two three four. Five six".into(),
                unsaid: "seven eight. Nine.".into(),
                at_line: 1,
            }
        );
        let told = i.context();
        assert!(told.contains("“One two three four. Five six”"), "{told}");
        assert!(told.contains("“seven eight. Nine.”"), "{told}");
        assert!(told.contains("first, briefly"));
        // Nothing heard, all heard, and lines that aren't there.
        let none = Interruption::at(&lines, 0, 0.0);
        assert!(none.said.is_empty() && none.context().contains("before you had said any"));
        let all = Interruption::at(&lines, 9, f32::NAN);
        assert!(all.unsaid.is_empty() && all.context().ends_with("offer to go on."));
        assert_eq!(Interruption::at(&[], 0, 1.0), Interruption::default());
        // Long replies are cut to the words around the place.
        let long = vec!["word ".repeat(400); 2];
        let told = Interruption::at(&long, 1, 0.5).context();
        assert!(told.split_whitespace().count() < 130, "{told}");
        assert!(told.contains("“…word") && told.contains("word…”"));
    }

    #[test]
    fn a_video_is_steered_and_talked_over() {
        let mut talk = quiet("video");
        // No video: the words are for the tutor.
        assert!(matches!(
            &hears(&talk, "Play the video.")[..],
            [Event::Said { .. }]
        ));
        talk.set_video(Video::Ready);
        assert_eq!(
            hears(&talk, "Play the video."),
            [Event::Video(VideoAsk::Play)]
        );
        talk.set_video(Video::Playing);
        assert_eq!(talk.quiet_for(), Duration::ZERO);
        // Someone speaks over it: it is held until it is clear what they said.
        let (tx, rx) = mpsc::channel();
        talk.shared.hold(&tx);
        talk.shared.hold(&tx);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Event::OverVideo]);
        talk.set_video(Video::Paused);
        assert_eq!(hears(&talk, "Oh wow."), [Event::VideoGoesOn]);
        talk.set_video(Video::Playing);
        assert_eq!(hears(&talk, "Hold on."), [Event::Video(VideoAsk::Pause)]);
        talk.set_video(Video::Paused);
        assert_eq!(
            hears(&talk, "Okay, carry on."),
            [Event::Video(VideoAsk::Play)]
        );
        assert!(matches!(
            &hears(&talk, "Why is it always late?")[..],
            [Event::Said { .. }]
        ));
        // While Mnemo itself is talking, "go on" is about its own words.
        talk.set_video(Video::Ready);
        talk.read_reply(1);
        talk.follow(REPLY, true);
        until(&talk, in_line(0));
        assert!(hears(&talk, "Hold on.").is_empty());
        assert!(talk.paused());
        // The video takes over from the voice.
        assert_eq!(
            hears(&talk, "Play the video"),
            [Event::Interrupted, Event::Video(VideoAsk::Play)]
        );
        assert!(!talk.speaking());

        // "Stop the video" while Mnemo talks holds its voice only while they say it.
        talk.set_video(Video::Paused);
        talk.read_reply(2);
        talk.follow(REPLY, true);
        until(&talk, in_line(0));
        let (tx, _rx) = mpsc::channel();
        talk.shared.hold(&tx);
        assert!(talk.paused());
        assert_eq!(
            hears(&talk, "Stop the video."),
            [Event::Video(VideoAsk::Pause)]
        );
        assert!(!talk.paused(), "nothing would let it go on");
        until(&talk, |t| !t.speaking());
        // Unless they had asked it to wait.
        assert!(talk.say_again());
        until(&talk, |t| t.saying().is_some());
        hears(&talk, "Hold on.");
        hears(&talk, "Close the video.");
        assert!(talk.paused());
        // Rewinding plays it, so the voice makes way.
        assert_eq!(
            hears(&talk, "Rewind the video"),
            [Event::Interrupted, Event::Video(VideoAsk::Back)]
        );
        assert!(!talk.speaking());
    }

    /// Sentences of a reply that was cut short may still be on their way to the voice.
    #[test]
    fn breaking_in_after_a_cut_leaves_nothing_paused() {
        let talk = quiet("cut");
        talk.interrupt();
        talk.shared.queued.fetch_add(1, Ordering::Relaxed);
        talk.set_video(Video::Playing);
        let (tx, rx) = mpsc::channel();
        talk.shared.hold(&tx);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Event::OverVideo]);
        assert!(!talk.paused());
        talk.shared.queued.fetch_sub(1, Ordering::Relaxed);
        assert!(talk.announce("Your video is ready."));
        until(&talk, |t| t.saying().is_some());
    }

    /// The stand-in learner goes on by itself after a turn that gets no reply.
    #[test]
    fn the_stand_in_goes_on_after_stopping_a_video() {
        let mut talk = Talk::start(setup("goes-on", "Why?|!Stop the video|What is that?")).unwrap();
        wait_long(&mut talk, |e| matches!(e, Event::Said { .. }));
        talk.interrupt();
        talk.set_video(Video::Playing);
        wait_long(&mut talk, |e| *e == Event::Video(VideoAsk::Pause));
        talk.set_video(Video::Paused);
        let stopped = Instant::now();
        wait_long(&mut talk, |e| matches!(e, Event::Said { .. }));
        assert!(stopped.elapsed().as_secs() < 10, "{:?}", stopped.elapsed());
    }

    #[test]
    fn news_waits_for_quiet_and_keeps_the_question_open() {
        let mut talk = quiet("news");
        talk.read_reply(1);
        assert!(!talk.announce("Your video is ready."), "a reply is coming");
        talk.follow("It turns. Why?", true);
        assert!(!talk.announce("Your video is ready."), "still talking");
        assert_eq!(talk.quiet_for(), Duration::ZERO);
        until(&talk, |t| !t.speaking());
        talk.quiet_for();
        std::thread::sleep(Duration::from_millis(30));
        assert!(talk.quiet_for() >= Duration::from_millis(30));
        assert!(talk.asked());
        assert!(talk.announce("Your video is ready."));
        until(&talk, in_line(2));
        assert_eq!(talk.saying().unwrap().text, "Your video is ready.");
        until(&talk, |t| !t.speaking());
        assert!(talk.asked(), "the question is still theirs to answer");

        // A plain yes to its offer starts the video.
        talk.set_video(Video::Ready);
        assert!(matches!(&hears(&talk, "Yes.")[..], [Event::Said { .. }]));
        talk.read_reply(2);
        talk.follow("Shall we go on with the video?", true);
        until(&talk, |t| !t.speaking());
        assert_eq!(hears(&talk, "Yes."), [Event::Video(VideoAsk::Play)]);
    }

    #[test]
    fn mock_turns_are_read() {
        let turn = |text: &str, breaks_in| MockTurn {
            text: text.into(),
            breaks_in,
        };
        assert_eq!(
            mock_turns("Why does the Moon have phases?|!wait, what lights it?| go on"),
            [
                turn("Why does the Moon have phases?", false),
                turn("wait, what lights it?", true),
                turn("go on", false)
            ]
        );
        assert_eq!(mock_turns("just one"), [turn("just one", false)]);
        assert!(mock_turns(" | !|").is_empty());
    }

    /// A whole conversation with the stand-in, the way the app drives it, with the silent
    /// caption following the voice.
    #[test]
    fn several_turns_with_one_that_breaks_in() {
        use crate::narration::{Driver, Narration};
        let mut talk =
            Talk::start(setup("turns", "Why?|!mm|!wait, what lights it?|OK thanks")).unwrap();
        let mut said = Vec::new();
        let mut interrupted = 0;
        let mut nods = 0;
        let mut narration = Narration::new(Driver::Voice);
        let start = Instant::now();
        while said.len() < 3 && start.elapsed().as_secs() < 60 {
            for m in talk.moments() {
                nods += usize::from(m == Moment::Nodded);
                narration.hear(&m);
            }
            if let (Some(s), Some(line)) = (talk.saying(), narration.line()) {
                // Taken a moment apart, so they may differ by one.
                assert!(s.line.abs_diff(line) <= 1, "{s:?} {line}");
                assert_eq!(narration.lines(), talk.lines());
            }
            for event in talk.poll() {
                match event {
                    Event::Said { text, .. } => {
                        said.push(text);
                        talk.interrupt();
                        talk.forget_reply();
                        if said.len() == 2 {
                            let i = talk.take_interruption().expect("it was cut short");
                            assert!(!i.unsaid.is_empty());
                        }
                        talk.awaiting = true;
                        talk.read_reply(said.len());
                        let reply = if said.len() == 1 { REPLY } else { "The Sun." };
                        talk.follow(reply, true);
                        narration = Narration::of(reply, Driver::Voice, Instant::now());
                    }
                    Event::Interrupted => {
                        interrupted += 1;
                        talk.forget_reply();
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(said, ["Why?", "wait, what lights it?", "OK thanks"]);
        assert_eq!((interrupted, nods), (1, 1));
    }

    /// The real listening loop, with the real detector and voice from `MNEMO_TEST_VOICES`
    /// (see `mnemo-voice`): someone else's voice plays into the "microphone", and what
    /// Whisper would write is what the test says they are saying. The "microphone" also
    /// hears Mnemo itself, as a laptop's does, about as loud as the learner.
    #[test]
    fn the_real_loop_hears_someone_break_in_think_and_finish() {
        let Some(dir) = std::env::var_os("MNEMO_TEST_VOICES").map(PathBuf::from) else {
            return;
        };
        /// How loud the learner is, and how loud Mnemo comes back from the speakers.
        const LEARNER: f32 = 1.0;
        const ECHO: f32 = 0.5;
        let learner = Speaker::load(SpeechVoice::Male1, &dir).unwrap();
        let say = |text: &str| -> Vec<f32> {
            let a = learner.say(text, "en").unwrap();
            let s = mnemo_voice::to_whisper_input(&a.samples, 1, a.rate);
            // Without the silence the voice puts around it, and good and loud.
            let from = s.iter().position(|x| x.abs() > 0.02).unwrap();
            let to = s.iter().rposition(|x| x.abs() > 0.02).unwrap();
            s[from..to]
                .iter()
                .map(|x| (x * LEARNER).clamp(-1.0, 1.0))
                .collect()
        };
        let (nod, question) = (say("Yeah, okay."), say("Wait, what lights the Moon?"));
        let (first, second) = (say("It changes because"), say("the Moon goes round us."));

        // The room: quiet, except for what is put in it; heard in real time.
        let room: Arc<Mutex<VecDeque<f32>>> = Arc::default();
        let saying: Arc<Mutex<&'static str>> = Arc::default();
        let lengths: Arc<Mutex<Vec<f32>>> = Arc::default();
        let speakers: Arc<Speakers> = Arc::default();
        let ears = {
            let (room, saying, lengths) = (room.clone(), saying.clone(), lengths.clone());
            let (start, mut taken) = (Instant::now(), 0usize);
            let played = speakers.listen();
            // 45 ms from the speakers to the microphone, and off the walls after that.
            let mut air: VecDeque<f32> = vec![0.0; 2_400].into();
            Ears {
                hear: Box::new(move || {
                    let due = (start.elapsed().as_secs_f32() * 16_000.0) as usize;
                    let n = due - taken;
                    taken = due;
                    let mut room = lock(&room);
                    Ok(played
                        .take(n)
                        .into_iter()
                        .map(|s| {
                            air.push_back(s);
                            let back = air[1_680] * 0.8 + air[900] * 0.3 + air[10] * 0.1;
                            air.pop_front();
                            room.pop_front().unwrap_or(0.0005) + back * ECHO
                        })
                        .collect())
                }),
                write: Box::new(move |samples| {
                    lock(&lengths).push(samples.len() as f32 / 16_000.0);
                    Ok((lock(&saying).to_string(), Some("en")))
                }),
            }
        };
        let mut s = setup("real", "");
        (s.mock, s.voices_dir, s.speakers) = (None, dir, speakers);
        let mut talk = Talk::open(s, Some(ears)).unwrap();
        until(&talk, |t| t.phase() != Phase::Starting);

        // Left to talk, it hears nobody: its own voice is taken out.
        *lock(&saying) = "Something Mnemo said itself.";
        talk.read_reply(0);
        talk.follow(
            "The Moon goes round the Earth once a month. It has no light.",
            true,
        );
        until(&talk, |t| t.saying().is_some());
        until(&talk, |t| {
            assert!(!t.paused(), "it stopped for its own voice");
            !t.speaking()
        });
        std::thread::sleep(Duration::from_millis(1200));
        let events = talk.poll();
        assert!(
            events.iter().all(|e| matches!(e, Event::Spoke(_))),
            "{events:?}"
        );

        // "Yeah, okay" over the voice: it stops, then carries on.
        talk.read_reply(1);
        let long = "The Moon has no light of its own at all, so something else must light it. \
            The Sun lights one half of it all the time, whichever way it is facing. \
            As it goes round us we see more or less of that bright half every night. \
            That is why it seems to change its shape from week to week.";
        talk.follow(long, true);
        until(&talk, |t| t.saying().is_some_and(|s| s.heard > 0.5));
        assert!(talk.voice_level() > 0.0 || talk.shared.player.level() > 0.0);
        *lock(&saying) = "Yeah, okay.";
        lock(&room).extend(&nod);
        until(&talk, |t| t.paused());
        until(&talk, |t| !t.paused());
        let events = talk.poll();
        assert!(!events
            .iter()
            .any(|e| matches!(e, Event::Said { .. } | Event::Interrupted)));

        // One short word is enough to stop it, and it stays stopped.
        let stop = say("Stop!");
        until(&talk, in_line(1));
        *lock(&saying) = "Stop!";
        lock(&room).extend(&stop);
        until(&talk, |t| t.shared.asked_to_wait.load(Ordering::Relaxed));
        assert!(talk.paused());
        std::thread::sleep(FALSE_ALARM + Duration::from_millis(300));
        assert!(talk.paused());
        talk.resume();

        // A question over the voice ends the reply.
        until(&talk, |t| {
            t.saying().is_some_and(|s| s.line >= 1 && s.heard > 0.3)
        });
        *lock(&saying) = "Wait, what lights the Moon?";
        lock(&room).extend(&question);
        let events = wait_long(&mut talk, |e| matches!(e, Event::Said { .. }));
        assert!(events.contains(&Event::Interrupted));
        let i = talk.take_interruption().unwrap();
        assert!(i.said.starts_with("The Moon has no light") && !i.unsaid.is_empty());

        // After a question they stop in the middle of a thought, and get the time.
        talk.read_reply(2);
        talk.follow("Why does it change?", true);
        until(&talk, |t| t.saying().is_some());
        until(&talk, |t| !t.speaking());
        std::thread::sleep(Duration::from_millis(600));
        lock(&lengths).clear();
        *lock(&saying) = "It changes because the Moon goes round us.";
        {
            let mut room = lock(&room);
            room.extend(&first);
            room.extend(vec![0.0005; 32_000]);
            room.extend(&second);
        }
        let events = wait_long(&mut talk, |e| matches!(e, Event::Said { .. }));
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Said { .. }))
                .count(),
            1
        );
        let whole = (first.len() + second.len()) as f32 / 16_000.0 + 2.0;
        // Written down as they went, and all of it at the end.
        let heard = lock(&lengths).clone();
        let longest = heard.iter().fold(0.0f32, |m, l| m.max(*l));
        assert!((longest - whole).abs() < 0.8, "{heard:?} of {whole}");
        assert!(
            (2.9..3.6).contains(&talk.waited().as_secs_f32()),
            "{:?}",
            talk.waited()
        );

        // "I'm done" ends the turn without the wait.
        talk.read_reply(3);
        talk.follow("And why is that?", true);
        until(&talk, |t| t.saying().is_some());
        until(&talk, |t| !t.speaking());
        std::thread::sleep(Duration::from_millis(600));
        *lock(&saying) = "Because the";
        lock(&room).extend(&second);
        until(&talk, |t| t.phase() == Phase::Hearing);
        until(&talk, |_| lock(&room).is_empty());
        let pressed = Instant::now();
        talk.done();
        wait_long(&mut talk, |e| matches!(e, Event::Said { .. }));
        assert!(
            pressed.elapsed().as_secs_f32() < 1.0,
            "{:?}",
            pressed.elapsed()
        );
    }

    /// The same loop with a video playing, whose sound the "microphone" hears as well, and
    /// a learner as quiet as a laptop's own microphone makes them.
    #[test]
    fn a_quiet_voice_over_a_video_stops_it_and_is_all_heard() {
        let Some(dir) = std::env::var_os("MNEMO_TEST_VOICES").map(PathBuf::from) else {
            return;
        };
        const LEARNER: f32 = 0.25;
        const ECHO: f32 = 0.1;
        let voice = |v, text: &str| -> Vec<f32> {
            let a = Speaker::load(v, &dir).unwrap().say(text, "en").unwrap();
            let s = mnemo_voice::to_whisper_input(&a.samples, 1, a.rate);
            let from = s.iter().position(|x| x.abs() > 0.02).unwrap();
            let to = s.iter().rposition(|x| x.abs() > 0.02).unwrap();
            s[from..to].to_vec()
        };
        let film = voice(
            SpeechVoice::Female1,
            "Light sets off at the same moment as the sound does. It arrives almost at once, \
             but the sound takes three seconds for every kilometre. So you see the flash \
             first and hear the thunder later. Count the seconds between them and divide by \
             three. That tells you how many kilometres away the storm is.",
        );
        let stop = voice(SpeechVoice::Male1, "Stop the video.");
        let question = voice(
            SpeechVoice::Male1,
            "Why is the sound slower than the light?",
        );

        // What the app plays, what the learner says, and how much Whisper was given.
        let playing: Arc<Mutex<VecDeque<f32>>> = Arc::default();
        let room: Arc<Mutex<VecDeque<f32>>> = Arc::default();
        let saying: Arc<Mutex<&'static str>> = Arc::default();
        let lengths: Arc<Mutex<Vec<f32>>> = Arc::default();
        let speakers: Arc<Speakers> = Arc::default();
        let ears = {
            let (playing, room) = (playing.clone(), room.clone());
            let (saying, lengths) = (saying.clone(), lengths.clone());
            let (start, mut taken) = (Instant::now(), 0usize);
            let mut tap = speakers.tap(16_000, 1);
            let mut air: VecDeque<f32> = vec![0.0; 2_400].into();
            Ears {
                hear: Box::new(move || {
                    let due = (start.elapsed().as_secs_f32() * 16_000.0) as usize;
                    let n = due - taken;
                    taken = due;
                    let (mut playing, mut room) = (lock(&playing), lock(&room));
                    Ok((0..n)
                        .map(|_| {
                            let s = playing.pop_front().unwrap_or(0.0);
                            tap.played(&[s]);
                            air.push_back(s);
                            let back = air[1_680] * 0.8 + air[900] * 0.3 + air[10] * 0.1;
                            air.pop_front();
                            room.pop_front().unwrap_or(0.0) * LEARNER + 0.0003 + back * ECHO
                        })
                        .collect())
                }),
                write: Box::new(move |samples| {
                    lock(&lengths).push(samples.len() as f32 / 16_000.0);
                    Ok((lock(&saying).to_string(), Some("en")))
                }),
            }
        };
        let mut s = setup("over-video", "");
        (s.mock, s.voices_dir, s.speakers) = (None, dir.clone(), speakers);
        let mut talk = Talk::open(s, Some(ears)).unwrap();
        until(&talk, |t| t.phase() != Phase::Starting);

        // Nobody speaks: the video isn't stopped by its own sound.
        talk.set_video(Video::Playing);
        *lock(&saying) = "Something the video said.";
        lock(&playing).extend(&film);
        std::thread::sleep(Duration::from_secs(6));
        assert_eq!(talk.poll(), []);

        *lock(&saying) = "Stop the video.";
        lock(&room).extend(&stop);
        let events = wait_long(&mut talk, |e| matches!(e, Event::Video(_)));
        assert_eq!(events, [Event::OverVideo, Event::Video(VideoAsk::Pause)]);
        lock(&playing).clear();
        talk.set_video(Video::Paused);
        std::thread::sleep(Duration::from_millis(500));

        // A question begun over its last words is heard from the start.
        lock(&lengths).clear();
        talk.set_video(Video::Playing);
        lock(&playing).extend(&film[film.len() - 40_000..]);
        std::thread::sleep(Duration::from_millis(1_500));
        *lock(&saying) = "Why is the sound slower than the light?";
        lock(&room).extend(&question);
        until(&talk, |_| lock(&playing).is_empty());
        talk.set_video(Video::Ready);
        wait_long(&mut talk, |e| matches!(e, Event::Said { .. }));
        let heard = lock(&lengths).iter().fold(0.0f32, |m, l| m.max(*l));
        let whole = question.len() as f32 / 16_000.0;
        assert!(heard > whole - 0.4, "{heard} of {whole}");
    }

    #[track_caller]
    fn wait_long(talk: &mut Talk, what: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut seen = Vec::new();
        for _ in 0..2000 {
            seen.extend(talk.poll());
            if seen.iter().any(&what) {
                return seen;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never happened; saw {seen:?}");
    }

    #[test]
    fn the_queue_knows_each_sentence_and_goes_back_to_its_start() {
        let mut q = Queue {
            rate: 100,
            ..Queue::default()
        };
        for (line, v) in [(0, 0.1f32), (1, 0.2)] {
            q.samples.extend([v; 10]);
            q.clips.push_back(Clip {
                line,
                samples: vec![v; 10],
                played: 0,
                started: None,
            });
        }
        assert_eq!(take(&mut q, 14).count(), 14);
        assert_eq!((q.next, q.clips.len()), (1, 1));
        assert!(matches!(
            q.moments[..],
            [
                Moment::Started { line: 0, .. },
                Moment::Ended { line: 0, .. },
                Moment::Started { line: 1, .. }
            ]
        ));
        let player = Player {
            queue: Arc::new(Mutex::new(q)),
        };
        assert_eq!(player.position(), (1, 0.4));
        assert!(!player.set_paused(true));
        assert_eq!(take(&mut lock(&player.queue), 3).sum::<f32>(), 0.0);
        assert!(player.set_paused(false));
        assert_eq!(lock(&player.queue).samples.len(), 10);
        assert_eq!(player.position(), (1, 0.0));
    }
}
