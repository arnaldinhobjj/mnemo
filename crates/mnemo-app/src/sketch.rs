//! Drawing on the board: the learner draws over whatever it shows and sends the drawing to
//! the tutor as a picture. Drawing an idea and then checking it against the right picture
//! helps it stick, and circling a thing is the natural way to ask "what is this bit?".
//!
//! Every place is kept in **board space**: 0..1 across and down the picture on the board,
//! which is fitted and centred the way [`crate::animations::Diagram`] fits its 320 × 200
//! box. So a stroke stays on what it was drawn on when the board changes size. The margins
//! beside the picture lie a little outside 0..1.
//!
//! How it fits together:
//!
//! - [`Sketch`] holds the drawing. Feed it every [`Msg`]; [`Sketch::update`] says when the
//!   learner asked about the drawing.
//! - [`layer`] is the see-through canvas to stack over the picture, [`toolbar`] the tools.
//! - [`Sketch::to_png`] is the picture for the tutor: the drawing over what it was drawn on.
//! - [`Sketch::circled`], [`Sketch::pointed`] and [`Sketch::marked`] say what it points out.

use std::path::Path as FilePath;
use std::sync::{Arc, LazyLock};

use iced::widget::canvas::{self, Canvas, Frame, Path};
use iced::widget::{button, container, opaque, row, svg, text, tooltip, Space};
use iced::{
    border, keyboard, mouse, Alignment, Background as Fill, Border, Color, Element, Length, Point,
    Rectangle, Renderer, Size, Theme,
};
use resvg::{tiny_skia, usvg};

use crate::animations::{svg_elements, Shape, DESIGN_SIZE};

/// The most strokes one drawing holds; past it a new line is not started.
pub const MAX_STROKES: usize = 200;
/// The most points one stroke holds; a longer line keeps going with fewer points per inch.
pub const MAX_POINTS: usize = 600;
/// How many steps can be undone.
const MAX_UNDO: usize = 100;
/// The widest and tallest picture sent to the tutor, in pixels.
pub const MAX_SIDE: u32 = 1280;
/// The largest PNG sent to the tutor, in bytes.
pub const MAX_BYTES: usize = 1_000_000;
/// The largest picture file read as a background.
const MAX_FILE: u64 = 40 << 20;

// Lengths below are shares of the picture's height.
/// The least distance between two kept points.
const SPACING: f32 = 0.004;
/// How far from its centre the eraser reaches.
const ERASER: f32 = 0.02;
/// A stroke that stays within this distance of its start is a tap.
const TAP: f32 = 0.02;
/// The smallest loop that counts as a circle around something (its box's diagonal).
const LOOP: f32 = 0.05;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

const NIGHT: Color = rgb(0x14, 0x17, 0x3a);
const NIGHT_RAISED: Color = rgb(0x1e, 0x21, 0x50);
const NIGHT_LIGHT: Color = rgb(0x2d, 0x2a, 0x6b);
const GOLD: Color = rgb(0xff, 0xc8, 0x3d);
const CYAN: Color = rgb(0x7c, 0xf0, 0xff);
const PINK: Color = rgb(0xff, 0x7e, 0xb6);
const PAPER: Color = rgb(0xf6, 0xf7, 0xfc);
const INK: Color = rgb(0x1b, 0x1d, 0x3a);

/// The pen's colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pen {
    #[default]
    Gold,
    Cyan,
    Pink,
    White,
}

impl Pen {
    pub const ALL: [Pen; 4] = [Pen::Gold, Pen::Cyan, Pen::Pink, Pen::White];

    pub fn name(self) -> &'static str {
        match self {
            Pen::Gold => "Gold",
            Pen::Cyan => "Light blue",
            Pen::Pink => "Pink",
            Pen::White => "White",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Pen::Gold => GOLD,
            Pen::Cyan => CYAN,
            Pen::Pink => PINK,
            Pen::White => PAPER,
        }
    }
}

/// How thick the pen draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Width {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl Width {
    /// The line's width as a share of the picture's height.
    fn share(self) -> f32 {
        match self {
            Width::Thin => 0.005,
            Width::Medium => 0.009,
            Width::Thick => 0.017,
        }
    }

    fn next(self) -> Width {
        match self {
            Width::Thin => Width::Medium,
            Width::Medium => Width::Thick,
            Width::Thick => Width::Thin,
        }
    }
}

/// One line: its points in board space.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub points: Vec<Point>,
    pub pen: Pen,
    pub width: Width,
}

/// Everything that can happen to a drawing. Places are in board space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Msg {
    /// Start drawing on the board.
    Open,
    /// Put the tools away. The drawing stays until it is cleared or the picture changes.
    Close,
    Press(Point),
    Drag(Point),
    Release,
    Pen(Pen),
    Width(Width),
    /// Turn the eraser on or off. It takes away every line it touches, whole.
    Eraser(bool),
    Undo,
    Redo,
    Clear,
    /// Send the drawing to the tutor.
    Ask,
}

/// What the drawing is laid over when it becomes a picture.
#[derive(Debug, Clone, Copy)]
pub enum Background<'a> {
    /// The empty night board.
    Night,
    /// An animation's or a scene's shapes, in the 320 × 200 design box.
    Shapes(&'a [Shape]),
    /// A picture file (PNG, JPEG, GIF or WebP).
    Image(&'a FilePath),
}

/// The learner's drawing and the tools in hand.
#[derive(Debug)]
pub struct Sketch {
    drawing: bool,
    strokes: Vec<Arc<Stroke>>,
    active: Option<Stroke>,
    /// The active stroke's least distance between points; doubles when it fills up.
    spacing: f32,
    pen: Pen,
    width: Width,
    eraser: bool,
    /// While the eraser is held: where it was, and whether this sweep has erased anything.
    sweep: Option<(Point, bool)>,
    undo: Vec<Vec<Arc<Stroke>>>,
    redo: Vec<Vec<Arc<Stroke>>>,
    aspect: f32,
    /// The finished strokes as drawn, kept until they change.
    cache: canvas::Cache,
}

impl Default for Sketch {
    fn default() -> Self {
        Sketch {
            drawing: false,
            strokes: Vec::new(),
            active: None,
            spacing: SPACING,
            pen: Pen::default(),
            width: Width::default(),
            eraser: false,
            sweep: None,
            undo: Vec::new(),
            redo: Vec::new(),
            aspect: DESIGN_SIZE.0 / DESIGN_SIZE.1,
            cache: canvas::Cache::new(),
        }
    }
}

impl Sketch {
    /// A new picture is on the board, `aspect` times as wide as it is high (1.6 for
    /// animations and scenes): wipes the drawing, which belonged to the old one, and keeps
    /// the pen in hand.
    pub fn new_board(&mut self, aspect: f32) {
        *self = Sketch {
            drawing: self.drawing,
            pen: self.pen,
            width: self.width,
            aspect: if aspect.is_finite() {
                aspect.clamp(0.1, 10.0)
            } else {
                DESIGN_SIZE.0 / DESIGN_SIZE.1
            },
            ..Sketch::default()
        };
    }

    /// Whether the learner is drawing now (the layer takes the mouse).
    pub fn is_drawing(&self) -> bool {
        self.drawing
    }

    /// Whether there is nothing to send.
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.active.is_none()
    }

    /// Whether the drawing holds as many lines as it can.
    pub fn is_full(&self) -> bool {
        self.strokes.len() >= MAX_STROKES
    }

    /// The finished lines, oldest first.
    pub fn strokes(&self) -> impl Iterator<Item = &Stroke> {
        self.strokes.iter().map(|s| &**s)
    }

    /// Applies `msg`. True when the learner asked about a drawing that has something in it:
    /// now make the picture with [`Sketch::to_png`] and send it.
    #[must_use = "true means the drawing should be sent to the tutor"]
    pub fn update(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Drag(p) => self.drag(p),
            Msg::Press(p) => {
                self.finish();
                self.press(p);
            }
            _ => {
                // Anything else ends the line being drawn.
                self.finish();
                match msg {
                    Msg::Open => self.drawing = true,
                    Msg::Close => self.drawing = false,
                    Msg::Pen(pen) => {
                        self.pen = pen;
                        self.eraser = false;
                    }
                    Msg::Width(width) => {
                        self.width = width;
                        self.eraser = false;
                    }
                    Msg::Eraser(on) => self.eraser = on,
                    Msg::Undo => {
                        if let Some(before) = self.undo.pop() {
                            self.redo.push(std::mem::replace(&mut self.strokes, before));
                            self.cache.clear();
                        }
                    }
                    Msg::Redo => {
                        if let Some(after) = self.redo.pop() {
                            self.undo.push(std::mem::replace(&mut self.strokes, after));
                            self.cache.clear();
                        }
                    }
                    Msg::Clear => {
                        if !self.strokes.is_empty() {
                            self.remember();
                            self.strokes.clear();
                        }
                    }
                    Msg::Ask => return !self.is_empty(),
                    Msg::Press(_) | Msg::Drag(_) | Msg::Release => {}
                }
            }
        }
        false
    }

    /// Keeps the lines as they are for undo, just before they change.
    fn remember(&mut self) {
        if self.undo.len() >= MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push(self.strokes.clone());
        self.redo.clear();
        self.cache.clear();
    }

    fn press(&mut self, p: Point) {
        let Some(p) = tidy(p) else { return };
        if self.eraser {
            self.sweep = Some((p, false));
            self.erase_to(p);
        } else if !self.is_full() {
            self.spacing = SPACING;
            self.active = Some(Stroke {
                points: vec![p],
                pen: self.pen,
                width: self.width,
            });
        }
    }

    fn drag(&mut self, p: Point) {
        let Some(p) = tidy(p) else { return };
        if self.sweep.is_some() {
            self.erase_to(p);
        } else if let Some(stroke) = &mut self.active {
            let last = stroke.points[stroke.points.len() - 1];
            if distance(last, p, self.aspect) < self.spacing {
                return;
            }
            if stroke.points.len() >= MAX_POINTS {
                let mut i = 0;
                stroke.points.retain(|_| {
                    i += 1;
                    i % 2 == 1
                });
                self.spacing *= 2.0;
            }
            stroke.points.push(p);
        }
    }

    /// The mouse was let go: the line being drawn joins the drawing.
    fn finish(&mut self) {
        self.sweep = None;
        if let Some(stroke) = self.active.take() {
            self.remember();
            self.strokes.push(Arc::new(stroke));
        }
    }

    /// Takes away every line the eraser touches on its way to `to`.
    fn erase_to(&mut self, to: Point) {
        let Some((from, erased)) = self.sweep else {
            return;
        };
        let aspect = self.aspect;
        let hit = |s: &Stroke| {
            let reach = ERASER + s.width.share() / 2.0;
            let pts = &s.points;
            pts.len() == 1 && between(from, to, pts[0], pts[0], aspect) <= reach
                || pts
                    .windows(2)
                    .any(|w| between(from, to, w[0], w[1], aspect) <= reach)
        };
        let gone = self.strokes.iter().any(|s| hit(s));
        if gone {
            if !erased {
                self.remember(); // One sweep is one step to undo.
            }
            self.strokes.retain(|s| !hit(s));
            self.cache.clear();
        }
        self.sweep = Some((to, erased || gone));
    }

    /// The area the latest line encloses, in board space, when it is roughly a loop. Tails
    /// where the ends cross are left out.
    pub fn circled(&self) -> Option<Rectangle> {
        let ring = ring(self.strokes.last()?, self.aspect)?;
        Some(bounds_of(&ring))
    }

    /// The place the latest line points at, in board space: a tap's place or an arrow's tip,
    /// whether its head was drawn in the same line or after it. `None` for a loop.
    pub fn pointed(&self) -> Option<Point> {
        let last = self.strokes.last()?;
        let (tip, reach) = farthest(last, self.aspect);
        if reach <= TAP {
            return Some(bounds_of(&last.points).center());
        }
        if ring(last, self.aspect).is_some() {
            return None;
        }
        // A short line touching the end of a longer one just before it is the arrow's head.
        for shaft in self.strokes.iter().rev().skip(1).take(2) {
            let (_, length) = farthest(shaft, self.aspect);
            if length < reach * 1.5 || ring(shaft, self.aspect).is_some() {
                continue;
            }
            let ends = [shaft.points[shaft.points.len() - 1], shaft.points[0]];
            let near = |end: Point| {
                last.points
                    .windows(2)
                    .any(|w| between(end, end, w[0], w[1], self.aspect) <= 0.03)
            };
            if let Some(end) = ends.into_iter().find(|&e| near(e)) {
                return Some(end);
            }
        }
        Some(tip)
    }

    /// Which of `places` (board space, such as a scene's labels) the latest line marks: the
    /// one it circles, nearest the middle if several, or the one it points at or taps.
    pub fn marked(&self, places: &[Point]) -> Option<usize> {
        let nearest = |to: Point, keep: &dyn Fn(Point) -> bool| {
            places
                .iter()
                .enumerate()
                .filter(|(_, p)| p.x.is_finite() && p.y.is_finite() && keep(**p))
                .min_by(|a, b| {
                    distance(*a.1, to, self.aspect).total_cmp(&distance(*b.1, to, self.aspect))
                })
                .map(|(i, _)| i)
        };
        if let Some(ring) = self.strokes.last().and_then(|s| ring(s, self.aspect)) {
            return nearest(bounds_of(&ring).center(), &|p| inside(&ring, p));
        }
        let at = self.pointed()?;
        nearest(at, &|p| distance(p, at, self.aspect) <= 0.15)
    }

    /// The drawing over `background` as a PNG, for the tutor to look at. `size` is the
    /// board's size; the picture keeps its shape, at most [`MAX_SIDE`] pixels a side and
    /// [`MAX_BYTES`] long. Needs no GPU or window. Errors are plain words to show the
    /// learner.
    pub fn to_png(&self, background: Background, size: Size) -> Result<Vec<u8>, String> {
        if self.is_empty() {
            return Err("Draw something on the board first.".into());
        }
        let failed = || "The drawing could not be turned into a picture.".to_string();
        if !(size.width >= 1.0 && size.height >= 1.0 && size.width.max(size.height).is_finite()) {
            return Err(failed());
        }
        let limit = MAX_SIDE as f32;
        let mut scale = (limit / size.width).min(limit / size.height).min(1.0);
        let photo = match background {
            Background::Image(path) => Some(photo(path, size.width * scale, size.height * scale)?),
            _ => None,
        };
        loop {
            let w = (size.width * scale).round().max(1.0);
            let h = (size.height * scale).round().max(1.0);
            let mut pixels = tiny_skia::Pixmap::new(w as u32, h as u32).ok_or_else(failed)?;
            let mut behind = night(w, h);
            if let Background::Shapes(shapes) = background {
                let (dw, dh) = DESIGN_SIZE;
                let b = fitted(Size::new(w, h), dw / dh);
                behind.push_str(&format!(
                    "<g transform=\"translate({} {}) scale({})\">{}</g>",
                    b.x,
                    b.y,
                    b.width / dw,
                    svg_elements(shapes)
                ));
            }
            paint(&behind, &mut pixels).ok_or_else(failed)?;
            if let Some(photo) = &photo {
                let (pw, ph) = (photo.width() as f32, photo.height() as f32);
                let b = fitted(Size::new(w, h), pw / ph);
                pixels.draw_pixmap(
                    0,
                    0,
                    photo.as_ref(),
                    &tiny_skia::PixmapPaint {
                        quality: tiny_skia::FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    tiny_skia::Transform::from_row(b.width / pw, 0.0, 0.0, b.height / ph, b.x, b.y),
                    None,
                );
            }
            paint(&self.svg_strokes(Size::new(w, h)), &mut pixels).ok_or_else(failed)?;
            let png = pixels.encode_png().map_err(|_| failed())?;
            if png.len() <= MAX_BYTES || w.max(h) <= 64.0 {
                return Ok(png);
            }
            // A busy photo: smaller, by about as much as it is over.
            scale *= ((MAX_BYTES as f32 / png.len() as f32).sqrt() * 0.95).clamp(0.3, 0.95);
        }
    }

    /// The lines as SVG elements on a board of `size` pixels.
    fn svg_strokes(&self, size: Size) -> String {
        let b = fitted(size, self.aspect);
        let mut out = String::new();
        for s in self.strokes().chain(self.active.as_ref()) {
            let at = |p: Point| place(b, p);
            let first = at(s.points[0]);
            let mut d = format!("M{:.1} {:.1}", first.x, first.y);
            for (c, p) in curve(&s.points) {
                let (c, p) = (at(c), at(p));
                d.push_str(&format!("Q{:.1} {:.1} {:.1} {:.1}", c.x, c.y, p.x, p.y));
            }
            if s.points.len() == 1 {
                d.push_str("l0.01 0"); // A tap: the round ends make a dot.
            }
            for (colour, width, opacity) in passes(s, b.height) {
                out.push_str(&format!(
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" \
                     opacity=\"{opacity}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    hex(colour)
                ));
            }
        }
        out
    }
}

/// A place from outside, kept within reach of the board; `None` when it is not a number.
fn tidy(p: Point) -> Option<Point> {
    (p.x.is_finite() && p.y.is_finite())
        .then(|| Point::new(p.x.clamp(-20.0, 20.0), p.y.clamp(-20.0, 20.0)))
}

/// Distance between two places, as a share of the picture's height.
fn distance(a: Point, b: Point, aspect: f32) -> f32 {
    ((a.x - b.x) * aspect).hypot(a.y - b.y)
}

/// The least distance between the lines `a`–`b` and `c`–`d`, as a share of the height.
fn between(a: Point, b: Point, c: Point, d: Point, aspect: f32) -> f32 {
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        return 0.0; // They cross.
    }
    let to_line = |p: Point, a: Point, b: Point| {
        let (dx, dy) = ((b.x - a.x) * aspect, b.y - a.y);
        let (px, py) = ((p.x - a.x) * aspect, p.y - a.y);
        let long = dx * dx + dy * dy;
        let t = if long > 0.0 {
            ((px * dx + py * dy) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (px - t * dx).hypot(py - t * dy)
    };
    to_line(a, c, d)
        .min(to_line(b, c, d))
        .min(to_line(c, a, b))
        .min(to_line(d, a, b))
}

/// The point of `s` farthest from where it starts, and how far that is.
fn farthest(s: &Stroke, aspect: f32) -> (Point, f32) {
    let start = s.points[0];
    s.points
        .iter()
        .map(|&p| (p, distance(start, p, aspect)))
        .fold((start, 0.0), |best, p| if p.1 > best.1 { p } else { best })
}

fn bounds_of(pts: &[Point]) -> Rectangle {
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for p in pts {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    Rectangle::new(lo, Size::new(hi.x - lo.x, hi.y - lo.y))
}

/// The loop `s` makes, without the tails past where its ends meet; `None` when it is open,
/// flat or tiny.
fn ring(s: &Stroke, aspect: f32) -> Option<Vec<Point>> {
    let pts = &s.points;
    let n = pts.len();
    if n < 4 {
        return None;
    }
    let diagonal = |b: Rectangle| (b.width * aspect).hypot(b.height);
    let whole = diagonal(bounds_of(pts));
    if whole < LOOP {
        return None;
    }
    // The two places, one in the first third and one in the last, that come closest.
    let third = (n / 3).max(1);
    let (mut from, mut to, mut gap) = (0, n - 1, f32::MAX);
    for i in 0..third {
        for j in (n - third..n).rev() {
            let d = distance(pts[i], pts[j], aspect);
            if d < gap {
                (from, to, gap) = (i, j, d);
            }
        }
    }
    let ring = &pts[from..=to];
    let b = bounds_of(ring);
    // A straight line there and back also ends where it began, but encloses nothing.
    let area = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(p, q)| (p.x - b.x) * (q.y - b.y) - (q.x - b.x) * (p.y - b.y))
        .sum::<f32>()
        .abs()
        / 2.0;
    let closed = gap <= 0.3 * whole && diagonal(b) >= 0.5 * whole;
    (closed && area >= 0.35 * b.width * b.height && area > 0.0).then(|| ring.to_vec())
}

/// Whether `p` is inside the loop `ring`.
fn inside(ring: &[Point], p: Point) -> bool {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
        })
        .count()
        % 2
        == 1
}

/// The points as smooth curves from the first one: each one's control place and its end.
fn curve(pts: &[Point]) -> Vec<(Point, Point)> {
    let mut out: Vec<(Point, Point)> = pts
        .windows(2)
        .skip(1)
        .map(|w| {
            let middle = Point::new((w[0].x + w[1].x) / 2.0, (w[0].y + w[1].y) / 2.0);
            (w[0], middle)
        })
        .collect();
    if let [.., last] = pts {
        if pts.len() > 1 {
            out.push((*last, *last));
        }
    }
    out
}

/// A line is painted twice: a dark edge, so it shows on pale pictures too, then its colour.
fn passes(s: &Stroke, height: f32) -> [(Color, f32, f32); 2] {
    let width = (s.width.share() * height).max(2.0);
    [
        (NIGHT, width + (width * 0.5).clamp(1.5, 4.0), 0.55),
        (s.pen.color(), width, 1.0),
    ]
}

/// Where a picture `aspect` times as wide as high sits when fitted and centred in `size`.
fn fitted(size: Size, aspect: f32) -> Rectangle {
    let w = size.width.min(size.height * aspect);
    let h = w / aspect;
    Rectangle::new(
        Point::new((size.width - w) / 2.0, (size.height - h) / 2.0),
        Size::new(w, h),
    )
}

/// A board-space place in pixels, for a picture sitting at `b`.
fn place(b: Rectangle, p: Point) -> Point {
    Point::new(b.x + p.x * b.width, b.y + p.y * b.height)
}

fn hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The empty night board.
fn night(w: f32, h: f32) -> String {
    format!(
        "<defs><linearGradient id=\"night\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
         <stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/>\
         </linearGradient></defs><rect width=\"{w}\" height=\"{h}\" fill=\"url(#night)\"/>",
        hex(NIGHT),
        hex(NIGHT_LIGHT)
    )
}

/// Paints SVG elements, measured in pixels, onto `pixels`.
fn paint(elements: &str, pixels: &mut tiny_skia::Pixmap) -> Option<()> {
    static BUNDLED: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| fonts(false));
    static SYSTEM: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| fonts(true));
    // Labels can hold anything a tutor wrote; these would make the SVG unreadable.
    let elements: String = elements
        .chars()
        .filter(|c| (*c >= ' ' || *c == '\n') && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .collect();
    // The bundled face covers Latin; the Mac's own fonts, slow to load, cover the rest.
    let latin = elements.chars().all(|c| (c as u32) < 0x250);
    let options = usvg::Options {
        fontdb: Arc::clone(if latin { &BUNDLED } else { &SYSTEM }),
        ..Default::default()
    };
    let (w, h) = (pixels.width(), pixels.height());
    let doc = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\">{elements}</svg>"
    );
    let tree = usvg::Tree::from_str(&doc, &options).ok()?;
    resvg::render(&tree, Default::default(), &mut pixels.as_mut());
    Some(())
}

fn fonts(system: bool) -> Arc<usvg::fontdb::Database> {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(
        include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf").to_vec(),
    );
    if system {
        db.load_system_fonts();
    }
    db.set_sans_serif_family("Atkinson Hyperlegible Next");
    Arc::new(db)
}

/// Reads a picture file, the right way up, no larger than it will be shown in `w` × `h`.
fn photo(path: &FilePath, w: f32, h: f32) -> Result<tiny_skia::Pixmap, String> {
    use image::ImageDecoder;
    let failed = || "The picture on the board could not be read.".to_string();
    if std::fs::metadata(path).map_err(|_| failed())?.len() > MAX_FILE {
        return Err("The picture on the board is too large to draw on.".into());
    }
    let mut decoder = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|_| failed())?
        .into_decoder()
        .map_err(|_| failed())?;
    let turn = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|_| failed())?;
    picture.apply_orientation(turn);
    let (w, h) = (w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32);
    if picture.width() > w || picture.height() > h {
        picture = picture.thumbnail(w, h);
    }
    let rgba = picture.into_rgba8();
    let mut out = tiny_skia::Pixmap::new(rgba.width(), rgba.height()).ok_or_else(failed)?;
    for (to, from) in out.pixels_mut().iter_mut().zip(rgba.pixels()) {
        let [r, g, b, a] = from.0;
        *to = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Ok(out)
}

/// What a key does while drawing: Esc closes, Cmd or Ctrl+Z undoes, with Shift it redoes.
pub fn key(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Msg> {
    match key.as_ref() {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Msg::Close),
        keyboard::Key::Character("z" | "Z") if modifiers.logo() || modifiers.control() => {
            Some(if modifiers.shift() {
                Msg::Redo
            } else {
                Msg::Undo
            })
        }
        _ => None,
    }
}

/// The see-through layer that shows the drawing and, while drawing, takes the mouse.
pub struct Layer<'a, Message> {
    sketch: &'a Sketch,
    on: fn(Msg) -> Message,
}

/// The drawing as an element to stack over the picture, the same size as it.
pub fn layer<'a, Message: 'a>(sketch: &'a Sketch, on: fn(Msg) -> Message) -> Element<'a, Message> {
    Canvas::new(Layer { sketch, on })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

impl<Message> Layer<'_, Message> {
    /// The place in board space of `p` in the window, held to the board's edges.
    fn at(&self, bounds: Rectangle, p: Point) -> Option<Point> {
        let b = fitted(bounds.size(), self.sketch.aspect);
        if b.width <= 0.0 || b.height <= 0.0 {
            return None;
        }
        let x = (p.x - bounds.x).clamp(0.0, bounds.width);
        let y = (p.y - bounds.y).clamp(0.0, bounds.height);
        Some(Point::new((x - b.x) / b.width, (y - b.y) / b.height))
    }

    fn stroke(&self, frame: &mut Frame, b: Rectangle, s: &Stroke) {
        let start = place(b, s.points[0]);
        for (colour, width, opacity) in passes(s, b.height) {
            let colour = Color {
                a: opacity,
                ..colour
            };
            if s.points.len() == 1 {
                frame.fill(&Path::circle(start, width / 2.0), colour);
                continue;
            }
            let path = Path::new(|p| {
                p.move_to(start);
                for (c, end) in curve(&s.points) {
                    p.quadratic_curve_to(place(b, c), place(b, end));
                }
            });
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(colour)
                    .with_width(width)
                    .with_line_cap(canvas::LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );
        }
    }
}

/// What the layer remembers of the mouse between events.
#[derive(Debug, Default)]
pub struct Hand {
    /// The button went down on the board and is still down.
    held: bool,
    /// Where the last move ended. Events come in batches that all carry the pointer's
    /// newest place, so a fast line would lose its start and corners without this.
    last: Option<Point>,
}

impl<Message> canvas::Program<Message> for Layer<'_, Message> {
    type State = Hand;

    fn update(
        &self,
        hand: &mut Hand,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        use mouse::{Button, Event};
        if !self.sketch.drawing {
            *hand = Hand::default();
            return None;
        }
        let canvas::Event::Mouse(event) = event else {
            return None;
        };
        let send = |msg| Some(canvas::Action::publish((self.on)(msg)).and_capture());
        match event {
            Event::ButtonPressed(Button::Left) if cursor.is_over(bounds) => {
                let p = hand.last.filter(|p| bounds.contains(*p));
                let p = self.at(bounds, p.or(cursor.position())?)?;
                hand.held = true;
                send(Msg::Press(p))
            }
            Event::CursorMoved { position } => {
                hand.last = Some(*position);
                if hand.held {
                    send(Msg::Drag(self.at(bounds, *position)?))
                } else {
                    // The eraser's ring follows the pointer.
                    self.sketch.eraser.then(canvas::Action::request_redraw)
                }
            }
            Event::ButtonReleased(Button::Left) if hand.held => {
                hand.held = false;
                send(Msg::Release)
            }
            // The picture below must not turn or zoom under the drawing.
            Event::ButtonPressed(_) | Event::WheelScrolled { .. } if cursor.is_over(bounds) => {
                Some(canvas::Action::capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _hand: &Hand,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let sketch = self.sketch;
        let b = fitted(bounds.size(), sketch.aspect);
        let mut out = vec![sketch.cache.draw(renderer, bounds.size(), |frame| {
            for s in sketch.strokes() {
                self.stroke(frame, b, s);
            }
        })];
        let eraser = (sketch.drawing && sketch.eraser)
            .then(|| cursor.position_in(bounds))
            .flatten();
        if sketch.active.is_some() || eraser.is_some() {
            let mut frame = Frame::new(renderer, bounds.size());
            if let Some(s) = &sketch.active {
                self.stroke(&mut frame, b, s);
            }
            if let Some(at) = eraser {
                let ring = Path::circle(at, (ERASER * b.height).max(4.0));
                for (colour, width) in [(NIGHT, 3.5), (PAPER, 1.5)] {
                    let line = canvas::Stroke::default()
                        .with_color(colour)
                        .with_width(width);
                    frame.stroke(&ring, line);
                }
            }
            out.push(frame.into_geometry());
        }
        out
    }

    fn mouse_interaction(
        &self,
        _hand: &Hand,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.sketch.drawing && cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::None // Lets the pointer through to what is below.
        }
    }
}

macro_rules! icon {
    ($name:ident, $body:literal) => {
        static $name: LazyLock<svg::Handle> = LazyLock::new(|| {
            svg::Handle::from_memory(
                concat!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" ",
                    "stroke=\"#fff\" stroke-width=\"2\" stroke-linecap=\"round\" ",
                    "stroke-linejoin=\"round\">",
                    $body,
                    "</svg>"
                )
                .as_bytes(),
            )
        });
    };
}
icon!(ERASE, "<path d=\"M8 20h12M5.5 17.5 3.6 15.6a2 2 0 0 1 0-2.8l8.7-8.7a2 2 0 0 1 2.8 0l4.8 4.8a2 2 0 0 1 0 2.8L11.6 20H8zM8.4 8l7.6 7.6\"/>");
icon!(
    UNDO,
    "<path d=\"M8.5 14 3.5 9l5-5M3.5 9H14a6 6 0 0 1 0 12h-3.5\"/>"
);
icon!(
    BIN,
    "<path d=\"M4 6.5h16M9 6.5V4h6v2.5M6 6.5 7 21h10l1-14.5M10 11v5.5M14 11v5.5\"/>"
);
icon!(CROSS, "<path d=\"m6 6 12 12M18 6 6 18\"/>");

fn picture<'a, M: 'a>(handle: &LazyLock<svg::Handle>, live: bool) -> Element<'a, M> {
    svg((**handle).clone())
        .width(18)
        .height(18)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(Color {
                a: if live { 1.0 } else { 0.35 },
                ..PAPER
            }),
        })
        .into()
}

/// A square tool: a pale edge while in use, lighter under the pointer.
fn tool(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (chosen || hot).then_some(Fill::Color(NIGHT_LIGHT)),
            text_color: PAPER,
            border: Border {
                color: if chosen { PAPER } else { Color::TRANSPARENT },
                width: 1.5,
                radius: 9.0.into(),
            },
            ..button::Style::default()
        }
    }
}

fn ask_style(_: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Disabled => (NIGHT_LIGHT, Color { a: 0.5, ..PAPER }),
        button::Status::Hovered => (rgb(0xff, 0xd6, 0x6b), INK),
        _ => (GOLD, INK),
    };
    button::Style {
        background: Some(Fill::Color(background)),
        text_color,
        border: border::rounded(999),
        ..button::Style::default()
    }
}

/// The row of drawing tools, one line high, for the board. Show it while
/// [`Sketch::is_drawing`]; it keeps its own clicks from reaching the board.
pub fn toolbar<'a, Message: Clone + 'a>(
    sketch: &Sketch,
    on: fn(Msg) -> Message,
) -> Element<'a, Message> {
    let tip = |what: Element<'a, Message>, says: &'static str| -> Element<'a, Message> {
        let note = container(text(says).size(12))
            .padding([4, 8])
            .style(|_: &Theme| container::Style {
                background: Some(Fill::Color(PAPER)),
                text_color: Some(INK),
                border: border::rounded(8),
                ..container::Style::default()
            });
        tooltip(what, note, tooltip::Position::Top).gap(6).into()
    };
    let square = |inside: Element<'a, Message>, chosen: bool, msg: Option<Msg>| {
        button(container(inside).center(Length::Fill))
            .width(32)
            .height(32)
            .padding(0)
            .style(tool(chosen))
            .on_press_maybe(msg.map(on))
            .into()
    };
    let dot = |size: f32, colour: Color| -> Element<'a, Message> {
        container(Space::new().width(size).height(size))
            .style(move |_: &Theme| container::Style {
                background: Some(Fill::Color(colour)),
                border: border::rounded(size),
                ..container::Style::default()
            })
            .into()
    };
    let divider = || -> Element<'a, Message> {
        container(Space::new().width(1).height(20))
            .style(|_: &Theme| container::Style {
                background: Some(Fill::Color(Color { a: 0.2, ..PAPER })),
                ..container::Style::default()
            })
            .into()
    };

    let mut tools = row![].spacing(4).align_y(Alignment::Center);
    for pen in Pen::ALL {
        let chosen = !sketch.eraser && sketch.pen == pen;
        let swatch = square(dot(16.0, pen.color()), chosen, Some(Msg::Pen(pen)));
        tools = tools.push(tip(swatch, pen.name()));
    }
    let (size, says) = match sketch.width {
        Width::Thin => (4.0, "Thin line. Click for medium"),
        Width::Medium => (8.0, "Medium line. Click for thick"),
        Width::Thick => (13.0, "Thick line. Click for thin"),
    };
    let width = square(
        dot(size, PAPER),
        false,
        Some(Msg::Width(sketch.width.next())),
    );
    let empty = sketch.is_empty();
    let eraser = square(
        picture(&ERASE, true),
        sketch.eraser,
        Some(Msg::Eraser(!sketch.eraser)),
    );
    let can_undo = !sketch.undo.is_empty();
    let undo = square(
        picture(&UNDO, can_undo),
        false,
        can_undo.then_some(Msg::Undo),
    );
    let clear = square(picture(&BIN, !empty), false, (!empty).then_some(Msg::Clear));
    let close = square(picture(&CROSS, true), false, Some(Msg::Close));
    let ask = button(
        text("Ask about this")
            .size(14)
            .wrapping(text::Wrapping::None),
    )
    .padding([7, 14])
    .style(ask_style)
    .on_press_maybe((!empty).then(|| on(Msg::Ask)));

    tools = tools
        .push(divider())
        .push(tip(width, says))
        .push(tip(eraser, "Eraser. Touch a line to take it away"))
        .push(tip(undo, "Undo"))
        .push(tip(clear, "Clear the drawing"))
        .push(divider());
    if sketch.is_full() {
        tools = tools.push(
            text("The board is full. Erase a line to draw more.")
                .size(12)
                .wrapping(text::Wrapping::None),
        );
    }
    tools = tools.push(ask).push(tip(close, "Stop drawing"));

    opaque(
        container(tools)
            .padding(6)
            .style(|_: &Theme| container::Style {
                background: Some(Fill::Color(NIGHT_RAISED)),
                text_color: Some(PAPER),
                border: Border {
                    color: Color { a: 0.18, ..PAPER },
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..container::Style::default()
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::Program;
    use std::f32::consts::TAU;

    fn draw(s: &mut Sketch, pts: &[(f32, f32)]) {
        for (i, &(x, y)) in pts.iter().enumerate() {
            let p = Point::new(x, y);
            let _ = s.update(if i == 0 { Msg::Press(p) } else { Msg::Drag(p) });
        }
        let _ = s.update(Msg::Release);
    }

    /// A wobbly loop that misses its start (or overshoots it when `turns` > 1).
    fn circle(c: (f32, f32), r: f32, turns: f32) -> Vec<(f32, f32)> {
        (0..=40)
            .map(|i| {
                let a = i as f32 / 40.0 * TAU * turns;
                let r = r * (1.0 + 0.06 * (a * 3.0).sin() + 0.05 * i as f32 / 40.0);
                (c.0 + r * a.cos() / 1.6, c.1 + r * a.sin())
            })
            .collect()
    }

    fn close_to(a: Point, b: (f32, f32), by: f32) -> bool {
        (a.x - b.0).abs() < by && (a.y - b.1).abs() < by
    }

    #[test]
    fn undo_redo_and_clear() {
        let mut s = Sketch::default();
        draw(&mut s, &[(0.1, 0.1), (0.5, 0.1)]);
        draw(&mut s, &[(0.1, 0.5), (0.5, 0.5)]);
        let _ = s.update(Msg::Undo);
        assert_eq!(s.strokes().count(), 1);
        let _ = s.update(Msg::Redo);
        assert_eq!(s.strokes().count(), 2);
        let _ = s.update(Msg::Clear);
        assert!(s.is_empty());
        let _ = s.update(Msg::Undo);
        assert_eq!(s.strokes().count(), 2);
        let _ = s.update(Msg::Undo);
        draw(&mut s, &[(0.8, 0.8)]);
        let _ = s.update(Msg::Redo); // Drawing something new leaves nothing to redo.
        assert_eq!(s.strokes().count(), 2);
        for _ in 0..5 {
            let _ = s.update(Msg::Undo);
        }
        assert!(s.is_empty());
    }

    #[test]
    fn the_eraser_takes_whole_lines_it_touches() {
        let mut s = Sketch::default();
        for y in [0.2, 0.4, 0.8] {
            draw(&mut s, &[(0.1, y), (0.9, y)]);
        }
        let _ = s.update(Msg::Eraser(true));
        // A quick flick: only two places, on either side of the first two lines.
        draw(&mut s, &[(0.5, 0.1), (0.5, 0.6)]);
        assert_eq!(s.strokes().count(), 1);
        assert_eq!(s.strokes().next().unwrap().points[0].y, 0.8);
        let _ = s.update(Msg::Undo); // One sweep is one step.
        assert_eq!(s.strokes().count(), 3);
        let _ = s.update(Msg::Eraser(true));
        draw(&mut s, &[(0.5, 0.6)]);
        assert_eq!(s.strokes().count(), 3);
        let _ = s.update(Msg::Redo); // A miss is not a step, so redo is still there.
        assert_eq!(s.strokes().count(), 1);
    }

    #[test]
    fn a_place_stays_on_the_picture_when_the_board_changes_size() {
        let s = Sketch::default();
        let layer = Layer {
            sketch: &s,
            on: |m| m,
        };
        for (w, h) in [(640.0, 400.0), (1280.0, 500.0), (500.0, 900.0)] {
            let bounds = Rectangle::new(Point::new(30.0, 70.0), Size::new(w, h));
            let p = place(fitted(bounds.size(), s.aspect), Point::new(0.25, 0.75));
            let cursor = Point::new(30.0 + p.x, 70.0 + p.y);
            assert!(close_to(
                layer.at(bounds, cursor).unwrap(),
                (0.25, 0.75),
                1e-4
            ));
        }
    }

    #[test]
    fn the_layer_takes_the_mouse_only_while_drawing() {
        let bounds = Rectangle::with_size(Size::new(320.0, 200.0));
        let over = mouse::Cursor::Available(Point::new(160.0, 100.0));
        let press = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let moved = |x| {
            canvas::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(x, 100.0),
            })
        };
        let mut s = Sketch::default();
        let mut hand = Hand::default();
        let on: fn(Msg) -> Msg = |m| m;
        let layer = Layer { sketch: &s, on };
        assert!(layer.update(&mut hand, &press, bounds, over).is_none());
        assert_eq!(
            layer.mouse_interaction(&hand, bounds, over),
            mouse::Interaction::None
        );
        let _ = s.update(Msg::Open);
        let layer = Layer { sketch: &s, on };
        assert_eq!(
            layer.mouse_interaction(&hand, bounds, over),
            mouse::Interaction::Crosshair
        );
        // The press lands where the pointer was then, not where the batch ended up.
        assert!(layer
            .update(&mut hand, &moved(80.0), bounds, over)
            .is_none());
        let (msg, _, status) = layer
            .update(&mut hand, &press, bounds, over)
            .unwrap()
            .into_inner();
        assert_eq!(msg, Some(Msg::Press(Point::new(0.25, 0.5))));
        assert_eq!(status, iced::event::Status::Captured);
        // Off the edge, the line follows along it.
        let off = mouse::Cursor::Available(Point::new(400.0, 100.0));
        let (msg, ..) = layer
            .update(&mut hand, &moved(400.0), bounds, off)
            .unwrap()
            .into_inner();
        assert_eq!(msg, Some(Msg::Drag(Point::new(1.0, 0.5))));
    }

    #[test]
    fn long_drawings_are_capped() {
        let mut s = Sketch::default();
        let long: Vec<_> = (0..20_000)
            .map(|i| ((i as f32 * 0.02).sin() / 2.0 + 0.5, i as f32 / 20_000.0))
            .collect();
        draw(&mut s, &long);
        let kept = &s.strokes().next().unwrap().points;
        assert!(kept.len() <= MAX_POINTS && kept.len() > MAX_POINTS / 3);
        assert!(kept[kept.len() - 1].y > 0.98, "the line reaches its end");
        for _ in 0..MAX_STROKES + 5 {
            draw(&mut s, &[(0.5, 0.5)]);
        }
        assert!(s.is_full());
        assert_eq!(s.strokes().count(), MAX_STROKES);
        assert!(s.undo.len() <= MAX_UNDO);
        draw(&mut s, &[(f32::NAN, 0.5), (f32::INFINITY, 0.5)]);
    }

    #[test]
    fn a_rough_loop_is_circled_and_a_line_is_not() {
        for turns in [0.92, 1.0, 1.15] {
            let mut s = Sketch::default();
            draw(&mut s, &circle((0.6, 0.4), 0.15, turns));
            let r = s
                .circled()
                .unwrap_or_else(|| panic!("{turns} turns is a loop"));
            assert!(close_to(r.center(), (0.6, 0.4), 0.02), "{r:?}");
            assert!((r.height - 0.3).abs() < 0.05, "{r:?}");
            assert_eq!(s.pointed(), None);
        }
        let there_and_back: Vec<_> = (0..40)
            .map(|i| (0.2 + 0.02 * 20f32.min((i as f32 - 20.0).abs()), 0.5))
            .collect();
        for open in [
            vec![(0.1, 0.1), (0.3, 0.3), (0.5, 0.5), (0.9, 0.9)],
            there_and_back,
            circle((0.5, 0.5), 0.2, 0.6),
            circle((0.5, 0.5), 0.005, 1.0),
        ] {
            let mut s = Sketch::default();
            draw(&mut s, &open);
            assert_eq!(s.circled(), None, "{open:?}");
        }
    }

    #[test]
    fn arrows_and_taps_point_at_their_place() {
        let tip = (0.7, 0.3);
        let mut s = Sketch::default();
        draw(&mut s, &[(0.2, 0.8), (0.4, 0.6), tip]);
        assert!(close_to(s.pointed().unwrap(), tip, 1e-4));
        // The head, as one bent line and as two short ones.
        draw(&mut s, &[(0.62, 0.3), (0.7, 0.3), (0.7, 0.4)]);
        assert!(close_to(s.pointed().unwrap(), tip, 1e-4));
        let _ = s.update(Msg::Undo);
        draw(&mut s, &[tip, (0.62, 0.3)]);
        draw(&mut s, &[tip, (0.7, 0.4)]);
        assert!(close_to(s.pointed().unwrap(), tip, 1e-4));
        // The head in the same line as the shaft.
        draw(
            &mut s,
            &[
                (0.1, 0.1),
                (0.5, 0.1),
                (0.45, 0.05),
                (0.5, 0.1),
                (0.45, 0.15),
            ],
        );
        assert!(close_to(s.pointed().unwrap(), (0.5, 0.1), 1e-4));
        draw(&mut s, &[(0.3, 0.3)]);
        assert!(close_to(s.pointed().unwrap(), (0.3, 0.3), 1e-4));
    }

    #[test]
    fn marks_the_thing_circled_or_pointed_at() {
        let places = [
            Point::new(0.2, 0.2),
            Point::new(0.6, 0.4),
            Point::new(f32::NAN, 0.4),
        ];
        let mut s = Sketch::default();
        assert_eq!(s.marked(&places), None);
        draw(&mut s, &circle((0.62, 0.42), 0.15, 1.0));
        assert_eq!(s.marked(&places), Some(1));
        draw(&mut s, &[(0.5, 0.9), (0.24, 0.24)]);
        assert_eq!(s.marked(&places), Some(0));
        draw(&mut s, &[(0.9, 0.9)]);
        assert_eq!(s.marked(&places), None);
    }

    #[test]
    fn an_empty_drawing_cannot_be_sent() {
        let mut s = Sketch::default();
        assert!(!s.update(Msg::Ask));
        assert!(s
            .to_png(Background::Night, Size::new(800.0, 500.0))
            .is_err());
        draw(&mut s, &[(0.5, 0.5)]);
        assert!(s.update(Msg::Ask));
        assert!(s.to_png(Background::Night, Size::ZERO).is_err());
        s.new_board(1.0);
        assert!(!s.update(Msg::Ask));
    }

    fn pixel(png: &image::RgbaImage, x: u32, y: u32, is: Color) -> bool {
        let want = is.into_rgba8();
        let got = png.get_pixel(x, y).0;
        (0..3).all(|i| got[i].abs_diff(want[i]) < 12)
    }

    #[test]
    fn the_picture_has_the_lines_over_the_background() {
        let mut s = Sketch::default();
        draw(&mut s, &[(0.25, 0.5), (0.75, 0.5)]);
        // A red box in the design box's lower half, and a label with an unreadable character.
        let red = rgb(200, 30, 30);
        let shapes = [
            Shape::Path {
                geom: crate::animations::Geom::Rect {
                    x: 0.0,
                    y: 120.0,
                    w: 320.0,
                    h: 80.0,
                    radius: 0.0,
                },
                paint: crate::animations::Paint::Fill,
                color: red,
            },
            Shape::Text {
                at: (10.0, 10.0),
                text: "a \u{1} < b".into(),
                size: 9.0,
                color: PAPER,
                centred: false,
            },
        ];
        // Wider than the picture: 640 × 400 in the middle, margins of 180 either side.
        let png = s
            .to_png(Background::Shapes(&shapes), Size::new(1000.0, 400.0))
            .unwrap();
        let png = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (1000, 400));
        for x in [345, 500, 655] {
            assert!(pixel(&png, x, 200, GOLD), "the line at {x}");
        }
        assert!(!pixel(&png, 320, 200, GOLD) && !pixel(&png, 680, 200, GOLD));
        assert!(pixel(&png, 500, 300, red) && !pixel(&png, 100, 300, red));
        // A large board comes out smaller, the same shape.
        let png = s
            .to_png(Background::Night, Size::new(2560.0, 1600.0))
            .unwrap();
        let png = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (1280, 800));
        assert!(pixel(&png, 640, 400, GOLD) && pixel(&png, 5, 2, NIGHT));
    }

    #[test]
    fn draws_over_a_photo_and_keeps_it_small() {
        let dir = std::env::temp_dir().join(format!("mnemo-sketch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("busy.png");
        // Noise does not compress, so the first try is far over the limit.
        let mut n = 1u32;
        image::RgbImage::from_fn(1400, 700, |_, _| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8])
        })
        .save(&file)
        .unwrap();
        let mut s = Sketch::default();
        s.new_board(2.0);
        let _ = s.update(Msg::Width(Width::Thick));
        draw(&mut s, &[(0.2, 0.5), (0.8, 0.5)]);
        let size = Size::new(1400.0, 700.0);
        let png = s.to_png(Background::Image(&file), size).unwrap();
        assert!(png.len() <= MAX_BYTES, "{} bytes", png.len());
        let png = image::load_from_memory(&png).unwrap().into_rgba8();
        let (w, h) = png.dimensions();
        assert!((w as f32 / h as f32 - 2.0).abs() < 0.02);
        assert!(pixel(&png, w / 2, h / 2, GOLD));
        std::fs::write(&file, b"not a picture").unwrap();
        assert!(s.to_png(Background::Image(&file), size).is_err());
        assert!(s
            .to_png(Background::Image(&dir.join("gone.png")), size)
            .is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keys() {
        use keyboard::{key::Named, Key, Modifiers};
        let z = Key::Character("z".into());
        assert_eq!(key(&z, Modifiers::LOGO), Some(Msg::Undo));
        assert_eq!(key(&z, Modifiers::CTRL), Some(Msg::Undo));
        assert_eq!(key(&z, Modifiers::LOGO | Modifiers::SHIFT), Some(Msg::Redo));
        assert_eq!(key(&z, Modifiers::empty()), None);
        assert_eq!(
            key(&Key::Named(Named::Escape), Modifiers::empty()),
            Some(Msg::Close)
        );
    }
}
