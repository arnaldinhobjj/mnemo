//! One reply played back as spoken lines, with or without sound: which line is being said,
//! how far through it, and which step of the picture goes with it.
//!
//! The lines are the sentences the voice says ([`mnemo_voice::sentences::Sentences`], which
//! leaves fenced blocks out). Two things can move them along ([`Driver`]):
//! - the **voice**: [`crate::talk::Talk::moments`] says when each sentence really starts
//!   and ends; pass each one to [`Narration::hear`];
//! - a silent **clock**, when no voice is set up or the sound is off: each line stays up
//!   for as long as it takes to read ([`Narration::tick`]).
//!
//! Time is always passed in, and nothing here touches the window, so all of it can be
//! tested. [`Narration::follow`] takes the reply's text as it streams in, the same text and
//! at the same moments as [`crate::talk::Talk::follow`], so both count the same lines.

use std::time::{Duration, Instant};

use mnemo_voice::sentences::Sentences;
use mnemo_voice::speech::Pace;

use crate::talk::Moment;

/// Comfortable reading speed, in words a second.
pub const WORDS_A_SECOND: f32 = 2.7;

/// The least time a line stays up.
pub const SHORTEST: Duration = Duration::from_millis(1600);

/// Added where a sentence ends, and at a comma or the like.
const FULL_STOP: f32 = 0.45;
const COMMA: f32 = 0.15;

/// What moves the lines along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    /// The voice's own sentences ([`Narration::hear`]).
    Voice,
    /// Reading speed ([`Narration::tick`]).
    Clock,
}

/// The playback of one reply.
#[derive(Debug)]
pub struct Narration {
    sentences: Sentences,
    /// How much of the reply's text was taken.
    taken: usize,
    lines: Vec<String>,
    /// All of the reply is here.
    complete: bool,
    driver: Driver,
    /// Words a second for the clock.
    speed: f32,
    /// The line being said.
    line: usize,
    /// Whether that line has started (the voice may not have got to it).
    started: bool,
    /// Time spent on the line before `since`.
    spent: Duration,
    /// When it started or went on; `None` while nothing moves.
    since: Option<Instant>,
    /// How long the voice needs for the line.
    lasts: Option<Duration>,
    paused: bool,
    finished: bool,
    /// The learner skipped to the end while the reply was still being written.
    skipping: bool,
    /// The line being said when the reply was complete: from there on it is known how many
    /// lines share the picture's steps.
    known_from: usize,
    /// How far through the line it was at the last call with a time.
    progress: f32,
    /// The lines said before the reply's picture was written: they open the reply, and the
    /// picture's steps start after them.
    before: Option<usize>,
}

/// The blocks whose steps follow the lines.
const PICTURES: [&str; 2] = ["```scene", "```animation"];

impl Narration {
    pub fn new(driver: Driver) -> Narration {
        Narration {
            sentences: Sentences::new(),
            taken: 0,
            lines: Vec::new(),
            complete: false,
            driver,
            speed: WORDS_A_SECOND,
            line: 0,
            started: false,
            spent: Duration::ZERO,
            since: None,
            lasts: None,
            paused: false,
            finished: false,
            skipping: false,
            known_from: 0,
            progress: 0.0,
            before: None,
        }
    }

    /// A whole reply, already written.
    pub fn of(text: &str, driver: Driver, now: Instant) -> Narration {
        let mut n = Narration::new(driver);
        n.follow(text, true, now);
        n
    }

    /// Takes the reply's text so far (all of it from its start; `done` once it is complete).
    pub fn follow(&mut self, text: &str, done: bool, now: Instant) {
        if self.complete {
            return;
        }
        let new = text.get(self.taken..).unwrap_or_default();
        self.taken = self.taken.max(text.len());
        self.lines.extend(self.sentences.push(new));
        if self.before.is_none() {
            if let Some(at) = PICTURES.iter().filter_map(|p| text.find(p)).min() {
                let mut opening = Sentences::new();
                let mut n = opening.push(&text[..at]).len();
                n += opening.finish().len();
                self.before = Some(n);
            }
        }
        if done {
            self.lines.extend(self.sentences.finish());
            self.complete = true;
            self.known_from = self.line.min(self.lines.len());
        }
        if self.skipping {
            self.jump_to_end(now);
        }
        self.tick(now);
        if self.complete && self.lines.is_empty() {
            self.finished = true;
        }
    }

    /// One more line after the reply, said by the app itself
    /// ([`crate::talk::Talk::announce`]).
    pub fn add_line(&mut self, text: &str) {
        self.lines.push(text.to_string());
    }

    /// Moves the lines along to `now`. With the voice driving it only notes how far through
    /// the line it is. Returns whether another line is being said (or the last one ended).
    pub fn tick(&mut self, now: Instant) -> bool {
        let before = (self.line, self.started, self.finished);
        if self.driver == Driver::Clock && !self.finished && !self.paused {
            loop {
                if self.line >= self.lines.len() {
                    // Waiting for the next line to be written.
                    if self.complete {
                        self.end();
                    }
                    break;
                }
                if !self.started {
                    self.start(self.line, now);
                }
                let (said, lasts) = (self.said_for(now), self.line_lasts());
                let Some(over) = said.checked_sub(lasts) else {
                    break;
                };
                if self.line + 1 < self.lines.len() {
                    // A late tick doesn't make the next line late, but never skips one.
                    let over = over.min(SHORTEST / 2);
                    self.start(self.line + 1, now);
                    self.spent = over;
                } else {
                    if self.complete {
                        self.end();
                    }
                    break;
                }
            }
        }
        self.progress = self.through(now);
        before != (self.line, self.started, self.finished)
    }

    /// Something the voice did. Ignored while the clock drives.
    pub fn hear(&mut self, moment: &Moment) {
        if self.driver != Driver::Voice {
            return;
        }
        match *moment {
            Moment::Started { line, at, lasts } => {
                self.paused = false;
                self.finished = false;
                self.start(line, at);
                self.lasts = Some(lasts);
            }
            Moment::Ended { line, at } => {
                if self.started && line == self.line {
                    self.spent = self.said_for(at).max(self.line_lasts());
                    self.since = None;
                    self.progress = 1.0;
                }
            }
            Moment::Paused { at } => self.pause(at),
            Moment::Resumed { at } => self.resume(at),
            Moment::Finished { .. } | Moment::Stopped { .. } => self.end(),
            Moment::Nodded | Moment::Pace(_) | Moment::Unanswered => {}
        }
    }

    fn start(&mut self, line: usize, at: Instant) {
        self.line = line;
        self.started = true;
        self.spent = Duration::ZERO;
        self.since = (!self.paused).then_some(at);
        self.lasts = None;
        self.progress = 0.0;
    }

    fn end(&mut self) {
        self.finished = true;
        self.paused = false;
        self.since = None;
        self.progress = 1.0;
    }

    fn jump_to_end(&mut self, now: Instant) {
        if let Some(last) = self.lines.len().checked_sub(1) {
            self.start(last, now);
        }
        if self.complete {
            self.end();
        }
    }

    /// The reply's lines so far.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The line being said, from 0. `None` before the first one starts.
    pub fn line(&self) -> Option<usize> {
        (self.started && self.line < self.lines.len()).then_some(self.line)
    }

    /// The words of the line being said: the caption. The last line stays after the end.
    pub fn caption(&self) -> Option<&str> {
        self.line().map(|i| self.lines[i].as_str())
    }

    /// Everything was said (or skipped, or cut short).
    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn driver(&self) -> Driver {
        self.driver
    }

    /// For how long the current line has been said, not counting pauses.
    pub fn said_for(&self, now: Instant) -> Duration {
        self.spent
            + self
                .since
                .map_or(Duration::ZERO, |s| now.saturating_duration_since(s))
    }

    /// How far through the current line it is, 0 to 1.
    pub fn through(&self, now: Instant) -> f32 {
        if self.finished {
            return 1.0;
        }
        if !self.started {
            return 0.0;
        }
        let lasts = self.line_lasts().as_secs_f32().max(0.001);
        (self.said_for(now).as_secs_f32() / lasts).min(1.0)
    }

    fn line_lasts(&self) -> Duration {
        self.lasts.unwrap_or_else(|| {
            self.lines
                .get(self.line)
                .map_or(SHORTEST, |l| reading_time(l, self.speed))
        })
    }

    /// The step of a picture with `beats` steps that goes with what is being said: step k
    /// with line k. When there are more of one than the other they are spread evenly, and
    /// the last step always comes. It never goes back on its own.
    pub fn beat_for(&self, beats: usize) -> usize {
        let Some(last) = beats.checked_sub(1) else {
            return 0;
        };
        let line = if self.started { self.line } else { 0 };
        if self.finished && self.complete && line + 1 >= self.lines.len() {
            return last;
        }
        // A picture at the very end goes with all of the lines.
        let before = self
            .before
            .filter(|b| !self.complete || *b < self.lines.len())
            .unwrap_or(0);
        if line < before {
            return 0;
        }
        let known_from = self.known_from.max(before);
        if !self.complete || line < known_from {
            // How many lines there will be isn't known yet, or wasn't then.
            return (line - before).min(last);
        }
        let first = (known_from - before).min(last);
        let lines = self.lines.len().saturating_sub(known_from).max(1);
        let steps = beats - first;
        // Several steps to a line go by while it is said.
        let within = if steps > lines { self.progress } else { 0.0 };
        let at = ((line - known_from) as f32 + within) * steps as f32 / lines as f32;
        // A hair over, so that 3 lines of 3 steps is not 0.99 rounded down.
        (first + (at + 1e-4) as usize).min(last)
    }

    /// Goes to the next line; past the last one of a whole reply, to the end. Returns the
    /// line to pass to [`crate::talk::Talk::go_to`] when the voice drives.
    pub fn next(&mut self, now: Instant) -> Option<usize> {
        if self.finished {
            return None;
        }
        let next = if self.started {
            self.line + 1
        } else {
            self.line
        };
        if next < self.lines.len() {
            self.start(next, now);
            return Some(next);
        }
        if self.complete {
            self.end();
        }
        None
    }

    /// Goes back a line; after the end, says the last one again. Returns the line, as
    /// [`Narration::next`] does.
    pub fn back(&mut self, now: Instant) -> Option<usize> {
        if self.lines.is_empty() {
            return None;
        }
        let line = if self.finished {
            self.line
        } else {
            self.line.saturating_sub(1)
        };
        let line = line.min(self.lines.len() - 1);
        self.finished = false;
        self.skipping = false;
        self.start(line, now);
        Some(line)
    }

    pub fn pause(&mut self, now: Instant) {
        if self.paused || self.finished {
            return;
        }
        self.spent = self.said_for(now);
        self.since = None;
        self.paused = true;
    }

    pub fn resume(&mut self, now: Instant) {
        if !self.paused {
            return;
        }
        self.paused = false;
        if self.started {
            self.since = Some(now);
        }
    }

    /// Shows the last line and stops there. (Skip the voice with
    /// [`crate::talk::Talk::interrupt`].)
    pub fn skip_to_end(&mut self, now: Instant) {
        self.paused = false;
        self.skipping = !self.complete;
        self.jump_to_end(now);
        self.progress = self.through(now);
    }

    /// Changes what moves the lines along (the sound was turned off, or the voice failed),
    /// from the start of the line it is in.
    pub fn set_driver(&mut self, driver: Driver, now: Instant) {
        if self.driver == driver {
            return;
        }
        self.driver = driver;
        if !self.finished && self.started {
            self.start(self.line, now);
        }
    }

    /// How fast the clock reads, in words a second (1 to 8).
    pub fn set_speed(&mut self, words_a_second: f32) {
        if words_a_second.is_finite() {
            self.speed = words_a_second.clamp(1.0, 8.0);
        }
    }

    /// Reads at the pace the voice would talk.
    pub fn set_pace(&mut self, pace: Pace) {
        self.set_speed(WORDS_A_SECOND * pace.times());
    }
}

/// How long `line` takes to read at `speed` words a second.
pub fn reading_time(line: &str, speed: f32) -> Duration {
    let mut words = line.split_whitespace().count() as f32;
    let mut pauses = 0.0;
    let mut stop = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        // Chinese, Japanese and Thai put no spaces between words: about two and a half
        // characters to a word.
        if matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{0e00}'..='\u{0e7f}')
        {
            words += 0.4;
        }
        let wide = matches!(c, '。' | '！' | '？' | '、' | '，');
        let ends = wide || chars.peek().is_none_or(|n| !n.is_alphanumeric());
        match c {
            '.' | '!' | '?' | '…' | '。' | '！' | '？' if ends => {
                // Several marks together are one stop.
                if !stop {
                    pauses += FULL_STOP;
                }
                stop = true;
                continue;
            }
            ',' | ';' | ':' | '—' | '、' | '，' if ends => pauses += COMMA,
            _ => {}
        }
        stop = false;
    }
    let speed = if speed.is_finite() {
        speed.max(0.1)
    } else {
        WORDS_A_SECOND
    };
    Duration::from_secs_f32(words / speed + pauses).max(SHORTEST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_starts_after_the_opening_words() {
        let t = Instant::now();
        let text = "Good question. Picture two pumps.\n\n```scene\nx\n```\n\nOne. Two. Three.";
        let mut n = Narration::of(text, Driver::Voice, t);
        assert_eq!(n.lines().len(), 5);
        let mut steps = Vec::new();
        for line in 0..5 {
            n.hear(&Moment::Started {
                line,
                at: t,
                lasts: Duration::from_secs(2),
            });
            steps.push(n.beat_for(3));
        }
        assert_eq!(steps, [0, 0, 0, 1, 2]);
        // With the picture last, it goes with everything said.
        let mut n = Narration::of("One. Two.\n\n```scene\nx\n```", Driver::Voice, t);
        n.hear(&Moment::Started {
            line: 1,
            at: t,
            lasts: Duration::from_secs(2),
        });
        assert_eq!(n.beat_for(2), 1);
    }

    const REPLY: &str = "The Moon has no light of its own. The Sun lights one half of it, all \
        the time. As it goes round us, we see more or less of that half. What do you think we \
        see when it is behind the Earth?\n\n```scene\nmoon a. b. c.\n```\n";

    fn secs(s: f32) -> Duration {
        Duration::from_secs_f32(s)
    }

    /// Runs the clock in small steps, returning each line change as (seconds, line).
    fn run(n: &mut Narration, from: Instant, mut now: Instant, until: f32) -> Vec<(f32, usize)> {
        let mut out = Vec::new();
        while now.duration_since(from) < secs(until) {
            now += Duration::from_millis(50);
            if n.tick(now) && !n.finished() {
                out.push((now.duration_since(from).as_secs_f32(), n.line().unwrap()));
            }
        }
        out
    }

    #[test]
    fn a_silent_reply_moves_at_reading_speed() {
        let t0 = Instant::now();
        let mut n = Narration::of(REPLY, Driver::Clock, t0);
        assert_eq!(n.lines().len(), 4, "{:?}", n.lines());
        assert_eq!(n.line(), Some(0));
        assert_eq!(n.caption(), Some("The Moon has no light of its own."));
        // 8 words at 2.7 a second and a full stop: about 3.4 s.
        let first = reading_time(n.caption().unwrap(), WORDS_A_SECOND);
        assert!((first.as_secs_f32() - 3.41).abs() < 0.02, "{first:?}");
        assert!((n.through(t0 + first / 2) - 0.5).abs() < 0.01);
        assert_eq!(n.said_for(t0 + secs(1.0)), secs(1.0));
        let changes = run(&mut n, t0, t0, 60.0);
        assert_eq!(changes.iter().map(|c| c.1).collect::<Vec<_>>(), [1, 2, 3]);
        assert!((changes[0].0 - first.as_secs_f32()).abs() < 0.06);
        assert!(n.finished());
        assert_eq!(n.line(), Some(3), "the last line stays up");
    }

    #[test]
    fn short_lines_stay_up_long_enough_and_pace_changes() {
        assert_eq!(reading_time("Yes.", WORDS_A_SECOND), SHORTEST);
        assert_eq!(reading_time("", 0.0), SHORTEST);
        assert!(reading_time("a b c d e f g h", f32::NAN) >= SHORTEST);
        let line = "The Sun lights one half of it, all of the time.";
        assert!(reading_time(line, 2.0) > reading_time(line, 3.0));
        // Numbers and "..." are not extra stops.
        let plain = reading_time("It is about three point four metres long in all.", 2.7);
        assert_eq!(
            reading_time("It is about three point 3.45 metres long in all...", 2.7),
            plain
        );
        // A language without spaces isn't one word.
        assert!(reading_time("月は太陽の光を反射して光っているように見えます。", 2.7) > secs(3.0));
        let t0 = Instant::now();
        let mut n = Narration::of(REPLY, Driver::Clock, t0);
        n.set_pace(Pace::Slower);
        n.tick(t0 + secs(3.6));
        assert_eq!(n.line(), Some(0));
        n.set_pace(Pace::Faster);
        n.tick(t0 + secs(3.6));
        assert_eq!(n.line(), Some(1));
        n.set_speed(f32::NAN);
        n.set_speed(0.0);
        n.tick(t0 + secs(3.7));
    }

    #[test]
    fn it_waits_for_lines_still_being_written() {
        let t0 = Instant::now();
        let mut n = Narration::new(Driver::Clock);
        n.follow("The Moon", false, t0);
        assert_eq!(n.line(), None);
        assert_eq!(n.caption(), None);
        n.follow("The Moon shines. And", false, t0 + secs(5.0));
        assert_eq!(n.line(), Some(0));
        n.tick(t0 + secs(30.0));
        assert_eq!(n.line(), Some(0));
        assert!(!n.finished());
        assert_eq!(n.through(t0 + secs(30.0)), 1.0);
        n.follow("The Moon shines. And so it does.", true, t0 + secs(31.0));
        assert_eq!(n.line(), Some(1));
        assert!(!n.finished());
        // The new line gets its full time (at most half a shortest line less).
        assert!(n.through(t0 + secs(31.0)) < 0.5);
        n.tick(t0 + secs(35.0));
        assert!(n.finished());
    }

    #[test]
    fn a_late_tick_never_skips_a_line() {
        let t0 = Instant::now();
        let mut n = Narration::of(REPLY, Driver::Clock, t0);
        n.tick(t0 + secs(100.0));
        assert_eq!(n.line(), Some(1));
    }

    #[test]
    fn a_reply_with_nothing_to_say_is_finished() {
        let t0 = Instant::now();
        for driver in [Driver::Clock, Driver::Voice] {
            let n = Narration::of("```quiz\n{}\n```", driver, t0);
            assert!(n.finished());
            assert_eq!(n.line(), None);
            assert_eq!(n.beat_for(3), 2);
            assert_eq!(n.beat_for(0), 0);
        }
    }

    /// The voice and the caption may take the same text in different pieces.
    #[test]
    fn the_lines_do_not_depend_on_how_the_text_arrives() {
        let t0 = Instant::now();
        let long = "a very long run of words, with commas in it, and no end ".repeat(8);
        let text = format!("## The Moon\n\n{REPLY}\n- **One** thing. Two!\n- Another\n\n{long}.");
        let whole = Narration::of(&text, Driver::Clock, t0);
        for size in [1, 3, 7, 20, 150] {
            let mut n = Narration::new(Driver::Clock);
            let mut at = size;
            while at < text.len() {
                if text.is_char_boundary(at) {
                    n.follow(&text[..at], false, t0);
                }
                at += size;
            }
            n.follow(&text, true, t0);
            assert_eq!(n.lines(), whole.lines(), "in pieces of {size}");
        }
    }

    #[test]
    fn next_back_pause_and_skip() {
        let t0 = Instant::now();
        let mut n = Narration::of(REPLY, Driver::Clock, t0);
        assert_eq!(n.next(t0), Some(1));
        assert_eq!(n.next(t0), Some(2));
        assert_eq!(n.back(t0), Some(1));
        n.pause(t0 + secs(1.0));
        assert!(n.paused());
        n.tick(t0 + secs(50.0));
        assert_eq!(n.line(), Some(1));
        assert_eq!(n.said_for(t0 + secs(50.0)), secs(1.0));
        n.resume(t0 + secs(50.0));
        assert_eq!(n.said_for(t0 + secs(50.5)), secs(1.5));
        // Stepping while paused stays paused.
        n.pause(t0 + secs(51.0));
        assert_eq!(n.next(t0 + secs(51.0)), Some(2));
        n.tick(t0 + secs(90.0));
        assert_eq!((n.line(), n.paused()), (Some(2), true));
        assert_eq!(n.said_for(t0 + secs(90.0)), Duration::ZERO);
        n.skip_to_end(t0 + secs(90.0));
        assert!(n.finished() && !n.paused());
        assert_eq!(n.line(), Some(3));
        assert_eq!(n.next(t0 + secs(90.0)), None);
        assert_eq!(n.back(t0 + secs(90.0)), Some(3), "the last line again");
        assert!(!n.finished());
        assert_eq!(n.next(t0 + secs(90.0)), None);
        assert!(n.finished());
    }

    #[test]
    fn skipping_while_the_reply_is_written_stays_at_the_end() {
        let t0 = Instant::now();
        let mut n = Narration::new(Driver::Clock);
        n.follow("One is here. Two is here. ", false, t0);
        n.skip_to_end(t0);
        assert_eq!(n.line(), Some(1));
        assert!(!n.finished());
        n.follow("One is here. Two is here. Three is here. Four", false, t0);
        assert_eq!(n.line(), Some(2));
        n.follow(
            "One is here. Two is here. Three is here. Four is here.",
            true,
            t0,
        );
        assert_eq!(n.line(), Some(3));
        assert!(n.finished());
    }

    #[test]
    fn the_voice_moves_the_lines_when_it_drives() {
        let t0 = Instant::now();
        let mut n = Narration::of(REPLY, Driver::Voice, t0);
        n.tick(t0 + secs(20.0));
        assert_eq!(n.line(), None, "nothing was said yet");
        let start = |line, at: f32| Moment::Started {
            line,
            at: t0 + secs(at),
            lasts: secs(2.0),
        };
        n.hear(&start(0, 21.0));
        assert_eq!(n.line(), Some(0));
        assert!((n.through(t0 + secs(22.0)) - 0.5).abs() < 0.01);
        n.hear(&Moment::Ended {
            line: 0,
            at: t0 + secs(23.0),
        });
        assert_eq!(n.through(t0 + secs(23.1)), 1.0);
        n.hear(&start(1, 23.2));
        // Late news of an older line changes nothing.
        n.hear(&Moment::Ended {
            line: 0,
            at: t0 + secs(23.3),
        });
        assert!(n.through(t0 + secs(23.7)) < 0.3);
        n.hear(&Moment::Paused {
            at: t0 + secs(24.2),
        });
        assert_eq!(n.said_for(t0 + secs(99.0)), secs(1.0));
        n.hear(&Moment::Resumed {
            at: t0 + secs(30.0),
        });
        n.hear(&start(1, 30.0));
        assert_eq!((n.line(), n.paused()), (Some(1), false));
        assert_eq!(n.said_for(t0 + secs(30.5)), secs(0.5));
        // The sound is turned off: the clock takes over from this line.
        n.set_driver(Driver::Clock, t0 + secs(31.0));
        assert_eq!(n.said_for(t0 + secs(31.0)), Duration::ZERO);
        n.hear(&start(3, 31.0));
        assert_eq!(n.line(), Some(1));
        n.tick(t0 + secs(50.0));
        assert_eq!(n.line(), Some(2));
        n.set_driver(Driver::Voice, t0 + secs(50.0));
        n.hear(&Moment::Finished {
            at: t0 + secs(60.0),
        });
        assert!(n.finished());
    }

    /// The step shown while each line is said (at its start).
    fn beats(lines: usize, beats: usize) -> Vec<usize> {
        let t0 = Instant::now();
        let text = "Here is a line. ".repeat(lines);
        let mut n = Narration::of(&text, Driver::Clock, t0);
        assert_eq!(n.lines().len(), lines);
        (0..lines)
            .map(|k| {
                if k > 0 {
                    n.next(t0);
                }
                n.beat_for(beats)
            })
            .collect()
    }

    #[test]
    fn the_picture_follows_the_lines() {
        for k in 1..12 {
            assert_eq!(beats(k, k), (0..k).collect::<Vec<_>>());
        }
        assert_eq!(beats(6, 3), [0, 0, 1, 1, 2, 2]);
        assert_eq!(beats(5, 3), [0, 0, 1, 1, 2]);
        assert_eq!(beats(4, 1), [0; 4]);
        assert_eq!(beats(2, 4), [0, 2]);
    }

    #[test]
    fn several_steps_go_by_within_one_line_and_none_is_missed() {
        let t0 = Instant::now();
        let mut n = Narration::of("One line here. And one more.", Driver::Clock, t0);
        let mut seen = vec![n.beat_for(5)];
        let mut now = t0;
        while !n.finished() {
            now += Duration::from_millis(50);
            n.tick(now);
            let b = n.beat_for(5);
            if seen.last() != Some(&b) {
                seen.push(b);
            }
        }
        assert_eq!(seen, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn the_picture_never_goes_back_when_the_reply_grows() {
        let t0 = Instant::now();
        let mut n = Narration::new(Driver::Clock);
        n.follow("One a. Two b. Three c. ", false, t0);
        // ("a." is an initial, so these are read as the splitter reads them.)
        while n.next(t0).is_some() {}
        let before = n.beat_for(4);
        let text = format!("One a. Two b. Three c. {}", "More of it here. ".repeat(6));
        n.follow(&text, true, t0);
        let mut last = n.beat_for(4);
        assert!(last >= before, "{before} then {last}");
        while n.next(t0).is_some() {
            assert!(n.beat_for(4) >= last);
            last = n.beat_for(4);
        }
        assert_eq!(n.beat_for(4), 3);
    }
}
