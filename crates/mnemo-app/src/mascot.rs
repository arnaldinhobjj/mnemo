//! Mnemo, the blue pixel dragon robot, alive in a conversation.
//!
//! [`sprite`] is a pure function from a mood, a clock and a sound level to a small grid of
//! palette indices. [`Mascot`] draws that grid on an iced canvas as crisp squares, and
//! [`to_png`] writes the same picture as an image. The dragon standing still is the
//! approved 20 × 21 drawing, cell for cell; every mood is that drawing with its parts
//! (head, jaw, eyes, horns, wings, core) moved. The grid has the same size in every mood,
//! with room for the hop and the raised wing, so the layout around it never jumps.

use iced::widget::canvas;
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::pixel;

/// What Mnemo is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Mood {
    /// Waiting: breathes, and blinks now and then.
    #[default]
    Idle,
    /// The learner is talking: leans in, and the horns light up with the microphone level.
    Listening,
    /// Working out an answer: looks up and around while the gold core pulses.
    Thinking,
    /// Talking: the jaw follows the voice level.
    Speaking,
    /// One wing raised towards the board (upper right). Talks too: the jaw follows `level`.
    Pointing,
    /// Smiling eyes and a small hop. The jaw follows `level`.
    Pleased,
    /// Head on one side, one eye smaller: a kind reaction to a miss. The jaw follows `level`.
    Puzzled,
}

impl Mood {
    pub const ALL: [Mood; 7] = [
        Mood::Idle,
        Mood::Listening,
        Mood::Thinking,
        Mood::Speaking,
        Mood::Pointing,
        Mood::Pleased,
        Mood::Puzzled,
    ];
}

/// The canvas every sprite is drawn on, in cells. The outermost cells are always empty.
pub const COLS: usize = 28;
pub const ROWS: usize = 26;

/// Where the approved drawing's top left cell sits on that canvas.
const LEFT: i32 = 4;
const TOP: i32 = 4;

/// Palette indices. 0 is empty.
const INK: u8 = 1;
const SKIN: u8 = 3;
const SHADE: u8 = 5;
const GOLD: u8 = 6;
const GOLD_DIM: u8 = 8;
const GOLD_BRIGHT: u8 = 9;
const MOUTH: u8 = 10;

/// The colours, by index less one. The first seven are the approved drawing's A to G; the
/// others are for its moving parts: the core dim and bright, and the inside of the mouth.
const PALETTE: [[u8; 3]; 10] = [
    [0x14, 0x14, 0x2B],
    [0xD8, 0xE6, 0xF5],
    [0x5A, 0xA9, 0xF5],
    [0x7C, 0xF0, 0xFF],
    [0x2E, 0x6C, 0xC2],
    [0xFF, 0xC8, 0x3D],
    [0x8B, 0x6C, 0xE0],
    [0xC8, 0x86, 0x2A],
    [0xFF, 0xF0, 0xB0],
    [0x3A, 0x1F, 0x5C],
];

/// The thin light edge drawn round the dragon on a dark background.
const RIM: [u8; 3] = [0x8F, 0xA6, 0xE8];

/// The colour of a palette index; `None` for an empty cell.
pub fn color(index: u8) -> Option<[u8; 3]> {
    PALETTE.get(usize::from(index).checked_sub(1)?).copied()
}

/// The head down to the upper lip (rows 0 to 11 of the approved drawing).
const HEAD: [&str; 12] = [
    "...AA..........AA...",
    "...ABA...AA...ABA...",
    "....ABA.ACCA.ABA....",
    ".....AACCCCCCAA.....",
    "....ACCCCCCCCCCA....",
    "...ACCCCCCCCCCCCA...",
    "...ACAAAAAAAAAACA...",
    "...ACADDAAAADDACA...",
    "...ACAAAAAAAAAACA...",
    "...ACCCCCCCCCCCCA...",
    "..ACBBBBBBBBBBBBCA..",
    "..ACBABBBBBBBBABCA..",
];
/// The jaw, closed on the zigzag grin (rows 12 and 13).
const JAW_SHUT: [&str; 2] = ["...AEBABABBABABEA...", "....AAEEEEEEEEAA...."];
/// The jaw open by one, two and three rows, starting at the upper lip (row 11).
const JAW_1: [&str; 4] = [
    "..ACBAAAAAAAAAABCA..",
    "...AEABHBHHBHBAEA...",
    "...AEBAAAAAAAABEA...",
    "....AAEEEEEEEEAA....",
];
const JAW_2: [&str; 5] = [
    "..ACBAAAAAAAAAABCA..",
    "...AEABHBHHBHBAEA...",
    "...AEAHHGGGGHHAEA...",
    "...AEBAAAAAAAABEA...",
    "....AAEEEEEEEEAA....",
];
const JAW_3: [&str; 6] = [
    "..ACBAAAAAAAAAABCA..",
    "...AEABHBHHBHBAEA...",
    "...AEAHHHHHHHHAEA...",
    "...AEAHGGGGGGHAEA...",
    "...AEBAAAAAAAABEA...",
    "....AAEEEEEEEEAA....",
];
/// A small closed smile for a puzzled face, in place of the grin.
const JAW_SMALL: [&str; 3] = [
    "..ACBBBBBBBABBBBCA..",
    "...AEBBBAAABBBBEA...",
    "....AAEEEEEEEEAA....",
];

/// The body without wings (rows 14 to 20).
const BODY: [&str; 7] = [
    ".....AACFFFFCAA.....",
    "....AECCFAAFCCEA....",
    "....AECCFFFFCCEA....",
    "....AECCCCCCCCEA....",
    "....AECCCCCCCCEA....",
    "....AECAA..AACEA....",
    "....AAAA....AAAA....",
];
/// The left wing at rest (rows 14 to 18). The right one is its mirror image.
const WING: [&str; 5] = ["AA..", "AGA.", "AGGA", ".AGG", "..AA"];
/// The left wing lifted, for a flap.
const WING_UP: [&str; 6] = ["A...", "AA..", "AGA.", "AGGA", "AGGG", ".AAA"];
/// The right wing raised to point, from the shoulder up; its left edge is column 15.
const WING_POINT: [&str; 13] = [
    "......AA", ".....AGA", "....AGGA", "...AGGGA", "...AGGGA", "..AGGGA.", "..AGGGA.", "..AGGGGA",
    ".AGGGGA.", ".AGGGA..", "AGGGA...", "AGGA....", "AAA.....",
];

/// A small curious question mark beside a puzzled head.
const QUESTION: [&str; 5] = ["CCC", "..C", ".CC", "...", ".C."];

/// The faces: what the visor shows, eight cells wide and three high.
type Face = [&'static str; 3];
const WIDE: Face = ["BDD..BDD", "DDD..DDD", "DDD..DDD"];
const TALKING: Face = ["........", "DD....DD", "DD....DD"];
const SHUT: Face = ["........", "........", "EE....EE"];
const UP_LEFT: Face = ["DD...DD.", "DD...DD.", "........"];
const UP: Face = [".DD..DD.", ".DD..DD.", "........"];
const UP_RIGHT: Face = [".DD...DD", ".DD...DD", "........"];
const SMILING: Face = [".D....D.", "DDD..DDD", "D.D..D.D"];
const ONE_SMALL: Face = ["DDD.....", "DDD...DD", "DDD....."];

/// One picture of Mnemo: [`COLS`] × [`ROWS`] palette indices, top row first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sprite {
    cells: [u8; COLS * ROWS],
}

impl Sprite {
    fn empty() -> Self {
        Sprite {
            cells: [0; COLS * ROWS],
        }
    }

    /// The palette index at a cell; 0 where nothing is drawn or outside the grid.
    pub fn at(&self, col: i32, row: i32) -> u8 {
        match Self::index(col, row) {
            Some(i) => self.cells[i],
            None => 0,
        }
    }

    fn index(col: i32, row: i32) -> Option<usize> {
        ((0..COLS as i32).contains(&col) && (0..ROWS as i32).contains(&row))
            .then(|| row as usize * COLS + col as usize)
    }

    fn put(&mut self, col: i32, row: i32, value: u8) {
        if let Some(i) = Self::index(col, row) {
            self.cells[i] = value;
        }
    }

    /// Draws `art` with its top left at (`x`, `y`), counted in the approved drawing's
    /// cells. Empty cells leave what is under them.
    fn stamp(&mut self, art: &[&str], x: i32, y: i32, mirrored: bool) {
        for (r, line) in art.iter().enumerate() {
            let width = line.len() as i32;
            for (c, letter) in line.bytes().enumerate() {
                let value = match letter {
                    b'A'..=b'G' => letter - b'A' + 1,
                    b'H' => MOUTH,
                    _ => continue,
                };
                let c = if mirrored {
                    width - 1 - c as i32
                } else {
                    c as i32
                };
                self.put(LEFT + x + c, TOP + y + r as i32, value);
            }
        }
    }

    /// Draws another grid over this one, each cell moved by what `shift` says.
    fn lay(&mut self, over: &Sprite, shift: impl Fn(i32, i32) -> (i32, i32)) {
        for row in 0..ROWS as i32 {
            for col in 0..COLS as i32 {
                let value = over.at(col, row);
                if value != 0 {
                    let (dx, dy) = shift(col, row);
                    self.put(col + dx, row + dy, value);
                }
            }
        }
    }

    /// The squares to fill to draw this at `cell` pixels a cell, as (x, y, w, h, colour):
    /// first the rim, if asked for, then the cells, joined into runs along each row.
    fn rects(&self, cell: f32, rim: Option<f32>) -> Vec<(f32, f32, f32, f32, [u8; 3])> {
        let mut out = Vec::new();
        for row in 0..ROWS as i32 {
            let mut col = 0;
            while col < COLS as i32 {
                let value = self.at(col, row);
                let mut end = col + 1;
                while end < COLS as i32 && self.at(end, row) == value {
                    end += 1;
                }
                if let Some(rgb) = color(value) {
                    out.push((
                        col as f32 * cell,
                        row as f32 * cell,
                        (end - col) as f32 * cell,
                        cell,
                        rgb,
                    ));
                }
                col = end;
            }
        }
        if let Some(edge) = rim {
            let grown = |&(x, y, w, h, _): &(f32, f32, f32, f32, [u8; 3])| {
                (x - edge, y - edge, w + 2.0 * edge, h + 2.0 * edge, RIM)
            };
            let mut all: Vec<_> = out.iter().map(grown).collect();
            all.append(&mut out);
            return all;
        }
        out
    }
}

/// How far the jaw opens, in rows, at a voice level from 0 to 1.
fn jaw(level: f32) -> i32 {
    match level {
        l if l < 0.08 => 0,
        l if l < 0.35 => 1,
        l if l < 0.7 => 2,
        _ => 3,
    }
}

/// How one mood holds the parts at one moment.
struct Pose {
    /// `None` keeps the approved drawing's own narrow visor and eyes.
    face: Option<Face>,
    /// Those own eyes shut for a moment.
    drowsy: bool,
    open: i32,
    head: (i32, i32),
    tilted: bool,
    small_smile: bool,
    /// Rows of each horn lit, from the root up (0 to 4).
    horns: i32,
    wings_up: bool,
    pointing: bool,
    /// The core's colour.
    core: u8,
    /// Thought dots showing beside the head (0 to 3).
    dots: usize,
    /// How far off the ground.
    hop: i32,
}

/// Mnemo in `mood`, `t` seconds into it. `level` (0 to 1) is the microphone's level when
/// listening and the voice's when talking; idle and thinking ignore it. Time moves in steps
/// of a tenth of a second, like the rest of the app's pixel art.
pub fn sprite(mood: Mood, t: f32, level: f32) -> Sprite {
    let level = if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    // Whole frames, so nothing depends on rounding; an hour is plenty before repeating.
    let t = if t.is_finite() { t } else { 0.0 };
    let frame = ((t * pixel::FPS + 0.001).floor() as i64).rem_euclid(36_000);
    let within = |period: i64, from: i64, to: i64| (from..to).contains(&(frame % period));

    let blink = within(37, 30, 32);
    let mut p = Pose {
        face: None,
        drowsy: false,
        open: 0,
        head: (0, 0),
        tilted: false,
        small_smile: false,
        horns: 0,
        wings_up: false,
        pointing: false,
        core: GOLD,
        dots: 0,
        hop: 0,
    };
    // Talking lifts the head a little so a wide mouth does not hide the core.
    let talk = |p: &mut Pose| {
        p.open = jaw(level);
        if p.open >= 2 {
            p.head.1 -= 1;
        }
    };
    match mood {
        Mood::Idle => {
            // Breathing out settles the head by one cell.
            p.head.1 = i32::from(within(32, 16, 32));
            p.drowsy = blink;
        }
        Mood::Listening => {
            p.face = Some(if blink { SHUT } else { WIDE });
            p.head = (1, 1);
            p.horns = (level * 4.0).ceil() as i32;
        }
        Mood::Thinking => {
            p.face = Some(match frame % 40 {
                0..=14 => UP_RIGHT,
                15..=17 => UP,
                18..=34 => UP_LEFT,
                _ => UP,
            });
            p.core = match frame % 10 {
                0..=2 => GOLD,
                3..=5 => GOLD_BRIGHT,
                6..=7 => GOLD,
                _ => GOLD_DIM,
            };
            p.dots = (frame % 20 / 5) as usize;
        }
        Mood::Speaking => {
            p.face = Some(if blink { SHUT } else { TALKING });
            talk(&mut p);
            p.wings_up = level >= 0.08 && within(8, 4, 8);
        }
        Mood::Pointing => {
            p.face = Some(if blink { SHUT } else { UP_RIGHT });
            p.pointing = true;
            talk(&mut p);
        }
        Mood::Pleased => {
            p.face = Some(SMILING);
            talk(&mut p);
            // Two quick hops, then a rest.
            p.hop = match frame % 20 {
                1 | 4 | 7 | 9 => 1,
                2 | 3 | 8 => 2,
                _ => 0,
            };
            p.wings_up = p.hop > 0;
        }
        Mood::Puzzled => {
            p.face = Some(if blink { SHUT } else { ONE_SMALL });
            p.tilted = true;
            p.small_smile = level < 0.08;
            talk(&mut p);
        }
    }
    draw(&p, frame)
}

fn draw(p: &Pose, frame: i64) -> Sprite {
    let mut out = Sprite::empty();
    let hop = -p.hop;

    // Wings, behind the body.
    let wing = |out: &mut Sprite, mirrored: bool| {
        let x = if mirrored { 16 } else { 0 };
        if p.wings_up {
            out.stamp(&WING_UP, x, 12 + hop, mirrored);
        } else {
            out.stamp(&WING, x, 14 + hop, mirrored);
        }
    };
    wing(&mut out, false);
    if p.pointing {
        // A small beckon now and then: the raised wing dips by one cell.
        let dip = i32::from((14..18).contains(&(frame % 24)));
        out.stamp(&WING_POINT, 15, 4 + dip + hop, false);
    } else {
        wing(&mut out, true);
    }

    // Body and its gold core.
    let mut body = Sprite::empty();
    body.stamp(&BODY, 0, 14 + hop, false);
    for cell in body.cells.iter_mut().filter(|c| **c == GOLD) {
        *cell = p.core;
    }
    out.lay(&body, |_, _| (0, 0));

    // Head and jaw, on their own grid so they can lean and tilt as one.
    let mut head = Sprite::empty();
    head.stamp(&HEAD, 0, 0, false);
    match p.open {
        0 if p.small_smile => head.stamp(&JAW_SMALL, 0, 11, false),
        0 => head.stamp(&JAW_SHUT, 0, 12, false),
        1 => head.stamp(&JAW_1, 0, 11, false),
        2 => head.stamp(&JAW_2, 0, 11, false),
        _ => head.stamp(&JAW_3, 0, 11, false),
    }
    if let Some(face) = &p.face {
        // The visor opens up by a row above and below to give the eyes room.
        for row in 5..=9 {
            head.stamp(&["AAAAAAAAAA"], 5, row, false);
        }
        head.stamp(face, 6, 6, false);
    }
    if p.drowsy {
        head.stamp(&["EEAAAAEE"], 6, 7, false);
    }
    // Horns light from the root up.
    for row in (4 - p.horns)..4 {
        for col in (2..8).chain(12..18) {
            let (c, r) = (LEFT + col, TOP + row);
            let root = row == 3 && !matches!(col, 5 | 6 | 13 | 14);
            if head.at(c, r) != 0 && head.at(c, r) != SKIN && !root {
                head.put(
                    c,
                    r,
                    if head.at(c, r) == INK {
                        GOLD
                    } else {
                        GOLD_BRIGHT
                    },
                );
            }
        }
    }
    if p.tilted {
        // The left half of the face rises by a cell (between the eyes, so each stays
        // whole) and the head steps to the right as it goes up, over a level muzzle.
        let mut raised = head.clone();
        raised.lay(&head, |col, row| {
            (0, -i32::from(col - LEFT < 10 && row - TOP < 10))
        });
        head = Sprite::empty();
        head.lay(&raised, |_, row| match row - TOP {
            ..=2 => (2, 0),
            3..=9 => (1, 0),
            _ => (0, 0),
        });
    }
    out.lay(&head, |_, _| (p.head.0, p.head.1 + hop));

    if p.tilted {
        let bob = i32::from((10..20).contains(&(frame % 20)));
        out.stamp(&QUESTION, 20, -2 + bob + hop, false);
    }

    // Thought dots rising from the head.
    for (x, y, size) in [(18, 5, 1), (19, 2, 2), (20, -2, 3)]
        .into_iter()
        .take(p.dots)
    {
        for r in 0..size {
            for c in 0..size {
                out.put(
                    LEFT + x + c,
                    TOP + y + r,
                    if size == 1 { SHADE } else { SKIN },
                );
            }
        }
    }
    out
}

/// The one picture that stands for a mood when motion is turned off.
pub fn still(mood: Mood) -> Sprite {
    match mood {
        // A mouth a little open, lit horns and two dots say what a still shut one cannot.
        Mood::Speaking | Mood::Listening => sprite(mood, 0.0, 0.5),
        Mood::Thinking => sprite(mood, 1.0, 0.0),
        _ => sprite(mood, 0.0, 0.0),
    }
}

/// The dragon as a widget. `t` is the seconds since the mood began (any running clock
/// works); redraw about ten times a second while it is on screen and motion is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mascot {
    pub mood: Mood,
    pub t: f32,
    pub level: f32,
    /// Holds one picture per mood, whatever the clock and the level do.
    pub reduce_motion: bool,
    /// Draws a thin light edge, for the night board. Leave off on light paper.
    pub rim: bool,
    /// The window's scale factor, so cells land on whole screen pixels. 1.0 if not known.
    pub scale: f32,
}

impl Mascot {
    pub fn new(mood: Mood) -> Self {
        Mascot {
            mood,
            t: 0.0,
            level: 0.0,
            reduce_motion: false,
            rim: false,
            scale: 1.0,
        }
    }

    /// The picture this shows now.
    pub fn sprite(&self) -> Sprite {
        if self.reduce_motion {
            still(self.mood)
        } else {
            sprite(self.mood, self.t, self.level)
        }
    }

    /// The widget, `height` high and as wide as the grid needs. The whole grid is
    /// [`ROWS`] cells high and the standing dragon 21 of them.
    pub fn view<'a, Message: 'a>(self, height: f32) -> Element<'a, Message> {
        iced::widget::canvas(self)
            .width(Length::Fixed((height * COLS as f32 / ROWS as f32).ceil()))
            .height(Length::Fixed(height))
            .into()
    }

    /// `scale`, or 1.0 when it makes no sense.
    fn screen_scale(&self) -> f32 {
        if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }

    /// The cell size and the top left of the grid for these bounds: whole screen pixels,
    /// centred.
    fn place(&self, bounds: Rectangle) -> (f32, Point) {
        let scale = self.screen_scale();
        let fit = (bounds.width / COLS as f32).min(bounds.height / ROWS as f32) * scale;
        // Too small for whole pixels: shrink rather than spill out.
        let cell = if fit >= 1.0 { fit.floor() } else { fit } / scale;
        let origin = |start: f32, room: f32, cells: usize| {
            let middle = start + (room - cell * cells as f32) / 2.0;
            (middle * scale).round() / scale - start
        };
        (
            cell,
            Point::new(
                origin(bounds.x, bounds.width, COLS),
                origin(bounds.y, bounds.height, ROWS),
            ),
        )
    }
}

impl<Message> canvas::Program<Message> for Mascot {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let (cell, origin) = self.place(bounds);
        if cell <= 0.0 {
            return Vec::new();
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let scale = self.screen_scale();
        let rim = self.rim.then(|| rim_width(cell * scale) / scale);
        for (x, y, w, h, [r, g, b]) in self.sprite().rects(cell, rim) {
            frame.fill_rectangle(
                Point::new(origin.x + x, origin.y + y),
                // A hair over, so no seam shows at an odd scale factor.
                Size::new(w + 0.04, h + 0.04),
                Color::from_rgb8(r, g, b),
            );
        }
        vec![frame.into_geometry()]
    }
}

/// A third of a cell, in whole pixels.
fn rim_width(cell: f32) -> f32 {
    (cell / 3.0).round().max(1.0)
}

/// The picture as RGBA bytes, `cell` pixels a cell: (width, height, bytes). Clear where
/// nothing is drawn.
pub fn to_rgba(sprite: &Sprite, cell: u32, rim: bool) -> (u32, u32, Vec<u8>) {
    let cell = cell.clamp(1, 128);
    let (w, h) = (COLS as u32 * cell, ROWS as u32 * cell);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let edge = rim.then(|| rim_width(cell as f32));
    for (x, y, rw, rh, [r, g, b]) in sprite.rects(cell as f32, edge) {
        let across = (x.max(0.0) as u32)..((x + rw) as u32).min(w);
        for row in (y.max(0.0) as u32)..((y + rh) as u32).min(h) {
            for col in across.clone() {
                let i = ((row * w + col) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    (w, h, px)
}

/// The picture as a PNG file's bytes, `cell` pixels a cell, on a clear background.
pub fn to_png(sprite: &Sprite, cell: u32, rim: bool) -> Vec<u8> {
    let (w, h, px) = to_rgba(sprite, cell, rim);
    encode_png(w, h, &px)
}

/// RGBA bytes (`w` × `h` × 4 of them) as a PNG file; empty if the size does not match.
pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(rgba));
    match written {
        Ok(()) => out,
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const LEVELS: [f32; 6] = [0.0, 0.1, 0.3, 0.5, 0.8, 1.0];

    /// Every picture a mood can show, over more than its longest loop.
    fn pictures(mood: Mood) -> HashSet<Sprite> {
        (0..400)
            .flat_map(|f| LEVELS.map(|l| sprite(mood, f as f32 / 10.0, l)))
            .collect()
    }

    fn count(s: &Sprite, value: u8) -> usize {
        s.cells.iter().filter(|c| **c == value).count()
    }

    #[test]
    fn standing_still_is_the_approved_drawing() {
        let approved = "\
...AA..........AA...
...ABA...AA...ABA...
....ABA.ACCA.ABA....
.....AACCCCCCAA.....
....ACCCCCCCCCCA....
...ACCCCCCCCCCCCA...
...ACAAAAAAAAAACA...
...ACADDAAAADDACA...
...ACAAAAAAAAAACA...
...ACCCCCCCCCCCCA...
..ACBBBBBBBBBBBBCA..
..ACBABBBBBBBBABCA..
...AEBABABBABABEA...
....AAEEEEEEEEAA....
AA...AACFFFFCAA...AA
AGA.AECCFAAFCCEA.AGA
AGGAAECCFFFFCCEAAGGA
.AGGAECCCCCCCCEAGGA.
..AAAECCCCCCCCEAAA..
....AECAA..AACEA....
....AAAA....AAAA....";
        let lines: Vec<&str> = approved.lines().collect();
        let mut want = Sprite::empty();
        want.stamp(&lines, 0, 0, false);
        assert_eq!(sprite(Mood::Idle, 0.0, 0.0), want);
    }

    #[test]
    fn every_mood_draws_and_stays_inside() {
        for mood in Mood::ALL {
            for s in pictures(mood) {
                assert!(s.cells.iter().filter(|c| **c != 0).count() > 200);
                // The outermost cells stay clear, so nothing was cut off and the rim fits.
                for col in 0..COLS as i32 {
                    assert_eq!(s.at(col, 0), 0, "{mood:?} top");
                    assert_eq!(s.at(col, ROWS as i32 - 1), 0, "{mood:?} bottom");
                }
                for row in 0..ROWS as i32 {
                    assert_eq!(s.at(0, row), 0, "{mood:?} left");
                    assert_eq!(s.at(COLS as i32 - 1, row), 0, "{mood:?} right");
                }
            }
        }
    }

    #[test]
    fn the_mouth_opens_with_the_voice() {
        for mood in [Mood::Speaking, Mood::Pointing, Mood::Pleased, Mood::Puzzled] {
            let sizes = LEVELS.map(|l| count(&sprite(mood, 0.0, l), MOUTH));
            assert_eq!(sizes[0], 0, "{mood:?} shuts its mouth in silence");
            assert!(
                sizes.is_sorted() && sizes[5] > sizes[1],
                "{mood:?} {sizes:?}"
            );
        }
    }

    #[test]
    fn the_horns_light_with_the_microphone() {
        let lit = LEVELS.map(|l| count(&sprite(Mood::Listening, 0.0, l), GOLD_BRIGHT));
        assert_eq!(lit[0], 0);
        assert!(lit.is_sorted() && lit[5] > lit[1], "{lit:?}");
    }

    #[test]
    fn no_two_moods_share_a_picture() {
        let all: Vec<_> = Mood::ALL.map(|m| (m, pictures(m), still(m))).into();
        for (i, (a, pics_a, still_a)) in all.iter().enumerate() {
            assert!(pics_a.len() > 1, "{a:?} moves");
            for (b, pics_b, still_b) in &all[i + 1..] {
                assert!(pics_a.is_disjoint(pics_b), "{a:?} and {b:?}");
                assert_ne!(still_a, still_b, "{a:?} and {b:?} held still");
            }
        }
    }

    #[test]
    fn reduced_motion_is_still() {
        for mood in Mood::ALL {
            let mut m = Mascot::new(mood);
            m.reduce_motion = true;
            let first = m.sprite();
            for f in 0..100 {
                m.t = f as f32 * 0.13;
                m.level = (f % 11) as f32 / 10.0;
                assert_eq!(m.sprite(), first, "{mood:?}");
            }
        }
    }

    #[test]
    fn odd_numbers_are_safe_and_time_steps() {
        for bad in [f32::NAN, f32::INFINITY, -7.3, f32::MAX] {
            for mood in Mood::ALL {
                sprite(mood, bad, bad);
            }
        }
        for f in 0..200 {
            let t = f as f32 / 10.0;
            let a = sprite(Mood::Thinking, t, 0.0);
            assert_eq!(a, sprite(Mood::Thinking, t + 0.08, 0.0), "at {t}");
        }
    }

    #[test]
    fn cells_are_whole_pixels_and_centred() {
        let mut m = Mascot::new(Mood::Idle);
        let bounds = Rectangle::new(Point::new(10.5, 7.0), Size::new(101.0, 84.0));
        for scale in [1.0, 1.5, 2.0] {
            m.scale = scale;
            let (cell, at) = m.place(bounds);
            for v in [cell, at.x + bounds.x, at.y + bounds.y] {
                assert!(((v * scale).round() - v * scale).abs() < 1e-3, "{v}");
            }
            assert!(at.x >= 0.0 && at.x + cell * COLS as f32 <= bounds.width);
            assert!(at.y >= 0.0 && at.y + cell * ROWS as f32 <= bounds.height);
        }
        // Tiny or empty bounds never spill or panic.
        let (cell, _) = m.place(Rectangle::new(Point::ORIGIN, Size::new(8.0, 8.0)));
        assert!(cell * ROWS as f32 <= 8.0);
        assert_eq!(m.place(Rectangle::default()).0, 0.0);
    }

    #[test]
    fn png_has_the_right_size_and_a_clear_background() {
        let s = sprite(Mood::Idle, 0.0, 0.0);
        let bytes = to_png(&s, 3, true);
        let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
        let mut px = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut px).unwrap();
        assert_eq!(
            (info.width, info.height),
            (COLS as u32 * 3, ROWS as u32 * 3)
        );
        assert_eq!(px[3], 0);
        assert!(px.chunks(4).any(|p| p[..3] == RIM));
        assert!(!to_rgba(&s, 3, false).2.chunks(4).any(|p| p[..3] == RIM));
    }
}
