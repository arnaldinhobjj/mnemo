//! The shapes a `model` block can name, turned into the spec's own primitives with their
//! edges already softened, plus the words for materials and colours.

use glam::{Quat, Vec3};

use super::read::{sum, words, Values};
use crate::spec::{Finish, Shape, SubShape};

/// Reads the numbers of one shape segment. Lengths come out in scene units.
pub(super) struct Args<'a> {
    pub values: &'a Values,
    /// Scene units per unit the author writes in.
    pub k: f32,
    /// Metres per unit the author writes in, for lengths written with their own unit.
    pub metres: f32,
}

impl Args<'_> {
    /// Plain numbers, in order; words that are not numbers are left out.
    pub fn numbers(&self, raw: &str) -> Vec<f32> {
        words(raw).iter().filter_map(|w| self.length(w)).collect()
    }

    /// One length in the author's units (`20cm` in a model in metres is 0.2).
    pub fn length(&self, w: &str) -> Option<f32> {
        let (v, unit) = sum(w, self.values)?;
        let metres = match unit.as_deref() {
            Some("m") => 1.0,
            Some("cm") => 0.01,
            Some("mm") => 0.001,
            Some("km") => 1000.0,
            _ => return Some(v),
        };
        Some(v * metres / self.metres)
    }

    fn points<const N: usize>(&self, raw: &str) -> Vec<[f32; N]> {
        let groups: Vec<Vec<f32>> = raw.split([',', ';']).map(|g| self.numbers(g)).collect();
        let flat: Vec<f32> = if groups.len() > 1 && groups.iter().all(|g| g.len() == N) {
            groups.concat()
        } else {
            self.numbers(raw)
        };
        flat.chunks_exact(N)
            .take(200)
            .map(|c| std::array::from_fn(|i| c[i] * self.k))
            .collect()
    }

    /// Fills `names.len()` slots from `raw`: by name (`radius 2`) or in order.
    fn slots(&self, raw: &str, names: &[&[&str]]) -> Vec<Option<f32>> {
        let mut out = vec![None; names.len()];
        let ws = words(raw);
        let mut i = 0;
        while i < ws.len() {
            let w = ws[i].to_lowercase();
            let w = w.trim_end_matches([':', '=']);
            let slot = names.iter().position(|n| n.contains(&w));
            let next = ws.get(i + 1).and_then(|n| self.length(n));
            match (slot, next) {
                (Some(s), Some(v)) if !self.values.contains_key(w) => {
                    out[s] = Some(v);
                    i += 2;
                    continue;
                }
                _ => {}
            }
            if let Some(v) = self.length(w) {
                if let Some(free) = out.iter_mut().find(|o| o.is_none()) {
                    *free = Some(v);
                }
            }
            i += 1;
        }
        out
    }
}

const R: &[&str] = &["radius", "r"];
const H: &[&str] = &["height", "h", "length", "l"];
const T: &[&str] = &["thickness", "thick", "t"];

/// The word that starts a shape segment, or `None` when the segment is not a shape.
pub(super) fn is_shape(key: &str) -> bool {
    matches!(
        key,
        "box"
            | "cube"
            | "ball"
            | "sphere"
            | "ellipsoid"
            | "cylinder"
            | "rod"
            | "disc"
            | "disk"
            | "cone"
            | "capsule"
            | "ring"
            | "torus"
            | "tube"
            | "pipe"
            | "lathe"
            | "prism"
            | "gear"
            | "coil"
            | "helix"
            | "spring_shape"
            | "shell"
            | "dome"
            | "wheel"
    )
}

/// Builds the shape a segment names. `span` is the length a `link` part has to cover, used
/// where the author left the height out.
pub(super) fn read_shape(
    key: &str,
    rest: &str,
    a: &Args,
    span: Option<f32>,
) -> Option<Vec<SubShape>> {
    let k = a.k;
    let one = |s: Shape| Some(vec![plain(s)]);
    match key {
        "box" | "cube" => {
            let s = a.slots(
                rest,
                &[
                    &["width", "w", "size", "x"],
                    &["height", "h", "y"],
                    &["depth", "d", "z"],
                    &["round", "rounded", "bevel"],
                ],
            );
            let w = s[0]? * k;
            let size = [w, s[1].map_or(w, |v| v * k), s[2].map_or(w, |v| v * k)];
            let small = size.iter().copied().fold(f32::MAX, f32::min);
            let radius = s[3].map_or(small * 0.14, |v| v * k);
            one(soft_box(size, radius))
        }
        "ball" | "sphere" => {
            let r = a.slots(rest, &[R])[0]? * k;
            one(Shape::Ellipsoid { radii: [r; 3] })
        }
        "ellipsoid" => {
            let s = a.slots(rest, &[&["x", "width"], &["y", "height"], &["z", "depth"]]);
            let x = s[0]? * k;
            let y = s[1].map_or(x, |v| v * k);
            one(Shape::Ellipsoid {
                radii: [x, y, s[2].map_or(x, |v| v * k)],
            })
        }
        "cylinder" | "rod" | "disc" | "disk" => {
            let s = a.slots(rest, &[R, H]);
            let r = s[0]? * k;
            let h = s[1].map(|v| v * k).or(span)?;
            one(soft_cone(r, r, h))
        }
        "cone" => {
            let s = a.slots(rest, &[R, &["top", "r2"], H]);
            let r = s[0]? * k;
            // Two numbers are a pointed cone's radius and height.
            let (top, h) = match (s[1], s[2], span) {
                (Some(t), Some(h), _) => (t * k, h * k),
                (Some(t), None, Some(span)) => (t * k, span),
                (Some(h), None, None) => (0.0, h * k),
                (None, Some(h), _) => (0.0, h * k),
                (None, None, span) => (0.0, span?),
            };
            one(soft_cone(r, top, h))
        }
        "capsule" => {
            let s = a.slots(rest, &[R, H]);
            let r = s[0]? * k;
            let h = s[1].map(|v| v * k).or(span)?.max(r * 2.0);
            one(capsule(r, h))
        }
        "ring" | "torus" => {
            let s = a.slots(rest, &[R, T]);
            let r = s[0]? * k;
            one(Shape::Torus {
                major_radius: r,
                minor_radius: s[1].map_or(r * 0.15, |v| v * k),
            })
        }
        "tube" | "pipe" => {
            let (first, points) = rest.trim().split_once(char::is_whitespace)?;
            let radius = a.length(first)? * k;
            let points = a.points::<3>(points);
            let path = smooth(&points);
            (path.len() >= 2).then(|| {
                let sides = if path.len() > 60 { 12 } else { 16 };
                let mut out = vec![plain(Shape::Tube {
                    path,
                    radius,
                    sides,
                    closed: false,
                })];
                // Round ends, so a vessel or a leg does not stop at a flat disc.
                for end in [points[0], points[points.len() - 1]] {
                    let mut cap = plain(Shape::Ellipsoid { radii: [radius; 3] });
                    cap.position = end;
                    out.push(cap);
                }
                out
            })
        }
        "lathe" => {
            let profile = a.points::<2>(rest);
            let ok = profile.len() >= 2 && profile.iter().any(|p| p[0] > 0.0);
            ok.then(|| {
                vec![plain(Shape::Lathe {
                    profile: profile.iter().map(|p| [p[0].max(0.0), p[1]]).collect(),
                    segments: 56,
                })]
            })
        }
        "prism" => {
            let (first, points) = rest.trim().split_once(char::is_whitespace)?;
            let height = a.length(first)? * k;
            let outline = a.points::<2>(points);
            let area: f32 = (0..outline.len())
                .map(|i| {
                    let (p, q) = (outline[i], outline[(i + 1) % outline.len()]);
                    p[0] * q[1] - p[1] * q[0]
                })
                .sum();
            (outline.len() >= 3 && area.abs() > 1e-6).then(|| {
                vec![plain(Shape::Extrude {
                    outline,
                    holes: vec![],
                    height,
                })]
            })
        }
        "gear" => {
            let s = a.slots(rest, &[&["teeth"], R, T, &["hole", "bore"]]);
            let teeth = (s[0]?.round() as u32).clamp(5, 120);
            let tip = s[1]? * k;
            // Real spur teeth are 2.25 modules deep.
            let root = tip * (1.0 - 4.5 / (teeth as f32 + 2.0)).max(0.6);
            let hole = s[3].map_or(tip * 0.18, |v| v * k).min(root * 0.8);
            one(Shape::Gear {
                teeth,
                root_radius: root,
                tip_radius: tip,
                thickness: s[2].map_or(tip * 0.25, |v| v * k),
                bore_radius: hole.max(0.0),
            })
        }
        "coil" | "helix" => {
            let s = if span.is_some() {
                let s = a.slots(rest, &[R, &["turns"], &["wire"]]);
                [s[0], None, s[1], s[2]]
            } else {
                let s = a.slots(rest, &[R, H, &["turns"], &["wire"]]);
                [s[0], s[1], s[2], s[3]]
            };
            let r = s[0]? * k;
            let h = s[1].map(|v| v * k).or(span)?;
            let turns = s[2].unwrap_or(8.0).clamp(0.25, 40.0);
            let wire = s[3].map_or(r * 0.12, |v| v * k);
            let steps = (turns * 18.0).ceil().max(8.0) as usize;
            let path = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    let (sn, cs) = (t * turns * std::f32::consts::TAU).sin_cos();
                    [r * cs, h * (t - 0.5), -r * sn]
                })
                .collect();
            one(Shape::Tube {
                path,
                radius: wire,
                sides: 10,
                closed: false,
            })
        }
        "shell" | "dome" => {
            let s = a.slots(rest, &[R, T]);
            let r = s[0]? * k;
            let t = s[1].map_or(r * 0.08, |v| v * k).clamp(r * 0.005, r * 0.9);
            let from = if key == "dome" { 0.0 } else { -90.0f32 };
            let arc = |r: f32, up: bool| {
                (0..=36).map(move |i| {
                    let u = i as f32 / 36.0;
                    let u = if up { u } else { 1.0 - u };
                    let (s, c) = (from + (90.0 - from) * u).to_radians().sin_cos();
                    [(r * c).max(0.0), r * s]
                })
            };
            let mut profile: Vec<[f32; 2]> = arc(r, true).chain(arc(r - t, false)).collect();
            if key == "dome" {
                profile.push([r, 0.0]);
            }
            one(Shape::Lathe {
                profile,
                segments: 72,
            })
        }
        "wheel" => {
            let s = a.slots(rest, &[R, &["width", "w"], &["spokes"]]);
            let r = s[0]? * k;
            Some(wheel(
                r,
                s[1].map_or(r * 0.2, |v| v * k),
                s[2].unwrap_or(12.0).clamp(0.0, 48.0) as u32,
            ))
        }
        _ => None,
    }
}

fn plain(shape: Shape) -> SubShape {
    SubShape {
        shape,
        position: [0.0; 3],
        rotation_deg: [0.0; 3],
        color: None,
    }
}

/// A box with rounded edges. The builder rounds the edges along Y and bevels the rims, so
/// tall and flat boxes both catch the light on every edge.
fn soft_box(size: [f32; 3], radius: f32) -> Shape {
    Shape::RoundedBox {
        radius: radius.clamp(0.0, 0.5 * size[0].min(size[2])),
        size,
    }
}

/// A cylinder or cone frustum centred on the origin with softened rims.
fn soft_cone(r0: f32, r1: f32, h: f32) -> Shape {
    let y = h * 0.5;
    let soft = |r: f32| (r * 0.12).min(h * 0.12);
    let (b0, b1) = (soft(r0), soft(r1));
    let mut profile = vec![[0.0, -y]];
    let slope = (r1 - r0) / h;
    if r0 > 0.0 {
        for i in 0..=3 {
            let (s, c) = (i as f32 * 30.0f32).to_radians().sin_cos();
            let up = b0 * (1.0 - c);
            profile.push([r0 - b0 + b0 * s + slope * up, -y + up]);
        }
    }
    if r1 > 0.0 {
        for i in 0..=3 {
            let (s, c) = (i as f32 * 30.0f32).to_radians().sin_cos();
            let down = b1 * (1.0 - s);
            profile.push([r1 - b1 + b1 * c - slope * down, y - down]);
        }
    }
    profile.push([0.0, y]);
    for p in &mut profile {
        p[0] = p[0].max(0.0);
    }
    Shape::Lathe {
        profile,
        segments: if r0.max(r1) > 1.5 { 48 } else { 24 },
    }
}

fn capsule(r: f32, h: f32) -> Shape {
    let y = (h * 0.5 - r).max(0.0);
    let arc = |from: f32, y: f32| {
        (0..=8).map(move |i| {
            let (s, c) = (from + i as f32 * 11.25).to_radians().sin_cos();
            [(r * c).max(0.0), y + r * s]
        })
    };
    Shape::Lathe {
        profile: arc(-90.0, -y).chain(arc(0.0, y)).collect(),
        segments: 28,
    }
}

/// A wheel lying in the XZ plane (its axle along Y): tyre, rim, hub and spokes.
fn wheel(r: f32, width: f32, spokes: u32) -> Vec<SubShape> {
    let tyre = width.min(r * 0.8) * 0.5;
    let rim = r - tyre * 1.7;
    let mut out = vec![plain(Shape::Torus {
        major_radius: r - tyre,
        minor_radius: tyre,
    })];
    let metal = Some([0.72, 0.74, 0.78]);
    let mut add = |shape, position, rotation_deg| {
        out.push(SubShape {
            shape,
            position,
            rotation_deg,
            color: metal,
        })
    };
    let w = width * 0.36;
    add(
        Shape::Lathe {
            profile: vec![
                [rim * 0.94, -w],
                [rim, -w],
                [rim, w],
                [rim * 0.94, w],
                [rim * 0.94, -w],
            ],
            segments: 56,
        },
        [0.0; 3],
        [0.0; 3],
    );
    add(
        soft_cone(r * 0.12, r * 0.12, width * 1.05),
        [0.0; 3],
        [0.0; 3],
    );
    for i in 0..spokes {
        let deg = i as f32 * 360.0 / spokes as f32;
        let (s, c) = deg.to_radians().sin_cos();
        add(
            Shape::Cylinder {
                radius: (r * 0.012).max(width * 0.04),
                height: rim * 0.9,
                segments: 8,
            },
            [c * rim * 0.5, 0.0, s * rim * 0.5],
            // Along local Y first, laid on its side, then turned to its place.
            turn_deg(
                Quat::from_rotation_y(-deg.to_radians())
                    * Quat::from_rotation_z(-90f32.to_radians()),
            ),
        );
    }
    out
}

/// A smooth curve through the points (Catmull-Rom), so a vessel written with five points
/// bends instead of kinking.
fn smooth(points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let p = |i: isize| Vec3::from(points[i.clamp(0, points.len() as isize - 1) as usize]);
    let steps = (240 / points.len()).clamp(2, 10);
    let mut out = Vec::new();
    for i in 0..points.len() as isize - 1 {
        let (a, b, c, d) = (p(i - 1), p(i), p(i + 1), p(i + 2));
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let v = b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t
                + (b * 3.0 - a - c * 3.0 + d) * t * t * t;
            out.push((v * 0.5).into());
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// A rotation as the spec's Euler degrees.
pub(super) fn turn_deg(q: Quat) -> [f32; 3] {
    let (x, y, z) = q.to_euler(glam::EulerRot::XYZ);
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

/// A rotation seen in a mirror that flips the axes whose sign is -1.
pub(super) fn mirror_turn(q: Quat, s: Vec3) -> Quat {
    // Conjugating by a reflection keeps the angle and maps the axis as an axial vector.
    let det = s.x * s.y * s.z;
    let axis = Vec3::new(q.x, q.y, q.z) * s * det;
    Quat::from_xyzw(axis.x, axis.y, axis.z, q.w)
}

/// A shape's mirror image, in the same place in its own space.
pub(super) fn mirror_shape(sub: &SubShape, s: Vec3) -> SubShape {
    let mut out = sub.clone();
    out.position = (Vec3::from(sub.position) * s).into();
    let q = crate::mesh::transform([0.0; 3], sub.rotation_deg)
        .to_scale_rotation_translation()
        .1;
    out.rotation_deg = turn_deg(mirror_turn(q, s));
    match &mut out.shape {
        Shape::Tube { path, .. } => {
            for p in path {
                *p = (Vec3::from(*p) * s).into();
            }
        }
        Shape::Extrude { outline, holes, .. } => {
            for p in outline.iter_mut().chain(holes.iter_mut().flatten()) {
                *p = [p[0] * s.x, p[1] * s.z];
            }
        }
        Shape::Lathe { profile, .. } if s.y < 0.0 => {
            profile.reverse();
            for p in profile {
                p[1] = -p[1];
            }
        }
        _ => {}
    }
    out
}

/// Rough triangle count, to stop a runaway block before its meshes are built.
pub(super) fn triangles(s: &Shape) -> usize {
    match s {
        Shape::Box { .. } => 12,
        Shape::RoundedBox { .. } => 200,
        Shape::Cylinder { segments, .. } => *segments as usize * 4,
        Shape::Sphere { .. } => 1000,
        Shape::Ellipsoid { radii } => match radii.iter().copied().fold(0.0, f32::max) {
            r if r > 7.0 => 7700,
            r if r > 2.0 => 2300,
            r if r > 0.6 => 670,
            _ => 220,
        },
        Shape::Lathe { profile, segments } => profile.len() * *segments as usize * 2,
        Shape::Extrude { outline, .. } => outline.len() * 4,
        Shape::Tube { path, sides, .. } => path.len() * *sides as usize * 2,
        Shape::Torus { .. } => 2560,
        Shape::Gear { teeth, .. } => *teeth as usize * 16,
    }
}

// ---------------------------------------------------------------------------------------------
// Looks
// ---------------------------------------------------------------------------------------------

/// What a material word means: how it shines, what it weighs and its usual colour.
pub(super) struct Look {
    pub metallic: f32,
    pub roughness: f32,
    pub finish: Finish,
    /// kg per cubic metre.
    pub density: f32,
    pub color: Option<[f32; 3]>,
}

pub(super) fn material(word: &str) -> Option<Look> {
    use Finish::*;
    let (metallic, roughness, finish, density, color) = match word {
        "steel" | "metal" => (1.0, 0.32, Brushed, 7800.0, Some([0.62, 0.64, 0.68])),
        "iron" => (0.8, 0.55, Cast, 7800.0, Some([0.42, 0.42, 0.45])),
        "aluminium" | "aluminum" => (0.95, 0.38, Brushed, 2700.0, Some([0.74, 0.75, 0.78])),
        "chrome" | "silver" => (1.0, 0.16, Smooth, 7800.0, Some([0.75, 0.77, 0.8])),
        "copper" => (1.0, 0.3, Brushed, 8900.0, Some([0.8, 0.45, 0.3])),
        "brass" => (1.0, 0.28, Smooth, 8500.0, Some([0.82, 0.64, 0.3])),
        "gold" => (1.0, 0.22, Smooth, 19300.0, Some([0.94, 0.72, 0.28])),
        "plastic" => (0.0, 0.45, Moulded, 1100.0, None),
        "rubber" => (0.0, 0.85, Moulded, 1200.0, Some([0.08, 0.08, 0.1])),
        "wood" => (0.0, 0.7, Cast, 650.0, Some([0.62, 0.43, 0.26])),
        "stone" | "rock" => (0.0, 0.85, Cast, 2600.0, Some([0.56, 0.55, 0.54])),
        "concrete" => (0.0, 0.85, Cast, 2400.0, Some([0.66, 0.65, 0.63])),
        "bone" => (0.0, 0.6, Cast, 1900.0, Some([0.9, 0.86, 0.75])),
        "ceramic" => (0.0, 0.22, Smooth, 2400.0, Some([0.93, 0.92, 0.88])),
        "glass" => (0.1, 0.08, Smooth, 2500.0, Some([0.7, 0.85, 0.9])),
        "ice" => (0.05, 0.15, Smooth, 917.0, Some([0.75, 0.88, 0.96])),
        "carbon" => (0.35, 0.35, Smooth, 1600.0, Some([0.13, 0.14, 0.17])),
        "tissue" | "skin" | "flesh" | "wet" => (0.0, 0.34, Smooth, 1050.0, None),
        "leaf" => (0.0, 0.5, Smooth, 700.0, Some([0.3, 0.58, 0.25])),
        "foam" => (0.0, 0.9, Moulded, 50.0, None),
        "paint" | "glossy" | "smooth" | "shiny" => (0.05, 0.28, Smooth, 1000.0, None),
        "matte" | "clay" | "dull" => (0.0, 0.8, Moulded, 1500.0, None),
        _ => return None,
    };
    Some(Look {
        metallic,
        roughness,
        finish,
        density,
        color,
    })
}

/// A colour by name or `#rrggbb`.
pub(super) fn color(word: &str) -> Option<[f32; 3]> {
    let hex = |s: &str| {
        let v = u32::from_str_radix(s, 16).ok()?;
        Some([16, 8, 0].map(|b| ((v >> b) & 255) as f32 / 255.0))
    };
    if let Some(h) = word.strip_prefix('#') {
        return match h.len() {
            6 => hex(h),
            3 => hex(&h.chars().flat_map(|c| [c, c]).collect::<String>()),
            _ => None,
        };
    }
    hex(match word {
        "red" => "d8453b",
        "crimson" | "darkred" => "a32632",
        "orange" => "ef8a34",
        "yellow" => "f4c63c",
        "gold" => "e9b949",
        "green" => "4cab5e",
        "darkgreen" => "2c6e49",
        "lime" => "9bd152",
        "teal" => "2f9c95",
        "cyan" => "62d3e8",
        "blue" => "3f7fe0",
        "lightblue" | "sky" | "skyblue" => "8ec5f4",
        "navy" | "darkblue" => "2b3f86",
        "indigo" => "5552b5",
        "purple" | "violet" => "8d5cc7",
        "lavender" => "b9a5e6",
        "magenta" => "c94fa6",
        "pink" => "ee94ad",
        "salmon" | "coral" => "ee8470",
        "peach" => "f5c0a0",
        "brown" => "8a5a3c",
        "tan" | "beige" | "sand" => "d9bf94",
        "cream" | "ivory" => "f2e6c9",
        "white" => "eef0f4",
        "lightgrey" | "lightgray" => "c3c7cf",
        "grey" | "gray" => "8a8f99",
        "silver" => "c0c5cd",
        "darkgrey" | "darkgray" | "charcoal" => "3d4250",
        "black" => "1a1c22",
        "maroon" => "7a2434",
        "olive" => "82853b",
        "turquoise" => "45c4b4",
        _ => return None,
    })
}

/// Colours for parts whose author named none, far enough apart to tell neighbours apart.
pub(super) fn default_color(i: usize) -> [f32; 3] {
    const WORDS: [&str; 8] = [
        "blue", "orange", "teal", "pink", "yellow", "lavender", "green", "salmon",
    ];
    color(WORDS[i % WORDS.len()]).unwrap_or([0.6; 3])
}
