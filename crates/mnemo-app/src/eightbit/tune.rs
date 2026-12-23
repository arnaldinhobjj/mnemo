//! The sound of an 8-bit video: a small looping tune on two square waves, a triangle bass
//! and a noise drum, the way old game consoles made music, with blips on the cuts. The tune
//! is our own, made from the film's title: its key, chords and pattern change with it.

use mnemo_voice::speech::Audio;

/// Samples a second.
pub const RATE: u32 = 44_100;

/// A sound for something that happens on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// The title appears.
    Start,
    /// A new part.
    Cut,
    /// A new caption.
    Blip,
    /// A letter typed.
    Type,
    /// The title comes back.
    End,
}

/// A note's pitch in Hz, `n` semitones from A4.
fn hz(n: i32) -> f32 {
    440.0 * 2f32.powf(n as f32 / 12.0)
}

/// A square wave that is up for `duty` of each turn.
fn square(phase: f32, duty: f32) -> f32 {
    if phase.fract() < duty {
        1.0
    } else {
        -1.0
    }
}

/// A triangle in 16 steps, as those consoles drew it.
fn triangle(phase: f32) -> f32 {
    let p = phase.fract();
    let v = if p < 0.5 {
        4.0 * p - 1.0
    } else {
        3.0 - 4.0 * p
    };
    (v * 8.0).round() / 8.0
}

struct Tape(Vec<f32>);

impl Tape {
    /// A note from `at`, `secs` long, fading out.
    fn note(&mut self, at: f32, secs: f32, freq: f32, gain: f32, wave: impl Fn(f32) -> f32) {
        let from = (at.max(0.0) * RATE as f32) as usize;
        let n = (secs * RATE as f32) as usize;
        let end = (from + n).min(self.0.len());
        for i in from..end {
            let t = (i - from) as f32 / RATE as f32;
            let fade = (1.0 - t / secs).min(t * 400.0).min(1.0);
            self.0[i] += wave(t * freq) * gain * fade;
        }
    }

    /// A short burst of noise.
    fn hit(&mut self, at: f32, secs: f32, gain: f32, hold: usize) {
        let from = (at.max(0.0) * RATE as f32) as usize;
        let n = (secs * RATE as f32) as usize;
        let mut lfsr: u32 = 0x4a35;
        let mut v = 0.0;
        for i in 0..n {
            let Some(s) = self.0.get_mut(from + i) else {
                return;
            };
            if i % hold.max(1) == 0 {
                let bit = (lfsr ^ (lfsr >> 1)) & 1;
                lfsr = (lfsr >> 1) | (bit << 14);
                v = if lfsr & 1 == 1 { 1.0 } else { -1.0 };
            }
            *s += v * gain * (1.0 - i as f32 / n as f32).powi(2);
        }
    }
}

/// Four chords, as semitones from the key, each a root and whether it is minor.
const CHORDS: [[(i32, bool); 4]; 4] = [
    [(0, false), (9, true), (5, false), (7, false)],
    [(0, true), (8, false), (3, false), (10, false)],
    [(0, false), (4, true), (5, false), (2, true)],
    [(0, true), (5, true), (10, false), (3, false)],
];

/// Orders the arpeggio plays a chord's notes in (indices into root, third, fifth, octave).
const PATTERNS: [[usize; 8]; 3] = [
    [0, 1, 2, 3, 2, 1, 2, 1],
    [0, 2, 1, 2, 3, 2, 1, 2],
    [3, 2, 1, 0, 1, 2, 1, 2],
];

/// The soundtrack: the tune (quieter while someone speaks), the cues and the voice.
pub fn mix(secs: f32, seed: u32, cues: &[(f32, Cue)], voices: &[(f32, Audio)]) -> Vec<f32> {
    let len = (secs * RATE as f32) as usize;
    let mut music = Tape(vec![0.0; len]);
    let key = (seed % 7) as i32 - 9;
    let chords = &CHORDS[(seed / 7 % 4) as usize];
    let pattern = &PATTERNS[(seed / 28 % 3) as usize];
    // An eighth note at 108 to 126 beats a minute.
    let step = 30.0 / (108.0 + (seed / 84 % 4) as f32 * 6.0);
    let bar = step * 8.0;
    for b in 0..(secs / bar).ceil() as usize {
        let (root, minor) = chords[b % 4];
        let third = if minor { 3 } else { 4 };
        let notes = [0, third, 7, 12].map(|n| hz(key + root + n));
        let at = b as f32 * bar;
        for (i, &p) in pattern.iter().enumerate() {
            let t = at + i as f32 * step;
            music.note(t, step * 0.95, notes[p], 0.10, |p| square(p, 0.25));
            // A soft echo, half a step later.
            music.note(t + step * 0.5, step * 0.7, notes[p], 0.03, |p| {
                square(p, 0.5)
            });
            if b >= 1 {
                music.hit(t, 0.03, if i % 2 == 0 { 0.05 } else { 0.025 }, 2);
            }
        }
        for i in [0.0, 3.0, 4.0, 6.0] {
            music.note(
                at + i * step,
                step * 1.6,
                hz(key + root - 24),
                0.22,
                triangle,
            );
        }
        if b >= 1 {
            music.hit(at + step * 2.0, 0.12, 0.09, 8);
            music.hit(at + step * 6.0, 0.12, 0.09, 8);
        }
    }
    // Quieter under speech, easing in and out.
    let mut speaking = vec![false; len];
    for (at, a) in voices {
        let from = (at * RATE as f32) as usize;
        let to = from + (a.seconds() * RATE as f32) as usize;
        speaking[from.min(len)..to.min(len)].fill(true);
    }
    let mut out = Tape(music.0);
    let fade = (0.8 * RATE as f32) as usize;
    let mut gain = 1.0f32;
    for (i, s) in out.0.iter_mut().enumerate() {
        let want = if speaking[i] { 0.3 } else { 1.0 };
        gain += (want - gain) * 0.0002;
        *s *= gain * ((len - i) as f32 / fade as f32).min(1.0);
    }
    for &(at, cue) in cues {
        match cue {
            Cue::Start | Cue::End => {
                for (i, n) in [0, 4, 7, 12].into_iter().enumerate() {
                    let t = at + i as f32 * 0.07;
                    out.note(t, 0.16, hz(key + 12 + n), 0.12, |p| square(p, 0.5));
                }
            }
            Cue::Cut => {
                out.note(at, 0.07, hz(key + 7), 0.13, |p| square(p, 0.5));
                out.note(at + 0.06, 0.14, hz(key + 19), 0.13, |p| square(p, 0.5));
            }
            Cue::Blip => out.note(at, 0.06, hz(key + 24), 0.05, |p| square(p, 0.5)),
            Cue::Type => out.note(at, 0.02, hz(key + 28), 0.05, |p| square(p, 0.5)),
        }
    }
    for (at, a) in voices {
        let from = (at * RATE as f32) as usize;
        let ratio = a.rate as f32 / RATE as f32;
        let n = (a.samples.len() as f32 / ratio) as usize;
        for i in 0..n.min(len.saturating_sub(from)) {
            let x = i as f32 * ratio;
            let k = x as usize;
            let next = a.samples.get(k + 1).copied().unwrap_or(0.0);
            let here = a.samples.get(k).copied().unwrap_or(0.0);
            out.0[from + i] += here + (next - here) * x.fract();
        }
    }
    for s in &mut out.0 {
        // Louder peaks are rounded off rather than clipped.
        *s = s.tanh();
    }
    out.0
}

/// `samples` as a 16-bit mono WAV file.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loud(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn the_tune_steps_back_for_the_voice() {
        // A silent "voice" from 4 to 8 s shows the music's own level.
        let quiet = Audio {
            samples: vec![0.0; 64_000],
            rate: 16_000,
        };
        let s = mix(12.0, 5, &[], &[(4.0, quiet)]);
        assert_eq!(s.len(), 12 * RATE as usize);
        assert!(s.iter().all(|v| v.abs() <= 1.0));
        let r = RATE as usize;
        assert!(loud(&s[5 * r..8 * r]) < loud(&s[2 * r..4 * r]) * 0.5);
        assert!(loud(&s[s.len() - r / 20..]) < 0.02, "fades out");
    }

    #[test]
    fn different_films_get_different_tunes() {
        assert_ne!(mix(3.0, 1, &[], &[]), mix(3.0, 9, &[], &[]));
        assert_eq!(&wav(&[0.0; 10])[..4], b"RIFF");
        assert_eq!(wav(&[0.0; 10]).len(), 64);
    }
}
