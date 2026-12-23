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
//!
//! In a conversation the picture follows the voice instead of looping: while sentence *k*
//! is spoken the board draws [`Scene::hold`]`(k, seconds)`, which plays beat *k* once and
//! then stays there. [`Scene::things_at`] says what can be pointed at.

use std::f32::consts::{PI, TAU};

use iced::Color;

use crate::animations::{alpha, AskDiagram, Diagram, Pen, Shape, DESIGN_SIZE};
use crate::pixel;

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
/// The cyan of Mnemo's visor, for the ring round what is pointed at.
const VISOR: u32 = 0x7cf0ff;
const INK: u32 = 0x1b1d3a;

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
    /// A box with its label written inside: an idea, a step, a cause.
    Card,
    /// An upright bar that grows with `value`, with its label under it.
    Bar,
    /// A line of time, left to right, with a marker at `value`.
    Timeline,
    /// The two axes of a graph, with a name each.
    Axes,
    /// Land (or sea) across the whole frame, from its `y` down.
    Ground,
    Mountain,
    Book,
    Brain,
    /// A nerve cell; the signal is at `value` along it (0 is quiet).
    Neuron,
    /// A glass flask, filled to `value`.
    Flask,
    /// A battery, charged to `value`.
    Battery,
    /// A lamp: dark until it glows.
    Bulb,
    Computer,
    Flag,
}

impl Kind {
    pub const ALL: [Kind; 39] = [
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
        Kind::Card,
        Kind::Bar,
        Kind::Timeline,
        Kind::Axes,
        Kind::Ground,
        Kind::Mountain,
        Kind::Book,
        Kind::Brain,
        Kind::Neuron,
        Kind::Flask,
        Kind::Battery,
        Kind::Bulb,
        Kind::Computer,
        Kind::Flag,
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
            Kind::Card => "box",
            Kind::Bar => "bar",
            Kind::Timeline => "timeline",
            Kind::Axes => "axes",
            Kind::Ground => "ground",
            Kind::Mountain => "mountain",
            Kind::Book => "book",
            Kind::Brain => "brain",
            Kind::Neuron => "neuron",
            Kind::Flask => "flask",
            Kind::Battery => "battery",
            Kind::Bulb => "bulb",
            Kind::Computer => "computer",
            Kind::Flag => "flag",
        }
    }

    fn from_word(w: &str) -> Option<Kind> {
        let w = w.to_ascii_lowercase();
        let w = match w.as_str() {
            "circle" | "particle" | "sphere" => "ball",
            "creature" | "critter" | "character" => "blob",
            "earth" | "world" => "planet",
            "square" | "cube" | "brick" => "block",
            "card" | "panel" | "step" | "idea" => "box",
            "column" => "bar",
            "axis" | "graph" | "chart" => "axes",
            "land" | "soil" | "sea" | "ocean" => "ground",
            "hill" | "volcano" => "mountain",
            "nerve" => "neuron",
            "beaker" | "tube" => "flask",
            "lamp" | "lightbulb" => "bulb",
            "laptop" | "phone" | "screen" => "computer",
            "page" | "scroll" => "book",
            "water" | "raindrop" => "drop",
            "fire" => "flame",
            "lightning" | "spark" | "energy" => "bolt",
            "money" => "coin",
            "label" | "word" => "text",
            "gauge" => "meter",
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
            Kind::Bar | Kind::Battery => 14.0,
            Kind::Card | Kind::Bulb | Kind::Flask | Kind::Computer | Kind::Flag => 17.0,
            Kind::Book | Kind::Neuron => 20.0,
            Kind::Brain => 22.0,
            Kind::Mountain => 28.0,
            Kind::Timeline | Kind::Axes | Kind::Ground => 40.0,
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
            Kind::Card | Kind::Bar | Kind::Neuron | Kind::Book => Hue::Blue,
            Kind::Timeline | Kind::Bulb => Hue::Yellow,
            Kind::Axes => Hue::White,
            Kind::Ground | Kind::Battery => Hue::Green,
            Kind::Mountain | Kind::Computer => Hue::Grey,
            Kind::Brain => Hue::Pink,
            Kind::Flask => Hue::Teal,
            Kind::Flag => Hue::Red,
        }
    }

    /// The level a thing starts at when its line gives none.
    fn default_value(self) -> f32 {
        match self {
            Kind::Timeline | Kind::Neuron => 0.0,
            Kind::Battery => 1.0,
            _ => 0.5,
        }
    }

    /// The most letters its label can have: words written inside or alone may be a phrase.
    fn label_max(self) -> usize {
        match self {
            Kind::Card => 60,
            Kind::Text => 80,
            Kind::Axes => 53,
            _ => 26,
        }
    }

    /// Whether it writes its own label (so no name tag is put beside it).
    fn writes_label(self) -> bool {
        matches!(self, Kind::Text | Kind::Card | Kind::Axes)
    }

    /// Whether it is scenery other things stand on: drawn first, and never in the way.
    fn is_backdrop(self) -> bool {
        matches!(self, Kind::Axes | Kind::Ground)
    }

    /// Whether it is much wider or taller than its size, so its edge is a box, not a ring.
    fn is_boxy(self) -> bool {
        matches!(
            self,
            Kind::Text
                | Kind::Card
                | Kind::Bar
                | Kind::Timeline
                | Kind::Axes
                | Kind::Neuron
                | Kind::Battery
                | Kind::Meter
                | Kind::Wave
                | Kind::Book
                | Kind::Mountain
                | Kind::Computer
        )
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
            Kind::Bar => 2.6,
            Kind::Timeline => 0.2,
            Kind::Axes => 1.7,
            Kind::Mountain | Kind::Computer => 0.95,
            Kind::Book | Kind::Neuron => 0.85,
            Kind::Battery => 0.65,
            Kind::Bulb | Kind::Flag | Kind::Flask => 1.15,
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
            Kind::Card => (2.0, 1.0),
            Kind::Bar => (0.95, 2.65),
            Kind::Timeline => (3.5, 0.25),
            Kind::Axes => (3.0, 1.7),
            Kind::Ground => (0.1, 0.1),
            Kind::Mountain => (1.4, 1.05),
            Kind::Book => (1.3, 0.9),
            Kind::Brain => (1.2, 1.05),
            Kind::Neuron => (2.1, 0.85),
            Kind::Flask => (0.95, 1.2),
            Kind::Battery => (1.35, 0.65),
            Kind::Bulb => (1.0, 1.2),
            Kind::Computer => (1.3, 1.0),
            Kind::Flag => (0.95, 1.2),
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

/// What a joining line is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkKind {
    Line,
    /// A tube things flow through.
    Pipe,
    /// A coloured cable.
    Wire,
}

/// A line joining two things until it is taken away: a bond, a road, a pipe, a wire. Two
/// gears joined this way turn together: teeth meshed when they are near each other, by a
/// belt when they are apart.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Link {
    a: usize,
    b: usize,
    kind: LinkKind,
    hue: Option<Hue>,
}

impl Link {
    fn joins(&self, a: usize, b: usize) -> bool {
        (self.a, self.b) == (a, b) || (self.a, self.b) == (b, a)
    }
}

/// Where a label sits beside its thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Below,
    Above,
    Right,
    Left,
    BelowRight,
    BelowLeft,
    AboveRight,
    AboveLeft,
}

impl Side {
    /// In the order they are preferred.
    const ALL: [Side; 8] = [
        Side::Below,
        Side::Above,
        Side::Right,
        Side::Left,
        Side::BelowRight,
        Side::BelowLeft,
        Side::AboveRight,
        Side::AboveLeft,
    ];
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
    links: Vec<Link>,
    /// Which side of each thing its label sits on, and where along each arrow (−1 to 1)
    /// and how far off it (signed) that arrow's label sits: chosen once, when the scene is
    /// read, so that nothing is covered at any moment of the beat.
    sides: Vec<Side>,
    notes: Vec<(f32, f32)>,
}

/// A labelled thing in the picture at one moment, in its 320 × 200 coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub label: String,
    pub centre: (f32, f32),
    /// Half its width and half its height.
    pub reach: (f32, f32),
    pub visible: bool,
    /// Its name tag: the middle, and half its width and height.
    pub tag: Option<((f32, f32), (f32, f32))>,
}

/// A moment of a scene: a beat, and how far into it.
#[derive(Debug, Clone, Copy)]
struct Moment {
    beat: usize,
    /// Seconds into the beat.
    secs: f32,
    /// How far through the beat (0–1).
    f: f32,
    /// The same, but going on past 1 while the beat is held for a longer sentence.
    run: f32,
    /// How far past its end (in beats) the beat before was held.
    over: f32,
    /// The clock of idle life (twinkling, bobbing).
    clock: f32,
}

/// A held moment is a whole number below zero that packs the beat, how long the beat before
/// was on, and the seconds into this one, both in tenths of a second (the pixel art's own
/// step). It fits a float exactly.
const HOLD_STEPS: u32 = 1024;

/// A scene the tutor wrote: things, and beats that move them, each with a caption.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub title: String,
    actors: Vec<Actor>,
    beats: Vec<Beat>,
    links: Vec<Link>,
    /// The headings of the left and right halves when the picture compares two things.
    split: Option<(String, String)>,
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
            split: None,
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
                        sides: Vec::new(),
                        notes: Vec::new(),
                    });
                    continue;
                }
            }
            let ws = words(line);
            if !ws.is_empty() && !ws[0].1 && ws[0].0.eq_ignore_ascii_case("split") {
                let mut names = ws.iter().filter(|w| w.1).map(|w| short(&w.0, 24));
                scene.split = Some((
                    names.next().unwrap_or_default(),
                    names.next().unwrap_or_default(),
                ));
                continue;
            }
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
        if scene.beats.is_empty() || scene.actors.is_empty() {
            return None;
        }
        scene.place_labels();
        Some(scene)
    }

    /// The states being written now: the last beat's ends, or the starts.
    fn current(&self) -> Vec<State> {
        match self.beats.last() {
            Some(b) => b.ends.clone(),
            None => self.actors.iter().map(|a| a.start.clone()).collect(),
        }
    }

    fn links_now(&self) -> Vec<Link> {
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
        let mut value = None;
        let mut i = 0;
        while i < ws.len() {
            let (w, quoted) = (&ws[i].0, ws[i].1);
            let lw = w.to_ascii_lowercase();
            if quoted {
                // A second one names the other axis of a graph.
                if !label.is_empty() {
                    label.push('|');
                }
                label.push_str(&short(w, 80));
            } else if lw == "at" {
                if let Some((p, n)) = point(ws, i + 1) {
                    at = Some(p);
                    i += n;
                }
            } else if lw == "size" {
                size = ws.get(i + 1).and_then(|w| number(&w.0));
                i += 1;
            } else if lw == "value" {
                value = ws.get(i + 1).and_then(|w| number(&w.0)).map(fraction);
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
        if kind != Kind::Axes {
            label = label.split('|').next().unwrap_or_default().to_string();
        }
        label = short(&label, kind.label_max());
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
                value: value.unwrap_or(kind.default_value()),
                label,
            },
        });
    }

    /// One line inside (or before) a beat: `id verb …`, `arrow a b "label"`, `link a b`.
    fn action(&mut self, ws: &[(String, bool)], ids: &[String]) {
        let find = |w: &str| ids.iter().position(|id| *id == clean_id(w));
        let kinds: Vec<Kind> = self.actors.iter().map(|a| a.kind).collect();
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
            if first == "arrow" {
                if let Some(beat) = self.beats.last_mut().filter(|b| b.arrows.len() < 6) {
                    beat.arrows.push((a, b, label));
                }
                return;
            }
            let rest = || ws.iter().skip(3).filter(|w| !w.1).map(|w| w.0.as_str());
            let kind = rest()
                .find_map(|w| match w.to_ascii_lowercase().as_str() {
                    "pipe" | "tube" => Some(LinkKind::Pipe),
                    "wire" | "cable" => Some(LinkKind::Wire),
                    _ => None,
                })
                .unwrap_or(LinkKind::Line);
            let hue = rest().find_map(Hue::from_word);
            let links = match self.beats.last_mut() {
                Some(beat) => &mut beat.links,
                None => &mut self.links,
            };
            links.retain(|l| !l.joins(a, b));
            if first == "link" {
                links.push(Link { a, b, kind, hue });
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
                    let u = (dx / d, dy / d);
                    let gap = (edge(kinds[j], other.size, &other.label, u)
                        + edge(kinds[i], s.size, &s.label, u))
                        * 0.9;
                    (s.x, s.y) = (other.x + u.0 * gap, other.y + u.1 * gap);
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
                    self.state_mut(i).label = short(&w.0, kinds[i].label_max());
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
            let mut states: Vec<State> = self.actors.iter().map(|a| a.start.clone()).collect();
            mesh_gears(&kinds, &mut states, &self.links);
            for (a, s) in self.actors.iter_mut().zip(states) {
                a.start = s;
            }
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
        mesh_gears(&kinds, &mut beat.ends, &beat.links);
    }

    /// Seconds per loop: every beat, then a short pause.
    pub fn period(&self) -> f32 {
        self.beats.iter().map(|b| b.secs).sum::<f32>() + END_HOLD
    }

    /// How many beats the scene has.
    pub fn beats(&self) -> usize {
        self.beats.len()
    }

    /// When beat `k` starts and ends, in seconds from the start of the loop.
    pub fn beat_span(&self, k: usize) -> (f32, f32) {
        let k = k.min(self.beats.len() - 1);
        let start: f32 = self.beats[..k].iter().map(|b| b.secs).sum();
        (start, start + self.beats[k].secs)
    }

    /// Which beat shows at `t`: a time in the loop, or one made by [`Scene::hold`].
    pub fn beat_index(&self, t: f32) -> usize {
        self.moment(t).beat
    }

    /// The caption of beat `k` (the last one's past the end).
    pub fn caption_at_beat(&self, k: usize) -> &str {
        &self.beats[k.min(self.beats.len() - 1)].caption
    }

    /// The time to draw when beat `k` has been showing for `secs` seconds, however long
    /// that is: what moves, moves once and stays where it ended; what goes on (orbits,
    /// spins, glows, pulses, streams, twinkling) goes on. Give the result to [`Scene::frame`],
    /// [`Scene::board`], [`Scene::things_at`] or [`Scene::caption`] as it is, and ask again
    /// for each frame: past the end of the beat it is a marker, not seconds to add to.
    pub fn hold(&self, k: usize, secs: f32) -> f32 {
        let k = k.min(self.beats.len() - 1);
        let (start, end) = self.beat_span(k);
        let t = start + tidy(secs);
        if t < end - 0.01 {
            t
        } else {
            self.hold_after(k, secs, 0.0)
        }
    }

    /// [`Scene::hold`], knowing that the beat before was on for `before` seconds: things
    /// still going round then carry on from where they were instead of jumping.
    pub fn hold_after(&self, k: usize, secs: f32, before: f32) -> f32 {
        let k = k.min(self.beats.len() - 1) as u32;
        let steps = |s: f32| ((tidy(s) * pixel::FPS + 0.01) as u32).min(HOLD_STEPS - 1);
        let code = (k * HOLD_STEPS + steps(before)) * HOLD_STEPS + steps(secs);
        -(code as f32) - 1.0
    }

    /// Reads a time back: a held one, or seconds into the loop.
    fn moment(&self, t: f32) -> Moment {
        if t <= -1.0 && t.is_finite() {
            let code = (-t - 1.0) as u32;
            let beat = ((code / HOLD_STEPS / HOLD_STEPS) as usize).min(self.beats.len() - 1);
            let secs = (code % HOLD_STEPS) as f32 / pixel::FPS;
            let before = (code / HOLD_STEPS % HOLD_STEPS) as f32 / pixel::FPS;
            let run = secs / self.beats[beat].secs;
            let extra = match beat {
                0 => 0.0,
                b => (before - self.beats[b - 1].secs).max(0.0),
            };
            return Moment {
                beat,
                secs,
                f: run.min(1.0),
                run,
                over: match beat {
                    0 => 0.0,
                    b => extra / self.beats[b - 1].secs,
                },
                clock: self.beat_span(beat).0 + extra + secs,
            };
        }
        let clock = tidy(t.rem_euclid(self.period()));
        let mut u = clock;
        let mut beat = 0;
        while beat + 1 < self.beats.len() && u >= self.beats[beat].secs {
            u -= self.beats[beat].secs;
            beat += 1;
        }
        let f = (u / self.beats[beat].secs).min(1.0);
        Moment {
            beat,
            secs: u,
            f,
            run: f,
            over: 0.0,
            clock,
        }
    }

    /// The caption for the moment `t`: what is happening in this beat, and why.
    pub fn caption(&self, t: f32) -> String {
        self.beats[self.beat_index(t)].caption.clone()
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

    /// The scene for the board: on the finer pixel grid, with a ring round the thing under
    /// the pointer. A click on a thing publishes `on_ask` of its label.
    pub fn board<'a, Message>(
        &self,
        t: f32,
        on_ask: impl Fn(String) -> Message + 'a,
    ) -> AskDiagram<'a, Message> {
        AskDiagram {
            shapes: self.board_frame(t),
            things: self.things_at(t),
            on_ask: Box::new(on_ask),
        }
    }

    /// The scene as the chat shows it at `t`: [`Scene::draw`] as pixel art, stepping a few
    /// frames a second, with the backdrop left without outlines.
    pub fn frame(&self, t: f32) -> Vec<Shape> {
        pixel::pixelate(&self.draw(stepped(t)), BACKDROP_SHAPES)
    }

    /// [`Scene::frame`] on the finer grid and without its night sky's plain part, for
    /// showing it large on the board, which is that sky.
    pub fn board_frame(&self, t: f32) -> Vec<Shape> {
        pixel::cut_out(
            &self.draw(stepped(t)),
            BACKDROP_SHAPES,
            BACKDROP_PLAIN,
            pixel::BOARD_COLS,
        )
    }

    /// [`Scene::draw`] without its night sky, for a picture that brings its own.
    pub fn draw_things(&self, t: f32) -> Vec<Shape> {
        self.draw(t).split_off(BACKDROP_SHAPES)
    }

    /// Every labelled thing at `t`, hidden ones too, in the order they were declared.
    pub fn things_at(&self, t: f32) -> Vec<Thing> {
        let m = self.moment(stepped(t));
        let poses = self.poses_at(m);
        let mut things: Vec<Thing> = Vec::new();
        for (i, q) in poses.iter().enumerate() {
            if q.label.is_empty() {
                continue;
            }
            let (centre, reach) = q.body();
            things.push(Thing {
                label: q.label.replace('|', " and "),
                centre,
                reach,
                visible: q.shown > 0.5,
                tag: (!q.kind.writes_label()).then(|| {
                    let (w, h) = pill_size(q.label, LABEL_SIZE);
                    (self.label_spot(m, i, q), (w / 2.0, h / 2.0))
                }),
            });
        }
        things
    }

    /// The labelled thing at a point of the picture (see
    /// [`crate::animations::design_point`]): the one the point is on (the smallest, where
    /// they overlap), or the nearest within a small margin.
    pub fn thing_at(&self, t: f32, point: (f32, f32)) -> Option<Thing> {
        pick(&self.things_at(t), point).cloned()
    }

    /// Where each thing is and how it looks at `t` (shown is 0–1 while appearing).
    #[cfg(test)]
    fn poses(&self, t: f32) -> Vec<Pose<'_>> {
        self.poses_at(self.moment(t))
    }

    /// The states before beat `b` starts.
    fn before(&self, b: usize) -> Vec<&State> {
        if b == 0 {
            self.actors.iter().map(|a| &a.start).collect()
        } else {
            self.beats[b - 1].ends.iter().collect()
        }
    }

    /// How far a thing has turned by the end of beat `b`, if each beat ran its own time.
    fn turned(&self, i: usize, b: usize) -> f32 {
        self.beats[..b]
            .iter()
            .map(|b| b.spin(i).unwrap_or(0.0) * TAU)
            .sum()
    }

    fn poses_at(&self, m: Moment) -> Vec<Pose<'_>> {
        let Moment { beat: b, secs, .. } = m;
        let beat = &self.beats[b];
        let from = self.before(b);
        let e = m.eased();
        let mut poses: Vec<Pose> = self
            .actors
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let (s0, s1) = (from[i], &beat.ends[i]);
                let vis = |s: &State| if s.shown { 1.0 } else { 0.0 };
                let (mut x0, mut y0, mut rot) = (s0.x, s0.y, self.turned(i, b));
                if m.over > 0.0 {
                    // The beat before was held: start from where it really stopped.
                    let last = &self.beats[b - 1];
                    if let Some((centre, turns)) = last.orbit(i) {
                        let was = self.before(b - 1);
                        let (r, a0) = orbit_start(was[i], was[centre]);
                        let at = a0 + turns * TAU * (1.0 + m.over);
                        let c = &last.ends[centre];
                        (x0, y0) = inside(a.kind, s0.size, c.x + r * at.cos(), c.y + r * at.sin());
                    }
                    rot += wrap(last.spin(i).unwrap_or(0.0) * TAU * m.over) * (1.0 - e);
                }
                Pose {
                    kind: a.kind,
                    x: lerp(x0, s1.x, e),
                    y: lerp(y0, s1.y, e),
                    size: lerp(s0.size, s1.size, e),
                    shown: lerp(vis(s0), vis(s1), e),
                    tones: Tones::between(s0.hue, s1.hue, e),
                    value: lerp(s0.value, s1.value, e),
                    label: if e < 0.5 { &s0.label } else { &s1.label },
                    rot,
                    glow: 0.0,
                    pulse: 1.0,
                    light: None,
                }
            })
            .collect();
        for &(i, motion) in &beat.motions {
            match motion {
                Motion::Orbit { centre, turns } => {
                    let (r, a0) = orbit_start(from[i], from[centre]);
                    let carried = match (m.over > 0.0).then(|| self.beats[b - 1].orbit(i)) {
                        Some(Some((c, before))) if c == centre => {
                            wrap(before * TAU * m.over) * (1.0 - e)
                        }
                        _ => 0.0,
                    };
                    let a = a0 + turns * TAU * m.run + carried;
                    let (cx, cy) = (poses[centre].x, poses[centre].y);
                    let p = &mut poses[i];
                    (p.x, p.y) = inside(p.kind, p.size, cx + r * a.cos(), cy + r * a.sin());
                }
                Motion::Spin(turns) => poses[i].rot += turns * TAU * m.run,
                Motion::Pulse => {
                    poses[i].pulse = 1.0 + 0.12 * (secs * TAU / 0.9).sin().powi(2);
                }
                Motion::Shake => poses[i].x += 1.4 * (secs * 37.0).sin(),
                Motion::Glow => poses[i].glow = 0.75 + 0.25 * (secs * TAU / 1.6).sin(),
            }
        }
        self.drive_gears(beat, &mut poses);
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
        for q in poses.iter_mut().filter(|q| q.kind.writes_label()) {
            // Words can be wider than the thing's size says.
            let (hw, up, down) = extent(q.kind, q.size, q.label);
            q.x = keep(q.x, hw + 3.0, W - hw - 3.0);
            q.y = keep(q.y, up + 3.0, H - down - 3.0);
        }
        poses
    }

    /// Turns every gear linked to a turning one: the other way with the teeth meshed when
    /// they touch, the same way by a belt when they are apart, and faster or slower by
    /// their numbers of teeth.
    fn drive_gears(&self, beat: &Beat, poses: &mut [Pose]) {
        let gear = |i: usize| self.actors[i].kind == Kind::Gear;
        let spins = |i: usize| self.beats.iter().any(|b| b.spin(i).is_some());
        let mut done = vec![false; poses.len()];
        // Gears the scene turns itself drive the rest.
        let mut order: Vec<usize> = (0..poses.len()).filter(|&i| gear(i)).collect();
        order.sort_by_key(|&i| !spins(i));
        for root in order {
            if done[root] {
                continue;
            }
            done[root] = true;
            let mut next = vec![root];
            while let Some(a) = next.pop() {
                for l in &beat.links {
                    let b = match (l.a == a, l.b == a) {
                        (true, _) => l.b,
                        (_, true) => l.a,
                        _ => continue,
                    };
                    if done[b] || !gear(b) {
                        continue;
                    }
                    done[b] = true;
                    let (na, nb) = (
                        gear_teeth(beat.ends[a].size) as f32,
                        gear_teeth(beat.ends[b].size) as f32,
                    );
                    let turn = poses[a].rot * na / nb;
                    poses[b].rot = if meshed(&beat.ends[a], &beat.ends[b]) {
                        // Angles run anticlockwise with y up, as the gear is drawn. A tooth
                        // of one falls in a gap of the other on the line between them.
                        let (dx, dy) = (poses[b].x - poses[a].x, poses[a].y - poses[b].y);
                        let toward = dy.atan2(dx);
                        toward + PI - TAU / nb * (0.5 - toward * na / TAU) - turn
                    } else {
                        turn
                    };
                    next.push(b);
                }
            }
        }
    }

    /// Chooses where every label goes in every beat, so that labels cover neither each
    /// other nor the things, arrows and lines, at any moment of the beat.
    fn place_labels(&mut self) {
        for b in 0..self.beats.len() {
            let beat = &self.beats[b];
            let round = beat
                .motions
                .iter()
                .any(|(_, m)| matches!(m, Motion::Orbit { .. }));
            let mut at = vec![0.35, 0.65, 0.85, 1.0];
            if round {
                at.extend([1.2, 1.4, 1.6, 1.8, 2.0]);
            }
            // What is in the way at each sampled moment, weighing the settled one most.
            let samples: Vec<(f32, Vec<Pose>)> = at
                .into_iter()
                .map(|run| {
                    let weight = if run == 1.0 { 3.0 } else { 1.0 };
                    let m = Moment {
                        beat: b,
                        secs: run * beat.secs,
                        f: run.min(1.0),
                        run,
                        over: 0.0,
                        clock: 0.0,
                    };
                    (weight, self.poses_at(m))
                })
                .collect();
            let arrows: Vec<(usize, usize)> = beat.arrows.iter().map(|a| (a.0, a.1)).collect();
            // The boxes labels must stay off, for each sample.
            let mut taken: Vec<Vec<Area>> = Vec::new();
            for (_, poses) in &samples {
                let mut areas = Vec::new();
                for q in poses.iter().filter(|q| q.shown > 0.3) {
                    if q.kind == Kind::Axes {
                        areas.extend(
                            axes_names(q)
                                .iter()
                                .map(|(_, a)| Area { weight: 8.0, ..*a }),
                        );
                    } else if !q.kind.is_backdrop() {
                        let ((x, y), (hw, hh)) = q.body();
                        // A body's corners are mostly empty: count a little inside it.
                        let k = if q.kind.is_boxy() { 1.0 } else { 0.9 };
                        areas.push(Area::new(x, y, hw * k, hh * k, 4.0));
                    }
                }
                if let Some(names) = &self.split {
                    areas.extend(split_names(names).map(|(_, a)| a));
                }
                let mut path = |a: (f32, f32), b: (f32, f32)| {
                    let n = ((b.0 - a.0).hypot(b.1 - a.1) / 6.0).ceil().max(1.0) as usize;
                    areas.extend((0..=n).map(|k| {
                        let u = k as f32 / n as f32;
                        Area::new(lerp(a.0, b.0, u), lerp(a.1, b.1, u), 1.5, 1.5, 0.8)
                    }));
                };
                for &(a, c) in &arrows {
                    if let Some((start, end, _)) = arrow_ends(&poses[a], &poses[c]) {
                        path(start, end);
                    }
                }
                for l in &beat.links {
                    let (a, c) = (&poses[l.a], &poses[l.b]);
                    if a.shown.min(c.shown) > 0.3 {
                        path((a.x, a.y), (c.x, c.y));
                    }
                }
                taken.push(areas);
            }
            let mut sides = vec![Side::Below; self.actors.len()];
            for i in 0..self.actors.len() {
                let before = (b > 0).then(|| self.beats[b - 1].sides[i]);
                let labelled =
                    |q: &Pose| q.shown > 0.3 && !q.label.is_empty() && !q.kind.writes_label();
                let mut best = (f32::MAX, Side::Below);
                for (rank, side) in Side::ALL.into_iter().enumerate() {
                    let mut cost = rank as f32 * 0.4;
                    if before == Some(side) {
                        // Better to stay than to hop about for little.
                        cost -= 1.5;
                    }
                    for ((weight, poses), areas) in samples.iter().zip(&taken) {
                        let q = &poses[i];
                        if labelled(q) {
                            let (area, moved) = label_area(q, side);
                            cost += weight * (area.cost(areas) + moved * 0.15);
                        }
                    }
                    if cost < best.0 {
                        best = (cost, side);
                    }
                }
                sides[i] = best.1;
                for ((_, poses), areas) in samples.iter().zip(&mut taken) {
                    if labelled(&poses[i]) {
                        areas.push(label_area(&poses[i], best.1).0);
                    }
                }
            }
            let mut notes = Vec::new();
            for (a, c, text) in &beat.arrows {
                let mut best = (f32::MAX, (0.0, -1.0));
                let mut rank = 0.0;
                for away in [1.0, 9.0, 18.0] {
                    for along in [0.0, -0.4, 0.4] {
                        for side in [-1.0, 1.0] {
                            let place = (along, away * side);
                            let mut cost = rank;
                            rank += 0.25;
                            for ((weight, poses), areas) in samples.iter().zip(&taken) {
                                if let Some(ends) = arrow_ends(&poses[*a], &poses[*c]) {
                                    let (area, moved) = note_area(ends, text, place);
                                    cost += weight * (area.cost(areas) + moved * 0.15);
                                }
                            }
                            if cost < best.0 {
                                best = (cost, place);
                            }
                        }
                    }
                }
                notes.push(best.1);
                for ((_, poses), areas) in samples.iter().zip(&mut taken) {
                    if let Some(ends) = arrow_ends(&poses[*a], &poses[*c]) {
                        areas.push(note_area(ends, text, best.1).0);
                    }
                }
            }
            drop(samples);
            let beat = &mut self.beats[b];
            beat.sides = sides;
            beat.notes = notes;
        }
    }

    /// Where a thing's name tag is centred: sliding, as things start to move, from the side
    /// it had in the beat before to the side it has in this one.
    fn label_spot(&self, m: Moment, i: usize, q: &Pose) -> (f32, f32) {
        let side = self.beats[m.beat].sides[i];
        let before = match m.beat {
            0 => side,
            b => self.beats[b - 1].sides[i],
        };
        let (a, b) = (label_area(q, before).0, label_area(q, side).0);
        let e = m.eased();
        (lerp(a.x, b.x, e), lerp(a.y, b.y, e))
    }

    /// One frame of the scene as shapes in the 320 × 200 design box.
    pub fn draw(&self, t: f32) -> Vec<Shape> {
        let mut p = Pen::default();
        let m = self.moment(t);
        backdrop(&mut p, m.clock);
        let beat = &self.beats[m.beat];
        let poses = self.poses_at(m);
        if self.split.is_some() {
            p.rect(W / 2.0, 0.0, W / 2.0, H, alpha(Color::WHITE, 0.05));
            p.rect(W / 2.0 - 1.0, 8.0, 2.0, H - 16.0, alpha(Color::WHITE, 0.35));
        }
        for q in poses.iter().filter(|q| q.kind.is_backdrop()) {
            actor(&mut p, q, m.clock);
        }
        let before: &[Link] = match m.beat {
            0 => &self.links,
            b => &self.beats[b - 1].links,
        };
        for l in &beat.links {
            let grow = if before.iter().any(|o| o.joins(l.a, l.b)) {
                1.0
            } else {
                // Things on their way to each other are joined once they have met.
                let from = self.before(m.beat);
                let moves = [l.a, l.b]
                    .iter()
                    .any(|&i| (from[i].x - beat.ends[i].x).hypot(from[i].y - beat.ends[i].y) > 4.0);
                if moves {
                    ease((m.f - MOVE_SHARE * 0.8) / 0.15)
                } else {
                    ease(m.f / 0.4)
                }
            };
            if self.actors[l.a].kind == Kind::Gear && self.actors[l.b].kind == Kind::Gear {
                if !meshed(&beat.ends[l.a], &beat.ends[l.b]) {
                    belt(&mut p, &poses[l.a], &poses[l.b], grow);
                }
                continue;
            }
            // A pipe shows the flow only while something is sent along it.
            let flow = beat.streams.iter().find_map(|s| {
                l.joins(s.from, s.to)
                    .then_some(if s.from == l.a { 1.0 } else { -1.0 })
            });
            join(&mut p, &poses[l.a], &poses[l.b], l, grow, flow, m.secs);
        }
        for q in poses.iter().filter(|q| q.glow > 0.0 && q.shown > 0.01) {
            let r = q.size * q.shown;
            for (grow, a) in [(1.22, 0.14), (1.1, 0.20)] {
                let c = alpha(q.tones.face, a * q.glow);
                if q.kind.is_boxy() {
                    let ((x, y), (hw, hh)) = q.body();
                    let pad = (grow - 1.0) * 30.0;
                    let (x0, y0) = ((x - hw - pad).max(0.0), (y - hh - pad).max(0.0));
                    let (x1, y1) = ((x + hw + pad).min(W), (y + hh + pad).min(H));
                    p.rrect(x0, y0, x1 - x0, y1 - y0, 6.0, c);
                } else {
                    let r = (r * grow).min(q.x.min(W - q.x)).min(q.y.min(H - q.y));
                    p.disc(q.x, q.y, r, c);
                }
            }
        }
        for s in &beat.streams {
            let link = beat.links.iter().find(|l| l.joins(s.from, s.to));
            // Along a pipe the flow is drawn inside it.
            if link.is_none_or(|l| l.kind != LinkKind::Pipe) {
                stream(
                    &mut p,
                    &poses[s.from],
                    &poses[s.to],
                    s,
                    m.secs,
                    link.is_some(),
                );
            }
        }
        for (i, q) in poses.iter().enumerate() {
            if q.shown > 0.01 && !q.kind.is_backdrop() {
                actor(&mut p, q, m.clock + i as f32 * 0.37);
            }
        }
        for (a, c, _) in &beat.arrows {
            arrow(&mut p, &poses[*a], &poses[*c], m.f);
        }
        if let Some(names) = &self.split {
            for (name, a) in split_names(names).filter(|(n, _)| !n.is_empty()) {
                pill(&mut p, a.x, a.y, name, HEADING_SIZE, 1.0);
            }
        }
        for q in poses.iter().filter(|q| q.kind == Kind::Axes) {
            for (name, a) in axes_names(q) {
                pill(&mut p, a.x, a.y, name, LABEL_SIZE, q.shown);
            }
        }
        for (i, q) in poses.iter().enumerate() {
            if q.shown > 0.3 && !q.label.is_empty() && !q.kind.writes_label() {
                let (x, y) = self.label_spot(m, i, q);
                let vis = ((q.shown - 0.3) / 0.7).clamp(0.0, 1.0);
                pill(&mut p, x, y, q.label, LABEL_SIZE, vis);
            }
        }
        if m.f > 0.3 {
            for ((a, c, text), place) in beat.arrows.iter().zip(&beat.notes) {
                let (a, c) = (&poses[*a], &poses[*c]);
                if let Some(ends) = arrow_ends(a, c).filter(|_| !text.is_empty()) {
                    let (area, _) = note_area(ends, text, *place);
                    pill(
                        &mut p,
                        area.x,
                        area.y,
                        text,
                        NOTE_SIZE,
                        a.shown.min(c.shown),
                    );
                }
            }
        }
        p.shapes
    }
}

impl Moment {
    /// How far things have moved between their places before and after the beat (0–1).
    fn eased(&self) -> f32 {
        ease((self.f / MOVE_SHARE).min(1.0))
    }
}

impl Beat {
    fn spin(&self, i: usize) -> Option<f32> {
        self.motions.iter().find_map(|(j, m)| match m {
            Motion::Spin(turns) if *j == i => Some(*turns),
            _ => None,
        })
    }

    fn orbit(&self, i: usize) -> Option<(usize, f32)> {
        self.motions.iter().find_map(|(j, m)| match m {
            Motion::Orbit { centre, turns } if *j == i => Some((*centre, *turns)),
            _ => None,
        })
    }
}

/// The thing a point is on: the smallest, where they overlap, or the nearest within a
/// margin a hand can miss by. A thing's name tag counts as the thing.
pub fn pick(things: &[Thing], (x, y): (f32, f32)) -> Option<&Thing> {
    const MARGIN: f32 = 6.0;
    let mut best: Option<(f32, f32, &Thing)> = None;
    for thing in things.iter().filter(|t| t.visible) {
        for (c, (hw, hh)) in [(thing.centre, thing.reach)].into_iter().chain(thing.tag) {
            let off = ((x - c.0).abs() - hw)
                .max(0.0)
                .hypot(((y - c.1).abs() - hh).max(0.0));
            let area = hw * hh;
            if off <= MARGIN && best.is_none_or(|(d, a, _)| (off, area) < (d, a)) {
                best = Some((off, area, thing));
            }
        }
    }
    best.map(|b| b.2)
}

/// The soft ring round a thing being pointed at, as pixels. It passes behind the thing's
/// name tag (draw the picture's text on top of it).
pub fn ring(thing: &Thing) -> Vec<Shape> {
    let mut p = Pen::default();
    let ((cx, cy), (hw, hh)) = (thing.centre, thing.reach);
    let edge = |pad: f32| {
        let (x0, y0) = ((cx - hw - pad).max(1.0), (cy - hh - pad).max(1.0));
        let (x1, y1) = ((cx + hw + pad).min(W - 1.0), (cy + hh + pad).min(H - 1.0));
        // Round for a round thing, a rounded box for a long one.
        let r = if (hw / hh.max(0.1) - 1.0).abs() < 0.35 {
            (x1 - x0).min(y1 - y0) / 2.0
        } else {
            8.0
        };
        crate::animations::Geom::Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
            radius: r,
        }
    };
    for (pad, width, a) in [(3.5, 5.0, 0.22), (2.5, 1.6, 1.0)] {
        let paint = crate::animations::Paint::Stroke {
            width,
            dashed: false,
        };
        p.path(edge(pad), paint, alpha(hex(VISOR), a));
    }
    if let Some(((x, y), (hw, hh))) = thing.tag {
        p.rrect(x - hw, y - hh, hw * 2.0, hh * 2.0, hh, hex(LABEL_BACK));
    }
    pixel::pixelate_on(&p.shapes, usize::MAX, pixel::BOARD_COLS)
}

/// `t` held to the start of its pixel-art frame; a held moment already is.
fn stepped(t: f32) -> f32 {
    if t <= -1.0 {
        t
    } else {
        pixel::step(t)
    }
}

/// Seconds that can be counted with: never less than none, never not a number.
fn tidy(secs: f32) -> f32 {
    if secs.is_finite() {
        secs.max(0.0)
    } else {
        0.0
    }
}

/// An angle as the shortest way round to it.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// `clamp` that takes the middle when there is no room.
fn keep(v: f32, lo: f32, hi: f32) -> f32 {
    if lo > hi {
        (lo + hi) / 2.0
    } else {
        v.clamp(lo, hi)
    }
}

/// The distance between a gear's teeth is the same on every gear, so that they mesh.
const TOOTH: f32 = 8.0;

fn gear_teeth(size: f32) -> usize {
    ((size * TAU / TOOTH).round() as usize).max(6)
}

/// A gear's radius to the middle of its teeth, from its whole number of teeth.
fn gear_pitch(size: f32) -> f32 {
    gear_teeth(size) as f32 * TOOTH / TAU
}

/// Whether two linked gears are near enough for their teeth to touch.
fn meshed(a: &State, b: &State) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < (gear_pitch(a.size) + gear_pitch(b.size)) * 1.35
}

/// Slides linked gears that are nearly touching until their teeth mesh.
fn mesh_gears(kinds: &[Kind], states: &mut [State], links: &[Link]) {
    for l in links {
        if kinds[l.a] != Kind::Gear || kinds[l.b] != Kind::Gear {
            continue;
        }
        let (a, b) = (states[l.a].clone(), states[l.b].clone());
        if !meshed(&a, &b) {
            continue;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let d = dx.hypot(dy);
        let (ux, uy) = if d < 0.01 {
            (1.0, 0.0)
        } else {
            (dx / d, dy / d)
        };
        let want = gear_pitch(a.size) + gear_pitch(b.size);
        let place = |from: &State, k: f32| (from.x + ux * want * k, from.y + uy * want * k);
        let (x, y) = place(&a, 1.0);
        if inside(Kind::Gear, b.size, x, y) == (x, y) {
            (states[l.b].x, states[l.b].y) = (x, y);
        } else {
            // No room that way: move the first one instead.
            let (x, y) = place(&b, -1.0);
            (states[l.a].x, states[l.a].y) = inside(Kind::Gear, a.size, x, y);
        }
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
    if kind == Kind::Ground {
        (s.x, s.y) = (W / 2.0, s.y.clamp(60.0, H - 10.0));
        return;
    }
    // A thing too big to fit is made smaller first.
    s.size = s.size.min((W / 2.0 - 4.0) / rx).min((H / 2.0 - 4.0) / ry);
    (s.x, s.y) = inside(kind, s.size, s.x, s.y);
}

/// A place moved so that a thing of this kind and size is inside the frame there.
fn inside(kind: Kind, size: f32, x: f32, y: f32) -> (f32, f32) {
    let (rx, ry) = kind.reach();
    (
        keep(x, rx * size + 3.0, W - rx * size - 3.0),
        keep(y, ry * size + 3.0, H - ry * size - 3.0),
    )
}

/// How far a thing reaches from its centre: half its width, up and down.
fn extent(kind: Kind, size: f32, label: &str) -> (f32, f32, f32) {
    let (rx, ry) = kind.reach();
    match kind {
        Kind::Text => {
            let lines = wrap_words(label, TEXT_WIDTH);
            let fs = text_size(size);
            let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            let h = lines.len().max(1) as f32 * fs * LINE / 2.0;
            (longest as f32 * fs * LETTER / 2.0 + 2.0, h, h)
        }
        Kind::Card => {
            let c = card(size, label);
            (c.hw, c.hh, c.hh)
        }
        // With the names at the ends of its axes.
        Kind::Axes => (rx * size, ry * size + 16.0, ry * size + 16.0),
        _ => (rx * size, ry * size, kind.bottom() * size),
    }
}

/// How far from its centre a thing's edge is, in a direction.
fn edge(kind: Kind, size: f32, label: &str, (ux, uy): (f32, f32)) -> f32 {
    if !kind.is_boxy() {
        return size;
    }
    let (hw, up, down) = extent(kind, size, label);
    let hh = if uy < 0.0 { up } else { down };
    (hw / ux.abs().max(0.001)).min(hh / uy.abs().max(0.001))
}

/// A letter's width and a line's height, in text sizes.
const LETTER: f32 = 0.54;
const LINE: f32 = 1.2;
/// The longest line of a `text`, in letters.
const TEXT_WIDTH: usize = 22;

fn text_size(size: f32) -> f32 {
    size.clamp(7.0, 18.0)
}

/// Words in lines of at most `max` letters (a longer word is cut).
fn wrap_words(text: &str, max: usize) -> Vec<String> {
    let max = max.max(4);
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let word = short(word, max);
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= max => {
                l.push(' ');
                l.push_str(&word);
            }
            _ => lines.push(word),
        }
    }
    lines
}

/// A box fitted to its words.
struct Card {
    hw: f32,
    hh: f32,
    text: f32,
    lines: Vec<String>,
}

/// The box grows with its words: wider first, then taller, never smaller than its size.
fn card(size: f32, label: &str) -> Card {
    let text = (size * 0.5).clamp(7.5, 12.0);
    let hh = size * 0.9;
    let mut hw = size * 1.9;
    loop {
        let lines = wrap_words(label, ((hw * 2.0 - 10.0) / (text * LETTER)) as usize);
        let tall = lines.len() as f32 * text * LINE + 7.0;
        let whole = lines.iter().all(|l| !l.ends_with('…')) || label.contains('…');
        if (tall <= hh * 2.0 && whole) || hw >= 70.0 {
            return Card {
                hw,
                hh: hh.max(tall / 2.0),
                text,
                lines,
            };
        }
        hw += 4.0;
    }
}

/// A box on the picture that labels keep off, and how much it matters.
#[derive(Debug, Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    hw: f32,
    hh: f32,
    weight: f32,
}

impl Area {
    fn new(x: f32, y: f32, hw: f32, hh: f32, weight: f32) -> Area {
        Area {
            x,
            y,
            hw,
            hh,
            weight,
        }
    }

    /// How badly this covers any of `others`: nothing when it clears them all.
    fn cost(&self, others: &[Area]) -> f32 {
        others
            .iter()
            .map(|o| {
                // A little air between them reads better than just not touching.
                let w = self.hw + o.hw + 1.5 - (self.x - o.x).abs();
                let h = self.hh + o.hh + 1.0 - (self.y - o.y).abs();
                if w <= 0.0 || h <= 0.0 {
                    0.0
                } else {
                    // Touching at all counts, covering more counts more.
                    let share = (w * h) / (4.0 * self.hw * self.hh);
                    o.weight * (0.3 + share.min(1.0))
                }
            })
            .sum()
    }
}

const LABEL_SIZE: f32 = 7.5;
const NOTE_SIZE: f32 = 7.0;
const HEADING_SIZE: f32 = 9.0;

/// A thing's name tag on one side of it, and how far it had to be moved to stay in the
/// frame.
fn label_area(q: &Pose, side: Side) -> (Area, f32) {
    let (w, h) = pill_size(q.label, LABEL_SIZE);
    let (hw, up, down) = extent(q.kind, q.size, q.label);
    let (x, y) = if q.kind == Kind::Ground {
        // On the land itself, at one end or the other.
        let y = q.y + 7.0 + h / 2.0;
        match side {
            Side::Below | Side::BelowLeft | Side::Left => (8.0 + w / 2.0, y),
            Side::Right | Side::BelowRight => (W - 8.0 - w / 2.0, y),
            _ => (W / 2.0, y),
        }
    } else {
        let below = q.y + down + 7.0;
        let above = q.y - up - 7.0;
        let out = hw + w / 2.0 + 3.0;
        // Beside and a little lower or higher, for a crowded place.
        let slant = w / 2.0 + hw * 0.5;
        match side {
            Side::Below => (q.x, below),
            Side::Above => (q.x, above),
            Side::Right => (q.x + out, q.y),
            Side::Left => (q.x - out, q.y),
            Side::BelowRight => (q.x + slant, below - 2.0),
            Side::BelowLeft => (q.x - slant, below - 2.0),
            Side::AboveRight => (q.x + slant, above + 2.0),
            Side::AboveLeft => (q.x - slant, above + 2.0),
        }
    };
    let (fx, fy) = fit(x, y, w, h);
    let moved = (fx - x).hypot(fy - y);
    (Area::new(fx, fy, w / 2.0, h / 2.0, 8.0), moved)
}

/// An arrow's label at a place along it (−1 to 1) and off it (signed, beyond clear).
fn note_area(
    (start, end, (ux, uy)): ArrowEnds,
    text: &str,
    (along, away): (f32, f32),
) -> (Area, f32) {
    let (w, h) = pill_size(text, NOTE_SIZE);
    let u = 0.5 + along * 0.5;
    let (mx, my) = (lerp(start.0, end.0, u), lerp(start.1, end.1, u));
    // Far enough out that the tag clears the line whichever way the arrow points.
    let clear = uy.abs() * w / 2.0 + ux.abs() * h / 2.0 + 3.0;
    let d = away.signum() * (clear + away.abs());
    let (x, y) = (mx - uy * d, my + ux * d);
    let (fx, fy) = fit(x, y, w, h);
    let moved = (fx - x).hypot(fy - y);
    (Area::new(fx, fy, w / 2.0, h / 2.0, 8.0), moved)
}

/// The names of a graph's axes, the one across and the one up, and where they are written.
fn axes_names<'a>(q: &Pose<'a>) -> Vec<(&'a str, Area)> {
    let (x0, y0, x1, y1) = axes_plot(q.x, q.y, q.size);
    let mut names = q.label.split('|');
    let mut out = Vec::new();
    let mut put = |name: Option<&'a str>, x: f32, y: f32| {
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            let (w, h) = pill_size(name, LABEL_SIZE);
            let (x, y) = fit(if x > q.x { x - w / 2.0 } else { x + w / 2.0 }, y, w, h);
            out.push((name, Area::new(x, y, w / 2.0, h / 2.0, 8.0)));
        }
    };
    put(names.next(), x1, y0 + 9.0);
    put(names.next(), x0 - 8.0, y1 - 9.0);
    out
}

/// A graph's corner (left, bottom) and the ends of its axes (right, top).
fn axes_plot(x: f32, y: f32, size: f32) -> (f32, f32, f32, f32) {
    (
        x - 2.9 * size,
        y + 1.7 * size,
        x + 2.9 * size,
        y - 1.7 * size,
    )
}

/// The headings of a two-part picture, at the top of each half.
fn split_names(names: &(String, String)) -> impl Iterator<Item = (&str, Area)> {
    [(&names.0, W * 0.25), (&names.1, W * 0.75)]
        .into_iter()
        .map(|(n, x)| {
            let (w, h) = pill_size(n, HEADING_SIZE);
            (n.as_str(), Area::new(x, 13.0, w / 2.0, h / 2.0, 8.0))
        })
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

impl Pose<'_> {
    /// The middle of the box it fills, and half that box's width and height.
    fn body(&self) -> ((f32, f32), (f32, f32)) {
        if self.kind == Kind::Ground {
            return ((W / 2.0, (self.y + H) / 2.0), (W / 2.0, (H - self.y) / 2.0));
        }
        let (hw, up, down) = extent(self.kind, self.size, self.label);
        (
            (self.x, self.y + (down - up) / 2.0),
            (hw, (up + down) / 2.0),
        )
    }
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
/// How many of those come before the stars (the sky's bands and its two faint glows).
const BACKDROP_PLAIN: usize = 10;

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
    // For the parts of a thing that are always the same colour.
    let see = q.shown.clamp(0.0, 1.0);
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
            let teeth = gear_teeth(q.size);
            let pitch = gear_pitch(q.size) * r / q.size;
            let deep = 1.9 * r / q.size;
            gear(p, x, y, pitch, deep, teeth, q.rot, tn.shade);
            p.disc(x, y, pitch - deep - 1.5, tn.face);
            // Holes that show it turning.
            for k in 0..4 {
                let a = q.rot + k as f32 * PI / 2.0;
                let d = pitch * 0.55;
                p.disc(
                    x + d * a.cos(),
                    y - d * a.sin(),
                    pitch * if k == 0 { 0.2 } else { 0.13 },
                    if k == 0 { tn.light } else { tn.shade },
                );
            }
            p.disc(x, y, pitch * 0.2, hex(SKY_BOTTOM));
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
            let k = r / q.size.max(0.1);
            let fs = text_size(q.size) * k;
            let lines = wrap_words(q.label, TEXT_WIDTH);
            let top = y - (lines.len() as f32 - 1.0) * fs * LINE / 2.0;
            for (i, l) in lines.iter().enumerate() {
                p.text(x, top + i as f32 * fs * LINE, l, fs, tn.light, true);
            }
        }
        Kind::Card => {
            let c = card(q.size, q.label);
            let grow = (pop(q.shown) * q.pulse)
                .min((x.min(W - x) - 2.0) / c.hw)
                .min((y.min(H - y) - 2.0) / c.hh)
                .max(0.02);
            let (hw, hh) = (c.hw * grow, c.hh * grow);
            let foot = 3.0 * grow;
            p.rrect(x - hw, y - hh, hw * 2.0, hh * 2.0, 5.0 * grow, tn.shade);
            p.rrect(
                x - hw,
                y - hh,
                hw * 2.0,
                hh * 2.0 - foot,
                5.0 * grow,
                tn.face,
            );
            p.rect(
                x - hw + 5.0 * grow,
                y - hh + 2.0 * grow,
                (hw * 2.0 - 10.0 * grow).max(0.0),
                1.6 * grow,
                alpha(tn.light, 0.8),
            );
            if q.shown > 0.6 {
                let fs = c.text * grow;
                let top = y - foot / 2.0 - (c.lines.len() as f32 - 1.0) * fs * LINE / 2.0;
                // Dark words on a light box, white on a dark one.
                let bright = tn.face.r * 0.3 + tn.face.g * 0.59 + tn.face.b * 0.11;
                let ink = if bright > 0.52 {
                    hex(INK)
                } else {
                    Color::WHITE
                };
                for (i, l) in c.lines.iter().enumerate() {
                    p.text(x, top + i as f32 * fs * LINE, l, fs, ink, true);
                }
            }
        }
        Kind::Bar => {
            let (hw, base) = (r * 0.62, y + r * 2.5);
            let full = r * 5.0;
            // The faint track shows how much the whole would be.
            p.rrect(
                x - hw,
                base - full,
                hw * 2.0,
                full,
                2.0,
                alpha(tn.light, 0.14 * see),
            );
            let h = full * q.value.clamp(0.0, 1.0);
            if h > 1.0 {
                p.rect(x - hw, base - h, hw * 2.0, h, tn.shade);
                p.rect(x - hw, base - h, hw * 1.55, h, tn.face);
                p.rect(x - hw, base - h, hw * 2.0, h.min(2.4), tn.light);
            }
            p.rect(
                x - r * 0.95,
                base,
                r * 1.9,
                2.0,
                alpha(Color::WHITE, 0.8 * see),
            );
        }
        Kind::Timeline => {
            let (x0, x1) = (x - r * 3.4, x + r * 3.4);
            let at = lerp(x0, x1, q.value.clamp(0.0, 1.0));
            let rail = alpha(hex(0xdde3ff), see);
            p.rect(x0, y - 1.2, x1 - x0 - 4.0, 2.4, rail);
            p.fill_poly(
                &[(x1 - 6.0, y - 4.5), (x1 + 2.0, y), (x1 - 6.0, y + 4.5)],
                rail,
            );
            p.rect(x0, y - 2.0, at - x0, 4.0, alpha(tn.face, see));
            for k in 0..=4 {
                let tx = lerp(x0, x1, k as f32 / 4.0);
                if k < 4 {
                    let c = if tx <= at + 0.5 { tn.face } else { rail };
                    p.rect(tx - 1.0, y - 5.0, 2.0, 10.0, alpha(c, see));
                }
            }
            p.disc(at, y, 6.4 * see, alpha(tn.light, see));
            p.disc(at, y, 4.6 * see, alpha(tn.shade, see));
        }
        Kind::Axes => {
            let (x0, y0, x1, y1) = axes_plot(x, y, r);
            for k in 1..=4 {
                let u = k as f32 / 5.0;
                let c = alpha(tn.light, 0.10 * see);
                p.rect(lerp(x0, x1, u) - 0.5, y1, 1.0, y0 - y1, c);
                p.rect(x0, lerp(y0, y1, u) - 0.5, x1 - x0, 1.0, c);
            }
            let c = alpha(tn.light, 0.9 * see);
            p.rect(x0 - 1.0, y1 + 4.0, 2.0, y0 - y1 - 3.0, c);
            p.rect(x0 - 1.0, y0 - 1.0, x1 - x0 - 3.0, 2.0, c);
            p.fill_poly(&[(x0 - 4.0, y1 + 6.0), (x0, y1), (x0 + 4.0, y1 + 6.0)], c);
            p.fill_poly(&[(x1 - 6.0, y0 - 4.0), (x1, y0), (x1 - 6.0, y0 + 4.0)], c);
        }
        Kind::Ground => {
            if see < 0.05 {
                return;
            }
            let top = H - (H - y) * see;
            p.rrect(0.0, top, W, H - top, 6.0_f32.min((H - top) / 2.0), tn.shade);
            p.rect(0.0, top, W, 5.0_f32.min(H - top), tn.face);
            p.rect(0.0, top, W, 1.6, tn.light);
            for i in 0..26u32 {
                let gx = 5.0 + noise(i * 13 + 5) * (W - 14.0);
                let gy = top + 9.0 + noise(i * 13 + 6) * (H - top - 14.0).max(0.0);
                if gy < H - 4.0 {
                    p.rect(gx, gy, 3.6, 1.8, alpha(tn.face, 0.55));
                }
            }
        }
        Kind::Mountain => {
            let pt = |dx: f32, dy: f32| (x + dx * r, y + dy * r);
            let foot = 0.92;
            p.fill_poly(
                &[
                    pt(-1.35, foot),
                    pt(-0.8, 0.12),
                    pt(-0.62, 0.05),
                    pt(-0.12, -0.92),
                    pt(0.0, -1.0),
                    pt(0.16, -0.86),
                    pt(0.55, -0.15),
                    pt(0.72, -0.08),
                    pt(1.35, foot),
                ],
                tn.face,
            );
            // The side away from the light.
            p.fill_poly(
                &[
                    pt(0.0, -1.0),
                    pt(0.16, -0.86),
                    pt(0.55, -0.15),
                    pt(0.72, -0.08),
                    pt(1.35, foot),
                    pt(0.3, foot),
                    pt(0.05, 0.3),
                    pt(0.22, -0.1),
                    pt(0.02, -0.5),
                ],
                tn.shade,
            );
            p.fill_poly(
                &[
                    pt(-0.12, -0.92),
                    pt(0.0, -1.0),
                    pt(0.16, -0.86),
                    pt(0.36, -0.5),
                    pt(0.2, -0.38),
                    pt(0.1, -0.52),
                    pt(-0.04, -0.3),
                    pt(-0.18, -0.48),
                    pt(-0.36, -0.42),
                ],
                hex(0xf4f7ff),
            );
        }
        Kind::Book => {
            let pt = |dx: f32, dy: f32| (x + dx * r, y + dy * r);
            // The cover, then a page each side curving down into the fold.
            p.rrect(
                x - r * 1.28,
                y - r * 0.68,
                r * 2.56,
                r * 1.5,
                r * 0.12,
                tn.shade,
            );
            p.rrect(
                x - r * 1.28,
                y - r * 0.68,
                r * 2.56,
                r * 1.38,
                r * 0.12,
                tn.face,
            );
            for (side, paper) in [(-1.0, 0xfbf8ee), (1.0, 0xe9e4d6)] {
                p.fill_poly(
                    &[
                        pt(0.0, -0.66),
                        pt(side * 0.35, -0.82),
                        pt(side * 0.8, -0.84),
                        pt(side * 1.14, -0.74),
                        pt(side * 1.14, 0.52),
                        pt(side * 0.8, 0.44),
                        pt(side * 0.35, 0.46),
                        pt(0.0, 0.62),
                    ],
                    hex(paper),
                );
                for k in 0..4 {
                    let ly = -0.5 + k as f32 * 0.24;
                    let end = if k == 3 { 0.65 } else { 0.96 };
                    p.line(
                        pt(side * 0.24, ly),
                        pt(side * end, ly - 0.03),
                        r * 0.07,
                        hex(0xa9a9bd),
                    );
                }
            }
            p.line(pt(0.0, -0.64), pt(0.0, 0.6), r * 0.07, hex(0xb9b2a2));
        }
        Kind::Brain => {
            let pt = |dx: f32, dy: f32| (x + dx * r, y + dy * r);
            // Seen from the left side: the front on the left, the stem below, and the
            // small striped cerebellum at the back.
            p.fill_poly(
                &[pt(0.12, 0.4), pt(0.46, 0.4), pt(0.42, 1.0), pt(0.2, 1.0)],
                tn.shade,
            );
            p.fill_poly(
                &ellipse(x + 0.66 * r, y + 0.52 * r, r * 0.4, r * 0.28, -0.25, 24),
                tn.shade,
            );
            for k in 0..3 {
                let yy = 0.42 + k as f32 * 0.13;
                p.line(pt(0.36, yy + 0.08), pt(0.98, yy - 0.06), r * 0.05, tn.face);
            }
            let lobes = [
                (-0.62, -0.02, 0.5),
                (-0.3, -0.42, 0.52),
                (0.22, -0.5, 0.5),
                (0.66, -0.2, 0.5),
                (0.1, 0.0, 0.62),
                (-0.15, 0.32, 0.36),
                (0.62, 0.12, 0.36),
            ];
            for (dx, dy, s) in lobes {
                p.disc(x + dx * r, y + dy * r + r * 0.05, s * r, tn.shade);
            }
            for (dx, dy, s) in lobes {
                p.disc(x + dx * r, y + dy * r - r * 0.02, s * r * 0.95, tn.face);
            }
            // The folds.
            let folds: [&[(f32, f32)]; 6] = [
                &[(-0.96, 0.02), (-0.72, -0.12), (-0.56, 0.08), (-0.36, -0.02)],
                &[(-0.66, -0.46), (-0.42, -0.3), (-0.26, -0.5), (-0.1, -0.34)],
                &[(-0.06, -0.86), (0.04, -0.6), (-0.08, -0.3), (0.06, -0.04)],
                &[(0.24, -0.72), (0.4, -0.52), (0.3, -0.3), (0.5, -0.14)],
                &[(0.66, -0.5), (0.74, -0.24), (0.94, -0.2)],
                &[(-0.46, 0.3), (-0.12, 0.18), (0.3, 0.22), (0.68, 0.06)],
            ];
            for f in folds {
                let pts: Vec<_> = f.iter().map(|&(a, b)| pt(a, b)).collect();
                p.stroke_poly(&pts, r * 0.075, tn.shade, false);
            }
            p.disc(x - r * 0.4, y - r * 0.66, r * 0.1, alpha(tn.light, 0.9));
        }
        Kind::Neuron => {
            let pt = |dx: f32, dy: f32| (x + dx * r, y + dy * r);
            let v = q.value.clamp(0.0, 1.0);
            // Branches that catch signals, on the left.
            for b in [
                [(-1.3, 0.0), (-1.72, -0.4), (-1.78, -0.78)],
                [(-1.5, -0.24), (-1.72, -0.4), (-2.04, -0.42)],
                [(-1.4, 0.0), (-1.8, 0.04), (-2.06, 0.0)],
                [(-1.3, 0.0), (-1.7, 0.42), (-1.76, 0.78)],
                [(-1.5, 0.24), (-1.7, 0.42), (-2.04, 0.46)],
            ] {
                p.stroke_poly(&b.map(|(a, c)| pt(a, c)), r * 0.12, tn.face, false);
            }
            // The long fibre, and its ends.
            p.line(pt(-1.2, 0.0), pt(1.5, 0.0), r * 0.14, tn.face);
            let ends = [(2.0, -0.5), (2.02, 0.0), (2.0, 0.5)];
            for (ex, ey) in ends {
                p.line(pt(1.45, 0.0), pt(ex - 0.05, ey), r * 0.1, tn.face);
            }
            for (ex, ey) in ends {
                let c = if v > 0.97 { hex(0xffd23f) } else { tn.shade };
                p.disc(x + ex * r - r * 0.05, y + ey * r, r * 0.12, c);
            }
            shaded_disc(p, x - r * 1.2, y, r * 0.44, tn);
            p.disc(x - r * 1.18, y + r * 0.02, r * 0.17, hex(0x27305f));
            // Its fatty coating, in pieces with gaps between.
            for k in 0..4 {
                let sx = -0.62 + k as f32 * 0.52;
                p.rrect(
                    x + sx * r,
                    y - r * 0.17,
                    r * 0.42,
                    r * 0.34,
                    r * 0.12,
                    hex(0xdedff0),
                );
                p.rrect(
                    x + sx * r,
                    y - r * 0.17,
                    r * 0.42,
                    r * 0.2,
                    r * 0.09,
                    Color::WHITE,
                );
            }
            if v > 0.02 && v < 0.98 {
                let at = x + lerp(-1.2, 1.5, v) * r;
                let beat = 1.0 + 0.12 * (t * 14.0).sin();
                p.disc(at, y, r * 0.42 * beat, alpha(hex(0xffd23f), 0.35));
                p.disc(at, y, r * 0.25, hex(0xffd23f));
                p.disc(at, y, r * 0.13, hex(0xfff3b0));
            }
        }
        Kind::Flask => {
            let pt = |dx: f32, dy: f32| (x + dx * r, y + dy * r);
            let glass = |s: f32| {
                [
                    pt(-0.24 * s, -1.08),
                    pt(0.24 * s, -1.08),
                    pt(0.24 * s, -0.35),
                    pt(0.88 * s, 0.86),
                    pt(0.76 * s, 1.06),
                    pt(-0.76 * s, 1.06),
                    pt(-0.88 * s, 0.86),
                    pt(-0.24 * s, -0.35),
                ]
            };
            p.fill_poly(&glass(1.0), alpha(hex(0xcfe6ff), 0.30 * see));
            // The liquid fills the cone from the bottom up.
            let v = q.value.clamp(0.0, 1.0);
            if v > 0.02 {
                let top = 0.98 - v * 1.3;
                let half = |yy: f32| 0.17 + ((yy + 0.35) / 1.21).clamp(0.0, 1.0) * 0.62;
                p.fill_poly(
                    &[
                        pt(-half(top), top),
                        pt(half(top), top),
                        pt(0.79, 0.86),
                        pt(0.7, 0.98),
                        pt(-0.7, 0.98),
                        pt(-0.79, 0.86),
                    ],
                    tn.face,
                );
                p.rect(
                    x - half(top) * r,
                    y + top * r,
                    half(top) * 2.0 * r,
                    r * 0.09,
                    tn.light,
                );
                for k in 0..4 {
                    let u = (t * 0.45 + k as f32 * 0.27).fract();
                    let by = lerp(0.85, top + 0.12, u);
                    let bx = (k as f32 - 1.5) * 0.24 * half(by) / 0.79 * 1.6;
                    p.disc(x + bx * r, y + by * r, r * 0.07, tn.light);
                }
            }
            let edge = alpha(hex(0xe8f3ff), see);
            p.stroke_poly(&glass(1.0), r * 0.08, edge, true);
            p.line(pt(-0.34, -1.1), pt(0.34, -1.1), r * 0.13, edge);
        }
        Kind::Battery => {
            let (hw, hh) = (r * 1.2, r * 0.6);
            let steel = Tones::of(Hue::Grey);
            p.rrect(
                x + hw - 1.0,
                y - hh * 0.4,
                r * 0.16 + 1.0,
                hh * 0.8,
                1.0,
                steel.light,
            );
            p.rrect(x - hw, y - hh, hw * 2.0, hh * 2.0, r * 0.16, steel.face);
            let pad = r * 0.12;
            let (iw, ih) = ((hw - pad) * 2.0, (hh - pad) * 2.0);
            p.rect(x - hw + pad, y - hh + pad, iw, ih, hex(LABEL_BACK));
            let v = q.value.clamp(0.0, 1.0);
            if v > 0.02 {
                p.rect(x - hw + pad, y - hh + pad, iw * v, ih, tn.shade);
                p.rect(x - hw + pad, y - hh + pad, iw * v, ih * 0.72, tn.face);
            }
            let arm = r * 0.2;
            for (cx, plus) in [(x - hw * 0.62, false), (x + hw * 0.62, true)] {
                p.rect(cx - arm, y - 1.1, arm * 2.0, 2.2, Color::WHITE);
                if plus {
                    p.rect(cx - 1.1, y - arm, 2.2, arm * 2.0, Color::WHITE);
                }
            }
        }
        Kind::Bulb => {
            let lit = q.glow > 0.0;
            let off = Tones {
                face: hex(0x8d95b5),
                shade: hex(0x666e92),
                light: hex(0xc9cfe6),
            };
            let g = if lit { tn } else { &off };
            let steel = Tones::of(Hue::Grey);
            p.rrect(
                x - r * 0.32,
                y + r * 0.5,
                r * 0.64,
                r * 0.62,
                r * 0.12,
                steel.shade,
            );
            for k in 0..2 {
                p.rect(
                    x - r * 0.32,
                    y + r * (0.64 + 0.2 * k as f32),
                    r * 0.64,
                    r * 0.09,
                    steel.light,
                );
            }
            shaded_disc(p, x, y - r * 0.3, r * 0.82, g);
            p.fill_poly(
                &[
                    (x - r * 0.6, y + r * 0.15),
                    (x + r * 0.6, y + r * 0.15),
                    (x + r * 0.32, y + r * 0.58),
                    (x - r * 0.32, y + r * 0.58),
                ],
                g.face,
            );
            let wire = if lit { hex(0xfffbe0) } else { off.shade };
            let pts = [
                (x - r * 0.2, y + r * 0.5),
                (x - r * 0.3, y - r * 0.2),
                (x - r * 0.1, y - r * 0.02),
                (x, y - r * 0.24),
                (x + r * 0.1, y - r * 0.02),
                (x + r * 0.3, y - r * 0.2),
                (x + r * 0.2, y + r * 0.5),
            ];
            p.stroke_poly(&pts, r * 0.08, wire, false);
        }
        Kind::Computer => {
            let steel = tn;
            p.rect(x - r * 0.18, y + r * 0.5, r * 0.36, r * 0.32, steel.shade);
            p.rrect(
                x - r * 0.6,
                y + r * 0.76,
                r * 1.2,
                r * 0.18,
                r * 0.05,
                steel.face,
            );
            p.rrect(
                x - r * 1.25,
                y - r * 0.98,
                r * 2.5,
                r * 1.55,
                r * 0.14,
                steel.shade,
            );
            p.rrect(
                x - r * 1.25,
                y - r * 0.98,
                r * 2.5,
                r * 1.46,
                r * 0.14,
                steel.face,
            );
            p.rect(
                x - r * 1.08,
                y - r * 0.82,
                r * 2.16,
                r * 1.14,
                hex(LABEL_BACK),
            );
            // Lines of code being typed.
            let typed = (t * 1.6) % 6.0;
            for k in 0..4 {
                let u = (typed - k as f32).clamp(0.0, 1.0);
                let long = [1.1, 1.5, 0.8, 1.3][k];
                let c = [0x7cf0ff, 0x6ccb5f, 0xffd23f, 0x7cf0ff][k];
                p.rect(
                    x - r * 0.95,
                    y - r * (0.68 - 0.24 * k as f32),
                    r * long * u,
                    r * 0.15,
                    hex(c),
                );
            }
        }
        Kind::Flag => {
            p.rrect(
                x - r * 0.8,
                y - r * 1.12,
                r * 0.14,
                r * 2.25,
                r * 0.05,
                hex(0xe4be98),
            );
            p.disc(x - r * 0.73, y - r * 1.08, r * 0.12, hex(0xffd23f));
            let wave = |u: f32| ((u * 5.0 - t * 3.0).sin() * 0.08) * u * r;
            let cloth = |y0: f32, y1: f32| -> Vec<(f32, f32)> {
                let at = |u: f32| x - r * 0.66 + r * 1.55 * u;
                let mut v: Vec<(f32, f32)> = (0..=10)
                    .map(|i| i as f32 / 10.0)
                    .map(|u| (at(u), y + y0 * r + wave(u)))
                    .collect();
                v.extend(
                    (0..=10)
                        .rev()
                        .map(|i| i as f32 / 10.0)
                        .map(|u| (at(u), y + y1 * r + wave(u))),
                );
                v
            };
            p.fill_poly(&cloth(-0.98, 0.1), tn.shade);
            p.fill_poly(&cloth(-0.98, -0.02), tn.face);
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
fn stream(p: &mut Pen, a: &Pose, b: &Pose, s: &Stream, secs: f32, straight: bool) {
    let vis = a.shown.min(b.shown);
    if vis < 0.05 {
        return;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy).max(1.0);
    let u = (dx / d, dy / d);
    // From the edge of a long thing, not from under its middle.
    let skip = |q: &Pose, u| {
        if q.kind.is_boxy() {
            edge(q.kind, q.size, q.label, u).min(d * 0.45)
        } else {
            0.0
        }
    };
    let (from, to) = (skip(a, u), skip(b, (-u.0, -u.1)));
    let start = (a.x + u.0 * from, a.y + u.1 * from);
    let d = (d - from - to).max(1.0);
    let (dx, dy) = (u.0 * d, u.1 * d);
    let (nx, ny) = (-dy / d, dx / d);
    let tones = Tones::of(s.hue);
    let size = if s.kind == Kind::Dot { 2.6 } else { 3.4 };
    let speed = 70.0 / d; // trips per second
    for k in 0..s.count {
        let u = (secs * speed + k as f32 / s.count as f32).fract();
        let bend = if straight {
            0.0
        } else {
            (u * PI).sin() * d * 0.12 + (secs * 3.0 + k as f32).sin() * 1.2
        };
        let (x, y) = (start.0 + dx * u + nx * bend, start.1 + dy * u + ny * bend);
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

/// Where an arrow starts and ends, and the unit vector along it.
type ArrowEnds = ((f32, f32), (f32, f32), (f32, f32));

/// An arrow runs from the edge of one thing to the edge of another; there is none when they
/// are too close or either is hidden.
fn arrow_ends(a: &Pose, b: &Pose) -> Option<ArrowEnds> {
    if a.shown.min(b.shown) < 0.05 {
        return None;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy);
    let (ux, uy) = (dx / d.max(0.01), dy / d.max(0.01));
    let gap = |q: &Pose, u: (f32, f32)| {
        let e = edge(q.kind, q.size, q.label, u);
        if q.kind.is_boxy() {
            e + 3.0
        } else {
            e * 1.2 + 3.0
        }
    };
    let (ra, rb) = (gap(a, (ux, uy)), gap(b, (-ux, -uy)) + 1.0);
    (d >= ra + rb + 4.0).then_some((
        (a.x + ux * ra, a.y + uy * ra),
        (b.x - ux * rb, b.y - uy * rb),
        (ux, uy),
    ))
}

/// An arrow from one thing toward another that draws itself in at the start of the beat.
fn arrow(p: &mut Pen, a: &Pose, b: &Pose, f: f32) {
    let Some((start, end, (ux, uy))) = arrow_ends(a, b) else {
        return;
    };
    let grow = ease((f / 0.35).min(1.0));
    let end = (lerp(start.0, end.0, grow), lerp(start.1, end.1, grow));
    let c = alpha(Color::WHITE, 0.9 * a.shown.min(b.shown));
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
}

/// A line joining two things: a plain one, a pipe with what flows in it, or a wire.
fn join(p: &mut Pen, a: &Pose, b: &Pose, l: &Link, grow: f32, flow: Option<f32>, secs: f32) {
    let vis = a.shown.min(b.shown);
    if vis <= 0.01 {
        return;
    }
    let start = (a.x, a.y);
    let end = (lerp(a.x, b.x, grow), lerp(a.y, b.y, grow));
    match l.kind {
        LinkKind::Line => {
            let c = match l.hue {
                Some(h) => alpha(Tones::of(h).face, vis),
                None => alpha(hex(0xdde3ff), 0.55 * vis),
            };
            p.line(start, end, if l.hue.is_some() { 3.0 } else { 2.6 }, c);
        }
        LinkKind::Pipe => {
            let t = Tones::of(l.hue.unwrap_or(Hue::Sky));
            let steel = Tones::of(Hue::Grey);
            p.line(start, end, 10.0, alpha(steel.shade, vis));
            p.line(start, end, 7.6, alpha(steel.light, vis));
            p.line(start, end, 5.6, alpha(t.shade, vis));
            let d = (end.0 - start.0).hypot(end.1 - start.1);
            if let Some(way) = flow.filter(|_| d > 8.0) {
                // Short lighter dashes moving the way it flows.
                let (ux, uy) = ((end.0 - start.0) / d, (end.1 - start.1) / d);
                let mut s = (secs * 26.0 * way).rem_euclid(14.0);
                while s < d - 3.0 {
                    let to = (s + 6.0).min(d);
                    p.line(
                        (start.0 + ux * s, start.1 + uy * s),
                        (start.0 + ux * to, start.1 + uy * to),
                        3.2,
                        alpha(t.light, vis),
                    );
                    s += 14.0;
                }
            }
        }
        LinkKind::Wire => {
            let t = Tones::of(l.hue.unwrap_or(Hue::Orange));
            p.line(start, end, 5.0, alpha(hex(LABEL_BACK), vis));
            p.line(start, end, 2.4, alpha(t.face, vis));
        }
    }
}

/// The belt round two gears that are apart.
fn belt(p: &mut Pen, a: &Pose, b: &Pose, grow: f32) {
    let vis = a.shown.min(b.shown) * grow;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy);
    if vis < 0.05 || d < 1.0 {
        return;
    }
    let (ra, rb) = (gear_pitch(a.size), gear_pitch(b.size));
    let lean = ((ra - rb) / d).clamp(-1.0, 1.0).acos();
    let along = dy.atan2(dx);
    for side in [-1.0, 1.0] {
        let at = along + side * lean;
        let on = |q: &Pose, r: f32| (q.x + r * at.cos(), q.y + r * at.sin());
        p.line(on(a, ra), on(b, rb), 3.0, alpha(hex(0xdbe1ee), 0.8 * vis));
    }
}

/// A gear with square-topped teeth, turned `rot` radians anticlockwise; a tooth points at
/// `rot`.
#[allow(clippy::too_many_arguments)]
fn gear(p: &mut Pen, x: f32, y: f32, pitch: f32, deep: f32, teeth: usize, rot: f32, c: Color) {
    let step = TAU / teeth as f32;
    let pts: Vec<(f32, f32)> = (0..teeth)
        .flat_map(|i| {
            let a = rot + i as f32 * step;
            [
                (a - step * 0.36, pitch - deep),
                (a - step * 0.21, pitch + deep),
                (a + step * 0.21, pitch + deep),
                (a + step * 0.36, pitch - deep),
            ]
        })
        .map(|(a, r)| (x + r * a.cos(), y - r * a.sin()))
        .collect();
    p.fill_poly(&pts, c);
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
pub const SAMPLES: [(&str, &str); 6] = [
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
    (
        "supply-demand",
        "title: What sets a price
graph = axes \"How many\" \"Price\" at 130,100 size 36
d1 = dot red at 50,60 hidden
d2 = dot red \"Buyers\" at 170,140 hidden
s1 = dot sky at 50,140 hidden
s2 = dot sky \"Sellers\" at 170,60 hidden
meet = ball yellow at 110,100 size 5 hidden
price = bar yellow \"Price\" at 282,92 size 16 value 0.5 hidden
link d1 d2 red
link s1 s2 sky
beat: When a thing is cheap, people want to buy more of it.
d1 show
d2 show
beat: When its price is high, sellers are willing to make more.
s1 show
s2 show
beat: The price settles where the two lines cross, because there every one made is bought.
meet show
meet glow
price show
beat: Now more people want it, so the whole buyers' line moves to the right.
d1 to 90,60
d2 to 210,140
meet to 130,86.7
price value 0.61
beat: The lines cross higher up, so the price rises and more are sold.
meet glow
price glow",
    ),
    (
        "nerve-signal",
        "title: How a nerve passes on a message
nerve = neuron blue \"Nerve cell\" at 100,95 size 32
next = neuron teal \"Next cell\" at 252,95 size 24
beat: A nerve cell gathers messages on its branches until it has enough to fire.
nerve pulse
beat: A quick electric pulse then runs along its long fibre.
nerve value 0.45
beat: The coating on the fibre makes the pulse hop from gap to gap, which is much faster.
nerve value 0.96
beat: At the far end the pulse makes the cell let out a chemical.
nerve value 1
nerve emit orange to next 6
beat: The next cell catches the chemical, and that can set off a pulse of its own.
nerve emit orange to next 6
next value 0.7",
    ),
    (
        "making-water",
        "title: Hydrogen burns and makes water
h1 = ball white \"Hydrogen\" at 50,58 size 11
h2 = ball white at 72,58 size 11
h3 = ball white at 50,142 size 11
h4 = ball white \"Hydrogen\" at 72,142 size 11
o1 = ball red \"Oxygen\" at 226,100 size 16
o2 = ball red at 258,100 size 16
spark = bolt yellow \"Spark\" at 150,90 size 20 hidden
link h1 h2
link h3 h4
link o1 o2
beat: In hydrogen gas and in oxygen gas, the atoms go about in pairs.
beat: A spark gives them the energy to break those pairs apart.
spark show
spark glow
unlink h1 h2
unlink h3 h4
unlink o1 o2
h1 to 42,44
h2 to 92,70
h3 to 42,156
h4 to 92,130
o1 to 212,72
o2 to 266,128
beat: Each oxygen atom joins with two hydrogen atoms, and that is water.
spark hide
h1 label \"\"
h4 label \"\"
o1 label \"Water\"
o2 label \"Water\"
o1 to 95,92
o2 to 225,92
h1 to 74.5,108
h2 to 115.5,108
h3 to 204.5,108
h4 to 245.5,108
link h1 o1
link h2 o1
link h3 o2
link h4 o2
beat: Joining up gives out more energy than breaking apart took, so it burns hot.
o1 glow
o2 glow
o1 shake
o2 shake",
    ),
];

/// Every kind of picture at once, a page at a time: for looking at them after a change.
pub fn gallery() -> Vec<Scene> {
    let pages = [
        "title: Kinds 1
a = box \"Price goes up\" at 45,36
b = box yellow \"Then fewer people want to buy it\" at 150,40
c = text \"A short note that runs on to a second line\" at 262,36
t = timeline \"Years\" at 160,96 value 0.5
w1 = text \"1914\" at 92,78
w2 = text \"1939\" at 228,78
b1 = bar \"One\" at 40,150 size 9 value 0.3
b2 = bar green \"Two\" at 72,150 size 9 value 0.9
g1 = gear \"Drive\" at 130,150 size 20
g2 = gear orange \"Small\" at 164,150 size 12
g3 = gear teal \"By belt\" at 230,150 size 16
f = flag at 290,140
link g1 g2
link g2 g3
arrow a b \"so\"
beat 4: Boxes, notes, a line of time, bars and gears.
g1 spin 1
t value 0.9
arrow a b \"so\"",
        "title: Kinds 2
sea = ground blue \"Sea\" at 160,160
m = mountain \"Mountain\" at 60,128
b = book \"Book\" at 150,40
br = brain \"Brain\" at 230,48
c = computer \"Computer\" at 150,118
f = flask \"Flask\" at 288,110 value 0.6
n = neuron \"Neuron\" at 58,46 value 0.4
fl = flag \"Flag\" at 222,128
beat 4: Land and sea, a mountain, a book, a brain and more.
n value 0.9",
        "title: Kinds 3
split \"Switch open\" \"Switch closed\"
b1 = battery \"Battery\" at 50,140
l1 = bulb \"Lamp\" at 120,80
b2 = battery \"Battery\" at 210,140
l2 = bulb \"Lamp\" at 280,80
link b1 l1 wire grey
link b2 l2 wire
beat 4: The same lamp, without and with a current.
b2 emit yellow to l2 4
l2 glow",
        "title: Kinds 4
tank = block blue \"Tank\" at 40,60
tap = drop \"Tap\" at 160,60
atom = atom \"Atom\" at 240,60
cell = cell \"Cell\" at 60,150
wave = wave \"Wave\" at 160,150
mol = molecule \"Molecule\" at 280,140
house = house \"House\" at 215,140
link tank tap pipe
beat 4: Water runs along a pipe.
tank emit to tap",
    ];
    pages.into_iter().filter_map(Scene::parse).collect()
}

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
        .or_else(|| pick(&["supply", "demand", "price"], "supply-demand"))
        .or_else(|| pick(&["nerve", "neuron", "synapse"], "nerve-signal"))
        .or_else(|| {
            pick(
                &["hydrogen", "chemical reaction", "bonds break"],
                "making-water",
            )
        })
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
short pixel-art animation in a flat, bright explainer style. Show the mechanism you are \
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
In a conversation the picture follows your voice, so write one beat for each sentence you \
say aloud, in the same order, with that sentence (or its short form) as the caption: while a \
sentence is spoken its beat is on the board, and it stays until the sentence ends.\n\n\
Rules: the frame is 320 wide and 200 high, x from the left, y from the top; keep things \
about 20 inside the edges and labels short (one to three words). Declare up to 12 things \
first, as `id = kind [colour] [\"label\"] at x,y [size n] [value v] [hidden]`; size is roughly \
the radius (about 4 to 30). Leave about 20 under or over a thing for its label. Kinds: {}. \
Colours: {}. Pick what the subject really looks like, and for ideas, steps and causes use a \
`box` with a few words in it and arrows between boxes. A `molecule` is bent with three \
atoms, like water; for any other shape use balls joined with `link`. When a scene has a \
`sun`, every `moon` and `planet` is lit on the side facing it and dark on the other.\n\
- `box`: its label (up to 60 letters) is written inside; about 70 wide and 32 high at \
size 17, and it grows to fit. `text`: words alone, for dates, numbers and short notes.\n\
- `bar`: an upright bar as tall as its `value` (0 to 1), 5 sizes high; put bars you compare \
at the same y and size, 40 or more apart. `meter` is the same lying down.\n\
- `timeline`: a line of time 7 sizes long with its marker at `value`; size 40 at 160,y runs \
from x 24 to 296. Write dates above it with `text`.\n\
- `axes \"across\" \"up\"`: a graph's two axes. At 160,100 size 40 the corner is at 44,168 and \
the ends at 276,168 and 44,32. Draw lines on it as two `dot`s and a coloured `link`; moving \
the dots moves the line. A higher amount is a smaller y.\n\
- `ground`: land from its y to the bottom, across the whole frame (`blue` for sea). Stand \
things on it.\n\
- `gear`: `link` two gears placed about touching and they mesh and turn opposite ways, the \
small one faster; linked but apart, they share a belt and turn the same way. Give `spin` to \
one of them only.\n\
- `neuron`: a nerve cell from its branches (left) to its ends (right); `value` moves the \
pulse along it, 0 is quiet. `flask` and `battery` fill to `value`. `bulb` is dark unless it \
has `glow` in that beat.\n\
- `split \"Before\" \"After\"` on its own line divides the frame at x 160 and names each half; \
keep each side's things in its half and below y 35.\n\
Then write two to six beats, each \
`beat: caption` (or `beat 4: caption` for 4 seconds), where the caption is one plain \
sentence saying what happens now and why; the lines under a beat say what changes in it: \
`id to x,y` (or `id to other`), `id size n`, `id show`, `id hide`, `id colour c`, `id \
label \"text\"`, `id value 0.7`, `id orbit other [turns]`, `id spin \
[turns]`, `id pulse`, `id shake`, `id glow`, `id emit [colour] [kind] to other [count]` \
(particles flowing: light, heat, blood, money, signals), `arrow a b \"label\"` (cause or \
flow, for that beat) and `link a b [colour]` / `unlink a b` (a line that stays: a bond, a \
road; `link a b pipe` is a tube that shows its flow while `a emit to b`, `link a b wire` a \
cable). Movement plays once in each beat; orbits, spins, glows and streams go on for as \
long as the sentence lasts. Lay a process out left to right, show amounts with size, a bar \
or a meter, and make the captions tell the story on their own.",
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
        scenes.extend(gallery());
        scenes.push(
            Scene::parse(
                "a = ground at 5,5 size 90\nb = axes \"x\" \"y\" at 0,0 size 90\n\
                 c = text \"a long line of words that has to be broken up to fit in the frame\" \
                 at 320,0 size 40\nd = box \"another long line of words in a box at the edge of it\" \
                 at 320,200 size 40\ne = timeline at 0,0 size 90\nf = gear at 0,0 size 40\n\
                 g = gear at 10,10 size 40\nh = bar at 300,0 size 90\nlink f g\n\
                 beat: x\nf spin 6\nd pulse\nd glow\nh glow\nc emit to d\narrow c d \"why\"",
            )
            .unwrap(),
        );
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

    /// A shape's middle, to compare frames by.
    fn place(s: &Scene, t: f32, i: usize) -> (f32, f32) {
        let q = &s.poses_at(s.moment(t))[i];
        (q.x, q.y)
    }

    #[test]
    fn a_held_beat_stays_on_its_beat_with_its_movement_done() {
        for s in all_samples() {
            for k in 0..s.beats() {
                let (start, end) = s.beat_span(k);
                assert!((end - start - s.beats[k].secs).abs() < 1e-4);
                for secs in [0.0, 0.5, end - start - 0.02, end - start, 7.3, 40.0, 500.0] {
                    let t = s.hold(k, secs);
                    assert_eq!(s.beat_index(t), k, "{} beat {k} at {secs}", s.heading());
                    assert_eq!(s.caption(t), s.caption_at_beat(k));
                }
                // Movement plays once, then everything stays where the beat put it.
                let m = s.moment(s.hold(k, 30.0));
                for (i, (q, e)) in s.poses_at(m).iter().zip(&s.beats[k].ends).enumerate() {
                    if s.beats[k].motions.iter().any(|(j, _)| *j == i) {
                        continue;
                    }
                    assert!((q.x - e.x).abs() < 0.01 && (q.y - e.y).abs() < 0.01);
                    assert_eq!(q.shown > 0.5, e.shown);
                }
            }
        }
        // Odd input is taken as the nearest thing that makes sense.
        let s = sample("heart").unwrap();
        for t in [
            s.hold(99, f32::NAN),
            s.hold(0, -3.0),
            f32::NAN,
            f32::INFINITY,
            f32::MIN,
            -0.5,
        ] {
            assert!(s.draw(t).len() > BACKDROP_SHAPES);
        }
    }

    #[test]
    fn what_goes_on_goes_on_without_a_jump() {
        let s = sample("moon-phases").unwrap();
        let (moon, k) = (2, 1);
        let mut last = place(&s, s.hold(k, 0.0), moon);
        let mut far = 0.0;
        for step in 1..150 {
            let now = place(&s, s.hold(k, step as f32 * 0.1), moon);
            let d = (now.0 - last.0).hypot(now.1 - last.1);
            assert!(d > 0.5 && d < 12.0, "moved {d} at step {step}");
            far += d;
            last = now;
        }
        assert!(far > 2.0 * TAU * 55.0, "it kept going round: {far}");
        // The next sentence picks the Moon up where it was.
        let next = place(&s, s.hold_after(k + 1, 0.0, 14.9), moon);
        assert!(
            (next.0 - last.0).hypot(next.1 - last.1) < 0.1,
            "{last:?} {next:?}"
        );
        // And by the end of its movement it is on the course the scene set.
        let secs = s.beats[k + 1].secs;
        let a = place(&s, s.hold_after(k + 1, secs, 14.9), moon);
        let b = place(&s, s.hold(k + 1, secs), moon);
        assert!((a.0 - b.0).hypot(a.1 - b.1) < 0.1);
        // Streams and glows keep changing too.
        let h = sample("heart").unwrap();
        assert_ne!(h.draw(h.hold(1, 20.0)), h.draw(h.hold(1, 20.5)));
    }

    #[test]
    fn what_is_pointed_at_is_found() {
        let s = sample("photosynthesis").unwrap();
        let at = |t, p| s.thing_at(t, p).map(|t| t.label);
        assert_eq!(at(0.5, (165.0, 100.0)).as_deref(), Some("Leaf"));
        assert_eq!(at(0.5, (42.0, 46.0)).as_deref(), Some("Sunlight"));
        // Hidden until its beat.
        assert_eq!(at(0.5, (270.0, 150.0)), None);
        assert_eq!(at(s.hold(2, 9.0), (270.0, 150.0)).as_deref(), Some("Sugar"));
        // A near miss counts; empty sky does not.
        let near = 60.0 - 7.0 * 1.25 - 4.0;
        assert_eq!(at(0.5, (300.0, near)).as_deref(), Some("CO2"));
        assert_eq!(at(0.5, (230.0, 30.0)), None);
        // Its name tag is the thing too.
        for t in s.things_at(0.5).iter().filter(|t| t.visible) {
            let (c, _) = t.tag.unwrap();
            assert_eq!(at(0.5, c), Some(t.label.clone()));
        }
        // The smaller of two that overlap.
        let s = Scene::parse(
            "a = ground \"Land\" at 160,120\nb = house \"Home\" at 80,140\nc = ball \"Door\" \
             at 80,146 size 4\nd = ball at 200,50\nbeat: x",
        )
        .unwrap();
        let at = |p| s.thing_at(1.0, p).map(|t| t.label);
        assert_eq!(at((80.0, 146.0)).as_deref(), Some("Door"));
        assert_eq!(at((70.0, 132.0)).as_deref(), Some("Home"));
        assert_eq!(at((250.0, 150.0)).as_deref(), Some("Land"));
        assert_eq!(at((200.0, 50.0)), None, "no label, nothing to ask about");
    }

    #[test]
    fn labels_cover_neither_each_other_nor_other_things() {
        for s in all_samples() {
            for k in 0..s.beats() {
                let t = s.hold(k, s.beats[k].secs);
                let things: Vec<Thing> = s.things_at(t).into_iter().filter(|t| t.visible).collect();
                for (i, a) in things.iter().enumerate() {
                    let Some((c, h)) = a.tag else { continue };
                    for (j, b) in things.iter().enumerate() {
                        let hits = |(d, g): ((f32, f32), (f32, f32)), slack: f32| {
                            (c.0 - d.0).abs() + slack < h.0 + g.0
                                && (c.1 - d.1).abs() + slack < h.1 + g.1
                        };
                        let name = format!("{} beat {k}: {} on {}", s.heading(), a.label, b.label);
                        assert!(i == j || !b.tag.is_some_and(|t| hits(t, 0.0)), "{name}");
                        let scenery = b.label.contains(" and ");
                        let thing = (b.centre, b.reach);
                        assert!(i == j || scenery || !hits(thing, 2.0), "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn linked_gears_mesh_and_turn_opposite_ways() {
        let s = Scene::parse(
            "a = gear at 100,100 size 20\nb = gear at 135,100 size 10\nc = gear at 250,100 \
             size 20\nlink a b\nlink a c\nbeat 3: x\na spin 1",
        )
        .unwrap();
        let (p, q) = (s.poses(1.0), s.poses(1.5));
        let gap = (p[0].x - p[1].x).hypot(p[0].y - p[1].y);
        assert!((gap - gear_pitch(20.0) - gear_pitch(10.0)).abs() < 0.01);
        let turn = |i: usize| q[i].rot - p[i].rot;
        assert!((turn(0) - TAU / 6.0).abs() < 0.001);
        // Half the teeth, twice the speed, the other way; by belt the same way.
        let ratio = gear_teeth(20.0) as f32 / gear_teeth(10.0) as f32;
        assert!((turn(1) + turn(0) * ratio).abs() < 0.001);
        assert!((turn(2) - turn(0)).abs() < 0.001);
        // On the line between them a tooth faces a gap, at every moment.
        for f in [0.0, 0.7, 1.1, 2.9] {
            let p = s.poses(f);
            let phase =
                |rot: f32, toward: f32, n: usize| ((toward - rot) * n as f32 / TAU).rem_euclid(1.0);
            let sum =
                phase(p[0].rot, 0.0, gear_teeth(20.0)) + phase(p[1].rot, PI, gear_teeth(10.0));
            assert!((sum.rem_euclid(1.0) - 0.5).abs() < 0.01, "{sum}");
        }
    }

    #[test]
    fn the_price_is_where_the_lines_cross() {
        let s = sample("supply-demand").unwrap();
        for k in 0..60 {
            let p = s.poses(s.period() * k as f32 / 60.0);
            let (d1, d2, s1, s2, meet) = (&p[1], &p[2], &p[3], &p[4], &p[5]);
            let on = |a: &Pose, b: &Pose, x: f32| lerp(a.y, b.y, (x - a.x) / (b.x - a.x));
            assert!((on(d1, d2, meet.x) - meet.y).abs() < 0.2);
            assert!((on(s1, s2, meet.x) - meet.y).abs() < 0.2);
            // The bar shows the same price as the graph.
            let (_, y0, _, y1) = axes_plot(p[0].x, p[0].y, p[0].size);
            assert!((p[6].value - (y0 - meet.y) / (y0 - y1)).abs() < 0.01);
        }
    }

    #[test]
    fn boxes_hold_their_words() {
        let s = Scene::parse(
            "a = box \"Heat makes the air rise and cooler air flows in below it\" at 160,100\n\
             b = box at 10,10\nsplit \"Before\" \"After\"\nbeat: x",
        )
        .unwrap();
        assert_eq!(s.split, Some(("Before".into(), "After".into())));
        let c = card(s.actors[0].start.size, &s.actors[0].start.label);
        assert!(c.lines.join(" ").ends_with("below it"), "{:?}", c.lines);
        for l in &c.lines {
            assert!(l.chars().count() as f32 * c.text * LETTER <= c.hw * 2.0 - 6.0);
        }
        assert!(c.lines.len() as f32 * c.text * LINE <= c.hh * 2.0);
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
