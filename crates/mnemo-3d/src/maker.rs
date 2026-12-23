//! Models the tutor makes. It writes a short ```model block (see [`prompt_guide`]) and this
//! module turns it into an [`AssemblySpec`], which the renderer, the explode view and picking
//! already understand, plus the facts [`crate::physics::Sim`] needs to make it move.
//!
//! The text comes from a language model, so reading never fails outright and never panics: a
//! line or a word that makes no sense is skipped and noted in [`Model::problems`], and counts
//! and sizes are capped. A block is only refused when no part at all could be read.
//!
//! Space: the author picks the units. Everything is scaled so the whole model has a radius of
//! [`SCENE_RADIUS`] scene units, the size the renderer's surface textures were made for;
//! [`Model::metres`] says what one scene unit is in the real world, for the physics.

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};

use crate::scene::{build_shape, Scene};
use crate::spec::{AssemblySpec, ExplodeSpec, Material, PartSpec, SubShape, MAX_SUBSHAPES};

mod read;
mod shapes;

pub use read::{slug, Slider, Values, MAX_SLIDERS};
use read::{sum, words, Doc, PartLine, Seg};
use shapes::{
    color, default_color, is_shape, material, mirror_shape, mirror_turn, read_shape, triangles,
    turn_deg, Args, Look,
};

/// Radius of every made model in scene units.
pub const SCENE_RADIUS: f32 = 30.0;
/// Most parts in one model, copies included.
pub const MAX_PARTS: usize = 240;
/// Most triangles in one model.
pub const MAX_TRIANGLES: usize = 500_000;
/// Most copies one line can ask for.
const MAX_COPIES: usize = 72;

/// A model read from a block, ready to draw ([`Model::scene`]) and to run
/// ([`crate::physics::Sim`]).
#[derive(Debug, Clone)]
pub struct Model {
    pub title: String,
    /// What the model shows and what it leaves out, for the caption.
    pub note: String,
    pub spec: AssemblySpec,
    /// How each part of `spec` moves, in the same order. Parents come before their children.
    pub moves: Vec<Move>,
    /// The learner's sliders, at their current values.
    pub sliders: Vec<Slider>,
    /// Metres per second squared, downwards.
    pub gravity: f32,
    /// Height of the ground in scene units. `None` means nothing to stand on.
    pub ground: Option<f32>,
    /// Real metres in one scene unit.
    pub metres: f32,
    /// Camera angles the author asked for: (turned, raised), in radians.
    pub view: Option<(f32, f32)>,
    /// What was skipped and why, in plain words, for asking the tutor to repair its block.
    pub problems: Vec<String>,
    doc: Doc,
    /// Scene units per unit the author writes in.
    k: f32,
}

/// How one part moves. Points and directions are world space, scene units, with every part in
/// its modelled place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Move {
    /// The part this one is attached to (an index into the spec's parts).
    pub parent: Option<usize>,
    pub fixed: bool,
    pub moving: bool,
    pub joint: Option<Joint>,
    /// Kilograms, when the author gave a mass.
    pub mass: Option<f32>,
    /// Kilograms per cubic metre.
    pub density: f32,
    pub friction: f32,
    pub bounce: f32,
    /// How fast air slows it, per second.
    pub drag: f32,
    /// Newtons per metre and newton-seconds per metre of a spring to the parent, for a part
    /// without a joint. With a joint the spring is in [`Joint::spring`].
    pub spring: Option<(f32, f32)>,
    /// Thrust in newtons along `up`.
    pub lift: Option<f32>,
    /// The part's own up direction.
    pub up: Vec3,
    /// A stabiliser: the lean (about x), heading (y) and bank (z) to hold, in radians.
    pub steady: Option<Vec3>,
    pub push: Option<Push>,
    /// Starting velocity in metres per second.
    pub velocity: Vec3,
    pub show: Option<Show>,
    /// A rod, rope or coil drawn between two parts, stretching as they move.
    pub link: Option<(usize, usize)>,
    /// Never touches anything.
    pub ghost: bool,
    /// Lit from inside, 0 to 1.
    pub glow: f32,
}

impl Move {
    /// Whether the part is a body of its own rather than stuck to its parent.
    pub fn is_body(&self) -> bool {
        self.link.is_none() && (self.moving || self.joint.is_some() || self.spring.is_some())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointKind {
    /// Turns about the axis.
    Hinge,
    /// Slides along the axis.
    Slide,
    /// Turns any way about the point.
    Ball,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub kind: JointKind,
    pub at: Vec3,
    /// Unit axis.
    pub axis: Vec3,
    /// Radians for a hinge, scene units for a slide.
    pub limits: Option<(f32, f32)>,
    /// Where the joint starts, in the same units.
    pub start: f32,
    pub drive: Drive,
    /// Stiffness (N/m, or N·m/rad on a hinge) and damping, pulling to the modelled place.
    pub spring: Option<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Drive {
    /// Nothing drives it: gravity and pushes do.
    #[default]
    Free,
    /// A motor holding this speed (radians or scene units per second).
    Speed(f32),
    /// A servo swinging to and fro about `centre`.
    Swing(Wave),
}

/// `centre + size · sin(2π · hz · t + phase)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wave {
    pub centre: f32,
    pub size: f32,
    pub hz: f32,
    /// Radians.
    pub phase: f32,
}

impl Wave {
    pub fn at(&self, t: f32) -> f32 {
        self.centre + self.size * (std::f32::consts::TAU * self.hz * t + self.phase).sin()
    }
    pub fn rate(&self, t: f32) -> f32 {
        let w = std::f32::consts::TAU * self.hz;
        self.size * w * (w * t + self.phase).cos()
    }
}

/// Movement that is only shown, with no forces behind it: a planet going round, a rotor too
/// fast to simulate, a beating heart.
#[derive(Debug, Clone, PartialEq)]
pub struct Show {
    /// Turning about an axis through a point, radians per second.
    pub spin: Option<(Vec3, Vec3, f32)>,
    /// Growing and shrinking about the part's own centre, as a fraction of its size.
    pub pulse: Option<Wave>,
}

/// A push on a part: a force in newtons, from `start` for `seconds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Push {
    pub force: Vec3,
    pub start: f32,
    pub seconds: f32,
}

impl Model {
    /// Reads a block. `Err` says, in plain words, why there is nothing to show.
    pub fn parse(text: &str) -> Result<Model, String> {
        let doc = Doc::read(text);
        let values = doc.starting_values();
        // The first pass finds out how big the model is, starting from the biggest number in
        // it so that neither atoms nor planets upset the arithmetic.
        let rough = 10.0 / doc.biggest_number(&values).max(1e-6);
        let first = Builder::new(&doc, &values, rough).build()?;
        let scene = Scene::from_spec(&first.spec);
        let radius = scene.bounds().radius();
        if !(radius.is_finite() && radius > 1e-4) {
            return Err("none of its parts has a size".into());
        }
        Builder::new(&doc, &values, rough * SCENE_RADIUS / radius).build()
    }

    /// The same model with one slider moved. `None` when there is no such slider or nothing
    /// is left to draw.
    pub fn with(&self, name: &str, value: f32) -> Option<Model> {
        let mut doc = self.doc.clone();
        let name = slug(name);
        let s = doc.sliders.iter_mut().find(|s| s.name == name)?;
        if !value.is_finite() {
            return None;
        }
        s.value = value.clamp(s.min, s.max);
        let values = doc.starting_values();
        Builder::new(&doc, &values, self.k).build().ok()
    }

    pub fn scene(&self) -> Scene {
        let mut scene = Scene::from_spec(&self.spec);
        for p in &mut scene.parts {
            p.cut_own = p.cutaway;
        }
        scene
    }

    /// The whole model as the sub-shapes of one part, still and in its modelled place, for
    /// putting it in another scene (an object in the memory palace). When there are more
    /// than `most` shapes, or more triangles than `triangles`, the smallest are left out.
    pub fn as_one(&self, most: usize, budget: usize) -> (Vec<SubShape>, Material) {
        let mut all: Vec<(f32, Material, SubShape)> = Vec::new();
        for p in &self.spec.parts {
            let part = crate::mesh::transform(p.position, p.rotation_deg)
                * Mat4::from_scale(Vec3::splat(p.scale));
            let own = p.shape.iter().map(|s| SubShape {
                shape: s.clone(),
                position: [0.0; 3],
                rotation_deg: [0.0; 3],
                color: None,
            });
            for mut s in own.chain(p.shapes.iter().cloned()) {
                let at = part * crate::mesh::transform(s.position, s.rotation_deg);
                let (_, turn, place) = at.to_scale_rotation_translation();
                s.position = place.into();
                s.rotation_deg = turn_deg(turn);
                s.color = s.color.or(Some(p.color));
                let (min, max) = build_shape(&s.shape)
                    .positions
                    .iter()
                    .map(|q| Vec3::from(*q))
                    .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), q| {
                        (lo.min(q), hi.max(q))
                    });
                all.push(((max - min).length(), p.material, s));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        // One part has one material: the one that covers most of it.
        let mut cover: Vec<(Material, f32)> = Vec::new();
        for (size, m, _) in &all {
            match cover.iter_mut().find(|c| c.0 == *m) {
                Some(c) => c.1 += size * size,
                None => cover.push((*m, size * size)),
            }
        }
        let material = cover
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(Material::default, |c| c.0);
        let mut left = budget;
        let shapes = all
            .into_iter()
            .map(|a| a.2)
            .filter(|s| {
                let cost = triangles(&s.shape);
                let fits = cost <= left;
                if fits {
                    left -= cost;
                }
                fits
            })
            .take(most)
            .collect();
        (shapes, material)
    }

    /// True if anything moves when the model is run.
    pub fn can_run(&self) -> bool {
        self.moves.iter().any(|m| m.is_body() || m.show.is_some())
    }

    /// True if some parts are drawn cut open.
    pub fn is_cut(&self) -> bool {
        self.spec.parts.iter().any(|p| p.cutaway)
    }

    /// Index of a part by its name or id.
    pub fn part(&self, name: &str) -> Option<usize> {
        let s = slug(name);
        let parts = &self.spec.parts;
        parts
            .iter()
            .position(|p| p.id == s)
            .or_else(|| parts.iter().position(|p| slug(&p.name) == s))
    }
}

impl Doc {
    fn biggest_number(&self, values: &Values) -> f32 {
        let mut big = 0.0f32;
        for p in &self.parts {
            for s in p.segs.iter().chain(p.more.iter().flatten()) {
                if is_shape(&s.key) || s.key == "at" {
                    for w in words(&s.rest.replace([',', ';'], " ")) {
                        if let Some((v, _)) = sum(&w, values) {
                            big = big.max(v.abs());
                        }
                    }
                }
            }
        }
        big
    }
}

/// A copy of a part: where it is, which way it is mirrored and which copy it is.
#[derive(Clone, Copy)]
struct Copy_ {
    turn: Quat,
    at: Vec3,
    /// -1 on every axis this copy is mirrored in.
    flip: Vec3,
    /// Which copy it is, counting mirror images as the next one along: odd and even copies
    /// take turns with `alternate`.
    order: usize,
    part: Option<usize>,
}

struct Builder<'a> {
    doc: &'a Doc,
    a: Args<'a>,
    out: Model,
    /// Copies of each part line, by slug.
    copies: HashMap<String, Vec<Copy_>>,
    triangles: usize,
}

impl<'a> Builder<'a> {
    fn new(doc: &'a Doc, values: &'a Values, k: f32) -> Self {
        let metres = metres_in(&doc.units);
        Builder {
            doc,
            a: Args { values, k, metres },
            out: Model {
                title: String::new(),
                note: doc.note.clone(),
                spec: AssemblySpec {
                    name: String::new(),
                    parts: vec![],
                    mechanism: None,
                },
                moves: vec![],
                sliders: doc.sliders.clone(),
                gravity: 9.81,
                ground: None,
                metres: metres / k,
                view: None,
                problems: vec![],
                doc: doc.clone(),
                k,
            },
            copies: HashMap::new(),
            triangles: 0,
        }
    }

    fn problem(&mut self, line: usize, what: impl AsRef<str>) {
        // `Doc` keeps the cap and the wording in one place.
        let mut d = Doc {
            problems: std::mem::take(&mut self.out.problems),
            ..Doc::default()
        };
        d.problem(line, what);
        self.out.problems = d.problems;
    }

    fn build(mut self) -> Result<Model, String> {
        let doc = self.doc;
        self.out.problems = doc.problems.clone();
        self.out.title = if doc.title.is_empty() {
            "Model".into()
        } else {
            doc.title.chars().take(80).collect()
        };
        self.out.spec.name = self.out.title.clone();

        for i in self.reading_order() {
            self.part(&doc.parts[i]);
        }
        if self.out.spec.parts.is_empty() {
            return Err(match self.out.problems.first() {
                Some(p) => format!("no part could be read ({p})"),
                None => "there are no parts in it".into(),
            });
        }
        self.out
            .spec
            .validate()
            .map_err(|e| format!("it can't be drawn: {e}"))?;

        if let Some(g) = &doc.gravity {
            self.out.gravity = gravity(g, self.a.values).unwrap_or(9.81);
        }
        self.out.ground = match doc.ground.as_deref().map(str::trim) {
            Some("none" | "no" | "off") => None,
            Some(g) => Some(self.a.numbers(g).first().copied().unwrap_or(0.0) * self.a.k),
            // Something free to fall needs something to land on.
            None => self
                .out
                .moves
                .iter()
                .any(|m| m.moving && m.joint.is_none())
                .then_some(0.0),
        };
        self.out.view = doc.view.as_ref().and_then(|v| {
            let n = self.a.numbers(v);
            let pitch = n.get(1).copied().unwrap_or(18.0).clamp(-20.0, 88.0);
            Some((n.first()?.to_radians(), pitch.to_radians()))
        });
        Ok(self.out)
    }

    /// Part lines with every parent before its children, links last. A part whose parent is
    /// missing, or that hangs from itself, is still read, attached to nothing.
    fn reading_order(&mut self) -> Vec<usize> {
        let doc = self.doc;
        let parts = &doc.parts;
        let find = |name: &str| {
            let s = slug(name);
            parts.iter().position(|p| slug(&p.name) == s)
        };
        let mut order = Vec::new();
        let mut placed = vec![false; parts.len()];
        let links: Vec<bool> = parts
            .iter()
            .map(|p| p.segs.iter().any(|s| s.key == "link"))
            .collect();
        loop {
            let before = order.len();
            for (i, p) in parts.iter().enumerate() {
                if placed[i] || links[i] {
                    continue;
                }
                let ready = match parent_name(p).map(find) {
                    None => true,
                    Some(Some(j)) => placed[j] || links[j],
                    Some(None) => {
                        self.problem(p.line, "it is part of something that isn't in the model");
                        true
                    }
                };
                if ready {
                    placed[i] = true;
                    order.push(i);
                }
            }
            if order.len() == before {
                break;
            }
        }
        for i in 0..parts.len() {
            if !placed[i] && !links[i] {
                self.problem(parts[i].line, "it is part of itself");
                order.push(i);
            }
        }
        order.extend((0..parts.len()).filter(|&i| links[i]));
        order
    }

    fn part(&mut self, line: &PartLine) {
        let seg = |keys: &[&str]| line.segs.iter().find(|s| keys.contains(&s.key.as_str()));
        if let Some(l) = seg(&["link"]) {
            let l = l.clone();
            return self.link(line, &l);
        }
        let parents: Vec<Copy_> = parent_name(line)
            .and_then(|n| self.copies.get(&slug(n)).cloned())
            .unwrap_or_else(|| {
                vec![Copy_ {
                    turn: Quat::IDENTITY,
                    at: Vec3::ZERO,
                    flip: Vec3::ONE,
                    order: 0,
                    part: None,
                }]
            });

        let shapes = self.shapes(line, None);
        if shapes.is_empty() {
            return self.problem(
                line.line,
                format!("\"{}\" was skipped, it has no shape", line.name),
            );
        }
        let at = seg(&["at", "position", "pos"]).map_or(Vec3::ZERO, |s| self.point(&s.rest));
        let turn =
            seg(&["turn", "rotate", "rotation"]).map_or(Quat::IDENTITY, |s| self.turn(&s.rest));
        let places = self.places(&line.segs, line.line);

        let mut made = Vec::new();
        for parent in &parents {
            for place in &places {
                if self.out.spec.parts.len() >= MAX_PARTS {
                    self.problem(line.line, "too many parts, the rest were left out");
                    self.copies.insert(slug(&line.name), made);
                    return;
                }
                // This part in its parent's space, then the whole of it seen in the parent's
                // mirror, if the parent is a mirror image.
                let flip = parent.flip * place.flip;
                let local_turn = mirror_turn(place.turn * turn, flip);
                let local_at = (place.turn * at + place.shift) * flip;
                let copy = Copy_ {
                    turn: (parent.turn * local_turn).normalize(),
                    at: parent.at + parent.turn * local_at,
                    flip,
                    order: parent.order + place.order,
                    part: Some(self.out.spec.parts.len()),
                };
                // Directions and points the author writes are in the parent's space too.
                let frame = Frame {
                    parent: *parent,
                    place: *place,
                    flip,
                };
                let shapes: Vec<SubShape> = if flip == Vec3::ONE {
                    shapes.clone()
                } else {
                    shapes.iter().map(|s| mirror_shape(s, flip)).collect()
                };
                let n = made.len();
                let many = parents.len() * places.len() > 1;
                if !self.push(line, shapes, &copy, many.then_some(n + 1)) {
                    self.copies.insert(slug(&line.name), made);
                    return;
                }
                let m = self.moves(line, &copy, &frame, at, n == 0);
                self.out.moves.push(m);
                made.push(copy);
            }
        }
        if self.copies.contains_key(&slug(&line.name)) {
            self.problem(line.line, "two parts have this name");
        }
        self.copies.insert(slug(&line.name), made);
    }

    /// Adds a part to the spec. False when the model is full.
    fn push(
        &mut self,
        line: &PartLine,
        shapes: Vec<SubShape>,
        copy: &Copy_,
        number: Option<usize>,
    ) -> bool {
        let cost: usize = shapes.iter().map(|s| triangles(&s.shape)).sum();
        if self.triangles + cost > MAX_TRIANGLES {
            self.problem(line.line, "too much detail, the rest was left out");
            return false;
        }
        self.triangles += cost;
        let look = self.look(&line.segs);
        let mut id = slug(&line.name);
        if let Some(n) = number {
            id = format!("{id}_{n}");
        }
        while self.out.spec.parts.iter().any(|p| p.id == id) {
            id.push('b');
        }
        let explode = line.segs.iter().find(|s| s.key == "explode");
        let dir = explode.map_or(Vec3::ZERO, |s| self.point(&s.rest).normalize_or_zero());
        self.out.spec.parts.push(PartSpec {
            id,
            name: line.name.clone(),
            description: line
                .segs
                .iter()
                .find(|s| s.key == "note")
                .map(|s| s.rest.chars().take(300).collect())
                .unwrap_or_default(),
            shape: None,
            shapes,
            position: copy.at.into(),
            rotation_deg: turn_deg(copy.turn),
            scale: 1.0,
            color: look
                .color
                .unwrap_or_else(|| default_color(self.copies.len())),
            material: Material {
                metallic: look.metallic,
                roughness: look.roughness,
                finish: look.finish,
            },
            explode: ExplodeSpec {
                dir: (copy.turn * dir).into(),
                stage: 0,
                scale: 1.0,
            },
            motion: None,
            cutaway: line
                .segs
                .iter()
                .any(|s| matches!(s.key.as_str(), "cut" | "cutaway")),
        });
        true
    }

    /// The part's own shape and its `+` lines, in its own space.
    fn shapes(&mut self, line: &PartLine, span: Option<f32>) -> Vec<SubShape> {
        let mut out: Vec<SubShape> = Vec::new();
        for (i, segs) in std::iter::once(&line.segs).chain(&line.more).enumerate() {
            let Some(s) = segs.iter().find(|s| is_shape(&s.key) && !is_ball_joint(s)) else {
                if i > 0 {
                    self.problem(line.line, "a + line has no shape");
                }
                continue;
            };
            let subs = read_shape(&s.key, &s.rest, &self.a, span)
                .filter(|subs| subs.iter().all(|s| s.shape.check().is_ok()));
            let Some(subs) = subs else {
                self.problem(
                    line.line,
                    format!("the {} needs different numbers: \"{}\"", s.key, s.rest),
                );
                continue;
            };
            if i == 0 {
                out.extend(subs);
                continue;
            }
            // A `+` line sits in the part's space, with its own place, copies and colour.
            let look = self.look(segs);
            let find = |k: &str| segs.iter().find(|s| s.key == k);
            let at = find("at").map_or(Vec3::ZERO, |s| self.point(&s.rest));
            let turn = find("turn").map_or(Quat::IDENTITY, |s| self.turn(&s.rest));
            for place in self.places(segs, line.line) {
                for s in &subs {
                    let base = crate::mesh::transform(s.position, s.rotation_deg);
                    let (_, q, p) = base.to_scale_rotation_translation();
                    let mut s = s.clone();
                    let q = place.turn * turn * q;
                    let p = place.turn * (at + turn * p) + place.shift;
                    s.position = p.into();
                    s.rotation_deg = turn_deg(q);
                    if place.flip != Vec3::ONE {
                        // `mirror_shape` flips position, turn and outline together.
                        s = mirror_shape(&s, place.flip);
                    }
                    if look.color.is_some() {
                        s.color = look.color;
                    }
                    out.push(s);
                }
            }
        }
        if out.len() > MAX_SUBSHAPES {
            self.problem(line.line, "too many shapes in one part");
            out.truncate(MAX_SUBSHAPES);
        }
        out.retain(|s| {
            s.position
                .iter()
                .chain(&s.rotation_deg)
                .all(|v| v.is_finite() && v.abs() < 1e6)
        });
        out
    }

    /// The material and colour words in some segments.
    fn look(&mut self, segs: &[Seg]) -> Look {
        let mut look = Look {
            metallic: 0.0,
            roughness: 0.42,
            finish: crate::spec::Finish::Smooth,
            density: 1000.0,
            color: None,
        };
        let mut painted = None;
        for s in segs {
            let ws: Vec<String> = match s.key.as_str() {
                "color" | "colour" | "finish" | "material" | "look" => {
                    s.rest.split_whitespace().map(str::to_lowercase).collect()
                }
                _ => std::iter::once(s.key.clone())
                    .chain(s.rest.split_whitespace().map(str::to_lowercase))
                    .collect(),
            };
            // Free-standing words count only when every one of them is a look, so the
            // "orange" in a note never paints anything.
            let named = matches!(
                s.key.as_str(),
                "color" | "colour" | "finish" | "material" | "look"
            );
            if !named && !is_look(s) {
                continue;
            }
            for w in ws {
                let w = w.trim_matches([',', '"']);
                let is_material_key = matches!(s.key.as_str(), "finish" | "material");
                if let (false, Some(c)) = (is_material_key, color(w)) {
                    // `gold` alone is the metal; `gold plastic` is a colour.
                    painted = Some(c);
                }
                if let Some(m) = material(w) {
                    let keep = look.color;
                    look = m;
                    look.color = look.color.or(keep);
                }
            }
        }
        look.color = painted.or(look.color);
        look
    }

    fn point(&self, raw: &str) -> Vec3 {
        let n = self.a.numbers(raw);
        let g = |i: usize| n.get(i).copied().unwrap_or(0.0) * self.a.k;
        Vec3::new(g(0), g(1), g(2))
    }

    /// `turn 0 90 0`: degrees about x, then y, then z.
    fn turn(&self, raw: &str) -> Quat {
        let n: Vec<f32> = words(raw)
            .iter()
            .filter_map(|w| sum(w, self.a.values).map(|v| v.0))
            .collect();
        if let (Some(axis), Some(&deg)) = (read_axis(raw), n.first()) {
            if n.len() == 1 {
                return Quat::from_axis_angle(axis, deg.to_radians());
            }
        }
        let g = |i: usize| n.get(i).copied().unwrap_or(0.0).to_radians();
        Quat::from_rotation_z(g(2)) * Quat::from_rotation_y(g(1)) * Quat::from_rotation_x(g(0))
    }

    /// Where the copies asked for by `repeat` and `mirror` go, in the parent's space.
    fn places(&mut self, segs: &[Seg], line: usize) -> Vec<Place> {
        let mut out = vec![Place {
            turn: Quat::IDENTITY,
            shift: Vec3::ZERO,
            flip: Vec3::ONE,
            order: 0,
        }];
        for s in segs
            .iter()
            .filter(|s| s.key == "repeat" || s.key == "copies")
        {
            let ws = words(&s.rest);
            let count = ws.first().and_then(|w| sum(w, self.a.values));
            let Some((count, _)) = count else {
                self.problem(line, "repeat needs a number of copies");
                continue;
            };
            let n = (count.round().max(1.0) as usize).min(MAX_COPIES);
            let after = |word: &str| {
                let i = ws.iter().position(|w| w.eq_ignore_ascii_case(word))?;
                Some(ws[i + 1..].join(" "))
            };
            let mut step = (Quat::IDENTITY, Vec3::ZERO);
            if let Some(tail) = after("around").or_else(|| after("about")) {
                let axis = read_axis(&tail).unwrap_or(Vec3::Y);
                let deg = words(&tail)
                    .iter()
                    .skip(1)
                    .map_while(|w| sum(w, self.a.values))
                    .map(|v| v.0)
                    .next()
                    .unwrap_or(360.0 / n as f32);
                let rise = after("rise").map_or(0.0, |t| self.point(&t).x);
                step = (Quat::from_axis_angle(axis, deg.to_radians()), axis * rise);
            }
            if let Some(tail) = after("by").or_else(|| after("every")) {
                let tail = tail.split(" around").next().unwrap_or("").to_string();
                step.1 += self.point(&tail);
            }
            if step == (Quat::IDENTITY, Vec3::ZERO) && n > 1 {
                self.problem(line, "repeat needs \"around y\" or \"by 1 0 0\"");
                continue;
            }
            let base = std::mem::take(&mut out);
            for b in &base {
                let (mut q, mut shift) = (Quat::IDENTITY, Vec3::ZERO);
                for i in 0..n {
                    out.push(Place {
                        turn: q * b.turn,
                        shift: q * b.shift + shift,
                        flip: b.flip,
                        order: b.order + i,
                    });
                    q = (step.0 * q).normalize();
                    shift += step.1;
                }
            }
            out.truncate(MAX_COPIES);
        }
        for s in segs.iter().filter(|s| s.key == "mirror") {
            for c in s.rest.to_lowercase().chars() {
                let flip = match c {
                    'x' => Vec3::new(-1.0, 1.0, 1.0),
                    'y' => Vec3::new(1.0, -1.0, 1.0),
                    'z' => Vec3::new(1.0, 1.0, -1.0),
                    _ => continue,
                };
                let twins: Vec<Place> = out
                    .iter()
                    .map(|p| Place {
                        flip: p.flip * flip,
                        order: p.order + 1,
                        ..*p
                    })
                    .collect();
                out.extend(twins);
            }
            out.truncate(MAX_COPIES);
        }
        out
    }

    /// A rod, rope, spring or muscle that always reaches from one part to another.
    fn link(&mut self, line: &PartLine, seg: &Seg) {
        let ends = self.link_ends(&seg.rest);
        let Some((from, to)) = ends else {
            return self.problem(line.line, "a link needs the names of two parts");
        };
        let n = from.len().max(to.len());
        let mut made = Vec::new();
        for i in 0..n {
            let (a, b) = (from[i % from.len()], to[i % to.len()]);
            let (Some(ia), Some(ib)) = (a.part, b.part) else {
                continue;
            };
            let span = b.at - a.at;
            if span.length() < 1e-3 || self.out.spec.parts.len() >= MAX_PARTS {
                continue;
            }
            let shapes = self.shapes(line, Some(span.length()));
            if shapes.is_empty() {
                return self.problem(line.line, "the link has no shape");
            }
            let copy = Copy_ {
                turn: Quat::from_rotation_arc(Vec3::Y, span.normalize()),
                at: (a.at + b.at) * 0.5,
                flip: Vec3::ONE,
                order: i,
                part: Some(self.out.spec.parts.len()),
            };
            if !self.push(line, shapes, &copy, (n > 1).then_some(i + 1)) {
                break;
            }
            self.out.moves.push(Move {
                link: Some((ia, ib)),
                up: Vec3::Y,
                ..Move::default()
            });
            made.push(copy);
        }
        self.copies.insert(slug(&line.name), made);
    }

    /// Names may have spaces, so every split of the words into two is tried.
    fn link_ends(&self, raw: &str) -> Option<(Vec<Copy_>, Vec<Copy_>)> {
        let ws: Vec<&str> = raw
            .split([' ', ','])
            .filter(|w| !w.is_empty() && !matches!(*w, "to" | "and" | "from"))
            .collect();
        (1..ws.len()).find_map(|i| {
            let a = self.copies.get(&slug(&ws[..i].join(" ")))?;
            let b = self.copies.get(&slug(&ws[i..].join(" ")))?;
            (!a.is_empty() && !b.is_empty()).then(|| (a.clone(), b.clone()))
        })
    }

    /// Everything about how one copy moves. `say` reports words it does not know, once.
    fn moves(&mut self, line: &PartLine, copy: &Copy_, frame: &Frame, at: Vec3, say: bool) -> Move {
        let mut m = Move {
            parent: frame.parent.part,
            density: self.look(&line.segs).density,
            friction: 0.8,
            up: copy.turn * (Vec3::Y * Vec3::new(1.0, copy.flip.y, 1.0)),
            ..Move::default()
        };
        let mut pivot = at;
        let mut kind = None;
        let mut axis = Vec3::Z;
        let mut limits = None;
        let mut start = None;
        let mut drive = Drive::Free;
        let mut show = Show {
            spin: None,
            pulse: None,
        };
        let mut spin = None;
        let values = self.a.values;
        let nums = |raw: &str| -> Vec<(f32, Option<String>)> {
            words(raw).iter().filter_map(|w| sum(w, values)).collect()
        };
        for s in &line.segs {
            let first = nums(&s.rest).into_iter().next();
            let number = first.as_ref().map(|f| f.0);
            match s.key.as_str() {
                "fixed" => m.fixed = true,
                "moving" | "free" | "falls" => {
                    m.moving = true;
                    if let Some(f) = &first {
                        m.mass = Some(kilograms(f));
                    }
                }
                "mass" | "weight" => m.mass = first.as_ref().map(kilograms),
                "density" => m.density = number.unwrap_or(1000.0).clamp(0.01, 30_000.0),
                "pivot" => pivot = self.point(&s.rest),
                "hinge" | "slide" => {
                    kind = Some(if s.key == "hinge" {
                        JointKind::Hinge
                    } else {
                        JointKind::Slide
                    });
                    axis = read_axis(&s.rest).unwrap_or(axis);
                }
                "socket" => kind = Some(JointKind::Ball),
                "ball" if is_ball_joint(s) => kind = Some(JointKind::Ball),
                "limit" | "limits" => {
                    let n = nums(&s.rest);
                    if let (Some(a), Some(b)) = (n.first(), n.get(1)) {
                        limits = Some((a.0.min(b.0), a.0.max(b.0)));
                    }
                }
                "start" => start = number,
                "motor" => {
                    if let Some(f) = &first {
                        drive = Drive::Speed(turn_rate(f));
                    }
                }
                "swing" => drive = Drive::Swing(self.wave(&s.rest, copy.order)),
                "spring" => {
                    let n = nums(&s.rest);
                    let k = n.first().map_or(50.0, |v| v.0).clamp(0.0, 1e7);
                    let c = after(&s.rest, "damping", values)
                        .or(n.get(1).map(|v| v.0))
                        .unwrap_or(0.0);
                    m.spring = Some((k, c.clamp(0.0, 1e6)));
                }
                "lift" | "thrust" => {
                    m.lift = first.as_ref().map(|f| newtons(f).clamp(-1e7, 1e7));
                }
                "steady" => {
                    let n = nums(&s.rest);
                    let g = |i: usize| n.get(i).map_or(0.0, |v| v.0.clamp(-60.0, 60.0));
                    m.steady = Some(Vec3::new(g(0), g(1), g(2)) * std::f32::consts::PI / 180.0);
                }
                "push" => {
                    let n = nums(&s.rest);
                    let g = |i: usize| n.get(i).map_or(0.0, |v| v.0);
                    m.push = Some(Push {
                        force: frame.direction(Vec3::new(g(0), g(1), g(2))),
                        start: after(&s.rest, "at", values).unwrap_or(0.0).max(0.0),
                        seconds: after(&s.rest, "for", values)
                            .unwrap_or(0.2)
                            .clamp(0.0, 600.0),
                    });
                }
                "velocity" | "speed" | "throw" => {
                    let v = self.point(&s.rest) / self.a.k * self.a.metres;
                    m.velocity = frame.direction(v);
                    m.moving = true;
                }
                "friction" => m.friction = number.unwrap_or(0.8).clamp(0.0, 5.0),
                "bounce" => m.bounce = number.unwrap_or(0.5).clamp(0.0, 1.0),
                "drag" => m.drag = number.unwrap_or(0.2).clamp(0.0, 50.0),
                "ghost" => m.ghost = true,
                "glow" => m.glow = number.unwrap_or(0.6).clamp(0.0, 1.0),
                "spin" | "orbit" => {
                    let rate = first.as_ref().map_or(1.0, turn_rate);
                    spin = Some((read_axis(&s.rest).unwrap_or(Vec3::Y), rate));
                }
                "pulse" => {
                    let mut w = self.wave(&s.rest, copy.order);
                    // A pulse is written in percent.
                    w.size = (w.size / 100.0).clamp(-0.5, 0.5);
                    w.centre = 0.0;
                    show.pulse = Some(w);
                }
                "at" | "position" | "pos" | "turn" | "rotate" | "rotation" | "of" | "on"
                | "note" | "repeat" | "copies" | "mirror" | "cut" | "cutaway" | "explode"
                | "color" | "colour" | "finish" | "material" | "look" => {}
                key if is_shape(key) || is_look(s) => {}
                key if say => self.problem(line.line, format!("\"{key}\" was skipped")),
                _ => {}
            }
        }
        let world_pivot = frame.point(pivot);
        if let Some((axis, rate)) = spin {
            show.spin = Some((frame.axis(axis), world_pivot, rate));
        }
        if show.spin.is_some() || show.pulse.is_some() {
            m.show = Some(show);
        }
        if let Some(kind) = kind.filter(|_| !m.fixed) {
            let (unit, axis) = match kind {
                JointKind::Slide => (self.a.k, frame.direction(axis)),
                _ => (std::f32::consts::PI / 180.0, frame.axis(axis)),
            };
            if let Drive::Swing(w) = &mut drive {
                w.size *= unit;
                w.centre *= unit;
            }
            if let (Drive::Speed(v), JointKind::Slide) = (&mut drive, kind) {
                // `turn_rate` read a bare number as turns a minute; a slide's is units a second.
                *v = *v * 60.0 / std::f32::consts::TAU * self.a.k;
            }
            let limits = limits.map(|(a, b): (f32, f32)| (a * unit, b * unit));
            let mut start = match (start, drive) {
                (Some(s), _) => s * unit,
                (None, Drive::Swing(w)) => w.at(0.0),
                _ => 0.0,
            };
            if let Some((a, b)) = limits {
                start = start.clamp(a, b);
            }
            m.joint = Some(Joint {
                kind,
                at: world_pivot,
                axis,
                limits,
                start,
                drive,
                spring: m.spring.take(),
            });
        } else if drive != Drive::Free && say {
            self.problem(line.line, "motor and swing need a hinge or a slide");
        }
        if m.fixed {
            m.moving = false;
            m.spring = None;
        }
        if m.spring.is_some() && m.parent.is_none() {
            m.spring = None;
            if say {
                self.problem(line.line, "a spring needs \"of\" another part, or a slide");
            }
        }
        if m.mass.is_some() && m.joint.is_none() && m.spring.is_none() && m.parent.is_none() {
            m.moving = !m.fixed;
        }
        m
    }

    /// `20deg at 1.5hz phase 90deg centre 10deg alternate`. Sizes stay in the author's units.
    fn wave(&self, raw: &str, order: usize) -> Wave {
        let v = self.a.values;
        let size = words(raw)
            .iter()
            .find_map(|w| sum(w, v))
            .map_or(10.0, |s| s.0);
        let get = |w: &str| after(raw, w, v);
        let mut phase = get("phase").unwrap_or(0.0);
        let step = get("step").unwrap_or(if raw.to_lowercase().contains("alternate") {
            180.0
        } else {
            0.0
        });
        phase += step * order as f32;
        Wave {
            centre: get("centre").or_else(|| get("center")).unwrap_or(0.0),
            size,
            hz: get("at")
                .or_else(|| get("every"))
                .unwrap_or(1.0)
                .clamp(0.0, 20.0),
            phase: (phase % 360.0).to_radians(),
        }
    }
}

/// One copy asked for by `repeat` or `mirror`, in the parent's space.
#[derive(Clone, Copy)]
struct Place {
    turn: Quat,
    shift: Vec3,
    flip: Vec3,
    order: usize,
}

/// The space a copy's points and directions are written in.
struct Frame {
    parent: Copy_,
    place: Place,
    flip: Vec3,
}

impl Frame {
    fn point(&self, p: Vec3) -> Vec3 {
        self.parent.at + self.parent.turn * ((self.place.turn * p + self.place.shift) * self.flip)
    }
    fn direction(&self, d: Vec3) -> Vec3 {
        self.parent.turn * ((self.place.turn * d) * self.flip)
    }
    /// A turning axis: seen in a mirror, a turn goes the other way.
    fn axis(&self, a: Vec3) -> Vec3 {
        let det = self.flip.x * self.flip.y * self.flip.z;
        (self.direction(a) * det).normalize_or(Vec3::Y)
    }
}

fn parent_name(p: &PartLine) -> Option<&str> {
    p.segs
        .iter()
        .find(|s| s.key == "of" || s.key == "on")
        .map(|s| s.rest.trim())
        .filter(|s| !s.is_empty())
}

/// `ball` with no size is the joint, `ball 0.2` is the shape.
fn is_ball_joint(s: &Seg) -> bool {
    s.key == "ball" && !s.rest.contains(|c: char| c.is_ascii_digit()) && s.rest.len() < 8
}

/// A segment made only of colour and material words, such as `red plastic`.
fn is_look(s: &Seg) -> bool {
    std::iter::once(s.key.as_str())
        .chain(s.rest.split_whitespace())
        .all(|w| {
            let w = w.to_lowercase();
            color(&w).is_some() || material(&w).is_some()
        })
}

/// `x`, `-y`, `z axis` or three numbers.
fn read_axis(raw: &str) -> Option<Vec3> {
    let first = raw.split_whitespace().next()?.to_lowercase();
    match first.trim_end_matches(',').trim_start_matches('+') {
        "x" => return Some(Vec3::X),
        "y" => return Some(Vec3::Y),
        "z" => return Some(Vec3::Z),
        "-x" => return Some(-Vec3::X),
        "-y" => return Some(-Vec3::Y),
        "-z" => return Some(-Vec3::Z),
        _ => {}
    }
    let none = Values::new();
    let n: Vec<f32> = words(raw)
        .iter()
        .map_while(|w| sum(w, &none))
        .map(|v| v.0)
        .collect();
    let v = Vec3::new(*n.first()?, *n.get(1)?, *n.get(2)?);
    (v.length() > 1e-4).then(|| v.normalize())
}

/// The number after a word: `after("20deg at 1.5hz", "at")` is 1.5.
fn after(raw: &str, word: &str, values: &Values) -> Option<f32> {
    let ws = words(raw);
    let i = ws.iter().position(|w| w.eq_ignore_ascii_case(word))?;
    sum(ws.get(i + 1)?, values).map(|v| v.0)
}

fn kilograms((v, unit): &(f32, Option<String>)) -> f32 {
    let v = if unit.as_deref() == Some("g") {
        v / 1000.0
    } else {
        *v
    };
    v.clamp(1e-6, 1e7)
}

fn newtons((v, unit): &(f32, Option<String>)) -> f32 {
    if unit.as_deref() == Some("kn") {
        v * 1000.0
    } else {
        *v
    }
}

/// Radians per second; a bare number is turns a minute.
fn turn_rate((v, unit): &(f32, Option<String>)) -> f32 {
    let tau = std::f32::consts::TAU;
    let w = match unit.as_deref() {
        Some("hz") => v * tau,
        Some("deg/s" | "deg") => v.to_radians(),
        Some("rad/s" | "rad") => *v,
        _ => v * tau / 60.0,
    };
    w.clamp(-600.0, 600.0)
}

fn metres_in(units: &str) -> f32 {
    match units.split_whitespace().next().unwrap_or("m") {
        "cm" | "centimetres" | "centimeters" => 0.01,
        "mm" | "millimetres" | "millimeters" => 0.001,
        "km" | "kilometres" | "kilometers" => 1000.0,
        "um" | "µm" | "micrometres" | "microns" => 1e-6,
        "nm" | "nanometres" | "nanometers" => 1e-9,
        _ => 1.0,
    }
}

fn gravity(raw: &str, values: &Values) -> Option<f32> {
    let g = match raw.trim().to_lowercase().as_str() {
        "earth" => 9.81,
        "moon" => 1.62,
        "mars" => 3.71,
        "jupiter" => 24.8,
        "none" | "zero" | "off" | "space" => 0.0,
        _ => sum(words(raw).first()?, values)?.0,
    };
    // Written as an acceleration (-9.81) or as a strength (9.81): both mean down.
    Some(g.abs().min(300.0))
}

/// The mesh of every shape in a part, for the physics to find its outline.
pub(crate) fn shape_points(part: &PartSpec) -> Vec<Vec<Vec3>> {
    part.shapes
        .iter()
        .map(|s| {
            let m = crate::mesh::transform(s.position, s.rotation_deg);
            build_shape(&s.shape)
                .positions
                .iter()
                .map(|p| m.transform_point3(Vec3::from(*p)))
                .collect()
        })
        .collect()
}

/// Rest placement of a part of the spec.
pub(crate) fn rest(part: &PartSpec) -> Mat4 {
    crate::scene::rest_matrix(part)
}

/// Models that ship with the app, written in the same format the tutor uses.
pub mod samples {
    /// A weight on a rod, with its length and gravity to change.
    pub const PENDULUM: &str = include_str!("maker/samples/pendulum.model");
    /// A robot that walks on eight legs.
    pub const SPIDER: &str = include_str!("maker/samples/spider.model");
    /// A four-rotor drone with a throttle.
    pub const DRONE: &str = include_str!("maker/samples/drone.model");
    /// An animal cell cut open.
    pub const CELL: &str = include_str!("maker/samples/cell.model");

    /// (name, text) of every sample.
    pub const ALL: [(&str, &str); 4] = [
        ("pendulum", PENDULUM),
        ("spider", SPIDER),
        ("drone", DRONE),
        ("cell", CELL),
    ];
}

/// The worked example inside [`prompt_guide`].
pub const EXAMPLE: &str = include_str!("maker/samples/example.model");

/// Teaches the tutor to write a `model` block. Meant for the system prompt.
pub fn prompt_guide() -> String {
    include_str!("maker/guide.md").replace("{EXAMPLE}", EXAMPLE.trim())
}

#[cfg(test)]
mod tests;
