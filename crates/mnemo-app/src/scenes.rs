//! Short animated scenes the tutor writes for any explanation, on any subject.
//!
//! The five named animations in [`crate::animations`] cover the demo engine only. A scene
//! lets the AI show *whatever it is explaining*: it writes a small ```` ```scene ```` block
//! that names a few things (a sun, a leaf, a cell, a coin…), where they sit, and what they
//! do in two to six beats, each with a caption. The app draws it in a flat, bright,
//! rounded explainer style: a deep blue-violet backdrop with faint drifting dust, simple
//! shapes with no outlines, one darker crescent of shade and a small highlight on each, soft
//! glows, and particles that stream from one thing to another.
//!
//! ````text
//! ```scene
//! title: How a leaf makes sugar
//! sun = sun "Sunlight" at 40,45
//! leaf = leaf green "Leaf" at 165,105 size 30
//! water = drop sky "Water" at 165,180 size 9
//! sugar = coin yellow "Sugar" at 275,105 hidden
//! beat: Light from the Sun reaches the leaf.
//! sun emit yellow to leaf
//! sun glow
//! beat: The roots bring water up to the leaf.
//! water to 165,125
//! beat: The leaf uses the light's energy to build sugar from water and air.
//! water hide
//! sugar show
//! leaf emit yellow to sugar 3
//! ```
//! ````
//!
//! Lines before the first `beat` declare things (`id = kind [colour] ["label"] [at x,y]
//! [size n] [hidden]`) or set how they start. Each `beat[ seconds]: caption` line starts a
//! beat; the lines under it say what changes in it (`id to x,y`, `size`, `show`, `hide`,
//! `colour`, `label`, `orbit`, `spin`, `pulse`, `shake`, `glow`, `value`, `emit`, and
//! `arrow a b "label"`, `link a b`, `unlink a b`). Anything the parser can't read is
//! skipped, so a slightly wrong line costs that line, not the scene.

use std::f32::consts::{PI, TAU};

use iced::Color;

use crate::animations::{alpha, Diagram, Pen, Shape, DESIGN_SIZE};

/// The fence that opens a scene block.
pub const FENCE: &str = "```scene";

const W: f32 = DESIGN_SIZE.0;
const H: f32 = DESIGN_SIZE.1;

/// At most this many things in a scene, beats, particle streams per beat.
const MAX_ACTORS: usize = 14;
const MAX_BEATS: usize = 6;
const MAX_STREAMS: usize = 4;
/// Movement in a beat finishes in its first part, so the end of the beat holds still to be
/// read with its caption.
const MOVE_SHARE: f32 = 0.65;
/// The quiet moment after the last beat before the loop starts again, seconds.
const END_HOLD: f32 = 0.8;

/// A colour in the scene palette: its flat face, the shade on its lower right and its
/// highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    Blue,
    Sky,
    Teal,
    Green,
    Lime,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
    White,
    Grey,
    Brown,
    Navy,
}

impl Hue {
    pub const ALL: [Hue; 14] = [
        Hue::Blue,
        Hue::Sky,
        Hue::Teal,
        Hue::Green,
        Hue::Lime,
        Hue::Yellow,
        Hue::Orange,
        Hue::Red,
        Hue::Pink,
        Hue::Purple,
        Hue::White,
        Hue::Grey,
        Hue::Brown,
        Hue::Navy,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Hue::Blue => "blue",
            Hue::Sky => "sky",
            Hue::Teal => "teal",
            Hue::Green => "green",
            Hue::Lime => "lime",
            Hue::Yellow => "yellow",
            Hue::Orange => "orange",
            Hue::Red => "red",
            Hue::Pink => "pink",
            Hue::Purple => "purple",
            Hue::White => "white",
            Hue::Grey => "grey",
            Hue::Brown => "brown",
            Hue::Navy => "navy",
        }
    }

    fn from_word(w: &str) -> Option<Hue> {
        let w = w.to_ascii_lowercase();
        let w = match w.as_str() {
            "gray" => "grey",
            "cyan" | "lightblue" | "light-blue" => "sky",
            "violet" => "purple",
            "gold" => "yellow",
            "silver" => "grey",
            "black" | "dark" => "navy",
            "magenta" => "pink",
            other => other,
        };
        Hue::ALL.into_iter().find(|h| h.name() == w)
    }

    /// (face, shade, highlight) as 0xRRGGBB.
    fn hex(self) -> (u32, u32, u32) {
        match self {
            Hue::Blue => (0x3d7de0, 0x2a5bb0, 0x9cc8ff),
            Hue::Sky => (0x5bc8f5, 0x3a9fd0, 0xc4f0ff),
            Hue::Teal => (0x2ec4b6, 0x1e978c, 0xa4f3ea),
            Hue::Green => (0x6ccb5f, 0x4a9c40, 0xc2f2b2),
            Hue::Lime => (0xb8e04a, 0x8db52c, 0xe6ffa6),
            Hue::Yellow => (0xffd23f, 0xe0a91f, 0xfff3b0),
            Hue::Orange => (0xff8c42, 0xd9662a, 0xffcfa6),
            Hue::Red => (0xef476f, 0xc02e52, 0xffa8bd),
            Hue::Pink => (0xf78fb3, 0xd06a90, 0xffd6e6),
            Hue::Purple => (0x9b5de5, 0x7440b8, 0xd8bfff),
            Hue::White => (0xf4f1ea, 0xc6c3d8, 0xffffff),
            Hue::Grey => (0x9aa3b8, 0x6f7891, 0xdbe1ee),
            Hue::Brown => (0xb07d52, 0x855a37, 0xe4be98),
            Hue::Navy => (0x3a4580, 0x27305f, 0x7884c4),
        }
    }
}

fn hex(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8 & 0xff) as u8, (c & 0xff) as u8)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// The three tones of a hue part-way to another (for a thing changing colour).
#[derive(Debug, Clone, Copy)]
struct Tones {
    face: Color,
    shade: Color,
    light: Color,
}

impl Tones {
    fn of(h: Hue) -> Tones {
        let (f, s, l) = h.hex();
        Tones {
            face: hex(f),
            shade: hex(s),
            light: hex(l),
        }
    }
    fn between(a: Hue, b: Hue, t: f32) -> Tones {
        let (a, b) = (Tones::of(a), Tones::of(b));
        Tones {
            face: mix(a.face, b.face, t),
            shade: mix(a.shade, b.shade, t),
            light: mix(a.light, b.light, t),
        }
    }
}

/// The backdrop, top and bottom, and the colour behind labels.
const SKY_TOP: u32 = 0x151a42;
const SKY_BOTTOM: u32 = 0x2d2a6e;
const LABEL_BACK: u32 = 0x0d1030;

/// What a thing in a scene is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ball,
    Dot,
    Blob,
    Person,
    Planet,
    Sun,
    Moon,
    Star,
    Cell,
    Atom,
    Molecule,
    Drop,
    Leaf,
    Tree,
    Flame,
    Bolt,
    Cloud,
    Heart,
    Block,
    Gear,
    Coin,
    House,
    Wave,
    Meter,
    Text,
}

impl Kind {
    pub const ALL: [Kind; 25] = [
        Kind::Ball,
        Kind::Dot,
        Kind::Blob,
        Kind::Person,
        Kind::Planet,
        Kind::Sun,
        Kind::Moon,
        Kind::Star,
        Kind::Cell,
        Kind::Atom,
        Kind::Molecule,
        Kind::Drop,
        Kind::Leaf,
        Kind::Tree,
        Kind::Flame,
        Kind::Bolt,
        Kind::Cloud,
        Kind::Heart,
        Kind::Block,
        Kind::Gear,
        Kind::Coin,
        Kind::House,
        Kind::Wave,
        Kind::Meter,
        Kind::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Ball => "ball",
            Kind::Dot => "dot",
            Kind::Blob => "blob",
            Kind::Person => "person",
            Kind::Planet => "planet",
            Kind::Sun => "sun",
            Kind::Moon => "moon",
            Kind::Star => "star",
            Kind::Cell => "cell",
            Kind::Atom => "atom",
            Kind::Molecule => "molecule",
            Kind::Drop => "drop",
            Kind::Leaf => "leaf",
            Kind::Tree => "tree",
            Kind::Flame => "flame",
            Kind::Bolt => "bolt",
            Kind::Cloud => "cloud",
            Kind::Heart => "heart",
            Kind::Block => "block",
            Kind::Gear => "gear",
            Kind::Coin => "coin",
            Kind::House => "house",
            Kind::Wave => "wave",
            Kind::Meter => "meter",
            Kind::Text => "text",
        }
    }

    fn from_word(w: &str) -> Option<Kind> {
        let w = w.to_ascii_lowercase();
        let w = match w.as_str() {
            "circle" | "particle" | "sphere" => "ball",
            "creature" | "critter" | "character" => "blob",
            "earth" | "world" => "planet",
            "box" | "square" | "cube" | "brick" => "block",
            "water" | "raindrop" => "drop",
            "fire" => "flame",
            "lightning" | "spark" | "energy" => "bolt",
            "money" => "coin",
            "label" | "word" => "text",
            "bar" | "gauge" => "meter",
            "plant" => "leaf",
            "human" | "people" => "person",
            other => other,
        };
        Kind::ALL.into_iter().find(|k| k.name() == w)
    }

    fn default_size(self) -> f32 {
        match self {
            Kind::Dot => 4.0,
            Kind::Ball | Kind::Coin => 9.0,
            Kind::Star | Kind::Drop | Kind::Heart | Kind::Bolt => 11.0,
            Kind::Moon | Kind::Molecule | Kind::Flame => 12.0,
            Kind::Blob | Kind::Person | Kind::Block | Kind::Gear => 14.0,
            Kind::Planet | Kind::Atom | Kind::Leaf | Kind::Cloud | Kind::House => 18.0,
            Kind::Sun | Kind::Tree | Kind::Cell => 20.0,
            Kind::Wave | Kind::Meter => 14.0,
            Kind::Text => 9.0,
        }
    }

    fn default_hue(self) -> Hue {
        match self {
            Kind::Ball | Kind::Dot | Kind::Gear => Hue::Grey,
            Kind::Blob | Kind::Planet | Kind::Wave => Hue::Blue,
            Kind::Person => Hue::Orange,
            Kind::Sun | Kind::Star | Kind::Bolt | Kind::Coin => Hue::Yellow,
            Kind::Moon | Kind::Cloud | Kind::Text => Hue::White,
            Kind::Cell | Kind::Atom => Hue::Pink,
            Kind::Molecule | Kind::Block => Hue::Purple,
            Kind::Drop => Hue::Sky,
            Kind::Leaf | Kind::Tree | Kind::Meter => Hue::Green,
            Kind::Flame => Hue::Orange,
            Kind::Heart => Hue::Red,
            Kind::House => Hue::Brown,
        }
    }

    /// How far below the centre the drawing ends, in sizes (where its label goes).
    fn bottom(self) -> f32 {
        match self {
            Kind::Leaf => 0.55,
            Kind::Wave => 0.75,
            Kind::Meter => 0.45,
            Kind::Cloud => 0.75,
            Kind::Sun => 1.3,
            Kind::Atom => 1.1,
            Kind::Tree | Kind::Person => 1.25,
            Kind::House | Kind::Drop | Kind::Heart => 1.0,
            _ => 1.0,
        }
    }

    /// How far the drawing reaches from the centre, in sizes, so it stays in the frame.
    fn reach(self) -> (f32, f32) {
        match self {
            Kind::Sun => (1.55, 1.55),
            Kind::Wave | Kind::Meter => (2.1, 0.8),
            Kind::Cloud => (1.5, 1.0),
            Kind::Atom => (1.25, 1.25),
            Kind::Tree | Kind::Person => (1.05, 1.3),
            Kind::Text => (0.5, 0.7),
            _ => (1.25, 1.25),
        }
    }
}

/// Where a thing is and how it looks at the end of a beat.
#[derive(Debug, Clone, PartialEq)]
struct State {
    x: f32,
    y: f32,
    size: f32,
    shown: bool,
    hue: Hue,
    value: f32,
    label: String,
}

/// Something done for the length of one beat on top of moving between states.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Motion {
    /// Round `centre` (another thing) `turns` times, starting where it is.
    Orbit {
        centre: usize,
        turns: f32,
    },
    Spin(f32),
    Pulse,
    Shake,
    Glow,
}

#[derive(Debug, Clone, PartialEq)]
struct Actor {
    kind: Kind,
    start: State,
}

/// Particles flowing from one thing to another (light, blood, money, heat…).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stream {
    from: usize,
    to: usize,
    kind: Kind,
    hue: Hue,
    count: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Beat {
    caption: String,
    secs: f32,
    /// Every thing's state when this beat ends.
    ends: Vec<State>,
    motions: Vec<(usize, Motion)>,
    arrows: Vec<(usize, usize, String)>,
    streams: Vec<Stream>,
    /// Lines joining things (bonds, wires, roads) shown in this beat.
    links: Vec<(usize, usize)>,
}

/// A scene the tutor wrote: things, and beats that move them, each with a caption.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub title: String,
    actors: Vec<Actor>,
    beats: Vec<Beat>,
    links: Vec<(usize, usize)>,
}

/// Splits a line into words, keeping "quoted text" as one word (quotes removed).
fn words(line: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if matches!(c, '"' | '“' | '”') {
            chars.next();
            let mut s = String::new();
            for c in chars.by_ref() {
                if matches!(c, '"' | '“' | '”') {
                    break;
                }
                s.push(c);
            }
            out.push((s, true));
        } else {
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || matches!(c, '"' | '“' | '”') {
                    break;
                }
                s.push(c);
                chars.next();
            }
            out.push((s, false));
        }
    }
    out
}

/// A point written as `x,y`, `x, y`, `(x,y)` or `x y`, starting at word `i`; with how many
/// words it took.
fn point(ws: &[(String, bool)], i: usize) -> Option<((f32, f32), usize)> {
    let mut joined = String::new();
    for (n, (w, quoted)) in ws.iter().enumerate().skip(i).take(3) {
        if *quoted {
            break;
        }
        if !joined.is_empty() && !joined.ends_with(',') && !w.starts_with(',') {
            joined.push(',');
        }
        joined.push_str(w);
        let clean: String = joined.chars().filter(|c| !matches!(c, '(' | ')')).collect();
        let mut parts = clean.split(',').filter(|p| !p.is_empty());
        if let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next()) {
            if let (Ok(x), Ok(y)) = (a.trim().parse::<f32>(), b.trim().parse::<f32>()) {
                if x.is_finite() && y.is_finite() {
                    return Some(((x, y), n + 1 - i));
                }
            }
        }
    }
    None
}

fn number(w: &str) -> Option<f32> {
    w.trim_end_matches(['s', '%', 'x'])
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

fn clean_id(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase()
}

fn short(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max - 1).collect();
        format!("{}…", cut.trim_end())
    }
}

/// How long a beat stays up when its line gives no time: long enough to read its caption.
fn read_secs(caption: &str) -> f32 {
    let words = caption.split_whitespace().count() as f32;
    (1.0 + words * 0.25).clamp(2.5, 6.0)
}

impl Scene {
    /// Reads a scene block's body. `None` when it has no beat or nothing to show.
    pub fn parse(body: &str) -> Option<Scene> {
        let mut scene = Scene {
            title: String::new(),
            actors: Vec::new(),
            beats: Vec::new(),
            links: Vec::new(),
        };
        let mut ids: Vec<String> = Vec::new();
        for raw in body.lines() {
            let line = raw.trim().trim_start_matches(['-', '*', '•']).trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("title:") {
                scene.title = short(line["title:".len()..].trim(), 60);
                continue;
            }
            if lower.starts_with("beat") {
                if let Some(colon) = line.find(':') {
                    let head = line[4..colon].trim();
                    let caption = short(line[colon + 1..].trim(), 240);
                    if scene.beats.len() >= MAX_BEATS || caption.is_empty() {
                        continue;
                    }
                    scene.finish_beat();
                    let secs = number(head)
                        .map(|s| s.clamp(1.5, 9.0))
                        .unwrap_or_else(|| read_secs(&caption));
                    let ends = scene.current().to_vec();
                    scene.beats.push(Beat {
                        caption,
                        secs,
                        ends,
                        motions: Vec::new(),
                        arrows: Vec::new(),
                        streams: Vec::new(),
                        links: scene.links_now(),
                    });
                    continue;
                }
            }
            let ws = words(line);
            if ws.len() >= 3 && !ws[0].1 && ws[1].0 == "=" {
                if scene.beats.is_empty() && scene.actors.len() < MAX_ACTORS {
                    let id = clean_id(&ws[0].0);
                    if !id.is_empty() && !ids.contains(&id) {
                        scene.declare(&ws[2..]);
                        ids.push(id);
                    }
                }
                continue;
            }
            scene.action(&ws, &ids);
        }
        scene.finish_beat();
        (!scene.beats.is_empty() && !scene.actors.is_empty()).then_some(scene)
    }

    /// The states being written now: the last beat's ends, or the starts.
    fn current(&self) -> Vec<State> {
        match self.beats.last() {
            Some(b) => b.ends.clone(),
            None => self.actors.iter().map(|a| a.start.clone()).collect(),
        }
    }

    fn links_now(&self) -> Vec<(usize, usize)> {
        match self.beats.last() {
            Some(b) => b.links.clone(),
            None => self.links.clone(),
        }
    }

    fn state_mut(&mut self, i: usize) -> &mut State {
        match self.beats.last_mut() {
            Some(b) => &mut b.ends[i],
            None => &mut self.actors[i].start,
        }
    }

    /// `kind [colour] ["label"] [at x,y] [size n] [hidden]`.
    fn declare(&mut self, ws: &[(String, bool)]) {
        let mut kind = None;
        let mut hue = None;
        let mut label = String::new();
        let mut at = None;
        let mut size = None;
        let mut shown = true;
        let mut value = 0.5;
        let mut i = 0;
        while i < ws.len() {
            let (w, quoted) = (&ws[i].0, ws[i].1);
            let lw = w.to_ascii_lowercase();
            if quoted {
                label = short(w, 26);
            } else if lw == "at" {
                if let Some((p, n)) = point(ws, i + 1) {
                    at = Some(p);
                    i += n;
                }
            } else if lw == "size" {
                size = ws.get(i + 1).and_then(|w| number(&w.0));
                i += 1;
            } else if lw == "value" {
                value = ws
                    .get(i + 1)
                    .and_then(|w| number(&w.0))
                    .map_or(value, fraction);
                i += 1;
            } else if lw == "hidden" {
                shown = false;
            } else if let Some(k) = Kind::from_word(&lw).filter(|_| kind.is_none()) {
                kind = Some(k);
            } else if let Some(h) = Hue::from_word(&lw) {
                hue = Some(h);
            } else if let Some((p, n)) = point(ws, i).filter(|_| at.is_none()) {
                at = Some(p);
                i += n - 1;
            }
            i += 1;
        }
        let kind = kind.unwrap_or(Kind::Ball);
        let n = self.actors.len() as f32;
        // Unplaced things go along the middle, left to right.
        let (x, y) = at.unwrap_or((40.0 + (n * 60.0) % 240.0, 100.0));
        self.actors.push(Actor {
            kind,
            start: State {
                x,
                y,
                size: size.unwrap_or(kind.default_size()).clamp(3.0, 40.0),
                shown,
                hue: hue.unwrap_or(kind.default_hue()),
                value,
                label,
            },
        });
    }

    /// One line inside (or before) a beat: `id verb …`, `arrow a b "label"`, `link a b`.
    fn action(&mut self, ws: &[(String, bool)], ids: &[String]) {
        let find = |w: &str| ids.iter().position(|id| *id == clean_id(w));
        let Some(first) = ws.first().map(|w| w.0.to_ascii_lowercase()) else {
            return;
        };
        if matches!(first.as_str(), "arrow" | "link" | "unlink") {
            let (Some(a), Some(b)) = (
                ws.get(1).and_then(|w| find(&w.0)),
                ws.get(2).and_then(|w| find(&w.0)).or_else(|| {
                    // "arrow a to b"
                    ws.get(3).and_then(|w| find(&w.0))
                }),
            ) else {
                return;
            };
            if a == b {
                return;
            }
            let label = ws
                .iter()
                .find(|w| w.1)
                .map(|w| short(&w.0, 22))
                .unwrap_or_default();
            match (first.as_str(), self.beats.last_mut()) {
                ("arrow", Some(beat)) => beat.arrows.push((a, b, label)),
                ("link", Some(beat)) if !beat.links.contains(&(a, b)) => beat.links.push((a, b)),
                ("link", None) if !self.links.contains(&(a, b)) => self.links.push((a, b)),
                ("unlink", Some(beat)) => beat.links.retain(|l| *l != (a, b) && *l != (b, a)),
                ("unlink", None) => self.links.retain(|l| *l != (a, b) && *l != (b, a)),
                _ => {}
            }
            return;
        }
        let Some(i) = find(&first) else {
            return;
        };
        let Some(verb) = ws.get(1).map(|w| w.0.to_ascii_lowercase()) else {
            return;
        };
        let arg = ws.get(2);
        let in_beat = !self.beats.is_empty();
        match verb.as_str() {
            "to" | "move" | "moves" | "goes" | "at" => {
                let from = if verb == "move" && arg.is_some_and(|a| a.0 == "to") {
                    3
                } else {
                    2
                };
                if let Some(((x, y), _)) = point(ws, from) {
                    let s = self.state_mut(i);
                    (s.x, s.y) = (x, y);
                } else if let Some(j) = ws.get(from).and_then(|w| find(&w.0)) {
                    // "to other": next to it, so they meet without covering each other.
                    let other = self.state_mut(j).clone();
                    let s = self.state_mut(i);
                    let (dx, dy) = (s.x - other.x, s.y - other.y);
                    let d = dx.hypot(dy).max(0.01);
                    let gap = (other.size + s.size) * 0.9;
                    (s.x, s.y) = (other.x + dx / d * gap, other.y + dy / d * gap);
                }
            }
            "size" | "grow" | "grows" | "shrink" | "shrinks" | "scale" => {
                if let Some(v) = arg.and_then(|w| number(&w.0)) {
                    let s = self.state_mut(i);
                    s.size = if verb == "scale" { s.size * v } else { v }.clamp(3.0, 40.0);
                }
            }
            "show" | "shows" | "appear" | "appears" => self.state_mut(i).shown = true,
            "hide" | "hides" | "vanish" | "vanishes" | "disappear" | "disappears" => {
                self.state_mut(i).shown = false
            }
            "colour" | "color" | "turns" | "becomes" => {
                if let Some(h) = ws.iter().skip(2).find_map(|w| Hue::from_word(&w.0)) {
                    self.state_mut(i).hue = h;
                }
            }
            "label" | "says" | "named" => {
                if let Some(w) = arg {
                    self.state_mut(i).label = short(&w.0, 26);
                }
            }
            "value" | "fill" | "level" => {
                if let Some(v) = arg.and_then(|w| number(&w.0)) {
                    self.state_mut(i).value = fraction(v);
                }
            }
            "orbit" | "orbits" | "circles" | "around" if in_beat => {
                let centre = ws
                    .iter()
                    .skip(2)
                    .find_map(|w| find(&w.0))
                    .filter(|&c| c != i);
                let turns = ws
                    .iter()
                    .skip(2)
                    .find_map(|w| number(&w.0))
                    .unwrap_or(1.0)
                    .clamp(-4.0, 4.0);
                if let Some(centre) = centre {
                    self.motion(i, Motion::Orbit { centre, turns });
                }
            }
            "spin" | "spins" | "turn" | "rotate" | "rotates" if in_beat => {
                let turns = arg.and_then(|w| number(&w.0)).unwrap_or(1.0);
                self.motion(i, Motion::Spin(turns.clamp(-6.0, 6.0)));
            }
            "pulse" | "pulses" | "beat" | "beats" | "throb" if in_beat => {
                self.motion(i, Motion::Pulse)
            }
            "shake" | "shakes" | "vibrate" | "vibrates" | "jiggle" if in_beat => {
                self.motion(i, Motion::Shake)
            }
            "glow" | "glows" | "shine" | "shines" | "light" if in_beat => {
                self.motion(i, Motion::Glow)
            }
            "emit" | "emits" | "send" | "sends" | "flow" | "flows" | "stream" | "streams"
                if in_beat =>
            {
                let mut kind = Kind::Dot;
                let mut hue = None;
                let mut to = None;
                let mut count = 5;
                for w in ws.iter().skip(2) {
                    if let Some(j) = find(&w.0).filter(|&j| j != i) {
                        to = Some(j);
                    } else if let Some(k) = Kind::from_word(&w.0) {
                        kind = k;
                    } else if let Some(h) = Hue::from_word(&w.0) {
                        hue = Some(h);
                    } else if let Some(n) = number(&w.0) {
                        count = (n as usize).clamp(1, 9);
                    }
                }
                let beat = self.beats.last_mut().expect("in a beat");
                if let Some(to) = to.filter(|_| beat.streams.len() < MAX_STREAMS) {
                    beat.streams.push(Stream {
                        from: i,
                        to,
                        kind,
                        hue: hue.unwrap_or(beat.ends[i].hue),
                        count,
                    });
                }
            }
            _ => {}
        }
    }

    fn motion(&mut self, i: usize, m: Motion) {
        if let Some(beat) = self.beats.last_mut() {
            beat.motions.retain(|(j, old)| {
                *j != i || std::mem::discriminant(old) != std::mem::discriminant(&m)
            });
            beat.motions.push((i, m));
        }
    }

    /// Settles the last beat: an orbit ends where its turns take it, and every position is
    /// kept inside the frame.
    fn finish_beat(&mut self) {
        let starts = if self.beats.len() >= 2 {
            self.beats[self.beats.len() - 2].ends.clone()
        } else {
            self.actors.iter().map(|a| a.start.clone()).collect()
        };
        for a in 0..self.actors.len() {
            let kind = self.actors[a].kind;
            let s = &mut self.actors[a].start;
            keep_inside(kind, s);
        }
        let kinds: Vec<Kind> = self.actors.iter().map(|a| a.kind).collect();
        let Some(beat) = self.beats.last_mut() else {
            return;
        };
        for &(i, m) in &beat.motions {
            if let Motion::Orbit { centre, turns } = m {
                let (r, a0) = orbit_start(&starts[i], &starts[centre]);
                let c = &beat.ends[centre];
                let a1 = a0 + turns * TAU;
                let (cx, cy) = (c.x, c.y);
                beat.ends[i].x = cx + r * a1.cos();
                beat.ends[i].y = cy + r * a1.sin();
            }
        }
        for (s, &k) in beat.ends.iter_mut().zip(&kinds) {
            keep_inside(k, s);
        }
    }

    /// Seconds per loop: every beat, then a short pause.
    pub fn period(&self) -> f32 {
        self.beats.iter().map(|b| b.secs).sum::<f32>() + END_HOLD
    }

    /// How many beats the scene has.
    pub fn beats(&self) -> usize {
        self.beats.len()
    }

    /// The beat showing at `t` seconds, the seconds into it, and how far through it (0–1).
    fn beat_at(&self, t: f32) -> (usize, f32, f32) {
        let mut u = t.rem_euclid(self.period());
        for (i, b) in self.beats.iter().enumerate() {
            if u < b.secs {
                return (i, u, u / b.secs);
            }
            u -= b.secs;
        }
        let last = self.beats.len() - 1;
        (last, self.beats[last].secs + u, 1.0)
    }

    /// The caption for the moment `t`: what is happening in this beat, and why.
    pub fn caption(&self, t: f32) -> String {
        self.beats[self.beat_at(t).0].caption.clone()
    }

    /// The card's title: the scene's own, or a plain one.
    pub fn heading(&self) -> &str {
        if self.title.is_empty() {
            "How it works"
        } else {
            &self.title
        }
    }

    /// The canvas program that draws the scene at `t` seconds.
    pub fn diagram(&self, t: f32) -> Diagram {
        Diagram {
            shapes: self.frame(t),
        }
    }

    /// The scene as the chat shows it at `t`: [`Scene::draw`] as pixel art, stepping a few
    /// frames a second, with the backdrop left without outlines.
    pub fn frame(&self, t: f32) -> Vec<Shape> {
        crate::pixel::pixelate(&self.draw(crate::pixel::step(t)), BACKDROP_SHAPES)
    }

    /// Where each thing is and how it looks at `t` (shown is 0–1 while appearing).
    fn poses(&self, t: f32) -> Vec<Pose<'_>> {
        let (b, secs, f) = self.beat_at(t);
        let beat = &self.beats[b];
        let from: Vec<&State> = if b == 0 {
            self.actors.iter().map(|a| &a.start).collect()
        } else {
            self.beats[b - 1].ends.iter().collect()
        };
        let e = ease((f / MOVE_SHARE).min(1.0));
        let mut poses: Vec<Pose> = self
            .actors
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let (s0, s1) = (from[i], &beat.ends[i]);
                let vis = |s: &State| if s.shown { 1.0 } else { 0.0 };
                Pose {
                    kind: a.kind,
                    x: lerp(s0.x, s1.x, e),
                    y: lerp(s0.y, s1.y, e),
                    size: lerp(s0.size, s1.size, e),
                    shown: lerp(vis(s0), vis(s1), e),
                    tones: Tones::between(s0.hue, s1.hue, e),
                    value: lerp(s0.value, s1.value, e),
                    label: if e < 0.5 { &s0.label } else { &s1.label },
                    rot: 0.0,
                    glow: 0.0,
                    pulse: 1.0,
                    light: None,
                }
            })
            .collect();
        for &(i, m) in &beat.motions {
            match m {
                Motion::Orbit { centre, turns } => {
                    let (r, a0) = orbit_start(from[i], from[centre]);
                    let a = a0 + turns * TAU * f;
                    let (cx, cy) = (poses[centre].x, poses[centre].y);
                    let p = &mut poses[i];
                    p.x = cx + r * a.cos();
                    p.y = cy + r * a.sin();
                    let (rx, ry) = p.kind.reach();
                    p.x = p.x.clamp(rx * p.size + 3.0, W - rx * p.size - 3.0);
                    p.y = p.y.clamp(ry * p.size + 3.0, H - ry * p.size - 3.0);
                }
                Motion::Spin(turns) => poses[i].rot = turns * TAU * f,
                Motion::Pulse => {
                    poses[i].pulse = 1.0 + 0.12 * (secs * TAU / 0.9).sin().powi(2);
                }
                Motion::Shake => poses[i].x += 1.4 * (secs * 37.0).sin(),
                Motion::Glow => poses[i].glow = 0.75 + 0.25 * (secs * TAU / 1.6).sin(),
            }
        }
        let sun = poses
            .iter()
            .find(|q| q.kind == Kind::Sun && q.shown > 0.5)
            .map(|q| (q.x, q.y));
        if let Some((sx, sy)) = sun {
            for q in poses
                .iter_mut()
                .filter(|q| matches!(q.kind, Kind::Moon | Kind::Planet))
            {
                q.light = Some((sy - q.y).atan2(sx - q.x));
            }
        }
        poses
    }

    /// One frame of the scene as shapes in the 320 × 200 design box.
    pub fn draw(&self, t: f32) -> Vec<Shape> {
        let mut p = Pen::default();
        backdrop(&mut p, t);
        let (b, secs, f) = self.beat_at(t);
        let beat = &self.beats[b];
        let poses = self.poses(t);
        let before: &[(usize, usize)] = if b == 0 {
            &self.links
        } else {
            &self.beats[b - 1].links
        };
        for &(a, c) in &beat.links {
            let grow = if before.contains(&(a, c)) {
                1.0
            } else {
                ease((f / 0.4).min(1.0))
            };
            let (pa, pc) = (&poses[a], &poses[c]);
            let vis = pa.shown.min(pc.shown);
            if vis > 0.01 {
                let end = (lerp(pa.x, pc.x, grow), lerp(pa.y, pc.y, grow));
                p.line((pa.x, pa.y), end, 2.6, alpha(hex(0xdde3ff), 0.55 * vis));
            }
        }
        for pose in poses.iter().filter(|q| q.glow > 0.0 && q.shown > 0.01) {
            let r = pose.size * pose.shown;
            p.disc(
                pose.x,
                pose.y,
                r * 1.22,
                alpha(pose.tones.face, 0.14 * pose.glow),
            );
            p.disc(
                pose.x,
                pose.y,
                r * 1.1,
                alpha(pose.tones.face, 0.20 * pose.glow),
            );
        }
        for s in &beat.streams {
            stream(&mut p, &poses[s.from], &poses[s.to], s, secs);
        }
        for (i, pose) in poses.iter().enumerate() {
            if pose.shown > 0.01 {
                actor(&mut p, pose, t + i as f32 * 0.37);
            }
        }
        let notes: Vec<_> = beat
            .arrows
            .iter()
            .filter_map(|(a, c, text)| arrow(&mut p, &poses[*a], &poses[*c], text, f))
            .collect();
        let mut taken = Vec::new();
        for pose in poses
            .iter()
            .filter(|q| q.shown > 0.3 && !q.label.is_empty())
        {
            if pose.kind != Kind::Text {
                label(&mut p, pose, &mut taken);
            }
        }
        for (mid, side, text, vis) in notes {
            arrow_label(&mut p, mid, side, &text, vis, &mut taken);
        }
        p.shapes
    }
}

/// Radius and angle of a thing round a centre at the start of an orbit.
fn orbit_start(s: &State, c: &State) -> (f32, f32) {
    let (dx, dy) = (s.x - c.x, s.y - c.y);
    let r = dx.hypot(dy).max(c.size + s.size + 4.0);
    let a = if dx.hypot(dy) < 0.01 {
        0.0
    } else {
        dy.atan2(dx)
    };
    (r, a)
}

fn keep_inside(kind: Kind, s: &mut State) {
    let (rx, ry) = kind.reach();
    // A thing too big to fit is made smaller first.
    s.size = s.size.min((W / 2.0 - 4.0) / rx).min((H / 2.0 - 4.0) / ry);
    s.x = s.x.clamp(rx * s.size + 3.0, W - rx * s.size - 3.0);
    s.y = s.y.clamp(ry * s.size + 3.0, H - ry * s.size - 3.0);
}

/// A value written as 0–1 or as a percentage.
fn fraction(v: f32) -> f32 {
    if v > 1.0 {
        (v / 100.0).clamp(0.0, 1.0)
    } else {
        v.clamp(0.0, 1.0)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smooth start and stop.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Growing in with a small overshoot, as things pop into view.
fn pop(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c = 1.7;
    1.0 + (c + 1.0) * (t - 1.0).powi(3) + c * (t - 1.0).powi(2)
}

/// A thing at one moment.
struct Pose<'a> {
    kind: Kind,
    x: f32,
    y: f32,
    size: f32,
    shown: f32,
    tones: Tones,
    value: f32,
    label: &'a str,
    rot: f32,
    glow: f32,
    pulse: f32,
    /// Toward the scene's sun, if it has one: a moon or planet is lit on that side only.
    light: Option<f32>,
}

/// Cheap repeatable noise for the backdrop's dust.
fn noise(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

/// How many shapes [`backdrop`] draws (the pixel look outlines only what comes after).
const BACKDROP_SHAPES: usize = 32;

/// The deep blue-violet backdrop: bands from dark to lighter, two faint large circles, and
/// dust that twinkles and drifts.
fn backdrop(p: &mut Pen, t: f32) {
    let (top, bottom) = (hex(SKY_TOP), hex(SKY_BOTTOM));
    let bands = 8;
    p.rrect(0.0, 0.0, W, H, 10.0, top);
    for k in 1..bands {
        let y = H * k as f32 / bands as f32;
        let c = mix(top, bottom, k as f32 / (bands - 1) as f32);
        let r = if k == bands - 1 { 10.0 } else { 0.0 };
        p.rrect(0.0, y, W, H - y, r, c);
    }
    p.disc(262.0, 46.0, 34.0, alpha(hex(0x8f7dff), 0.035));
    p.disc(58.0, 168.0, 26.0, alpha(hex(0x5bc8f5), 0.03));
    for i in 0..22u32 {
        let x = 6.0 + noise(i * 3) * (W - 12.0);
        let drift = (t * 1.5 + noise(i * 7) * 40.0) % 40.0;
        let y = 6.0 + (noise(i * 3 + 1) * (H - 12.0) - drift).rem_euclid(H - 12.0);
        let tw = 0.5 + 0.5 * (t * (1.0 + noise(i * 5) * 1.5) + i as f32).sin();
        p.disc(
            x,
            y,
            0.5 + noise(i * 11) * 0.7,
            alpha(Color::WHITE, 0.10 + 0.30 * tw),
        );
    }
}

/// A ball with the style's flat shading: face, a darker crescent at the lower right and a
/// small highlight at the upper left.
fn shaded_disc(p: &mut Pen, x: f32, y: f32, r: f32, t: &Tones) {
    p.disc(x, y, r, t.shade);
    p.disc(x - r * 0.1, y - r * 0.1, r * 0.88, t.face);
    p.disc(x - r * 0.38, y - r * 0.38, r * 0.2, alpha(t.light, 0.85));
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, n: usize) -> Vec<(f32, f32)> {
    (0..n)
        .map(|i| {
            let a = i as f32 * TAU / n as f32;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            (
                cx + x * rot.cos() - y * rot.sin(),
                cy + x * rot.sin() + y * rot.cos(),
            )
        })
        .collect()
}

fn star_points(cx: f32, cy: f32, r: f32, rot: f32) -> Vec<(f32, f32)> {
    (0..10)
        .map(|i| {
            let a = rot - PI / 2.0 + i as f32 * PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            (cx + rr * a.cos(), cy + rr * a.sin())
        })
        .collect()
}

/// Draws one thing at its pose. `t` gives the idle life (bobbing, blinking, flicker).
fn actor(p: &mut Pen, q: &Pose, t: f32) {
    let (x, y) = (q.x, q.y);
    // Popping in, pulsing or bobbing never pushes a thing past the frame's edge.
    let (rx, ry) = q.kind.reach();
    let room = ((x.min(W - x) - 2.5) / rx).min((y.min(H - y) - 2.5) / ry);
    let r = (q.size * pop(q.shown) * q.pulse).min(room.max(0.5));
    let tn = &q.tones;
    match q.kind {
        Kind::Ball | Kind::Dot => shaded_disc(p, x, y, r, tn),
        Kind::Blob => {
            let y = y + (t * 2.3).sin() * 0.8;
            p.fill_poly(
                &ellipse(x, y + r * 0.06, r * 1.04, r * 0.94, 0.0, 28),
                tn.shade,
            );
            p.fill_poly(
                &ellipse(x - r * 0.08, y - r * 0.04, r * 0.92, r * 0.84, 0.0, 28),
                tn.face,
            );
            let blink = (t % 3.1) < 0.14;
            for side in [-1.0, 1.0] {
                let (ex, ey) = (x + side * r * 0.32, y - r * 0.12);
                if blink {
                    p.line(
                        (ex - r * 0.14, ey),
                        (ex + r * 0.14, ey),
                        r * 0.08,
                        hex(0x1b1d3a),
                    );
                } else {
                    p.disc(ex, ey, r * 0.22, Color::WHITE);
                    p.disc(ex + r * 0.06, ey + r * 0.03, r * 0.11, hex(0x1b1d3a));
                }
            }
            p.disc(x - r * 0.45, y - r * 0.45, r * 0.12, alpha(tn.light, 0.8));
        }
        Kind::Person => {
            let y = y + (t * 2.0).sin() * 0.6;
            p.rrect(
                x - r * 0.62,
                y - r * 0.05,
                r * 1.24,
                r * 1.3,
                r * 0.55,
                tn.shade,
            );
            p.rrect(
                x - r * 0.62,
                y - r * 0.05,
                r * 1.06,
                r * 1.22,
                r * 0.5,
                tn.face,
            );
            let skin = Tones::of(Hue::Yellow);
            let head = Tones {
                face: hex(0xf6c99a),
                shade: hex(0xd9a575),
                light: skin.light,
            };
            shaded_disc(p, x, y - r * 0.55, r * 0.45, &head);
        }
        Kind::Planet => {
            shaded_disc(p, x, y, r, tn);
            // Two lighter patches that turn with the planet.
            for k in 0..2 {
                let a = q.rot + t * 0.25 + k as f32 * 2.6;
                let px = x + a.cos() * r * 0.45;
                if a.sin() > -0.2 {
                    p.fill_poly(
                        &ellipse(
                            px,
                            y + (k as f32 - 0.5) * r * 0.6,
                            r * 0.28,
                            r * 0.18,
                            0.0,
                            14,
                        ),
                        alpha(tn.light, 0.55),
                    );
                }
            }
            night(p, x, y, r, q.light);
        }
        Kind::Sun => {
            let spin = q.rot + t * 0.3;
            p.disc(x, y, r * 1.5, alpha(tn.face, 0.10));
            p.disc(x, y, r * 1.28, alpha(tn.face, 0.16));
            let rays: Vec<(f32, f32)> = (0..24)
                .map(|i| {
                    let a = spin + i as f32 * TAU / 24.0;
                    let rr = if i % 2 == 0 { r * 1.22 } else { r * 0.95 };
                    (x + rr * a.cos(), y + rr * a.sin())
                })
                .collect();
            p.fill_poly(&rays, tn.shade);
            p.disc(x, y, r, tn.face);
            p.disc(x - r * 0.3, y - r * 0.3, r * 0.3, alpha(tn.light, 0.7));
        }
        Kind::Moon => {
            shaded_disc(p, x, y, r, tn);
            for (dx, dy, cr) in [(0.3, -0.2, 0.22), (-0.25, 0.3, 0.16), (0.1, 0.45, 0.1)] {
                p.disc(x + dx * r, y + dy * r, cr * r, alpha(tn.shade, 0.7));
            }
            night(p, x, y, r, q.light);
        }
        Kind::Star => {
            p.fill_poly(&star_points(x + r * 0.08, y + r * 0.08, r, q.rot), tn.shade);
            p.fill_poly(&star_points(x, y, r * 0.92, q.rot), tn.face);
            p.disc(x - r * 0.15, y - r * 0.2, r * 0.14, alpha(tn.light, 0.8));
        }
        Kind::Cell => {
            p.disc(x, y, r, alpha(tn.light, 0.28));
            p.ring(x, y, r - 1.0, 2.0, tn.face);
            shaded_disc(
                p,
                x + r * 0.15,
                y + r * 0.05,
                r * 0.38,
                &Tones::of(Hue::Purple),
            );
            for k in 0..4 {
                let a = q.rot + t * 0.4 + k as f32 * 1.7;
                let d = r * (0.55 + 0.1 * (k as f32));
                p.disc(
                    x + a.cos() * d * 0.9,
                    y + a.sin() * d * 0.9,
                    r * 0.08,
                    tn.shade,
                );
            }
        }
        Kind::Atom => {
            for k in 0..3 {
                let tilt = q.rot + k as f32 * PI / 3.0;
                p.stroke_poly(
                    &ellipse(x, y, r * 1.15, r * 0.42, tilt, 36),
                    0.9,
                    alpha(tn.light, 0.6),
                    true,
                );
                let a = t * 2.2 + k as f32 * 2.1;
                let (ex, ey) = (r * 1.15 * a.cos(), r * 0.42 * a.sin());
                p.disc(
                    x + ex * tilt.cos() - ey * tilt.sin(),
                    y + ex * tilt.sin() + ey * tilt.cos(),
                    r * 0.12,
                    hex(0x9cc8ff),
                );
            }
            let n = Tones::of(Hue::Red);
            let b = Tones::of(Hue::Blue);
            shaded_disc(p, x - r * 0.12, y + r * 0.05, r * 0.2, &n);
            shaded_disc(p, x + r * 0.12, y + r * 0.08, r * 0.2, &b);
            shaded_disc(p, x, y - r * 0.12, r * 0.2, tn);
        }
        Kind::Molecule => {
            let a = q.rot;
            let arm = |k: f32| (x + (a + k).cos() * r * 0.85, y + (a + k).sin() * r * 0.85);
            let (l, rr) = (arm(PI * 0.8), arm(PI * 0.2));
            let small = Tones::of(Hue::White);
            p.line((x, y), l, r * 0.2, alpha(tn.light, 0.6));
            p.line((x, y), rr, r * 0.2, alpha(tn.light, 0.6));
            shaded_disc(p, l.0, l.1, r * 0.38, &small);
            shaded_disc(p, rr.0, rr.1, r * 0.38, &small);
            shaded_disc(p, x, y, r * 0.58, tn);
        }
        Kind::Drop => {
            let pts = |s: f32, dx: f32, dy: f32| -> Vec<(f32, f32)> {
                let mut v: Vec<(f32, f32)> = (0..=20)
                    .map(|i| {
                        let a = -PI * 0.15 + i as f32 * PI * 1.3 / 20.0;
                        (
                            x + dx + s * 0.7 * a.cos(),
                            y + dy + s * 0.3 + s * 0.7 * a.sin(),
                        )
                    })
                    .collect();
                v.push((x + dx, y + dy - s));
                v
            };
            p.fill_poly(&pts(r, 0.0, 0.0), tn.shade);
            p.fill_poly(&pts(r * 0.86, -r * 0.08, -r * 0.04), tn.face);
            p.disc(x - r * 0.28, y + r * 0.1, r * 0.13, alpha(tn.light, 0.85));
        }
        Kind::Leaf => {
            let leaf = |s: f32| -> Vec<(f32, f32)> {
                let mut v = Vec::new();
                for i in 0..=16 {
                    let u = i as f32 / 16.0;
                    v.push((x - s + 2.0 * s * u, y - (u * PI).sin() * s * 0.55));
                }
                for i in (0..16).rev() {
                    let u = i as f32 / 16.0;
                    v.push((x - s + 2.0 * s * u, y + (u * PI).sin() * s * 0.45));
                }
                v
            };
            let sway = (t * 1.3).sin() * 0.04;
            let rot = |v: Vec<(f32, f32)>| -> Vec<(f32, f32)> {
                v.into_iter()
                    .map(|(px, py)| {
                        let (dx, dy) = (px - x, py - y);
                        (
                            x + dx * sway.cos() - dy * sway.sin(),
                            y + dx * sway.sin() + dy * sway.cos(),
                        )
                    })
                    .collect()
            };
            p.fill_poly(&rot(leaf(r)), tn.shade);
            p.fill_poly(&rot(leaf(r * 0.9)), tn.face);
            p.line(
                (x - r * 0.95, y),
                (x + r * 0.85, y - r * 0.05),
                r * 0.07,
                alpha(tn.light, 0.8),
            );
        }
        Kind::Tree => {
            let brown = Tones::of(Hue::Brown);
            p.rrect(x - r * 0.14, y, r * 0.28, r * 1.25, r * 0.08, brown.shade);
            shaded_disc(p, x - r * 0.45, y - r * 0.05, r * 0.55, tn);
            shaded_disc(p, x + r * 0.45, y - r * 0.05, r * 0.55, tn);
            shaded_disc(p, x, y - r * 0.5, r * 0.65, tn);
        }
        Kind::Flame => {
            let flick = 1.0 + 0.08 * (t * 13.0).sin() + 0.05 * (t * 7.3).cos();
            let flame = |s: f32, h: f32| -> Vec<(f32, f32)> {
                let mut v: Vec<(f32, f32)> = (0..=18)
                    .map(|i| {
                        let a = i as f32 * PI / 18.0;
                        (x - s * a.cos(), y + s * 0.4 + s * 0.6 * a.sin())
                    })
                    .collect();
                v.push((x + s * 0.55, y - s * 0.4));
                v.push((x + (t * 5.0).sin() * s * 0.15, y - s * h));
                v.push((x - s * 0.55, y - s * 0.35));
                v
            };
            p.fill_poly(&flame(r, 1.05 * flick), tn.face);
            p.fill_poly(&flame(r * 0.55, 0.9 * flick), Tones::of(Hue::Yellow).face);
        }
        Kind::Bolt => {
            let bolt = |s: f32, dx: f32| -> Vec<(f32, f32)> {
                [
                    (0.2, -1.0),
                    (-0.55, 0.12),
                    (-0.02, 0.12),
                    (-0.25, 1.0),
                    (0.55, -0.2),
                    (0.05, -0.2),
                    (0.35, -1.0),
                ]
                .iter()
                .map(|(px, py)| (x + dx + px * s, y + py * s))
                .collect()
            };
            p.fill_poly(&bolt(r, r * 0.08), tn.shade);
            p.fill_poly(&bolt(r * 0.95, 0.0), tn.face);
        }
        Kind::Cloud => {
            let drift = (t * 0.6).sin() * 1.0;
            let x = x + drift;
            for (dx, dy, s) in [
                (-0.8, 0.2, 0.55),
                (0.8, 0.2, 0.55),
                (-0.25, -0.15, 0.72),
                (0.4, -0.3, 0.6),
            ] {
                p.disc(x + dx * r, y + dy * r + r * 0.08, s * r, tn.shade);
            }
            for (dx, dy, s) in [
                (-0.8, 0.2, 0.5),
                (0.8, 0.2, 0.5),
                (-0.25, -0.15, 0.66),
                (0.4, -0.3, 0.54),
            ] {
                p.disc(x + dx * r, y + dy * r, s * r, tn.face);
            }
            p.rrect(
                x - r * 0.8,
                y + r * 0.05,
                r * 1.6,
                r * 0.62,
                r * 0.3,
                tn.face,
            );
        }
        Kind::Heart => {
            let heart = |s: f32, dx: f32, dy: f32| -> Vec<(f32, f32)> {
                (0..40)
                    .map(|i| {
                        let a = i as f32 * TAU / 40.0;
                        let hx = 16.0 * a.sin().powi(3);
                        let hy = 13.0 * a.cos()
                            - 5.0 * (2.0 * a).cos()
                            - 2.0 * (3.0 * a).cos()
                            - (4.0 * a).cos();
                        (x + dx + hx * s / 17.0, y + dy - hy * s / 17.0)
                    })
                    .collect()
            };
            p.fill_poly(&heart(r, 0.0, 0.0), tn.shade);
            p.fill_poly(&heart(r * 0.88, -r * 0.06, -r * 0.06), tn.face);
            p.disc(x - r * 0.45, y - r * 0.4, r * 0.14, alpha(tn.light, 0.85));
        }
        Kind::Block => {
            p.rrect(x - r, y - r, r * 2.0, r * 2.0, r * 0.3, tn.shade);
            p.rrect(x - r, y - r, r * 2.0, r * 1.72, r * 0.3, tn.face);
            p.rrect(
                x - r * 0.7,
                y - r * 0.75,
                r * 0.6,
                r * 0.18,
                r * 0.09,
                alpha(tn.light, 0.7),
            );
        }
        Kind::Gear => {
            p.gear(x + r * 0.06, y + r * 0.06, r * 0.86, 10, q.rot, tn.shade);
            p.gear(x, y, r * 0.86, 10, q.rot, tn.face);
            p.disc(x, y, r * 0.3, hex(SKY_BOTTOM));
        }
        Kind::Coin => {
            shaded_disc(p, x, y, r, tn);
            p.ring(
                x - r * 0.05,
                y - r * 0.05,
                r * 0.6,
                r * 0.12,
                alpha(tn.shade, 0.8),
            );
        }
        Kind::House => {
            let wall = Tones::of(Hue::White);
            p.rrect(
                x - r * 0.8,
                y - r * 0.2,
                r * 1.6,
                r * 1.15,
                r * 0.08,
                wall.shade,
            );
            p.rrect(
                x - r * 0.8,
                y - r * 0.2,
                r * 1.45,
                r * 1.15,
                r * 0.08,
                wall.face,
            );
            p.fill_poly(
                &[
                    (x - r, y - r * 0.15),
                    (x, y - r * 1.1),
                    (x + r, y - r * 0.15),
                ],
                tn.face,
            );
            p.rrect(
                x - r * 0.2,
                y + r * 0.35,
                r * 0.4,
                r * 0.6,
                r * 0.06,
                tn.shade,
            );
        }
        Kind::Wave => {
            let w = r * 2.0;
            let pts: Vec<(f32, f32)> = (0..=48)
                .map(|i| {
                    let u = i as f32 / 48.0;
                    let px = x - w + 2.0 * w * u;
                    (px, y + (u * TAU * 2.0 - t * 4.0 - q.rot).sin() * r * 0.55)
                })
                .collect();
            p.stroke_poly(&pts, r * 0.22, tn.face, false);
        }
        Kind::Meter => {
            let (w, h) = (r * 4.0, r * 0.65);
            p.rrect(x - w / 2.0, y - h / 2.0, w, h, h / 2.0, hex(0x0d1030));
            let fill = (w - 2.0) * q.value.clamp(0.0, 1.0);
            if fill > h * 0.4 {
                p.rrect(
                    x - w / 2.0 + 1.0,
                    y - h / 2.0 + 1.0,
                    fill,
                    h - 2.0,
                    (h - 2.0) / 2.0,
                    tn.face,
                );
            }
        }
        Kind::Text => {
            p.text(
                x,
                y,
                q.label,
                (r * pop(q.shown)).clamp(5.0, 18.0),
                tn.light,
                true,
            );
        }
    }
}

/// The half of a ball turned away from the light, in shadow.
fn night(p: &mut Pen, x: f32, y: f32, r: f32, light: Option<f32>) {
    let Some(toward) = light else {
        return;
    };
    let pts: Vec<(f32, f32)> = (0..=24)
        .map(|i| {
            let a = toward + PI / 2.0 + i as f32 * PI / 24.0;
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect();
    p.fill_poly(&pts, alpha(hex(0x0b0e26), 0.72));
}

/// Particles flowing along a gentle curve from one thing to another.
fn stream(p: &mut Pen, a: &Pose, b: &Pose, s: &Stream, secs: f32) {
    let vis = a.shown.min(b.shown);
    if vis < 0.05 {
        return;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy).max(1.0);
    let (nx, ny) = (-dy / d, dx / d);
    let tones = Tones::of(s.hue);
    let size = if s.kind == Kind::Dot { 2.6 } else { 3.4 };
    let speed = 70.0 / d; // trips per second
    for k in 0..s.count {
        let u = (secs * speed + k as f32 / s.count as f32).fract();
        let bend = (u * PI).sin() * d * 0.12 + (secs * 3.0 + k as f32).sin() * 1.2;
        let (x, y) = (a.x + dx * u + nx * bend, a.y + dy * u + ny * bend);
        let fade = ((u * 6.0).min(1.0) * ((1.0 - u) * 6.0).min(1.0)) * vis;
        let pose = Pose {
            kind: s.kind,
            x: x.clamp(7.0, W - 7.0),
            y: y.clamp(7.0, H - 7.0),
            size,
            shown: fade,
            tones,
            value: 0.0,
            label: "",
            rot: 0.0,
            glow: 0.0,
            pulse: 1.0,
            light: None,
        };
        if s.kind == Kind::Dot || s.kind == Kind::Ball {
            p.disc(pose.x, pose.y, size * 1.8, alpha(tones.light, 0.12 * fade));
            p.disc(
                pose.x,
                pose.y,
                size * fade.max(0.2),
                alpha(tones.face, fade),
            );
        } else {
            actor(p, &pose, secs);
        }
    }
}

/// Where an arrow's label goes: its middle, the unit normal to it, the text and how
/// visible.
type Note = ((f32, f32), (f32, f32), String, f32);

/// An arrow from one thing toward another that draws itself in at the start of the beat.
/// Its label is placed later, once the things' own labels are down.
fn arrow(p: &mut Pen, a: &Pose, b: &Pose, label: &str, f: f32) -> Option<Note> {
    let vis = a.shown.min(b.shown);
    if vis < 0.05 {
        return None;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy);
    let (ra, rb) = (a.size * 1.2 + 3.0, b.size * 1.2 + 4.0);
    if d < ra + rb + 4.0 {
        return None;
    }
    let (ux, uy) = (dx / d, dy / d);
    let start = (a.x + ux * ra, a.y + uy * ra);
    let len = (d - ra - rb) * ease((f / 0.35).min(1.0));
    let end = (start.0 + ux * len, start.1 + uy * len);
    let c = alpha(Color::WHITE, 0.9 * vis);
    p.line(start, end, 2.2, c);
    let head = 6.0;
    p.fill_poly(
        &[
            (end.0 + ux * head * 0.6, end.1 + uy * head * 0.6),
            (
                end.0 - ux * head * 0.6 - uy * head * 0.6,
                end.1 - uy * head * 0.6 + ux * head * 0.6,
            ),
            (
                end.0 - ux * head * 0.6 + uy * head * 0.6,
                end.1 - uy * head * 0.6 - ux * head * 0.6,
            ),
        ],
        c,
    );
    (!label.is_empty() && f > 0.3).then(|| {
        let mid = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
        (mid, (-uy, ux), label.to_string(), vis)
    })
}

/// An arrow's label beside its middle, on whichever side (and distance) is clear of the
/// labels already placed.
fn arrow_label(
    p: &mut Pen,
    mid: (f32, f32),
    normal: (f32, f32),
    text: &str,
    vis: f32,
    taken: &mut Vec<(f32, f32, f32, f32)>,
) {
    let size = 7.0;
    let (w, h) = pill_size(text, size);
    // Far enough out that the pill clears the line whichever way the arrow points.
    let base = (normal.0.abs() * w / 2.0 + normal.1.abs() * h / 2.0) + 3.0;
    let free = |(x, y): (f32, f32), taken: &[(f32, f32, f32, f32)]| {
        !taken.iter().any(|&(tx, ty, tw, th)| {
            (x - tx).abs() < (w + tw) / 2.0 && (y - ty).abs() < (h + th) / 2.0
        })
    };
    let mut spots = Vec::new();
    for extra in [0.0, 8.0, 16.0] {
        for sign in [-1.0, 1.0] {
            let d = sign * (base + extra);
            spots.push(fit(mid.0 + normal.0 * d, mid.1 + normal.1 * d, w, h));
        }
    }
    let at = spots
        .iter()
        .copied()
        .find(|&s| free(s, taken))
        .unwrap_or(spots[0]);
    taken.push((at.0, at.1, w, h));
    pill(p, at.0, at.1, text, size, vis);
}

/// A thing's name under it (or over it, near the bottom edge).
/// A thing's name under it, or over it when that place is taken by another label or is
/// off the bottom edge. `taken` holds the labels already placed (x, y, w, h).
fn label(p: &mut Pen, q: &Pose, taken: &mut Vec<(f32, f32, f32, f32)>) {
    let size = 7.5;
    let (w, h) = pill_size(q.label, size);
    let below = q.y + q.kind.bottom() * q.size + 7.0;
    let above = q.y - q.kind.reach().1 * q.size - 7.0;
    let clashes = |(x, y): (f32, f32), taken: &[(f32, f32, f32, f32)]| {
        let (x, y) = fit(x, y, w, h);
        taken.iter().any(|&(tx, ty, tw, th)| {
            (x - tx).abs() < (w + tw) / 2.0 && (y - ty).abs() < (h + th) / 2.0
        })
    };
    let mut at = (q.x, below);
    if below + h / 2.0 > H - 3.0 || clashes(at, taken) {
        let up = (q.x, above);
        if !clashes(up, taken) && above - h / 2.0 > 3.0 {
            at = up;
        } else {
            // Both taken: beside it, on the side with more room.
            let side = if q.x < W / 2.0 { 1.0 } else { -1.0 };
            at = (
                q.x + side * (q.kind.reach().0 * q.size + w / 2.0 + 4.0),
                q.y,
            );
        }
    }
    let (x, y) = fit(at.0, at.1, w, h);
    taken.push((x, y, w, h));
    pill(
        p,
        x,
        y,
        q.label,
        size,
        ((q.shown - 0.3) / 0.7).clamp(0.0, 1.0),
    );
}

fn pill_size(text: &str, size: f32) -> (f32, f32) {
    (text.chars().count() as f32 * size * 0.56 + 8.0, size + 4.5)
}

/// A box of `w` × `h` centred near (x, y), moved inside the frame.
fn fit(x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
    (
        x.clamp(w / 2.0 + 3.0, W - w / 2.0 - 3.0),
        y.clamp(h / 2.0 + 3.0, H - h / 2.0 - 3.0),
    )
}

/// Small white text on a dark rounded backing, kept inside the frame.
fn pill(p: &mut Pen, x: f32, y: f32, text: &str, size: f32, vis: f32) {
    let (w, h) = pill_size(text, size);
    let (x, y) = fit(x, y, w, h);
    p.rrect(
        x - w / 2.0,
        y - h / 2.0,
        w,
        h,
        h / 2.0,
        alpha(hex(LABEL_BACK), 0.6 * vis),
    );
    p.text(x, y, text, size, alpha(Color::WHITE, vis), true);
}

/// Scenes used as examples: by the tests, the frame renderer and placeholder replies.
pub const SAMPLES: [(&str, &str); 3] = [
    (
        "photosynthesis",
        "title: How a leaf makes sugar
sun = sun \"Sunlight\" at 42,46
leaf = leaf green \"Leaf\" at 165,100 size 30
water = drop sky \"Water\" at 120,178 size 8
air = ball grey \"CO2\" at 300,60 size 7
sugar = coin yellow \"Sugar\" at 270,150 hidden
oxygen = ball sky \"Oxygen\" at 265,40 size 6 hidden
beat: Sunlight falls on the leaf. Its green pigment soaks up the light's energy.
sun glow
sun emit yellow to leaf 6
leaf pulse
beat: Water comes up from the roots, and carbon dioxide comes in from the air.
water to 138,140
air to 205,92
beat: The leaf uses the light's energy to join them into sugar, its food.
water hide
air hide
sugar show
leaf emit yellow to sugar 4
arrow leaf sugar \"food\"
beat: Oxygen is left over, and the leaf lets it out into the air.
oxygen show
oxygen to 280,30
leaf emit sky to oxygen 3",
    ),
    (
        "moon-phases",
        "title: Why the Moon has phases
sun = sun \"Sun\" at 32,100 size 18
earth = planet blue \"Earth\" at 190,100 size 16
moon = moon \"Moon\" at 250,100 size 10
beat: The Sun always lights the half of the Moon that faces it.
sun glow
sun emit yellow to moon 5
beat: The Moon goes round the Earth about once a month.
moon orbit earth 0.5
beat: From Earth we see a different share of its lit half, so its shape seems to change.
moon orbit earth 0.5
arrow earth moon \"we look\"",
    ),
    (
        "heart",
        "title: How the heart pumps blood
heart = heart red \"Heart\" at 160,105 size 26
lungs = cloud pink \"Lungs\" at 160,30 size 18
body = person orange \"Body\" at 270,130 size 16
beat 3: The right side of the heart pumps used blood to the lungs.
heart pulse
heart emit blue to lungs 5
beat 3: In the lungs the blood picks up oxygen and turns bright red.
lungs glow
lungs emit red to heart 5
beat 3.5: The left side pumps the fresh blood out to the whole body.
heart pulse
heart emit red to body 6
arrow heart body \"oxygen\"",
    ),
];

/// A sample scene's body that fits a question, for placeholder replies (no AI connected).
pub fn for_question(question: &str) -> Option<&'static str> {
    let q = question.to_lowercase();
    let pick = |words: &[&str], name: &str| {
        words
            .iter()
            .any(|w| q.contains(w))
            .then(|| SAMPLES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b))
            .flatten()
    };
    pick(&["leaf", "plant", "photosynth"], "photosynthesis")
        .or_else(|| pick(&["moon", "phase"], "moon-phases"))
        .or_else(|| pick(&["heart", "blood"], "heart"))
}

/// A sample scene by name.
pub fn sample(name: &str) -> Option<Scene> {
    SAMPLES
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, body)| Scene::parse(body))
}

/// Instructions for an AI model on writing a scene, for the system prompt.
pub fn prompt_guide() -> String {
    let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
    let hues: Vec<&str> = Hue::ALL.iter().map(|h| h.name()).collect();
    format!(
        "When no named animation fits, draw your own: a ```scene block the app turns into a \
short looping animation in a flat, bright explainer style. Show the mechanism you are \
explaining (what moves where, what turns into what, what causes what), never decoration. \
Format, one instruction per line:\n\n\
```scene\n\
title: How a leaf makes sugar\n\
sun = sun \"Sunlight\" at 42,46\n\
leaf = leaf green \"Leaf\" at 165,100 size 30\n\
water = drop sky \"Water\" at 120,178 size 8\n\
sugar = coin yellow \"Sugar\" at 270,150 hidden\n\
beat: Sunlight falls on the leaf, which soaks up its energy.\n\
sun emit yellow to leaf\n\
sun glow\n\
beat: Water comes up from the roots into the leaf.\n\
water to 150,118\n\
beat: The leaf uses that energy to build sugar, its food.\n\
water hide\n\
sugar show\n\
arrow leaf sugar \"food\"\n\
```\n\n\
Rules: the frame is 320 wide and 200 high, x from the left, y from the top; keep things \
about 20 inside the edges and labels short (one to three words). Declare up to 12 things \
first, as `id = kind [colour] [\"label\"] at x,y [size n] [hidden]`; size is roughly the \
radius (about 4 to 30). Kinds: {}. Colours: {}. A `molecule` is bent with three atoms, \
like water; for any other shape use balls joined with `link`. When a scene has a `sun`, \
every `moon` and `planet` is lit on the side facing it and dark on the other. Then write two to five beats, each \
`beat: caption` (or `beat 4: caption` for 4 seconds), where the caption is one plain \
sentence saying what happens now and why; the lines under a beat say what changes in it: \
`id to x,y` (or `id to other`), `id size n`, `id show`, `id hide`, `id colour c`, `id \
label \"text\"`, `id value 0.7` (a meter's level), `id orbit other [turns]`, `id spin \
[turns]`, `id pulse`, `id shake`, `id glow`, `id emit [colour] [kind] to other [count]` \
(particles flowing: light, heat, blood, money, signals), `arrow a b \"label\"` (cause or \
flow, for that beat) and `link a b` / `unlink a b` (a line that stays: a bond, a wire, a \
road). Lay a process out left to right, show amounts with size or a meter, and make the \
captions tell the story on their own.",
        kinds.join(", "),
        hues.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_samples() -> Vec<Scene> {
        SAMPLES
            .iter()
            .map(|(n, body)| Scene::parse(body).unwrap_or_else(|| panic!("{n} parses")))
            .collect()
    }

    #[test]
    fn samples_parse_with_their_beats() {
        let s = all_samples();
        assert_eq!(s[0].title, "How a leaf makes sugar");
        assert_eq!(s[0].actors.len(), 6);
        assert_eq!(s[0].beats(), 4);
        assert_eq!(s[1].beats(), 3);
        assert_eq!(s[2].beats[0].secs, 3.0);
        assert!(s[0].beats[0].streams.len() == 1);
        assert_eq!(s[0].beats[2].arrows[0].2, "food");
    }

    #[test]
    fn captions_follow_the_beats() {
        let s = sample("photosynthesis").unwrap();
        let mut seen = Vec::new();
        for k in 0..200 {
            let c = s.caption(s.period() * k as f32 / 200.0);
            if seen.last() != Some(&c) {
                seen.push(c);
            }
        }
        assert_eq!(seen.len(), 4, "each beat's caption in turn: {seen:?}");
        assert!(seen[0].starts_with("Sunlight"));
        assert!(seen[3].starts_with("Oxygen"));
    }

    #[test]
    fn things_move_to_where_a_beat_sends_them() {
        let s = sample("photosynthesis").unwrap();
        let water = 2;
        // End of beat 2 (the water has risen to the leaf), and before it starts.
        let b0 = s.beats[0].secs;
        let mid = b0 + s.beats[1].secs * 0.95;
        let p = s.poses(mid);
        assert!((p[water].x - 138.0).abs() < 0.5 && (p[water].y - 140.0).abs() < 0.5);
        let p = s.poses(0.1);
        assert!((p[water].y - 178.0).abs() < 0.5);
        // Hidden things are hidden until shown; then they pop in.
        let sugar = 4;
        assert_eq!(s.poses(0.1)[sugar].shown, 0.0);
        let b2_end: f32 = s.beats[..3].iter().map(|b| b.secs).sum::<f32>() - 0.05;
        assert_eq!(s.poses(b2_end)[sugar].shown, 1.0);
    }

    #[test]
    fn an_orbit_goes_round_and_carries_on_from_where_it_stopped() {
        let s = sample("moon-phases").unwrap();
        let (moon, earth) = (2, 1);
        let start = s.beats[0].secs;
        let half = start + s.beats[1].secs;
        let p = s.poses(start + 0.001);
        let r0 = (p[moon].x - p[earth].x).hypot(p[moon].y - p[earth].y);
        assert!((r0 - 60.0).abs() < 0.5, "radius {r0}");
        // Half a turn later the Moon is on the far side of the Earth.
        let p = s.poses(half - 0.001);
        assert!((p[moon].x - 130.0).abs() < 1.0, "x {}", p[moon].x);
        let q = s.poses(half + 0.001);
        assert!((q[moon].x - p[moon].x).abs() < 1.0, "no jump between beats");
    }

    #[test]
    fn every_frame_stays_in_the_design_box() {
        let mut scenes = all_samples();
        // A careless scene: things at the edges, too big, orbiting off the frame.
        scenes.push(
            Scene::parse(
                "a = sun at 0,0 size 90\nb = wave at 320,200\nc = ball at 300,100\n\
                 beat: x\nc orbit a 2\nb to -50,400\na emit to c 9\narrow a c \"a long label here\"",
            )
            .unwrap(),
        );
        for s in &scenes {
            for k in 0..96 {
                let t = s.period() * k as f32 / 96.0;
                for shape in s.draw(t) {
                    for (x, y) in shape.points() {
                        assert!(
                            (-1.0..=W + 1.0).contains(&x) && (-1.0..=H + 1.0).contains(&y),
                            "{} at t={t}: ({x}, {y}) outside the frame",
                            s.heading()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn mistakes_cost_a_line_not_the_scene() {
        let s = Scene::parse(
            "title: Test\nx = unicorn purpleish \"X\" at 50, 60\ny = ball\n\
             nonsense line here\nbeat: First.\nx to (100, 120)\nghost to 5,5\nx frobnicate\n\
             beat: Second.\ny emit to nobody\nx colour teal",
        )
        .unwrap();
        assert_eq!(s.actors.len(), 2);
        assert_eq!(s.actors[0].kind, Kind::Ball, "an unknown kind is a ball");
        assert_eq!((s.actors[0].start.x, s.actors[0].start.y), (50.0, 60.0));
        assert_eq!((s.beats[0].ends[0].x, s.beats[0].ends[0].y), (100.0, 120.0));
        assert!(s.beats[1].streams.is_empty());
        assert_eq!(s.beats[1].ends[0].hue, Hue::Teal);
        // Nothing to show, or no beat: no scene.
        assert!(Scene::parse("title: Empty").is_none());
        assert!(Scene::parse("a = ball at 10,10").is_none());
        assert!(Scene::parse("beat: Only words").is_none());
    }

    #[test]
    fn a_beat_without_a_time_lasts_long_enough_to_read() {
        assert_eq!(read_secs("Short."), 2.5);
        let long = "word ".repeat(30);
        assert_eq!(read_secs(&long), 6.0);
        let s = Scene::parse("a = ball\nbeat 0.2: too fast\nbeat 99: too slow").unwrap();
        assert_eq!((s.beats[0].secs, s.beats[1].secs), (1.5, 9.0));
    }

    #[test]
    fn points_read_in_several_spellings() {
        for line in [
            "at 10,20",
            "at 10, 20",
            "at (10,20)",
            "at 10 20",
            "at 10 ,20",
        ] {
            let ws = words(line);
            assert_eq!(point(&ws, 1).map(|p| p.0), Some((10.0, 20.0)), "{line}");
        }
        assert_eq!(point(&words("at \"10,20\""), 1), None);
    }

    #[test]
    fn the_backdrop_is_as_many_shapes_as_counted() {
        let mut p = Pen::default();
        backdrop(&mut p, 1.0);
        assert_eq!(p.shapes.len(), BACKDROP_SHAPES);
    }

    #[test]
    fn frames_export_as_valid_svg() {
        for s in all_samples() {
            let svg = crate::animations::to_svg(&s.frame(s.period() * 0.4), 2.0);
            resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())
                .unwrap_or_else(|e| panic!("{}: {e}", s.heading()));
        }
    }

    #[test]
    fn the_prompt_lists_every_kind_and_colour() {
        let g = prompt_guide();
        for k in Kind::ALL {
            assert!(g.contains(k.name()));
        }
        for h in Hue::ALL {
            assert!(g.contains(h.name()));
        }
        // Its own example is a valid scene.
        let start = g.find("```scene\n").unwrap() + 9;
        let end = start + g[start..].find("```").unwrap();
        assert!(Scene::parse(&g[start..end]).is_some());
    }
}
