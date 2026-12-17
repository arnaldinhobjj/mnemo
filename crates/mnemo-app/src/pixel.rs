//! Pixel-art look for the chat's animations and scenes.
//!
//! A frame is drawn as vector shapes (see [`crate::animations::Shape`]). This module turns
//! those shapes into a coarse grid of square pixels, the way a pixel-art explainer looks:
//! every pixel takes the colour of the topmost shape covering its centre (no smoothing),
//! see-through fills such as glows and gas become an ordered dither pattern instead of a
//! blend, a one-pixel dark edge is drawn round things that stand out from what is behind
//! them, and time moves in steps of a few frames a second. Text stays as text on top, so
//! labels can still be read at any size.

use iced::Color;

use crate::animations::{Geom, Paint, Shape, DESIGN_SIZE};

/// The grid: 160 × 100 pixels over the 320 × 200 design box (two design units a pixel).
pub const COLS: usize = 160;
pub const ROWS: usize = 100;
const UNIT: f32 = DESIGN_SIZE.0 / COLS as f32;

/// Frames a second: pixel-art animation steps rather than glides.
pub const FPS: f32 = 10.0;

/// `t` held to the start of its pixel-art frame.
pub fn step(t: f32) -> f32 {
    (t * FPS).floor() / FPS
}

/// 4 × 4 ordered-dither thresholds (0–1).
const BAYER: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

fn threshold(col: usize, row: usize) -> f32 {
    (BAYER[row % 4][col % 4] + 0.5) / 16.0
}

/// Whether the design point (x, y) is inside `geom` painted with `paint`.
fn covers(geom: &Geom, paint: &Paint, x: f32, y: f32) -> bool {
    // Lines are at least one pixel wide, or they would vanish between pixel centres.
    let half = |w: f32| (w.max(UNIT * 1.05)) / 2.0;
    match (geom, paint) {
        (Geom::Circle { c, r }, Paint::Fill) => (x - c.0).hypot(y - c.1) <= *r,
        (Geom::Circle { c, r }, Paint::Stroke { width, .. }) => {
            ((x - c.0).hypot(y - c.1) - r).abs() <= half(*width)
        }
        (
            Geom::Rect {
                x: rx,
                y: ry,
                w,
                h,
                radius,
            },
            paint,
        ) => {
            let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
            let (cx, cy) = (rx + w / 2.0, ry + h / 2.0);
            let (qx, qy) = (
                (x - cx).abs() - (w / 2.0 - r),
                (y - cy).abs() - (h / 2.0 - r),
            );
            let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            match paint {
                Paint::Fill => outside <= 0.0,
                Paint::Stroke { width, .. } => outside.abs() <= half(*width),
            }
        }
        (Geom::Poly { pts, .. }, Paint::Fill) => inside(pts, x, y),
        (Geom::Poly { pts, closed }, Paint::Stroke { width, dashed }) => {
            let n = pts.len();
            let segs = if *closed { n } else { n.saturating_sub(1) };
            (0..segs).any(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                let (d, along) = to_segment(a, b, x, y);
                // Dashes: 4 on, 4 off along each segment, as in the vector drawing.
                d <= half(*width) && (!dashed || along.rem_euclid(8.0) < 4.0)
            })
        }
    }
}

/// Even-odd test.
fn inside(pts: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut odd = false;
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + n - 1) % n]);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
    }
    odd
}

/// Distance from (x, y) to the segment a–b, and how far along it the nearest point is.
fn to_segment(a: (f32, f32), b: (f32, f32), x: f32, y: f32) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let u = if len2 > 0.0 {
        (((x - a.0) * dx + (y - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (px, py) = (a.0 + dx * u, a.1 + dy * u);
    ((x - px).hypot(y - py), u * len2.sqrt())
}

/// The design-unit box a shape can touch, padded for line widths.
fn bounds(geom: &Geom, paint: &Paint) -> (f32, f32, f32, f32) {
    let pad = match paint {
        Paint::Fill => 0.0,
        Paint::Stroke { width, .. } => width.max(UNIT) / 2.0 + 0.5,
    };
    let (x0, y0, x1, y1) = match geom {
        Geom::Circle { c, r } => (c.0 - r, c.1 - r, c.0 + r, c.1 + r),
        Geom::Rect { x, y, w, h, .. } => (*x, *y, x + w, y + h),
        Geom::Poly { pts, .. } => pts.iter().fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)),
        ),
    };
    (x0 - pad, y0 - pad, x1 + pad, y1 + pad)
}

/// One pixel: its colour and which shape (by order) painted it last.
#[derive(Clone, Copy)]
struct Px {
    color: Color,
    by: usize,
    /// Painted by a line rather than a fill (lines get no outline of their own).
    line: bool,
}

/// The pixel grid of a frame, top row first.
pub struct Grid {
    px: Vec<Option<Px>>,
}

impl Grid {
    /// Paints `shapes` in order onto an empty grid; text is left out.
    pub fn paint(shapes: &[Shape]) -> Grid {
        let mut px: Vec<Option<Px>> = vec![None; COLS * ROWS];
        for (k, shape) in shapes.iter().enumerate() {
            let Shape::Path { geom, paint, color } = shape else {
                continue;
            };
            if color.a <= 0.01 {
                continue;
            }
            let line = matches!(paint, Paint::Stroke { .. });
            let (x0, y0, x1, y1) = bounds(geom, paint);
            let c0 = ((x0 / UNIT).floor().max(0.0)) as usize;
            let r0 = ((y0 / UNIT).floor().max(0.0)) as usize;
            let c1 = (((x1 / UNIT).ceil()) as isize).clamp(0, COLS as isize) as usize;
            let r1 = (((y1 / UNIT).ceil()) as isize).clamp(0, ROWS as isize) as usize;
            for row in r0..r1 {
                for col in c0..c1 {
                    let (x, y) = ((col as f32 + 0.5) * UNIT, (row as f32 + 0.5) * UNIT);
                    if !covers(geom, paint, x, y) {
                        continue;
                    }
                    let cell = &mut px[row * COLS + col];
                    if color.a >= 0.97 {
                        *cell = Some(Px {
                            color: Color { a: 1.0, ..*color },
                            by: k,
                            line,
                        });
                    } else if let Some(under) = *cell {
                        // See-through over something: one flat mixed colour per pixel, so
                        // a glow is a few flat steps and text on a tint stays readable.
                        *cell = Some(Px {
                            color: mix(under.color, *color, color.a),
                            ..under
                        });
                    } else if color.a * 1.4 > threshold(col, row) {
                        // See-through over nothing: an ordered dither.
                        *cell = Some(Px {
                            color: Color { a: 1.0, ..*color },
                            by: k,
                            line,
                        });
                    }
                }
            }
        }
        Grid { px }
    }

    fn at(&self, col: usize, row: usize) -> Option<Px> {
        self.px[row * COLS + col]
    }

    /// Darkens the pixels on the edge of every thing that stands out from what is beside
    /// it (a different shape and a clearly different colour), giving the one-pixel outline
    /// of pixel art. Pixels next to nothing (the card behind) get it too.
    fn outline(&mut self, from_shape: usize) {
        let before = self.px.clone();
        for row in 0..ROWS {
            for col in 0..COLS {
                let Some(p) = before[row * COLS + col] else {
                    continue;
                };
                if p.by < from_shape || p.line {
                    continue;
                }
                let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dc, dr)| {
                    let (c, r) = (col as isize + dc, row as isize + dr);
                    if c < 0 || r < 0 || c >= COLS as isize || r >= ROWS as isize {
                        return false;
                    }
                    match before[r as usize * COLS + c as usize] {
                        None => true,
                        Some(q) => q.by < p.by && !q.line && contrast(q.color, p.color) > 0.18,
                    }
                });
                if edge {
                    self.px[row * COLS + col] = Some(Px {
                        color: mix(p.color, Color::from_rgb(0.05, 0.05, 0.12), 0.55),
                        ..p
                    });
                }
            }
        }
    }

    /// The grid as rectangles, one per run of equal pixels in a row.
    fn to_shapes(&self) -> Vec<Shape> {
        let mut out = Vec::new();
        for row in 0..ROWS {
            let mut col = 0;
            while col < COLS {
                let Some(p) = self.at(col, row) else {
                    col += 1;
                    continue;
                };
                let mut end = col + 1;
                while end < COLS && self.at(end, row).is_some_and(|q| q.color == p.color) {
                    end += 1;
                }
                out.push(Shape::Path {
                    geom: Geom::Rect {
                        x: col as f32 * UNIT,
                        y: row as f32 * UNIT,
                        // A hair wider and taller so no seam shows between runs.
                        w: (end - col) as f32 * UNIT + 0.08,
                        h: UNIT + 0.08,
                        radius: 0.0,
                    },
                    paint: Paint::Fill,
                    color: p.color,
                });
                col = end;
            }
        }
        out
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

fn contrast(a: Color, b: Color) -> f32 {
    (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs()
}

/// A frame in pixel art: the shapes as pixels (outlined from shape `outline_from` on, so a
/// backdrop drawn first gets no outline), then the text on top unchanged.
pub fn pixelate(shapes: &[Shape], outline_from: usize) -> Vec<Shape> {
    let mut grid = Grid::paint(shapes);
    grid.outline(outline_from);
    let mut out = grid.to_shapes();
    out.extend(
        shapes
            .iter()
            .filter(|s| matches!(s, Shape::Text { .. }))
            .cloned(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc(x: f32, y: f32, r: f32, color: Color) -> Shape {
        Shape::Path {
            geom: Geom::Circle { c: (x, y), r },
            paint: Paint::Fill,
            color,
        }
    }

    #[test]
    fn a_disc_becomes_square_pixels_on_the_grid() {
        let g = Grid::paint(&[disc(100.0, 100.0, 20.0, Color::WHITE)]);
        // Inside, outside, and every pixel solid (no smoothing).
        assert!(g.at(50, 50).is_some());
        assert!(g.at(50, 35).is_none());
        let n = g.px.iter().flatten().count() as f32;
        let area = std::f32::consts::PI * 10.0 * 10.0; // r = 10 pixels
        assert!((n - area).abs() / area < 0.08, "{n} pixels for {area}");
        for p in g.px.iter().flatten() {
            assert_eq!(p.color.a, 1.0);
        }
    }

    #[test]
    fn see_through_fills_dither_instead_of_blending() {
        let glow = Color {
            a: 0.3,
            ..Color::from_rgb(1.0, 0.8, 0.2)
        };
        let g = Grid::paint(&[disc(160.0, 100.0, 40.0, glow)]);
        let (mut on, mut off) = (0, 0);
        for row in 40..60 {
            for col in 70..90 {
                if g.at(col, row).is_some() {
                    on += 1;
                } else {
                    off += 1;
                }
            }
        }
        assert!(
            on > 0 && off > 0,
            "a pattern, not a solid fill: {on} on, {off} off"
        );
        // Over something it is one flat mixed colour instead.
        let back = disc(160.0, 100.0, 60.0, Color::BLACK);
        let g = Grid::paint(&[back, disc(160.0, 100.0, 40.0, glow)]);
        let c = g.at(80, 50).unwrap().color;
        assert!((c.r - 0.3).abs() < 0.01 && (c.g - 0.24).abs() < 0.01);
        assert_eq!(g.at(81, 50).unwrap().color, c);
    }

    #[test]
    fn things_get_a_dark_edge_but_the_backdrop_does_not() {
        let back = Shape::Path {
            geom: Geom::Rect {
                x: 0.0,
                y: 0.0,
                w: 320.0,
                h: 200.0,
                radius: 0.0,
            },
            paint: Paint::Fill,
            color: Color::from_rgb(0.1, 0.1, 0.3),
        };
        let ball = disc(160.0, 100.0, 20.0, Color::from_rgb(1.0, 0.8, 0.2));
        let mut g = Grid::paint(&[back, ball]);
        g.outline(1);
        let centre = g.at(80, 50).unwrap().color;
        let edge = g.at(80, 40).unwrap().color; // top row of the ball
        assert!(edge.r < centre.r * 0.7, "edge darker than the face");
        // The backdrop at the frame's edge keeps its colour.
        assert_eq!(g.at(0, 0).unwrap().color, Color::from_rgb(0.1, 0.1, 0.3));
    }

    #[test]
    fn time_moves_in_steps() {
        assert_eq!(step(0.04), 0.0);
        assert_eq!(step(0.13), 0.1);
        assert_eq!(step(2.0), 2.0);
    }

    #[test]
    fn runs_merge_and_text_stays() {
        let shapes = vec![
            disc(160.0, 100.0, 30.0, Color::WHITE),
            Shape::Text {
                at: (10.0, 10.0),
                text: "Label".into(),
                size: 8.0,
                color: Color::WHITE,
                centred: false,
            },
        ];
        let out = pixelate(&shapes, 0);
        let rects = out
            .iter()
            .filter(|s| matches!(s, Shape::Path { .. }))
            .count();
        // About 30 rows with a few runs each (face and its two edge pixels), not 700 pixels.
        assert!(rects < 120, "{rects} rectangles");
        assert!(matches!(out.last(), Some(Shape::Text { .. })));
    }
}
