//! Explainer videos Mnemo draws itself, in 8-bit pixel art, for free.
//!
//! A [`Film`] (see `mnemo_core::video`) is one to four parts, each a heading over a scene in
//! the language of [`crate::scenes`], then a recap. This module turns it into pictures and
//! sound: a 320 × 180 grid of square pixels in a small fixed palette on a starry night, a
//! big yellow title with a hard shadow, capital-letter captions, flat colours, hard cuts
//! between parts, a recap that types itself out, the title once more at the end, and a small
//! synthesised tune ([`tune`]). Mnemo the pixel dragon stands beside the picture and talks.
//!
//! Every frame is a pure function of the time, so a film is the same each time it is made.
//! `video_jobs::spawn_film` hands the frames and the sound to ffmpeg.

pub mod font;
pub mod tune;

use iced::Color;
use mnemo_core::video::Film;
use mnemo_voice::speech::Audio;

use crate::animations::{Geom, Paint, Shape};
use crate::mascot::{self, Mood};
use crate::pixel;
use crate::scenes::Scene;
use font::Font;

/// The grid, in pixels.
pub const W: i32 = 320;
pub const H: i32 = 180;
/// Video pixels to one grid pixel: 1280 × 720.
pub const SCALE: i32 = 4;
/// Frames a second in the file.
pub const FPS: u32 = 30;
/// New drawings of the picture a second (captions and stars go at [`FPS`]).
const DRAWN: f32 = 15.0;

/// The picture's place: a scene's 320 × 200 box on 200 × 125 pixels.
const PIC_W: i32 = 200;
const PIC_H: i32 = 125;
const PIC_X: i32 = 88;
const PIC_Y: i32 = 17;
/// Scene units to a pixel.
const UNIT: f32 = 320.0 / PIC_W as f32;
/// The middle of the picture, where headings and the recap are centred.
const MID: i32 = PIC_X + PIC_W / 2;
const CAPTION_WIDTH: i32 = 304;
const RECAP_WIDTH: i32 = 220;

type Rgb = [u8; 3];

const NIGHT: Rgb = [0x07, 0x09, 0x1c];
const WHITE: Rgb = [0xff, 0xf1, 0xe8];
const YELLOW: Rgb = [0xff, 0xdd, 0x20];
const ORANGE: Rgb = [0xff, 0xa3, 0x00];
const GREEN: Rgb = [0x00, 0xc8, 0x40];
const PLUM: Rgb = [0x7e, 0x25, 0x53];
const RIM: Rgb = [0x8f, 0xa6, 0xe8];

/// Every colour the picture may use: few and flat, so it looks like an old screen.
const PALETTE: [Rgb; 30] = [
    NIGHT,
    [0x1d, 0x2b, 0x53],
    [0x10, 0x26, 0x66],
    PLUM,
    [0x00, 0x87, 0x51],
    [0xab, 0x52, 0x36],
    [0x74, 0x2f, 0x29],
    [0x5f, 0x57, 0x4f],
    [0x83, 0x76, 0x9c],
    [0xc2, 0xc3, 0xc7],
    WHITE,
    [0xff, 0x00, 0x4d],
    [0xbe, 0x12, 0x50],
    [0xff, 0x6c, 0x24],
    ORANGE,
    YELLOW,
    [0xf3, 0xef, 0x7d],
    GREEN,
    [0xa8, 0xe7, 0x2e],
    [0x00, 0xb5, 0x9c],
    [0x12, 0x53, 0x59],
    [0x29, 0xad, 0xff],
    [0x06, 0x5a, 0xb5],
    [0x8f, 0xdc, 0xff],
    [0x75, 0x46, 0xc8],
    [0x42, 0x21, 0x36],
    [0xb9, 0x8b, 0xf0],
    [0xff, 0x77, 0xa8],
    [0xff, 0xcc, 0xaa],
    [0x3a, 0x3f, 0x63],
];

/// The palette colour nearest to `c`.
fn snap(c: Color) -> Rgb {
    // The scenes' colours are softer than an old screen's: deepen them first.
    let grey = (c.r + c.g + c.b) / 3.0;
    let v = [c.r, c.g, c.b].map(|v| ((grey + (v - grey) * 1.35) * 255.0).clamp(0.0, 255.0));
    let far = |p: &Rgb| -> f32 {
        let d = |i: usize| v[i] - f32::from(p[i]);
        // Eyes weigh green most and blue least; how much depends on how red it is.
        let r = (v[0] + f32::from(p[0])) / 510.0;
        (2.0 + r) * d(0).powi(2) + 4.0 * d(1).powi(2) + (3.0 - r) * d(2).powi(2)
    };
    *PALETTE
        .iter()
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap_or(&NIGHT)
}

/// One frame, top row first, three bytes a pixel.
#[derive(Clone, PartialEq)]
pub struct Frame {
    px: Vec<Rgb>,
}

impl Frame {
    fn night() -> Frame {
        Frame {
            px: vec![NIGHT; (W * H) as usize],
        }
    }

    fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if (0..W).contains(&x) && (0..H).contains(&y) {
            self.px[(y * W + x) as usize] = c;
        }
    }

    pub fn at(&self, x: i32, y: i32) -> [u8; 3] {
        self.px[(y * W + x) as usize]
    }

    /// The bytes ffmpeg reads as `rgb24`, one pixel a grid pixel.
    pub fn bytes(&self) -> Vec<u8> {
        self.px.iter().flatten().copied().collect()
    }

    /// `text` in `font`, each of its pixels `scale` wide, with a dark edge so it reads over
    /// anything.
    fn text(&mut self, font: Font, x: i32, y: i32, text: &str, c: Rgb, scale: i32) {
        let mut dots = Vec::new();
        font.draw(text, |dx, dy| dots.push((x + dx * scale, y + dy * scale)));
        for &(dx, dy) in &dots {
            for ex in -1..=scale {
                for ey in -1..=scale {
                    self.put(dx + ex, dy + ey, NIGHT);
                }
            }
        }
        for &(dx, dy) in &dots {
            for ex in 0..scale {
                for ey in 0..scale {
                    self.put(dx + ex, dy + ey, c);
                }
            }
        }
    }

    /// Clears the sky behind `text` at (`x`, `y`): a star touching a letter looks like dirt.
    fn clear(&mut self, font: Font, x: i32, y: i32, text: &str, scale: i32) {
        for dy in -3..font.height() * scale + 3 {
            for dx in -12..font.measure(text) * scale + 12 {
                self.put(x + dx, y + dy, NIGHT);
            }
        }
    }

    /// Lines centred on `mid`, `pitch` apart, from `y` down.
    fn lines(&mut self, font: Font, mid: i32, y: i32, pitch: i32, lines: &[String], c: Rgb) {
        for (i, l) in lines.iter().enumerate() {
            let x = mid - font.measure(l) / 2;
            self.clear(font, x, y + i as i32 * pitch, l, 1);
        }
        for (i, l) in lines.iter().enumerate() {
            let x = mid - font.measure(l) / 2;
            self.text(font, x, y + i as i32 * pitch, l, c, 1);
        }
    }
}

/// What is on screen for a stretch of the film.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Show {
    /// The title over the first part's picture.
    Title,
    /// Beat `beat` of part `part`.
    Beat {
        part: usize,
        beat: usize,
    },
    Recap,
}

/// A stretch of the film.
#[derive(Debug, Clone)]
struct Shot {
    show: Show,
    start: f32,
    secs: f32,
    /// How loud the voice is, ten times a second (0 to 1): moves the dragon's jaw.
    levels: Vec<f32>,
}

/// A part ready to draw: its scene, timed to what is said.
struct Drawn {
    heading: String,
    scene: Scene,
    /// Which font each beat's labels fit in.
    fonts: Vec<Font>,
}

/// A film ready to draw.
pub struct Reel {
    title: Vec<String>,
    parts: Vec<Drawn>,
    recap: Vec<(Vec<String>, Rgb)>,
    shots: Vec<Shot>,
    voices: Vec<(f32, Audio)>,
    seed: u32,
}

/// How long the title stays up at least, and again at the end.
const TITLE_SECS: f32 = 2.4;
const FINALE_SECS: f32 = 2.2;
/// Letters the recap types a second.
const TYPING: f32 = 20.0;
/// The breath after a spoken line.
const BREATH: f32 = 0.45;

/// Time enough to read `text`, when nobody says it.
fn reading(text: &str) -> f32 {
    (1.3 + text.split_whitespace().count() as f32 * 0.32).clamp(2.6, 8.0)
}

/// `drawing` with the time of each of its beats set.
fn timed(drawing: &str, secs: &[f32]) -> String {
    let mut secs = secs.iter();
    let mut out = String::new();
    for line in drawing.lines() {
        let is_beat = line.to_lowercase().starts_with("beat");
        match line
            .split_once(':')
            .filter(|(_, c)| is_beat && !c.trim().is_empty())
        {
            Some((_, caption)) => match secs.next() {
                Some(s) => out.push_str(&format!("beat {s:.2}:{caption}")),
                // Past the most beats a scene has: the scene leaves it out too.
                None => out.push_str(line),
            },
            None => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// The loudness of `a` ten times a second, its loudest moment being 1.
fn levels(a: &Audio) -> Vec<f32> {
    let step = (a.rate as usize / 10).max(1);
    let rms: Vec<f32> = a
        .samples
        .chunks(step)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let top = rms.iter().copied().fold(0.001, f32::max);
    rms.iter().map(|r| r / top).collect()
}

/// A mouth that chatters while a caption that nobody speaks would be said.
fn chatter(secs: f32) -> Vec<f32> {
    (0..(secs * 6.5) as usize)
        .map(|i| [0.7, 0.15, 0.9, 0.4, 0.0, 0.8, 0.3][i % 7])
        .collect()
}

impl Reel {
    /// Times `film` to its words. `say` speaks a line, or gives `None` for a film with
    /// captions and music only; `progress` hears how far along that is (0 to 1).
    pub fn new(
        title: &str,
        film: &Film,
        mut say: impl FnMut(&str) -> Option<Audio>,
        mut progress: impl FnMut(f32),
    ) -> Option<Reel> {
        let scenes: Vec<(&str, &str, Scene)> = film
            .parts
            .iter()
            .filter_map(|p| {
                Some((
                    p.heading.as_str(),
                    p.drawing.as_str(),
                    Scene::parse(&p.drawing)?,
                ))
            })
            .collect();
        if scenes.is_empty() {
            return None;
        }
        let lines = 2.0 + scenes.iter().map(|(_, _, s)| s.beats()).sum::<usize>() as f32;
        let mut said = 0.0;
        let mut at = 0.0;
        let mut shots = Vec::new();
        let mut voices = Vec::new();
        let mut shoot = |show: Show, text: &str, least: f32| -> f32 {
            let voice = say(text).filter(|a| a.seconds() > 0.1);
            said += 1.0;
            progress(said / lines);
            let (secs, levels) = match &voice {
                Some(a) => ((a.seconds() + BREATH).max(least), levels(a)),
                None => {
                    let s = reading(text).max(least);
                    (s, chatter(s))
                }
            };
            if let Some(a) = voice {
                voices.push((at + 0.1, a));
            }
            shots.push(Shot {
                show,
                start: at,
                secs,
                levels,
            });
            at += secs;
            secs
        };
        shoot(Show::Title, title, TITLE_SECS);
        let mut parts = Vec::new();
        for (part, (heading, drawing, scene)) in scenes.iter().enumerate() {
            let secs: Vec<f32> = (0..scene.beats())
                .map(|beat| shoot(Show::Beat { part, beat }, scene.caption_at_beat(beat), 2.2))
                .collect();
            let scene = Scene::parse(&timed(drawing, &secs))?;
            parts.push(Drawn {
                heading: if heading.is_empty() {
                    scene.title.clone()
                } else {
                    heading.to_string()
                },
                fonts: (0..scene.beats()).map(|k| label_font(&scene, k)).collect(),
                scene,
            });
        }
        let typed: usize = film.recap.iter().map(|l| l.chars().count()).sum();
        if !film.recap.is_empty() {
            shoot(
                Show::Recap,
                &film.recap.join(" "),
                typed as f32 / TYPING + 1.0,
            );
        }
        // The title comes back for the last moments.
        if let Some(last) = shots.last_mut() {
            last.secs += FINALE_SECS;
        }
        let colours = [WHITE, YELLOW, GREEN];
        Some(Reel {
            title: font::balance(title, Font::Big, 110)
                .into_iter()
                .take(2)
                .collect(),
            parts,
            recap: film
                .recap
                .iter()
                .zip(colours)
                .map(|(l, c)| (font::balance(l, Font::Big, RECAP_WIDTH), c))
                .collect(),
            shots,
            voices,
            seed: title
                .bytes()
                .fold(17u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())),
        })
    }

    pub fn seconds(&self) -> f32 {
        self.shots.last().map_or(0.0, |s| s.start + s.secs)
    }

    pub fn frames(&self) -> usize {
        (self.seconds() * FPS as f32).ceil() as usize
    }

    /// Whether anyone speaks in it.
    pub fn spoken(&self) -> bool {
        !self.voices.is_empty()
    }

    /// The whole soundtrack: the tune, the blips on cuts and typing, and the voice.
    pub fn sound(&self) -> Vec<f32> {
        let mut cues = Vec::new();
        for s in &self.shots {
            match s.show {
                Show::Title => cues.push((s.start, tune::Cue::Start)),
                Show::Beat { beat: 0, .. } => cues.push((s.start, tune::Cue::Cut)),
                Show::Beat { .. } => cues.push((s.start, tune::Cue::Blip)),
                Show::Recap => {
                    cues.push((s.start, tune::Cue::Cut));
                    let letters: usize = self
                        .recap
                        .iter()
                        .flat_map(|(l, _)| l)
                        .map(|l| l.chars().count())
                        .sum();
                    cues.extend(
                        (0..letters / 2)
                            .map(|i| (s.start + i as f32 * 2.0 / TYPING, tune::Cue::Type)),
                    );
                }
            }
        }
        cues.push((self.seconds() - FINALE_SECS, tune::Cue::End));
        tune::mix(self.seconds(), self.seed, &cues, &self.voices)
    }

    /// The frame `t` seconds in.
    pub fn frame(&self, t: f32) -> Frame {
        let mut f = Frame::night();
        stars(&mut f, t);
        let i = self
            .shots
            .iter()
            .rposition(|s| s.start <= t)
            .unwrap_or_default();
        let shot = &self.shots[i];
        let on = t - shot.start;
        let finale = t > self.seconds() - FINALE_SECS;
        let level = shot
            .levels
            .get(((on - 0.1).max(0.0) * 10.0) as usize)
            .copied()
            .unwrap_or(0.0);
        let mood = match shot.show {
            _ if finale => Mood::Pleased,
            Show::Title => Mood::Pleased,
            Show::Beat { beat: 0, .. } | Show::Recap => Mood::Speaking,
            Show::Beat { .. } => Mood::Pointing,
        };
        match shot.show {
            Show::Title => {
                self.picture(&mut f, 0, 0, on, 22);
                self.title(&mut f);
            }
            Show::Beat { part, beat } => {
                self.picture(&mut f, part, beat, on, 0);
                let p = &self.parts[part];
                if finale {
                    self.title(&mut f);
                } else {
                    f.lines(
                        Font::Big,
                        MID,
                        5,
                        9,
                        std::slice::from_ref(&p.heading),
                        WHITE,
                    );
                }
                let lines = font::balance(p.scene.caption_at_beat(beat), Font::Big, CAPTION_WIDTH);
                let lines = &lines[..lines.len().min(3)];
                let top = 161 - lines.len() as i32 * 10 / 2;
                f.lines(Font::Big, W / 2, top, 10, lines, WHITE);
            }
            Show::Recap => {
                if finale {
                    self.title(&mut f);
                } else {
                    f.lines(Font::Big, MID, 24, 9, &["REMEMBER".to_string()], RIM);
                }
                self.recap(&mut f, ((on - 0.1).max(0.0) * TYPING) as usize);
            }
        }
        dragon(&mut f, mood, t, level);
        f
    }

    /// The title: twice the size, yellow, with a hard plum shadow.
    fn title(&self, f: &mut Frame) {
        for (i, l) in self.title.iter().enumerate() {
            let x = MID - Font::Big.measure(l);
            let y = 6 + i as i32 * 17;
            let mut dots = Vec::new();
            Font::Big.draw(l, |dx, dy| dots.push((x + dx * 2, y + dy * 2)));
            for (by, c) in [(1, PLUM), (0, YELLOW)] {
                for &(dx, dy) in &dots {
                    for (ex, ey) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        f.put(dx + ex + by, dy + ey + by, c);
                    }
                }
            }
        }
    }

    /// The recap with its first `typed` letters written.
    fn recap(&self, f: &mut Frame, mut typed: usize) {
        let mut y = 50;
        for (lines, c) in &self.recap {
            for l in lines {
                let shown: String = l.chars().take(typed).collect();
                typed -= shown.chars().count();
                let x = MID - Font::Big.measure(l) / 2;
                f.clear(Font::Big, x, y, &shown, 1);
                f.text(Font::Big, x, y, &shown, *c, 1);
                y += 11;
            }
            y += 11;
        }
    }

    /// Part `part`'s picture, `on` seconds into beat `beat`, `down` pixels lower than usual.
    fn picture(&self, f: &mut Frame, part: usize, beat: usize, on: f32, down: i32) {
        let p = &self.parts[part];
        let (start, end) = p.scene.beat_span(beat);
        let on = (on * DRAWN).floor() / DRAWN;
        // A line longer than the longest beat holds the picture where it ended.
        let t = if start + on < end - 0.02 {
            start + on
        } else {
            p.scene.hold(beat, on)
        };
        let (shapes, words) = part_words(p.scene.draw_things(t));
        let at = |x: f32, y: f32| {
            (
                PIC_X + (x / UNIT).round() as i32,
                PIC_Y + down + (y / UNIT).round() as i32,
            )
        };
        for s in pixel::cut_out(&shapes, 0, 0, PIC_W as usize) {
            let Shape::Path {
                geom: Geom::Rect { x, y, w, h, .. },
                color,
                ..
            } = s
            else {
                continue;
            };
            let c = snap(color);
            let ((x0, y0), (x1, y1)) = (at(x, y), at(x + w, y + h));
            for y in y0..y1.min(PIC_Y + down + PIC_H) {
                for x in x0..x1 {
                    f.put(x, y, c);
                }
            }
        }
        for w in &words {
            let (x, y) = at(w.at.0, w.at.1);
            let (font, lines) = w.set(p.fonts[beat]);
            let pitch = font.height() + 2;
            let tall = lines.len() as i32 * pitch - 2;
            for (i, l) in lines.iter().enumerate() {
                let wide = font.measure(l);
                let x = (x - wide / 2).clamp(PIC_X - 12, (W - 3 - wide).max(0));
                let y = y - tall / 2 + i as i32 * pitch;
                let c = snap(w.color);
                if w.room.is_some() {
                    // On a box: no dark edge, the box is the background.
                    font.draw(l, |dx, dy| f.put(x + dx, y + dy, c));
                } else {
                    f.text(font, x, y, l, c, 1);
                }
            }
        }
    }
}

/// Words in a picture: a name tag, the text on a box, or text on its own.
struct Words {
    text: String,
    at: (f32, f32),
    color: Color,
    /// The box they are written on, in pixels.
    room: Option<(i32, i32)>,
    /// A thing's name rather than text on its own.
    tag: bool,
}

impl Words {
    /// The font and the lines they are set in, name tags in `tags`.
    fn set(&self, tags: Font) -> (Font, Vec<String>) {
        if self.tag {
            return (tags, vec![self.text.clone()]);
        }
        let (w, h) = self.room.unwrap_or((120, 40));
        for font in [Font::Big, Font::Small] {
            let lines = font::wrap(&self.text, font, w);
            let fits = lines.iter().all(|l| font.measure(l) <= w)
                && lines.len() as i32 * (font.height() + 2) - 2 <= h;
            if fits || font == Font::Small {
                return (font, lines);
            }
        }
        unreachable!("the small font is always taken")
    }

    /// Where they are, in pixels of the picture: left, top, right, bottom.
    fn area(&self, tags: Font) -> (i32, i32, i32, i32) {
        let (font, lines) = self.set(tags);
        let w = lines.iter().map(|l| font.measure(l)).max().unwrap_or(0);
        let h = lines.len() as i32 * (font.height() + 2) - 2;
        let (x, y) = ((self.at.0 / UNIT) as i32, (self.at.1 / UNIT) as i32);
        (x - w / 2, y - h / 2, x + w / 2, y + h / 2)
    }
}

/// Takes the words out of a scene's shapes, and the rounded tags behind names: here they are
/// set in a pixel font straight on the picture. Lines of one text are joined again, to be
/// broken where the pixel font needs it.
fn part_words(shapes: Vec<Shape>) -> (Vec<Shape>, Vec<Words>) {
    let mut kept: Vec<Shape> = Vec::new();
    let mut words: Vec<Words> = Vec::new();
    // The x, size, colour and lines of the text the last words joined, while nothing else
    // comes between.
    let mut open: Option<(f32, f32, Color, Vec<f32>)> = None;
    for s in shapes {
        let Shape::Text {
            at,
            text,
            size,
            color,
            ..
        } = s
        else {
            open = None;
            kept.push(s);
            continue;
        };
        if color.a < 0.5 {
            continue;
        }
        if let (Some((x, fs, ink, ys)), Some(w)) = (&mut open, words.last_mut()) {
            let below = at.1 - ys.last().copied().unwrap_or(at.1);
            let next_line = (0.1..size * 1.6).contains(&below);
            if next_line && *ink == color && (*x - at.0).abs() < 0.1 && (*fs - size).abs() < 0.01 {
                ys.push(at.1);
                w.text.push(' ');
                w.text.push_str(&text);
                w.at.1 = ys.iter().sum::<f32>() / ys.len() as f32;
                continue;
            }
        }
        let on = |g: &Shape, see_through: bool| match g {
            Shape::Path {
                geom: Geom::Rect { x, y, w, h, .. },
                paint: Paint::Fill,
                color: c,
            } => ((c.a < 0.9) == see_through
                && (*x..=x + w).contains(&at.0)
                && (*y..=y + h).contains(&at.1))
            .then_some((*w, *h)),
            _ => None,
        };
        let tag = kept
            .last()
            .is_some_and(|g| on(g, true).is_some_and(|(_, h)| h < size * 2.0));
        if tag {
            kept.pop();
        }
        let room = if tag {
            None
        } else {
            kept.iter()
                .rev()
                .take(3)
                .find_map(|g| on(g, false))
                .map(|(w, h)| ((w / UNIT) as i32 - 4, (h / UNIT) as i32 - 3))
        };
        open = (!tag).then(|| (at.0, size, color, vec![at.1]));
        words.push(Words {
            text,
            at,
            color: Color { a: 1.0, ..color },
            room,
            tag,
        });
    }
    (kept, words)
}

/// The font name tags are set in through beat `k`: the big one if nothing then covers
/// anything else at the start or the end of the beat, else the small one.
fn label_font(scene: &Scene, k: usize) -> Font {
    let (start, end) = scene.beat_span(k);
    let clear = [(start + end) / 2.0, end - 0.05].into_iter().all(|t| {
        let (_, words) = part_words(scene.draw_things(t));
        let areas: Vec<_> = words.iter().map(|w| (w, w.area(Font::Big))).collect();
        let things = scene.things_at(t);
        areas.iter().enumerate().all(|(i, (w, a))| {
            let meets = |b: &(i32, i32, i32, i32)| {
                a.0 - 2 < b.2 && b.0 - 2 < a.2 && a.1 - 1 < b.3 && b.1 - 1 < a.3
            };
            !w.tag
                || (a.0 >= -10
                    && a.2 <= PIC_W + 20
                    && !areas
                        .iter()
                        .enumerate()
                        .any(|(j, (_, b))| j != i && meets(b))
                    && !things
                        .iter()
                        .filter(|q| q.visible && q.label != w.text)
                        .any(|q| {
                            let (c, r) = (q.centre, q.reach);
                            meets(&(
                                ((c.0 - r.0) / UNIT) as i32 + 1,
                                ((c.1 - r.1) / UNIT) as i32 + 1,
                                ((c.0 + r.0) / UNIT) as i32 - 1,
                                ((c.1 + r.1) / UNIT) as i32 - 1,
                            ))
                        }))
        })
    });
    if clear {
        Font::Big
    } else {
        Font::Small
    }
}

/// A steady number from 0 to 1 for `i`.
fn noise(i: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    (h & 0xffff) as f32 / 65535.0
}

/// A night sky: single pixels, each twinkling in its own time.
fn stars(f: &mut Frame, t: f32) {
    const SHADES: [Rgb; 3] = [[0x22, 0x29, 0x55], [0x83, 0x86, 0xa8], WHITE];
    for i in 0..90u32 {
        let x = (noise(i * 3) * W as f32) as i32;
        let y = (noise(i * 3 + 1) * H as f32) as i32;
        let bright = i % 3;
        let dim = (t * (0.25 + noise(i * 7 + 5) * 0.5) + noise(i * 11)).fract() < 0.12;
        let shade = if dim {
            bright.saturating_sub(1)
        } else {
            bright
        };
        f.put(x, y, SHADES[shade as usize]);
    }
}

/// Mnemo at the picture's left, twice the size of the drawing's own pixels.
fn dragon(f: &mut Frame, mood: Mood, t: f32, level: f32) {
    const X: i32 = 14;
    const Y: i32 = 82;
    let s = mascot::sprite(mood, t, level);
    let cells = || {
        (0..mascot::ROWS as i32)
            .flat_map(|r| (0..mascot::COLS as i32).map(move |c| (c, r)))
            .filter_map(|(c, r)| Some((c, r, mascot::color(s.at(c, r))?)))
    };
    for (c, r, _) in cells() {
        for dx in -1..3 {
            for dy in -1..3 {
                f.put(X + c * 2 + dx, Y + r * 2 + dy, RIM);
            }
        }
    }
    for (c, r, rgb) in cells() {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            f.put(X + c * 2 + dx, Y + r * 2 + dy, rgb);
        }
    }
}

/// Whether the pixel fonts can write this film (they have the Latin alphabet only).
pub fn can_write(title: &str, film: &Film) -> bool {
    font::can_draw(title)
        && film.recap.iter().all(|l| font::can_draw(l))
        && film.parts.iter().all(|p| {
            Scene::parse(&p.drawing)
                .is_none_or(|s| (0..s.beats()).all(|k| font::can_draw(s.caption_at_beat(k))))
        })
}

/// An example film's block, for placeholder replies and for trying the style.
pub const SAMPLE: &str = include_str!("thunder.film");

/// How to write a film, for the AI's instructions.
pub fn prompt_guide() -> String {
    format!(
        "```video\n{SAMPLE}```\n\
- `subject:` exactly one of the subjects above. `title:` the question the video answers, at \
most 40 letters: it is written large.\n\
- Then 2 or 3 `part:` lines, each with a heading of at most 30 letters, followed by that \
part's picture in the ```scene language described below (things first, then 2 to 4 beats; no \
`title:` line). Everything about scenes holds here too.\n\
- Tell it as a short story. First part: what most people would guess, or the puzzle, shown \
in a picture that makes it look right or wrong. Next: the real cause, shown working, with \
the one number that proves it. Compare two cases side by side when that is what explains it.\n\
- The caption of each beat is written under the picture and read aloud: one plain sentence \
of at most 16 words, true on its own. Only one thing changes in each beat, and it is what \
the caption is about.\n\
- Every part carries the idea: no decorative scenes and no extra things in the picture. In \
each beat the thing to look at is the one that moves, glows or grows.
- Labels are short (one or two words) and few: at most 5 on screen at once. Put amounts on \
screen with `text` things (\"147 million km\"), coloured like the thing they belong to, and \
always give the unit.\n\
- Get the facts right: real numbers, real directions, real order. If sizes or distances are \
not to scale, don't let the picture suggest something false.\n\
- End with 2 or 3 `recap:` lines of at most 60 letters each: the idea in one line, then what \
follows from it.\n\
- Write in the learner's language if it uses the Latin alphabet; otherwise leave the video \
out.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemo_core::video::parse_block;

    fn sample(voice: bool) -> Reel {
        let b = parse_block(SAMPLE).expect("the sample parses");
        Reel::new(
            &b.title,
            &b.film.unwrap(),
            |text| {
                voice.then(|| Audio {
                    samples: vec![0.3; text.len() * 600],
                    rate: 10_000,
                })
            },
            |_| {},
        )
        .expect("the sample can be drawn")
    }

    #[test]
    fn a_silent_film_gives_time_to_read_every_caption() {
        let r = sample(false);
        assert!(!r.spoken());
        assert!((20.0..75.0).contains(&r.seconds()), "{}", r.seconds());
        for s in &r.shots {
            assert!(s.secs >= 2.2);
        }
        // Shots follow one another with no gap.
        for w in r.shots.windows(2) {
            assert!((w[0].start + w[0].secs - w[1].start).abs() < 1e-3);
        }
    }

    #[test]
    fn a_spoken_film_waits_for_each_line() {
        let r = sample(true);
        assert_eq!(r.voices.len(), r.shots.len());
        for (s, (at, a)) in r.shots.iter().zip(&r.voices) {
            assert!(at + a.seconds() <= s.start + s.secs, "the line is cut off");
        }
    }

    #[test]
    fn frames_use_the_palette_and_are_the_same_each_time() {
        let r = sample(false);
        for i in 0..12 {
            let t = r.seconds() * i as f32 / 12.0;
            let f = r.frame(t);
            assert!(f == r.frame(t));
            assert_eq!(f.bytes().len(), (W * H * 3) as usize);
            let mut seen: Vec<Rgb> = f.px.clone();
            seen.sort_unstable();
            seen.dedup();
            assert!(seen.len() <= PALETTE.len() + 14, "{} colours", seen.len());
        }
    }

    #[test]
    fn the_title_opens_and_closes_it() {
        let r = sample(false);
        let yellow = |t: f32| {
            (0..38).any(|y| (0..W).filter(|&x| r.frame(t).at(x, y) == YELLOW).count() > 30)
        };
        assert!(yellow(0.5));
        assert!(!yellow(r.shots[1].start + 0.5));
        assert!(yellow(r.seconds() - 0.5));
    }

    #[test]
    fn beats_get_their_own_times() {
        let body = "a = ball at 100,100\nbeat: One.\na to 120,100\nBeat 3: Two.\nbeat:\n";
        let s = Scene::parse(&timed(body, &[4.25, 2.5])).unwrap();
        assert_eq!(s.beats(), 2);
        assert!((s.beat_span(0).1 - 4.25).abs() < 0.01);
        assert!((s.beat_span(1).1 - 6.75).abs() < 0.01);
    }

    #[test]
    fn the_guides_example_is_a_film() {
        let g = prompt_guide();
        let start = g.find("```video\n").unwrap() + 9;
        let end = start + g[start..].find("```").unwrap();
        let b = parse_block(&g[start..end]).unwrap();
        assert!(b.title.chars().count() <= 40);
        assert!(can_write(&b.title, b.film.as_ref().unwrap()));
    }
}
