//! Taking Mnemo's own sound out of what the microphone hears, so a spoken conversation
//! works through a laptop's speakers: the learner can talk over Mnemo (or over a video) in
//! an ordinary voice, and Mnemo doesn't answer itself.
//!
//! Everything the app plays during a conversation goes past [`Speakers`] on its way out
//! (each output stream has a [`Tap`]). The listener takes the same stretch of it from
//! [`Speakers::listen`] as it takes from the microphone and gives both to [`Echo`], which
//! runs WebRTC's echo canceller (AEC3, the one browsers use for calls) through `sonora`, a
//! port to Rust. All of it stays on this computer.
//!
//! The canceller works out by itself how late and how loud the sound comes back, but the
//! two sides must keep step: [`Resampler`] never loses a fraction of a sample, and a queue
//! that gets ahead (a stream that started earlier) is cut back to [`CUSHION`].

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use sonora::config::EchoCanceller;
use sonora::{AudioProcessing, Config, StreamConfig};
use sonora_aec3::config::EchoCanceller3Config;

use crate::RATE;

/// The canceller works on 10 ms at a time.
const FRAME: usize = RATE as usize / 100;

/// Played sound kept back, so that a late callback doesn't leave a hole: 20 ms.
const CUSHION: usize = 2 * FRAME;

/// How much later the microphone is taken than it could be: an echo must never reach the
/// canceller before the sound that made it.
const HOLD_BACK: usize = 3 * FRAME;

/// Played sound nobody took is let go after this long.
const KEEP: usize = 30 * RATE as usize;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Brings a stream of mono sound to 16 kHz piece by piece, keeping the fraction of a
/// sample left over between two pieces (dropping it makes the stream drift).
#[derive(Debug, Clone)]
pub struct Resampler {
    /// Input samples for each output sample.
    step: f64,
    waiting: Vec<f32>,
    /// Where the next output sample starts, in `waiting`.
    at: f64,
}

impl Resampler {
    pub fn new(from: u32) -> Resampler {
        Resampler {
            step: from.max(1) as f64 / RATE as f64,
            waiting: Vec::new(),
            at: 0.0,
        }
    }

    pub fn push(&mut self, mono: impl IntoIterator<Item = f32>) -> Vec<f32> {
        self.waiting.extend(mono);
        if self.step == 1.0 {
            return std::mem::take(&mut self.waiting);
        }
        let mut out = Vec::with_capacity((self.waiting.len() as f64 / self.step) as usize + 1);
        loop {
            let a = self.at.floor() as usize;
            if self.step > 1.0 {
                // The average of the samples it stands for: a simple low-pass.
                let b = (self.at + self.step).ceil() as usize;
                if b > self.waiting.len() {
                    break;
                }
                out.push(self.waiting[a..b].iter().sum::<f32>() / (b - a) as f32);
            } else {
                if a + 1 >= self.waiting.len() {
                    break;
                }
                let t = (self.at - a as f64) as f32;
                out.push(self.waiting[a] * (1.0 - t) + self.waiting[a + 1] * t);
            }
            self.at += self.step;
        }
        let used = (self.at.floor() as usize).min(self.waiting.len());
        self.waiting.drain(..used);
        self.at -= used as f64;
        out
    }
}

/// Everything the app plays, for whoever needs to know it.
#[derive(Default)]
pub struct Speakers {
    ears: Mutex<Vec<Weak<Ear>>>,
    /// Numbers for the taps.
    next: AtomicU64,
}

#[derive(Default)]
struct Ear {
    /// What each tap played and nobody took yet, 16 kHz mono.
    queues: Mutex<Vec<(u64, VecDeque<f32>)>>,
}

impl Speakers {
    /// This computer's speakers, which every sound of the app goes to.
    pub fn shared() -> Arc<Speakers> {
        static ALL: OnceLock<Arc<Speakers>> = OnceLock::new();
        ALL.get_or_init(Arc::default).clone()
    }

    /// For one output stream: give it every buffer the stream plays, silence too.
    pub fn tap(self: &Arc<Speakers>, rate: u32, channels: u16) -> Tap {
        Tap {
            id: self.next.fetch_add(1, Ordering::Relaxed),
            speakers: self.clone(),
            channels: channels.max(1) as usize,
            resampler: Resampler::new(rate),
        }
    }

    /// Hears what is played from now on.
    pub fn listen(&self) -> Listener {
        let ear = Arc::new(Ear::default());
        lock(&self.ears).push(Arc::downgrade(&ear));
        Listener { ear }
    }
}

/// One output stream's way of telling [`Speakers`] what it plays.
pub struct Tap {
    id: u64,
    speakers: Arc<Speakers>,
    channels: usize,
    resampler: Resampler,
}

impl Tap {
    /// The stream plays `samples` (interleaved).
    pub fn played(&mut self, samples: &[f32]) {
        let mut ears = lock(&self.speakers.ears);
        if ears.is_empty() {
            return;
        }
        ears.retain(|e| e.strong_count() > 0);
        let n = self.channels;
        let sound = self.resampler.push(
            samples
                .chunks_exact(n)
                .map(|f| f.iter().sum::<f32>() / n as f32),
        );
        for ear in ears.iter().filter_map(Weak::upgrade) {
            let mut queues = lock(&ear.queues);
            let at = match queues.iter().position(|(id, _)| *id == self.id) {
                Some(i) => i,
                None => {
                    queues.push((self.id, VecDeque::new()));
                    queues.len() - 1
                }
            };
            let q = &mut queues[at].1;
            q.extend(&sound);
            let extra = q.len().saturating_sub(KEEP);
            q.drain(..extra);
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        for ear in lock(&self.speakers.ears).iter().filter_map(Weak::upgrade) {
            lock(&ear.queues).retain(|(id, _)| *id != self.id);
        }
    }
}

/// Takes what the speakers played, in step with a microphone.
pub struct Listener {
    ear: Arc<Ear>,
}

impl Listener {
    /// The next `n` samples of everything played, mixed; silence where there was none.
    pub fn take(&self, n: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; n];
        for (_, q) in lock(&self.ear.queues).iter_mut() {
            // Started before the microphone did: only the newest goes with it.
            let ahead = q.len().saturating_sub(n + CUSHION);
            q.drain(..ahead);
            let have = n.min(q.len());
            for (o, s) in out.iter_mut().zip(q.drain(..have)) {
                *o += s;
            }
        }
        out
    }
}

/// The echo canceller over a running microphone.
pub struct Echo {
    apm: AudioProcessing,
    mic: VecDeque<f32>,
    played: VecDeque<f32>,
}

impl Default for Echo {
    fn default() -> Self {
        Echo::new()
    }
}

impl Echo {
    pub fn new() -> Echo {
        let one = StreamConfig::new(RATE, 1);
        let config = Config {
            echo_canceller: Some(EchoCanceller::default()),
            ..Config::default()
        };
        // As it comes, it silences whatever might be echo, which is most of a short "stop
        // the video" said over one. A little echo left is better: [`BargeIn`] and the
        // speech detector tell it from the learner.
        //
        // [`BargeIn`]: crate::listen::BargeIn
        let mut tuning = EchoCanceller3Config::default();
        let gentle = &mut tuning.suppressor.normal_tuning;
        gentle.mask_lf.enr_transparent = 1.09;
        gentle.mask_lf.enr_suppress = 1.5;
        gentle.mask_hf.enr_transparent = 0.5;
        gentle.mask_hf.enr_suppress = 1.0;
        Echo {
            apm: AudioProcessing::builder()
                .config(config)
                .echo_canceller3_config(tuning)
                .capture_config(one)
                .render_config(one)
                .build(),
            mic: vec![0.0; HOLD_BACK].into(),
            played: VecDeque::new(),
        }
    }

    /// `mic` without the echo of `played`: as much of each as was heard and played since
    /// the last call, 16 kHz mono. What comes back is up to 10 ms short, which comes with
    /// the next call.
    pub fn clean(&mut self, mic: &[f32], played: &[f32]) -> Vec<f32> {
        self.mic.extend(mic);
        self.played.extend(played);
        let mut out = Vec::with_capacity(mic.len() + FRAME);
        let mut unused = [0.0f32; FRAME];
        while self.mic.len() >= HOLD_BACK + FRAME {
            let far: Vec<f32> = (0..FRAME)
                .map(|_| self.played.pop_front().unwrap_or(0.0))
                .collect();
            let near: Vec<f32> = self.mic.drain(..FRAME).collect();
            let mut clean = [0.0f32; FRAME];
            let done = self
                .apm
                .process_render_f32(&[&far], &mut [&mut unused])
                .and_then(|()| self.apm.process_capture_f32(&[&near], &mut [&mut clean]));
            // It only refuses odd formats; then the sound goes on as it is.
            match done {
                Ok(()) => out.extend(clean),
                Err(_) => out.extend(near),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listen::rms;

    /// Something like speech: noise in bursts, about four a second.
    fn babble(n: usize, seed: u32, level: f32) -> Vec<f32> {
        let mut x = seed;
        let mut low = 0.0f32;
        (0..n)
            .map(|i| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let white = (x >> 8) as f32 / (1 << 23) as f32 - 1.0;
                low += (white - low) * 0.4;
                let t = i as f32 / RATE as f32;
                low * level * (t * 12.5).sin().max(0.0)
            })
            .collect()
    }

    /// `sound` as the microphone gets it back: late, quieter and off the walls.
    fn room(sound: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0f32; sound.len()];
        for (late, share) in [(640, 0.4), (900, 0.2), (1700, 0.1), (2600, 0.05)] {
            for i in late..sound.len() {
                out[i] += sound[i - late] * share;
            }
        }
        out
    }

    #[test]
    fn the_echo_goes_and_the_learner_stays() {
        let n = 12 * RATE as usize;
        let played = babble(n, 1, 0.6);
        let echo = room(&played);
        // From 8 s on the learner talks too, about as loud as the echo.
        let mut mic = echo.clone();
        let learner = babble(n, 77, 0.3);
        for i in 8 * RATE as usize..n {
            mic[i] += learner[i];
        }
        let mut e = Echo::new();
        let mut out = Vec::new();
        for (m, p) in mic.chunks(480).zip(played.chunks(480)) {
            out.extend(e.clean(m, p));
        }
        let s = RATE as usize;
        let before = rms(&echo[4 * s..8 * s]);
        let after = rms(&out[4 * s..8 * s]);
        assert!(after < before / 10.0, "echo {before} is still {after}");
        let heard = rms(&out[9 * s..11 * s]);
        let said = rms(&learner[9 * s..11 * s]);
        assert!(
            heard > said * 0.3,
            "the learner's {said} came out as {heard}"
        );
    }

    #[test]
    fn without_playback_the_voice_comes_through_as_it_was() {
        let voice = babble(4 * RATE as usize, 5, 0.3);
        let mut e = Echo::new();
        let mut out = Vec::new();
        for m in voice.chunks(500) {
            out.extend(e.clean(m, &vec![0.0; m.len()]));
        }
        assert!(voice.len() - out.len() < HOLD_BACK + FRAME);
        let (a, b) = (rms(&voice), rms(&out));
        assert!((a - b).abs() < a * 0.25, "{a} {b}");
    }

    #[test]
    fn resampling_in_pieces_keeps_time() {
        for rate in [8_000u32, 16_000, 22_050, 44_100, 48_000] {
            let mut r = Resampler::new(rate);
            let mut got = 0;
            // Ten seconds in uneven pieces.
            let mut left = 10 * rate as usize;
            let mut k = 0;
            while left > 0 {
                let n = (311 + 97 * (k % 5)).min(left);
                got += r.push(vec![0.5; n]).len();
                left -= n;
                k += 1;
            }
            assert!(got.abs_diff(160_000) <= 2, "{rate}: {got}");
        }
    }

    #[test]
    fn a_listener_mixes_streams_and_drops_what_came_before_it() {
        let speakers = Arc::new(Speakers::default());
        let mut voice = speakers.tap(RATE, 1);
        voice.played(&[0.9; 400]);
        let ear = speakers.listen();
        let mut video = speakers.tap(RATE, 2);
        voice.played(&[0.25; 320]);
        video.played(&[0.5, 0.0].repeat(160));
        let got = ear.take(320);
        assert_eq!(got[0], 0.5);
        assert_eq!(got[319], 0.25);
        assert_eq!(ear.take(2), [0.0, 0.0]);
        // One that ran on while nobody took anything is cut back.
        voice.played(&[0.1; 5_000]);
        voice.played(&[0.2; 480]);
        assert_eq!(ear.take(160), vec![0.2; 160]);
        drop(video);
        drop(ear);
        voice.played(&[0.1; 10]);
        assert!(lock(&speakers.ears).is_empty());
    }
}
