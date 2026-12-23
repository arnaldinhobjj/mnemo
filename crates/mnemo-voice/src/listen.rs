//! Hearing when the learner starts and stops talking, for a spoken conversation.
//!
//! [`Turns`] runs Silero's voice activity detector (through sherpa-onnx) over the
//! microphone, 16 kHz mono, and hands back each stretch of speech once the learner has
//! been quiet long enough: that is their turn, ready for Whisper. How long is long enough
//! is up to the app ([`Turns::set_pause`]), and [`Patience`] holds the lengths: people need
//! longer after a question, or in the middle of a thought.
//!
//! [`BargeIn`] decides when the learner talks over Mnemo. The microphone also hears
//! Mnemo's own voice from the speakers. [`crate::echo`] takes most of that away first, but
//! some is left (above all in the first second), so speech alone is not enough: it must be
//! clearly louder than the echo the playback level predicts.

use std::collections::VecDeque;
use std::path::Path;

/// How long a pause ends the learner's turn, unless they need longer. Shorter answers sooner but cuts in when
/// someone stops to think; 0.7 s is a guess to try on a real Mac.
pub const PAUSE: f32 = 0.7;

/// Silero's window at 16 kHz.
const WINDOW: usize = 512;

/// The silence Silero itself needs to end a stretch of speech. Shorter than any pause that
/// ends a turn, so [`Gather`] can decide the rest.
const BREATH: f32 = 0.35;

/// The longest turn, in seconds: past this it ends wherever it is.
const LONGEST_TURN: u64 = 110;

/// How long the learner may be quiet before their turn ends, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patience {
    /// Usually.
    pub pause: f32,
    /// Once they have started answering something Mnemo asked: they stop to think, and
    /// cutting in early hurts learning.
    pub after_question: f32,
    /// When what they said so far stops in the middle of a thought ("because…").
    pub mid_thought: f32,
    /// While breaking in, when it matters to know quickly whether they only said "mm".
    pub breaking_in: f32,
}

impl Default for Patience {
    fn default() -> Self {
        Patience {
            pause: PAUSE,
            after_question: 3.0,
            mid_thought: 3.0,
            breaking_in: 0.5,
        }
    }
}

/// Where a turn stands, for [`Patience::wait`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    /// Mnemo's last words were a question.
    pub asked: bool,
    /// What was said so far ends in the middle of a thought
    /// ([`crate::intent::ends_mid_thought`]).
    pub mid_thought: bool,
    /// They are talking over Mnemo.
    pub breaking_in: bool,
}

impl Patience {
    /// The pause that ends the turn now, in seconds.
    pub fn wait(&self, now: Standing) -> f32 {
        let wait = if now.mid_thought {
            let usual = if now.asked {
                self.after_question
            } else {
                self.pause
            };
            // Between one thought and the next, a little longer than they get anyway.
            self.mid_thought.max(usual + 0.5)
        } else if now.breaking_in {
            self.breaking_in
        } else if now.asked {
            self.after_question.max(self.pause)
        } else {
            self.pause
        };
        // The detector can't tell a shorter silence from a breath.
        wait.clamp(BREATH, 10.0)
    }
}

/// A stretch of speech, ended by a pause.
#[derive(Debug, Clone, PartialEq)]
pub struct Utterance {
    /// Where it starts, counted in samples since the detector began.
    pub start: u64,
    pub samples: Vec<f32>,
}

impl Utterance {
    pub fn end(&self) -> u64 {
        self.start + self.samples.len() as u64
    }
}

/// Puts the detector's stretches of speech together into turns: a stretch that starts
/// before the pause is over belongs to the same turn, with the quiet between them.
#[derive(Debug, Default)]
struct Gather {
    /// The turn so far.
    open: Option<Utterance>,
    /// The last of what the microphone heard, to fill the quiet between two stretches.
    heard: VecDeque<f32>,
    /// Samples heard in all: `heard` ends here.
    now: u64,
}

impl Gather {
    /// How much sound is kept: the longest stretch the detector hands over, and the
    /// longest pause before it.
    const KEEP: usize = 75 * crate::RATE as usize;

    fn hear(&mut self, samples: &[f32]) {
        self.heard.extend(samples);
        self.now += samples.len() as u64;
        let extra = self.heard.len().saturating_sub(Self::KEEP);
        self.heard.drain(..extra);
    }

    /// What was heard from `from` to `to`; silence for what is no longer kept.
    fn between(&self, from: u64, to: u64) -> impl Iterator<Item = f32> + '_ {
        let first = self.now - self.heard.len() as u64;
        (from..to).map(move |at| {
            at.checked_sub(first)
                .and_then(|i| self.heard.get(i as usize))
                .copied()
                .unwrap_or(0.0)
        })
    }

    /// The detector handed over a stretch of speech.
    fn add(&mut self, next: Utterance) {
        self.open = Some(match self.open.take() {
            None => next,
            Some(mut turn) => {
                let end = turn.end();
                if next.start >= end {
                    let gap: Vec<f32> = self.between(end, next.start).collect();
                    turn.samples.extend(gap);
                    turn.samples.extend(next.samples);
                } else {
                    // Overlapping stretches: only what is new.
                    let known = (end - next.start) as usize;
                    turn.samples.extend(next.samples.iter().skip(known));
                }
                turn
            }
        });
    }

    /// The turn, if it is over: quiet for `pause` seconds, or far too long.
    fn finished(&mut self, speaking: bool, pause: f32) -> Option<Utterance> {
        let turn = self.open.as_ref()?;
        let quiet = self.now.saturating_sub(turn.end()) as f32 / crate::RATE as f32;
        let over = !speaking && quiet >= pause;
        let too_long = turn.samples.len() as u64 >= LONGEST_TURN * crate::RATE as u64;
        if over || too_long {
            self.open.take()
        } else {
            None
        }
    }

    /// Takes the turn up to the last sample heard.
    #[cfg_attr(not(feature = "speech"), allow(dead_code))]
    fn up_to_now(&mut self) {
        let Some(end) = self.open.as_ref().map(Utterance::end) else {
            return;
        };
        let rest: Vec<f32> = self.between(end, self.now).collect();
        if let Some(turn) = &mut self.open {
            turn.samples.extend(rest);
        }
    }

    /// Forgets what was said before `at`.
    fn forget_before(&mut self, at: u64) {
        let Some(turn) = &mut self.open else { return };
        if turn.end() <= at {
            self.open = None;
        } else if turn.start < at {
            turn.samples.drain(..(at - turn.start) as usize);
            turn.start = at;
        }
    }
}

/// The voice activity detector over a running microphone.
pub struct Turns {
    #[cfg(feature = "speech")]
    vad: sherpa_onnx::VoiceActivityDetector,
    /// Samples waiting to fill a window.
    pending: Vec<f32>,
    gather: Gather,
    /// The pause that ends a turn, in seconds.
    pause: f32,
    /// Where what is being said right now began.
    since: Option<u64>,
}

impl Turns {
    /// Loads Silero from `model` (`silero_vad.onnx`).
    pub fn new(model: &Path) -> Result<Turns, String> {
        #[cfg(feature = "speech")]
        {
            use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};
            if !model.is_file() {
                return Err("The voice isn't set up yet.".into());
            }
            let config = VadModelConfig {
                silero_vad: SileroVadModelConfig {
                    model: Some(model.to_string_lossy().into_owned()),
                    threshold: 0.5,
                    min_silence_duration: BREATH,
                    // "Stop!" is a quarter of a second of voice.
                    min_speech_duration: 0.12,
                    window_size: WINDOW as i32,
                    max_speech_duration: 60.0,
                },
                sample_rate: crate::RATE as i32,
                num_threads: 1,
                ..Default::default()
            };
            let vad = VoiceActivityDetector::create(&config, 90.0)
                .ok_or("Couldn't load the voice activity detector. Set the voice up again.")?;
            Ok(Turns {
                vad,
                pending: Vec::new(),
                gather: Gather::default(),
                pause: PAUSE,
                since: None,
            })
        }
        #[cfg(not(feature = "speech"))]
        {
            let _ = model;
            Err("This build of Mnemo was made without voices.".into())
        }
    }

    /// Takes more of the microphone (16 kHz mono) and returns any turns it ended.
    pub fn accept(&mut self, samples: &[f32]) -> Vec<Utterance> {
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() - self.pending.len() % WINDOW;
        let mut out = Vec::new();
        for i in (0..whole).step_by(WINDOW) {
            let window = &self.pending[i..i + WINDOW];
            self.gather.hear(window);
            #[cfg(feature = "speech")]
            {
                self.vad.accept_waveform(window);
                while let Some(segment) = self.vad.front() {
                    self.gather.add(Utterance {
                        start: segment.start().max(0) as u64,
                        samples: segment.samples().to_vec(),
                    });
                    self.vad.pop();
                }
            }
            let speaking = self.speaking();
            self.since = speaking.then(|| self.since.unwrap_or(self.gather.now));
            out.extend(self.gather.finished(speaking, self.pause));
        }
        self.pending.drain(..whole);
        out
    }

    /// How long a pause ends a turn, in seconds, from now on ([`Patience::wait`]).
    pub fn set_pause(&mut self, seconds: f32) {
        self.pause = seconds.max(BREATH);
    }

    /// Ends the turn now, without waiting for the pause (the learner says they are done).
    pub fn finish(&mut self) -> Option<Utterance> {
        #[cfg(feature = "speech")]
        {
            // What is being said right now, which the detector would still hold on to.
            let speaking = self.vad.detected();
            self.vad.flush();
            while let Some(segment) = self.vad.front() {
                self.gather.add(Utterance {
                    start: segment.start().max(0) as u64,
                    samples: segment.samples().to_vec(),
                });
                self.vad.pop();
            }
            if speaking {
                // It leaves off the last moment, as if that were silence.
                self.gather.up_to_now();
            }
        }
        self.gather.open.take()
    }

    /// The turn as it stands at a breath, while it may still go on.
    pub fn so_far(&self) -> Option<Utterance> {
        self.gather.open.clone()
    }

    /// The turn with what is being said right now, from a moment before it began.
    pub fn up_to_now(&self) -> Option<Utterance> {
        let start = match (&self.gather.open, self.since) {
            (Some(turn), _) => turn.start,
            (None, Some(at)) => at.saturating_sub(crate::RATE as u64 / 4),
            (None, None) => return None,
        };
        Some(Utterance {
            start,
            samples: self.gather.between(start, self.gather.now).collect(),
        })
    }

    /// Puts back a turn [`Turns::accept`] handed over, because the learner is probably not
    /// done: it comes back once the pause (set longer first) is over, with whatever they
    /// add.
    pub fn reopen(&mut self, turn: Utterance) {
        let later = self.gather.open.replace(turn);
        if let Some(later) = later {
            self.gather.add(later);
        }
    }

    /// A turn has begun and isn't over.
    pub fn open(&self) -> bool {
        self.gather.open.is_some() || self.speaking()
    }

    /// Forgets anything heard before `at` (counted as [`Turns::now`]): Mnemo's own voice.
    pub fn forget_before(&mut self, at: u64) {
        self.gather.forget_before(at);
    }

    /// Someone is speaking right now.
    pub fn speaking(&self) -> bool {
        #[cfg(feature = "speech")]
        {
            self.vad.detected()
        }
        #[cfg(not(feature = "speech"))]
        false
    }

    /// Samples given to the detector so far: "now", in [`Utterance::start`]'s terms.
    pub fn now(&self) -> u64 {
        self.gather.now
    }
}

/// The rule for talking over Mnemo or a video: speech, clearly louder than the echo of the
/// playback for [`BargeIn::HOLD`] of the last [`BargeIn::WINDOW`]. The moments needn't be
/// together, nor at the same time as the detector's answer: it takes a few tenths of a
/// second to tell speech, and the echo canceller swallows syllables while both talk.
#[derive(Debug, Clone)]
pub struct BargeIn {
    /// How loud the microphone hears the speakers: microphone level over playback level,
    /// learnt while Mnemo speaks and the learner doesn't. It starts high (loud speakers,
    /// close microphone) and falls quickly with headphones or once the echo is taken out.
    pub coupling: f32,
    /// The last moments, oldest first.
    recent: VecDeque<Moment>,
    /// How long ago the learner started, when [`BargeIn::step`] last said they had.
    since: f32,
}

#[derive(Debug, Clone, Copy)]
struct Moment {
    dt: f32,
    /// Louder than the echo.
    loud: bool,
    /// The echo it would be, if it is one.
    echo: Option<f32>,
}

impl Default for BargeIn {
    fn default() -> Self {
        BargeIn {
            coupling: 0.5,
            recent: VecDeque::new(),
            since: 0.0,
        }
    }
}

impl BargeIn {
    /// Being louder than the echo for this long stops it. Short enough for "stop"; when it
    /// turns out to be nothing, Mnemo carries on.
    pub const HOLD: f32 = 0.18;
    /// The stretch it is counted over. The echo is learnt this late, so that the learner's
    /// first syllables, not yet known for speech, aren't taken for one.
    pub const WINDOW: f32 = 0.6;
    /// How much louder than the predicted echo the learner must be.
    pub const MARGIN: f32 = 6.0;
    /// Below this the microphone hears nothing worth acting on. A laptop's microphone
    /// hears its owner at 0.005 to 0.05 once the echo is taken out.
    pub const QUIET: f32 = 0.002;

    /// One step of `dt` seconds: the microphone's level, the playback's level (both 0 to
    /// 1, the playback's held over the last fraction of a second so the echo's delay is
    /// covered) and whether the detector hears speech. True when the learner interrupts.
    pub fn step(&mut self, mic: f32, playback: f32, speech: bool, dt: f32) -> bool {
        if playback <= 0.0 {
            self.recent.clear();
            return false;
        }
        if dt <= 0.0 {
            return false;
        }
        if speech {
            // Whatever led up to it may be the learner too.
            self.recent.iter_mut().for_each(|m| m.echo = None);
        }
        self.recent.push_back(Moment {
            dt,
            loud: mic > Self::QUIET && mic > Self::MARGIN * self.coupling * playback,
            echo: (!speech && playback > 0.01).then(|| (mic / playback).min(4.0)),
        });
        let mut span: f32 = self.recent.iter().map(|m| m.dt).sum();
        while span > Self::WINDOW + dt / 2.0 {
            let Some(old) = self.recent.pop_front() else {
                break;
            };
            span -= old.dt;
            if let Some(seen) = old.echo {
                self.coupling += (seen - self.coupling) * 0.1;
            }
        }
        let loud: f32 = self.recent.iter().filter(|m| m.loud).map(|m| m.dt).sum();
        if speech && loud >= Self::HOLD - dt / 2.0 {
            self.since = self
                .recent
                .iter()
                .skip_while(|m| !m.loud)
                .map(|m| m.dt)
                .sum();
            self.recent.clear();
            return true;
        }
        false
    }

    /// How many seconds before the interruption the learner was first heard.
    pub fn since(&self) -> f32 {
        self.since
    }
}

/// The level of a stretch of sound: its root mean square.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.032;

    #[test]
    fn echo_alone_never_interrupts() {
        let mut b = BargeIn::default();
        // Laptop speakers: the microphone hears the voice at 60% of its level, and the
        // detector takes most of it for speech.
        for i in 0..900 {
            let play = 0.2 + 0.1 * ((i as f32) * 0.3).sin();
            assert!(!b.step(0.6 * play, play, i % 90 > 40, DT), "step {i}");
        }
        assert!((b.coupling - 0.6).abs() < 0.1, "{}", b.coupling);
    }

    #[test]
    fn talking_over_the_voice_interrupts_after_a_moment() {
        let mut b = BargeIn::default();
        for _ in 0..60 {
            b.step(0.05, 0.2, false, DT);
        }
        // The learner speaks, much louder than the echo (0.05).
        let steps = (0..30).take_while(|_| !b.step(0.4, 0.2, true, DT)).count();
        let took = (steps + 1) as f32 * DT;
        assert!(
            (BargeIn::HOLD - DT..BargeIn::HOLD + 2.0 * DT).contains(&took),
            "{took}"
        );
        assert!((b.since() - took).abs() < DT, "{}", b.since());
    }

    #[test]
    fn a_short_word_interrupts() {
        let mut b = BargeIn::default();
        for _ in 0..60 {
            b.step(0.05, 0.2, false, DT);
        }
        // "Stop!": a third of a second, which the detector knows for speech only at its end.
        let coupling = b.coupling;
        for _ in 0..9 {
            assert!(!b.step(0.4, 0.2, false, DT));
        }
        assert!(b.coupling <= coupling, "not taken for an echo");
        assert!((0..2).any(|_| b.step(0.4, 0.2, true, DT)));
        // A louder echo (the volume went up) is learnt, not waited out for ever.
        let mut b = BargeIn::default();
        for _ in 0..60 {
            b.step(0.002, 0.2, false, DT);
        }
        for _ in 0..200 {
            assert!(!b.step(0.12, 0.2, false, DT));
        }
        assert!((b.coupling - 0.6).abs() < 0.4, "{}", b.coupling);
        assert!(!b.step(0.12, 0.2, true, DT));
    }

    /// What a MacBook's own microphone hears once the video is taken out: the learner is
    /// quiet, the canceller swallows every other syllable, and the detector is late.
    #[test]
    fn a_quiet_voice_with_holes_in_it_interrupts_a_video() {
        let mut b = BargeIn::default();
        for i in 0..200 {
            assert!(!b.step(0.0003, 0.06, i > 150 && i < 155, DT));
        }
        let hit = (0..30).position(|i| {
            let mic = if i % 4 < 2 { 0.008 } else { 0.0005 };
            b.step(mic, 0.06, i > 12, DT)
        });
        assert!(hit.is_some_and(|i| i < 20), "{hit:?}");
        // What it began with is kept.
        assert!(b.since() > 0.35, "{}", b.since());
        // What is left of a loud moment isn't the learner, even if it sounds like speech.
        let mut b = BargeIn::default();
        for i in 0..400 {
            let (mic, play) = if i % 50 < 10 {
                (0.01, 0.2)
            } else {
                (0.0005, 0.05)
            };
            assert!(!b.step(mic, play, i % 50 > 5, DT), "step {i}");
        }
    }

    #[test]
    fn with_headphones_a_normal_voice_interrupts() {
        let mut b = BargeIn::default();
        for _ in 0..90 {
            assert!(!b.step(0.003, 0.3, false, DT));
        }
        assert!(b.coupling < 0.05, "{}", b.coupling);
        assert!((0..20).any(|_| b.step(0.08, 0.3, true, DT)));
    }

    #[test]
    fn a_cough_or_a_quiet_room_does_not_interrupt() {
        let mut b = BargeIn::default();
        for _ in 0..60 {
            b.step(0.01, 0.2, false, DT);
        }
        // Loud for a tenth of a second only.
        for _ in 0..3 {
            assert!(!b.step(0.5, 0.2, true, DT));
        }
        for _ in 0..20 {
            assert!(!b.step(0.01, 0.2, false, DT));
        }
        // Speech too quiet to be anything but noise.
        for _ in 0..40 {
            assert!(!b.step(0.015, 0.2, true, DT));
        }
        // Nothing playing: nothing to interrupt.
        assert!(!(0..40).any(|_| b.step(0.5, 0.0, true, DT)));
    }

    const RATE: u64 = crate::RATE as u64;

    fn speech(gather: &mut Gather, seconds: f32) {
        let n = (seconds * RATE as f32) as usize;
        let start = gather.now;
        gather.hear(&vec![0.5; n]);
        gather.add(Utterance {
            start,
            samples: vec![0.5; n],
        });
    }

    fn quiet(gather: &mut Gather, seconds: f32) {
        gather.hear(&vec![0.01; (seconds * RATE as f32) as usize]);
    }

    #[test]
    fn a_short_pause_joins_and_a_long_one_ends_the_turn() {
        let mut g = Gather::default();
        quiet(&mut g, 1.0);
        speech(&mut g, 1.0);
        quiet(&mut g, 0.5);
        assert_eq!(g.finished(false, 0.7), None);
        speech(&mut g, 0.5);
        assert_eq!(g.finished(true, 0.7), None);
        quiet(&mut g, 0.6);
        assert_eq!(g.finished(false, 0.7), None);
        quiet(&mut g, 0.1);
        // Still speaking as far as the detector can tell: not over.
        assert_eq!(g.finished(true, 0.7), None);
        let turn = g.finished(false, 0.7).unwrap();
        assert_eq!(turn.start, RATE);
        assert_eq!(turn.samples.len() as u64, 2 * RATE);
        // The quiet between is what the microphone really heard.
        assert_eq!(turn.samples[RATE as usize + 100], 0.01);
        assert_eq!(g.finished(false, 0.7), None, "handed over once");
    }

    #[test]
    fn a_turn_put_back_waits_longer_and_grows() {
        let mut g = Gather::default();
        speech(&mut g, 1.0);
        quiet(&mut g, 0.7);
        let turn = g.finished(false, 0.7).unwrap();
        g.open = Some(turn);
        assert_eq!(g.finished(false, 2.8), None);
        quiet(&mut g, 1.0);
        assert_eq!(g.finished(false, 2.8), None);
        speech(&mut g, 1.0);
        quiet(&mut g, 0.7);
        let turn = g.finished(false, 0.7).unwrap();
        assert_eq!(turn.start, 0);
        assert!((turn.samples.len() as f32 / RATE as f32 - 3.7).abs() < 0.01);
    }

    #[test]
    fn mnemos_own_voice_is_cut_off_the_front() {
        let mut g = Gather::default();
        speech(&mut g, 2.0);
        g.forget_before(RATE);
        assert_eq!(g.open.as_ref().unwrap().start, RATE);
        assert_eq!(g.open.as_ref().unwrap().samples.len() as u64, RATE);
        g.forget_before(2 * RATE);
        assert_eq!(g.open, None);
    }

    #[test]
    fn a_very_long_turn_ends_and_old_sound_is_let_go() {
        let mut g = Gather::default();
        for _ in 0..LONGEST_TURN {
            assert_eq!(g.finished(true, 0.7), None);
            speech(&mut g, 1.0);
        }
        assert!(g.finished(true, 0.7).is_some());
        assert!(g.heard.len() <= Gather::KEEP);
        // Asking for sound no longer kept gives silence, not a panic.
        assert_eq!(g.between(0, 2).collect::<Vec<_>>(), vec![0.0, 0.0]);
    }

    #[test]
    fn thinking_gets_more_time() {
        let p = Patience::default();
        let now = Standing::default();
        let asked = Standing { asked: true, ..now };
        let thought = Standing {
            mid_thought: true,
            ..asked
        };
        let over = Standing {
            breaking_in: true,
            ..now
        };
        assert_eq!(p.wait(now), PAUSE);
        assert!(p.wait(asked) > p.wait(now));
        assert!(p.wait(thought) > p.wait(asked));
        assert!(p.wait(over) < p.wait(now));
        // Odd settings stay workable.
        let odd = Patience {
            pause: 0.0,
            after_question: -1.0,
            mid_thought: 99.0,
            breaking_in: 0.0,
        };
        assert_eq!(odd.wait(asked), BREATH);
        assert_eq!(odd.wait(thought), 10.0);
    }

    #[test]
    fn levels_are_root_mean_square() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5, -0.5]) - 0.5).abs() < 1e-6);
    }

    /// With the real detector: a pause inside a thought joins when the app allows it, and
    /// "I'm done" ends the turn at once, even mid-word.
    #[cfg(feature = "speech")]
    #[test]
    fn the_real_detector_waits_and_can_be_told_to_stop() {
        let Ok(dir) = std::env::var("MNEMO_TEST_VOICES") else {
            return;
        };
        let dir = Path::new(&dir);
        let speaker =
            crate::speech::Speaker::load(crate::speech::SpeechVoice::Female1, dir).unwrap();
        let say = |text| {
            let audio = speaker.say(text, "en").unwrap();
            crate::to_whisper_input(&audio.samples, 1, audio.rate)
        };
        let mut sound = say("It turns because the Moon goes round the Earth.");
        // With the quiet around the voice's own words, about two seconds.
        sound.extend(vec![0.0f32; 16_000]);
        sound.extend(say("And the Sun lights one side of it."));
        let model = dir.join(crate::speech::VAD_FILE);
        for (pause, want) in [(PAUSE, 2), (3.0, 1)] {
            let mut turns = Turns::new(&model).unwrap();
            turns.set_pause(pause);
            let mut heard = Vec::new();
            for chunk in sound.chunks(480) {
                heard.extend(turns.accept(chunk));
            }
            heard.extend(turns.accept(&vec![0.0; 64_000]));
            let spans: Vec<_> = heard.iter().map(|u| (u.start, u.end())).collect();
            assert_eq!(
                heard.len(),
                want,
                "pause {pause}: {spans:?} of {}",
                sound.len()
            );
        }
        let mut turns = Turns::new(&model).unwrap();
        assert!(turns.accept(&sound[..24_000]).is_empty());
        assert!(turns.open());
        let turn = turns.finish().expect("the words so far");
        assert_eq!(turn.end(), turns.now(), "up to the last sound");
        assert!(turns.finish().is_none());
        // It goes on hearing after that.
        assert!(turns.accept(&sound[24_000..]).len() <= 1);
        assert!(turns.finish().is_some());
    }

    /// With the real detector in `MNEMO_TEST_VOICES`: a voice saying a sentence, then
    /// silence, is one turn that ends about [`PAUSE`] after the words.
    #[cfg(feature = "speech")]
    #[test]
    fn the_real_detector_hears_a_turn_end() {
        let Ok(dir) = std::env::var("MNEMO_TEST_VOICES") else {
            return;
        };
        let dir = Path::new(&dir);
        let speaker =
            crate::speech::Speaker::load(crate::speech::SpeechVoice::Female1, dir).unwrap();
        let audio = speaker
            .say("How does the camshaft know when to open the valve?", "en")
            .unwrap();
        let speech = crate::to_whisper_input(&audio.samples, 1, audio.rate);
        let mut sound = vec![0.0f32; 8_000];
        sound.extend(&speech);
        sound.extend(vec![0.0f32; 32_000]);
        let mut turns = Turns::new(&dir.join(crate::speech::VAD_FILE)).unwrap();
        let mut heard = Vec::new();
        let mut ended_at = None;
        for chunk in sound.chunks(480) {
            let got = turns.accept(chunk);
            if !got.is_empty() && ended_at.is_none() {
                ended_at = Some(turns.now());
            }
            heard.extend(got);
        }
        assert_eq!(
            heard.len(),
            1,
            "{:?}",
            heard.iter().map(|u| u.samples.len()).collect::<Vec<_>>()
        );
        let u = &heard[0];
        // Voices lead and trail with a little silence of their own.
        let loud = |x: &&f32| x.abs() > 0.02;
        let lead = speech.iter().position(|x| loud(&x)).unwrap_or(0) as u64;
        let trail = speech.iter().rev().position(|x| loud(&x)).unwrap_or(0) as u64;
        let words_end = 8_000 + speech.len() as u64 - trail;
        assert!(
            u.start < 8_000 + lead + 4_000,
            "starts near the words: {}",
            u.start
        );
        let delay = (ended_at.unwrap() - words_end) as f32 / 16_000.0;
        assert!(
            (PAUSE - 0.2..PAUSE + 0.5).contains(&delay),
            "turn ended {delay} s after"
        );
    }
}
