//! Runs a made [`Model`] with real rigid-body physics (rapier3d, Apache-2.0).
//!
//! The simulation works in its own unit, the model's radius, so a pocket watch and a crane
//! are equally stable; masses, forces and gravity stay in kilograms, newtons and metres. It
//! always advances in fixed steps of [`STEP`] whatever the frame rate, so a run is the same
//! every time.
//!
//! Safe by construction: parts joined together never collide with each other, speeds are
//! capped, a stalled frame never jumps ahead, and if anything stops being a number the run
//! starts again.
//!
//! What is idealised: joints have no friction, motors and servos are as strong as they need
//! to be, moving parts touch as if shrink-wrapped, and air is a simple drag.

use std::collections::HashSet;

use glam::{Mat4, Quat, Vec3};
use rapier3d::prelude as rp;

use crate::maker::{self, Drive, Joint, JointKind, Model, Move, SCENE_RADIUS};
use crate::pick::Aabb;

/// Length of one inner step in seconds.
pub const STEP: f32 = 1.0 / 240.0;
/// Longest time one call to [`Sim::step`] moves on, so a stalled frame does not jump.
const MAX_FRAME: f32 = 0.1;
/// Most bodies of their own; later ones stay stuck to their parents.
const MAX_BODIES: usize = 64;
/// Fastest anything goes, in model radii per second.
const MAX_SPEED: f32 = 60.0;
/// Fastest anything turns, in radians per second.
const MAX_TURN: f32 = 120.0;
/// Parts drawn deeper into each other than this (in model radii) do not collide.
const OVERLAP: f32 = 0.005;
/// Further than this many model radii away, the run has gone wrong.
const MAX_AWAY: f32 = 5000.0;

/// A model being run. Poses come out in the model's scene units.
pub struct Sim {
    model: Model,
    world: World,
    time: f32,
    left_over: f32,
    /// Runs that had to start again because the numbers broke down.
    pub faults: u32,
}

struct World {
    rapier: rp::PhysicsWorld,
    /// Pairs that were drawn inside each other: they pass through instead of bursting apart.
    ignored: Ignored,
    bodies: Vec<Body>,
    /// The body each part belongs to.
    body_of: Vec<Option<usize>>,
    /// Forces act at particular parts (thrust, pushes, free springs), so their places are
    /// worked out every inner step and not just once a frame.
    watched: bool,
    /// Where each part is, own movement included.
    poses: Vec<Mat4>,
}

struct Body {
    handle: rp::RigidBodyHandle,
    /// The part that made it a body.
    owner: usize,
    colliders: Vec<(rp::ColliderHandle, f32, f32)>,
    joint: Option<Held>,
    /// The body on the other side of its joint or spring (`None` = the world).
    other: rp::RigidBodyHandle,
    /// Parts with thrust that ride on it.
    lifts: Vec<usize>,
    /// Where the owner's origin started, for springs without a joint.
    rest_length: f32,
    /// Not held to anything fixed, however indirectly.
    loose: bool,
}

/// A body's joint to the one it hangs from.
struct Held {
    by: Solver,
    /// The joint's place on each of the two bodies.
    frames: (rp::Pose, rp::Pose),
}

/// Which of the solver's two kinds of joint is used. Undriven things (pendulums, springs)
/// use the one that keeps energy best. Machines with motors use the one whose joints cannot
/// come apart, which is what lets eight light legs carry a heavy body.
enum Solver {
    Loose(rp::ImpulseJointHandle),
    Rigid(rp::MultibodyJointHandle),
}

/// Collider pairs that never touch.
#[derive(Default)]
struct Ignored(HashSet<(rp::ColliderHandle, rp::ColliderHandle)>);

impl rp::PhysicsHooks for Ignored {
    fn filter_contact_pair(&self, c: &rp::PairFilterContext) -> Option<rp::SolverFlags> {
        let (a, b) = (c.collider1, c.collider2);
        let pair = if a.0 < b.0 { (a, b) } else { (b, a) };
        (!self.0.contains(&pair)).then(rp::SolverFlags::default)
    }
}

// ---- between glam versions, and between scene units and physics units ----

fn v(p: Vec3) -> rp::Vector {
    rp::Vector::new(p.x, p.y, p.z)
}
fn g(p: rp::Vector) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}
fn gq(q: rp::Rotation) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}
fn pose(turn: Quat, at: Vec3) -> rp::Pose {
    let q = turn.normalize();
    rp::Pose::from_parts(v(at), rp::Rotation::from_xyzw(q.x, q.y, q.z, q.w))
}
fn parts_of(m: &Mat4) -> (Quat, Vec3) {
    let (_, q, p) = m.to_scale_rotation_translation();
    (q, p)
}
/// A turn (or a slide) of `amount` along a joint, as a movement of space.
fn joint_motion(j: &Joint, amount: f32) -> Mat4 {
    match j.kind {
        JointKind::Slide => Mat4::from_translation(j.axis * amount),
        _ => {
            Mat4::from_translation(j.at)
                * Mat4::from_axis_angle(j.axis, amount)
                * Mat4::from_translation(-j.at)
        }
    }
}

impl Sim {
    pub fn new(model: &Model) -> Sim {
        Sim {
            world: World::new(model),
            model: model.clone(),
            time: 0.0,
            left_over: 0.0,
            faults: 0,
        }
    }

    /// The model being run, with the sliders where the learner left them.
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Seconds since the start.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Moves on by `dt` seconds, in fixed inner steps.
    pub fn step(&mut self, dt: f32) {
        if !self.model.can_run() || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.left_over += dt.min(MAX_FRAME);
        while self.left_over >= STEP {
            self.left_over -= STEP;
            self.world.advance(&self.model, self.time);
            self.time += STEP;
            if self.world.watched {
                self.world.place(&self.model, self.time);
            }
            if !self.world.is_sane() {
                self.faults += 1;
                self.reset();
                return;
            }
        }
        self.world.place(&self.model, self.time);
    }

    /// Back to the start, keeping the sliders.
    pub fn reset(&mut self) {
        self.world = World::new(&self.model);
        self.time = 0.0;
        self.left_over = 0.0;
    }

    /// Moves a slider. What can change while running does (gravity, motors, thrust, springs,
    /// masses); a change of size or place starts the run again. Returns true when the parts
    /// themselves changed, so the caller must rebuild its scene from [`Sim::model`].
    pub fn set(&mut self, name: &str, value: f32) -> bool {
        let Some(next) = self.model.with(name, value) else {
            return false;
        };
        let reshaped = next.spec != self.model.spec;
        let restart = reshaped || !same_build(&self.model, &next);
        self.model = next;
        if restart {
            self.reset();
        } else {
            self.world.retune(&self.model);
        }
        reshaped
    }

    /// Local-to-world matrix of one part, in scene units.
    pub fn pose(&self, part: usize) -> Mat4 {
        self.world
            .poses
            .get(part)
            .copied()
            .unwrap_or(Mat4::IDENTITY)
    }

    /// Every part's matrix, in the spec's order: what the renderer and picking take.
    pub fn poses(&self) -> &[Mat4] {
        &self.world.poses
    }

    /// Speed of a part in metres per second, `None` for one that never moves by itself.
    pub fn speed(&self, part: usize) -> Option<f32> {
        let b = &self.world.bodies[(*self.world.body_of.get(part)?)?];
        let body = &self.world.rapier.bodies[b.handle];
        let at = self.pose(part).w_axis.truncate() / SCENE_RADIUS;
        let speed = g(body.velocity_at_point(v(at))).length();
        Some(speed * self.model.metres * SCENE_RADIUS)
    }

    /// Gives a part a knock: an impulse in newton-seconds. Nothing happens to parts that
    /// cannot move.
    pub fn push(&mut self, part: usize, impulse: Vec3) {
        let Some(Some(b)) = self.world.body_of.get(part).copied() else {
            return;
        };
        if !impulse.is_finite() {
            return;
        }
        let per_metre = 1.0 / (self.model.metres * SCENE_RADIUS);
        let at = self.pose(part).w_axis.truncate() / SCENE_RADIUS;
        let body = &mut self.world.rapier.bodies[self.world.bodies[b].handle];
        body.apply_impulse_at_point(v(impulse * per_metre), v(at), true);
    }

    /// Mass in kilograms of the body a part belongs to.
    pub fn mass(&self, part: usize) -> Option<f32> {
        let b = (*self.world.body_of.get(part)?)?;
        Some(self.world.bodies[b].colliders.iter().map(|c| c.1).sum())
    }

    /// How far the thing that moves about has travelled, in scene units, for a camera that
    /// follows it: the first body that is not held to anything. Zero when there is none.
    pub fn travelled(&self) -> Vec3 {
        self.world
            .bodies
            .iter()
            .find(|b| b.loose)
            .map_or(Vec3::ZERO, |b| {
                let rest = Vec3::from(self.model.spec.parts[b.owner].position);
                self.world.poses[b.owner].w_axis.truncate() - rest
            })
    }
}

/// True when two versions of a model differ only in what [`World::retune`] can change.
fn same_build(a: &Model, b: &Model) -> bool {
    a.ground == b.ground
        && a.moves.len() == b.moves.len()
        && a.moves.iter().zip(&b.moves).all(|(a, b)| {
            let joint = |m: &Move| {
                m.joint
                    .as_ref()
                    .map(|j| (j.kind, j.at, j.axis, j.limits, j.spring.is_some()))
            };
            joint(a) == joint(b)
                && a.is_body() == b.is_body()
                && a.velocity == b.velocity
                && a.joint.as_ref().is_none_or(|j| {
                    // Where it starts matters unless a servo decides it.
                    matches!(j.drive, Drive::Swing(_))
                        || Some(j.start) == b.joint.as_ref().map(|j| j.start)
                })
        })
}

impl World {
    fn new(model: &Model) -> World {
        let unit = SCENE_RADIUS; // scene units in one physics unit
        let parts = &model.spec.parts;
        let n = parts.len();
        let rest: Vec<Mat4> = parts.iter().map(maker::rest).collect();

        // Which parts are bodies, and which body each other part rides on.
        let mut owners: Vec<usize> = Vec::new();
        let mut body_of: Vec<Option<usize>> = vec![None; n];
        for (i, m) in model.moves.iter().enumerate() {
            if m.is_body() && owners.len() < MAX_BODIES {
                body_of[i] = Some(owners.len());
                owners.push(i);
            } else if !m.fixed && m.link.is_none() {
                body_of[i] = m.parent.and_then(|p| body_of[p]);
            }
        }
        let is_owner = |i: usize| body_of[i].is_some_and(|b| owners[b] == i);

        // Bodies joined to each other never collide: find each part's assembly.
        let mut assembly: Vec<usize> = (0..n).collect();
        let mut held = vec![false; n];
        for (i, m) in model.moves.iter().enumerate() {
            let joined = m.joint.is_some() || m.spring.is_some() || !is_owner(i);
            match m.parent {
                Some(p) if joined => {
                    assembly[i] = assembly[p];
                    held[i] = held[p];
                }
                // A joint without a parent hangs from the world; a still part is the world.
                _ => held[i] = m.joint.is_some() || body_of[i].is_none(),
            }
        }

        // Where everything starts: joints turned to their starting angles.
        let mut shift = vec![Mat4::IDENTITY; n];
        for (i, m) in model.moves.iter().enumerate() {
            let base = m.parent.map_or(Mat4::IDENTITY, |p| shift[p]);
            shift[i] = match &m.joint {
                Some(j) if is_owner(i) && j.kind != JointKind::Ball => {
                    base * joint_motion(j, j.start)
                }
                _ => base,
            };
        }
        // Loose things start on the ground, not in it.
        let shapes: Vec<Vec<Vec<Vec3>>> = parts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let m = &model.moves[i];
                if m.link.is_some() || m.ghost {
                    vec![]
                } else {
                    maker::shape_points(p)
                }
            })
            .collect();
        if let Some(ground) = model.ground {
            let mut low = vec![f32::MAX; n];
            for i in 0..n {
                let at = shift[i] * rest[i];
                for p in shapes[i].iter().flatten() {
                    let y = at.transform_point3(*p).y;
                    low[assembly[i]] = low[assembly[i]].min(y);
                }
            }
            for i in 0..n {
                let sunk = ground - low[assembly[i]];
                if !held[i] && sunk > 0.0 && sunk < 1.0e6 {
                    shift[i] = Mat4::from_translation(Vec3::Y * sunk) * shift[i];
                }
            }
        }

        let mut w = rp::PhysicsWorld::new();
        w.integration_parameters.dt = STEP;
        w.integration_parameters.num_solver_iterations = 4;
        w.integration_parameters.warmstart_joints = true;

        let world_body = w.bodies.insert(rp::RigidBodyBuilder::fixed());
        let ground = model.ground.map(|y| {
            w.colliders.insert(
                rp::ColliderBuilder::cuboid(4000.0, 1.0, 4000.0)
                    .translation(v(Vec3::Y * (y / unit - 1.0)))
                    .friction(1.0)
                    .friction_combine_rule(rp::CoefficientCombineRule::Multiply)
                    .restitution(0.0)
                    .restitution_combine_rule(rp::CoefficientCombineRule::Max),
            )
        });

        // Every assembly gets a bit; the last bit is shared once they run out.
        let mut kinds: Vec<usize> = assembly.clone();
        kinds.sort_unstable();
        kinds.dedup();
        let groups = |i: usize| {
            let k = kinds.iter().position(|a| *a == assembly[i]).unwrap_or(0);
            let bit = rp::Group::from_bits_truncate(1 << k.min(30));
            let world = rp::Group::from_bits_truncate(1 << 31);
            let all = rp::Group::ALL;
            rp::InteractionGroups::new(
                bit | world,
                if k < 30 { all & !bit } else { all },
                rp::InteractionTestMode::And,
            )
        };

        // Bodies.
        let mut bodies: Vec<Body> = Vec::new();
        for (b, &owner) in owners.iter().enumerate() {
            let m = &model.moves[owner];
            let (q, p) = parts_of(&(shift[owner] * rest[owner]));
            let speed = m.velocity / (model.metres * unit);
            let handle = w.bodies.insert(
                rp::RigidBodyBuilder::dynamic()
                    .pose(pose(q, p / unit))
                    .linvel(v(speed.clamp_length_max(MAX_SPEED)))
                    .linear_damping(m.drag)
                    .angular_damping(m.drag)
                    .can_sleep(false),
            );
            bodies.push(Body {
                handle,
                owner,
                colliders: vec![],
                joint: None,
                other: world_body,
                lifts: (0..n)
                    .filter(|&i| body_of[i] == Some(b) && model.moves[i].lift.is_some())
                    .collect(),
                rest_length: 0.0,
                loose: !held[owner],
            });
        }

        // Colliders.
        for i in 0..n {
            let m = &model.moves[i];
            let friction = |c: rp::ColliderBuilder| {
                c.friction(m.friction)
                    .friction_combine_rule(rp::CoefficientCombineRule::Multiply)
                    .restitution(m.bounce)
                    .restitution_combine_rule(rp::CoefficientCombineRule::Max)
                    .collision_groups(groups(i))
            };
            match body_of[i] {
                Some(b) => {
                    // The part's place on its body.
                    let on = rest[owners[b]].inverse() * rest[i];
                    let mut hulls = shapes[i].clone();
                    if m.ghost {
                        hulls = maker::shape_points(&parts[i]);
                    }
                    if hulls.len() > 14 {
                        hulls = vec![hulls.concat()];
                    }
                    for pts in hulls {
                        let pts: Vec<Vec3> =
                            pts.iter().map(|p| on.transform_point3(*p) / unit).collect();
                        let Some(c) = hull(&pts) else { continue };
                        let mut c = friction(c).build();
                        if m.ghost {
                            c.set_sensor(true);
                        }
                        let volume = c.volume().max(1e-9);
                        let h = w
                            .colliders
                            .insert_with_parent(c, bodies[b].handle, &mut w.bodies);
                        bodies[b]
                            .colliders
                            .push((h, 0.0, volume * density(model, i)));
                    }
                }
                None if m.link.is_none() && !m.ghost => {
                    // Still things keep their hollows, so a ball can roll in a bowl.
                    let mesh = crate::scene::part_mesh(&parts[i]);
                    if mesh.triangle_count() == 0 || mesh.triangle_count() > 40_000 {
                        continue;
                    }
                    let at = shift[i] * rest[i];
                    let pts: Vec<rp::Vector> = mesh
                        .positions
                        .iter()
                        .map(|p| v(at.transform_point3(Vec3::from(*p)) / unit))
                        .collect();
                    let tris: Vec<[u32; 3]> = mesh
                        .indices
                        .chunks_exact(3)
                        .map(|t| [t[0], t[1], t[2]])
                        .collect();
                    if let Ok(c) = rp::ColliderBuilder::trimesh(pts, tris) {
                        w.colliders.insert(friction(c));
                    }
                }
                None => {}
            }
        }

        // Joints.
        let driven = |i: usize| {
            model.moves.iter().enumerate().any(|(j, m)| {
                assembly[j] == assembly[i]
                    && m.joint.as_ref().is_some_and(|k| k.drive != Drive::Free)
            })
        };
        let handles: Vec<rp::RigidBodyHandle> = bodies.iter().map(|b| b.handle).collect();
        for body in &mut bodies {
            let m = &model.moves[body.owner];
            let parent = m.parent;
            if let Some(b) = parent.and_then(|p| body_of[p]) {
                body.other = handles[b];
            }
            if let (None, Some(p)) = (&m.joint, parent) {
                let a = (shift[body.owner] * rest[body.owner]).w_axis.truncate();
                let b = (shift[p] * rest[p]).w_axis.truncate();
                body.rest_length = (a - b).length() / unit;
            }
            let Some(j) = &m.joint else { continue };
            // Both frames in the modelled pose, so the joint's zero is the modelled place.
            let along = Quat::from_rotation_arc(Vec3::X, j.axis);
            let frame = Mat4::from_rotation_translation(along, j.at);
            let on = |part: Option<usize>| {
                let base = part.map_or(Mat4::IDENTITY, |p| rest[p]);
                let (q, p) = parts_of(&(base.inverse() * frame));
                pose(q, p / unit)
            };
            let other_owner = parent.and_then(|p| body_of[p]).map(|b| owners[b]);
            let mask = match j.kind {
                JointKind::Hinge => rp::JointAxesMask::LOCKED_REVOLUTE_AXES,
                JointKind::Slide => rp::JointAxesMask::LOCKED_PRISMATIC_AXES,
                JointKind::Ball => rp::JointAxesMask::LOCKED_SPHERICAL_AXES,
            };
            let mut joint = rp::GenericJoint::new(mask);
            let frames = (on(other_owner), on(Some(body.owner)));
            joint.set_local_frame1(frames.0);
            joint.set_local_frame2(frames.1);
            joint.set_contacts_enabled(false);
            if let (Some((a, b)), Some(axis)) = (j.limits, joint_axis(j.kind)) {
                let s = if j.kind == JointKind::Slide {
                    unit
                } else {
                    1.0
                };
                joint.set_limits(axis, [a / s, b / s]);
            }
            let by = if driven(body.owner) {
                if other_owner.is_none() {
                    // One anchor each, so that separate machines stay separate.
                    body.other = w.bodies.insert(rp::RigidBodyBuilder::fixed());
                }
                w.multibody_joints
                    .insert(body.other, body.handle, joint, true)
                    .map(Solver::Rigid)
            } else {
                let h = w
                    .impulse_joints
                    .insert(body.other, body.handle, joint, true);
                Some(Solver::Loose(h))
            };
            if let Some(Solver::Rigid(h)) = by {
                if let Some((tree, link)) = w.multibody_joints.get_mut(h) {
                    // These keep their own account of the angle: give it the starting one.
                    let s = if j.kind == JointKind::Slide {
                        unit
                    } else {
                        1.0
                    };
                    if let (Some(l), true) = (tree.link_mut(link), j.kind != JointKind::Ball) {
                        l.joint.apply_displacement(&[j.start / s]);
                    }
                    tree.damping_mut().fill(0.0);
                }
            }
            body.joint = by.map(|by| Held { by, frames });
        }

        // Things drawn overlapping (a bob in front of its scale, a wheel in its arch) would be
        // thrown apart by the first step. Touching is fine: that is how things stand.
        let mut ignored = Ignored::default();
        let movers: Vec<rp::ColliderHandle> = bodies
            .iter()
            .flat_map(|b| b.colliders.iter().map(|c| c.0))
            .collect();
        for &a in &movers {
            let ca = &w.colliders[a];
            for (b, cb) in w.colliders.iter() {
                let same = !ca.collision_groups().test(cb.collision_groups());
                if a == b || same || Some(b) == ground {
                    continue;
                }
                let place = |c: &rp::Collider| {
                    let on = c.position_wrt_parent().copied();
                    match (c.parent(), on) {
                        (Some(p), Some(on)) => *w.bodies[p].position() * on,
                        _ => *c.position(),
                    }
                };
                let near = rapier3d::parry::query::contact(
                    &place(ca),
                    ca.shape(),
                    &place(cb),
                    cb.shape(),
                    0.0,
                );
                if matches!(near, Ok(Some(c)) if c.dist < -OVERLAP) {
                    ignored.0.insert(if a.0 < b.0 { (a, b) } else { (b, a) });
                }
            }
        }
        for pair in &ignored.0 {
            for h in [pair.0, pair.1] {
                if let Some(c) = w.colliders.get_mut(h) {
                    c.set_active_hooks(rp::ActiveHooks::FILTER_CONTACT_PAIRS);
                }
            }
        }

        let watched = model.moves.iter().enumerate().any(|(i, m)| {
            m.lift.is_some()
                || m.push.is_some()
                || (m.spring.is_some() && m.joint.is_none() && is_owner(i))
        });
        let mut world = World {
            rapier: w,
            ignored,
            bodies,
            body_of,
            watched,
            poses: vec![],
        };
        world.retune(model);
        world.place(model, 0.0);
        world
    }

    /// Everything a slider can change without starting again.
    fn retune(&mut self, model: &Model) {
        let physics_per_metre = 1.0 / (model.metres * SCENE_RADIUS);
        // Very small models would fall a thousand times their size in a blink.
        let fall = (model.gravity * physics_per_metre).min(400.0);
        self.rapier.gravity = v(Vec3::new(0.0, -fall, 0.0));
        for (b, body) in self.bodies.iter_mut().enumerate() {
            let own: f32 = body.colliders.iter().map(|c| c.2).sum();
            let extra: f32 = (0..model.moves.len())
                .filter(|&i| self.body_of[i] == Some(b) && i != body.owner)
                .filter_map(|i| model.moves[i].mass)
                .sum();
            let total = match model.moves[body.owner].mass {
                Some(m) => m + extra,
                None => own + extra,
            }
            .clamp(1e-9, 1e9);
            for (h, mass, weight) in &mut body.colliders {
                *mass = total * *weight / own.max(1e-12);
                if let Some(c) = self.rapier.colliders.get_mut(*h) {
                    c.set_mass(*mass);
                }
            }
            if let Some(rb) = self.rapier.bodies.get_mut(body.handle) {
                let drag = model.moves[body.owner].drag;
                rb.set_linear_damping(drag);
                rb.set_angular_damping(drag);
                rb.recompute_mass_properties_from_colliders(&self.rapier.colliders);
            }
        }
    }

    /// One inner step at time `t`.
    fn advance(&mut self, model: &Model, t: f32) {
        let per_metre = 1.0 / (model.metres * SCENE_RADIUS);
        for i in 0..self.bodies.len() {
            let h = self.bodies[i].handle;
            self.rapier.bodies[h].reset_forces(false);
            self.rapier.bodies[h].reset_torques(false);
        }
        for i in 0..self.bodies.len() {
            self.drive(model, i, t);
            self.springs(model, i);
            self.thrust(model, i, per_metre);
            let body = &self.bodies[i];
            for part in (0..model.moves.len()).filter(|&p| self.body_of[p] == Some(i)) {
                let Some(p) = model.moves[part].push else {
                    continue;
                };
                if t >= p.start && t < p.start + p.seconds {
                    let at = self.poses[part].w_axis.truncate() / SCENE_RADIUS;
                    self.rapier.bodies[body.handle].add_force_at_point(
                        v(p.force * per_metre),
                        v(at),
                        true,
                    );
                }
            }
        }
        self.rapier.step_with_events(&self.ignored, &());
        // The speed limits. A machine's joints share one set of speeds, so it slows as one.
        for b in &self.bodies {
            let Some(Held {
                by: Solver::Rigid(h),
                ..
            }) = b.joint
            else {
                continue;
            };
            let rb = &self.rapier.bodies[b.handle];
            let over =
                (g(rb.linvel()).length() / MAX_SPEED).max(g(rb.angvel()).length() / MAX_TURN);
            if over > 1.0 {
                if let Some((tree, _)) = self.rapier.multibody_joints.get_mut(h) {
                    let mut speeds = tree.generalized_velocity_mut();
                    speeds /= over;
                }
            }
        }
        for b in &self.bodies {
            let rb = &mut self.rapier.bodies[b.handle];
            let (lin, ang) = (g(rb.linvel()), g(rb.angvel()));
            if lin.length() > MAX_SPEED {
                rb.set_linvel(v(lin.clamp_length_max(MAX_SPEED)), true);
            }
            if ang.length() > MAX_TURN {
                rb.set_angvel(v(ang.clamp_length_max(MAX_TURN)), true);
            }
        }
    }

    /// Sets the joint's motor for this moment.
    fn drive(&mut self, model: &Model, i: usize, t: f32) {
        let body = &self.bodies[i];
        let (Some(j), Some(held)) = (&model.moves[body.owner].joint, &body.joint) else {
            return;
        };
        let Some(axis) = joint_axis(j.kind) else {
            return;
        };
        let s = if j.kind == JointKind::Slide {
            SCENE_RADIUS
        } else {
            1.0
        };
        let data = match held.by {
            Solver::Loose(h) => self
                .rapier
                .impulse_joints
                .get_mut(h, false)
                .map(|j| &mut j.data),
            Solver::Rigid(h) => self
                .rapier
                .multibody_joints
                .get_mut(h)
                .and_then(|(tree, link)| tree.link_mut(link))
                .map(|l| &mut l.joint.data),
        };
        let Some(joint) = data else {
            return;
        };
        match j.drive {
            Drive::Free => {}
            Drive::Speed(speed) => {
                let speed = (speed / s).clamp(-MAX_TURN, MAX_TURN);
                joint.set_motor_velocity(axis, speed, 400.0);
            }
            Drive::Swing(w) => {
                let next = t + STEP;
                // A stiff, critically damped servo: 60 rad/s, solved implicitly.
                joint.set_motor(axis, w.at(next) / s, w.rate(next) / s, 2.0e5, 1.2e3);
            }
        }
    }

    /// Springs are worked out here rather than by the solver, whose springs lose energy.
    fn springs(&mut self, model: &Model, i: usize) {
        let body = &self.bodies[i];
        let m = &model.moves[body.owner];
        let me = &self.rapier.bodies[body.handle];
        let it = &self.rapier.bodies[body.other];
        // Stiffer than this and one step would overshoot.
        let soft = |k: f32, c: f32, mass: f32| {
            let top = mass * (0.5 / STEP) * (0.5 / STEP);
            (k.min(top), c.min(mass * 0.5 / STEP))
        };
        let (force, torque, at) = match (&m.joint, m.spring) {
            (Some(j), _) => {
                let Some((k, c)) = j.spring else { return };
                let Some(held) = &body.joint else { return };
                let f1 = *it.position() * held.frames.0;
                let f2 = *me.position() * held.frames.1;
                let axis = gq(f1.rotation) * Vec3::X;
                if j.kind == JointKind::Slide {
                    let (k, c) = soft(k, c, me.mass());
                    let p = g(f2.translation);
                    let x = (p - g(f1.translation)).dot(axis);
                    let at = v(p);
                    let rate = g(me.velocity_at_point(at) - it.velocity_at_point(at)).dot(axis);
                    (axis * (-k * x - c * rate), Vec3::ZERO, p)
                } else {
                    let q = gq(f1.rotation).inverse() * gq(f2.rotation);
                    let angle = 2.0 * q.x.atan2(q.w);
                    let pi = std::f32::consts::PI;
                    let angle = (angle + pi).rem_euclid(2.0 * pi) - pi;
                    let rate = (g(me.angvel()) - g(it.angvel())).dot(axis);
                    // Newton metres here, but torques are in kg·(physics unit)²/s².
                    let scale = 1.0 / (model.metres * SCENE_RADIUS).powi(2);
                    let arm = (g(me.center_of_mass()) - g(f1.translation)).length();
                    let inertia = me.mass() * (arm * arm + 1e-4);
                    let (k, c) = soft(k * scale, c * scale, inertia);
                    (Vec3::ZERO, axis * (-k * angle - c * rate), Vec3::ZERO)
                }
            }
            (None, Some((k, c))) => {
                let Some(p) = m.parent else { return };
                let (k, c) = soft(k, c, me.mass());
                let a = self.poses[body.owner].w_axis.truncate() / SCENE_RADIUS;
                let b = self.poses[p].w_axis.truncate() / SCENE_RADIUS;
                let dir = (a - b).normalize_or_zero();
                let rate = g(me.velocity_at_point(v(a)) - it.velocity_at_point(v(b))).dot(dir);
                let x = (a - b).length() - body.rest_length;
                let force = dir * (-k * x - c * rate);
                let other = body.other;
                let bodies = &mut self.rapier.bodies;
                bodies[body.handle].add_force_at_point(v(force), v(a), true);
                bodies[other].add_force_at_point(v(-force), v(b), true);
                // This step's place, for the springs that hang from this one.
                return;
            }
            (None, None) => return,
        };
        let other = body.other;
        let bodies = &mut self.rapier.bodies;
        let me = &mut bodies[body.handle];
        if force != Vec3::ZERO {
            me.add_force_at_point(v(force), v(at), true);
        }
        me.add_torque(v(torque), true);
        let it = &mut bodies[other];
        if it.is_dynamic() {
            if force != Vec3::ZERO {
                it.add_force_at_point(v(-force), v(at), true);
            }
            it.add_torque(v(-torque), true);
        }
    }

    /// Thrust, shared out by the stabiliser when there is one.
    fn thrust(&mut self, model: &Model, i: usize, per_metre: f32) {
        let body = &self.bodies[i];
        if body.lifts.is_empty() && model.moves[body.owner].steady.is_none() {
            return;
        }
        let rest_turn = |part: usize| parts_of(&maker::rest(&model.spec.parts[part])).0;
        let rb = &self.rapier.bodies[body.handle];
        let turn = gq(*rb.rotation()) * rest_turn(body.owner).inverse();
        let com = g(rb.center_of_mass());
        let mut jets: Vec<(Vec3, Vec3, f32)> = body
            .lifts
            .iter()
            .map(|&p| {
                let m = &model.moves[p];
                (
                    self.poses[p].w_axis.truncate() / SCENE_RADIUS,
                    turn * m.up,
                    m.lift.unwrap_or(0.0) * per_metre,
                )
            })
            .collect();
        let mut torque = Vec3::ZERO;
        if let Some(hold) = model.moves[body.owner].steady {
            // A flight controller: turn towards the wanted attitude, without overshooting.
            let want = Quat::from_rotation_y(hold.y)
                * Quat::from_rotation_x(hold.x)
                * Quat::from_rotation_z(hold.z);
            let off = want * turn.inverse();
            let off = if off.w < 0.0 { -off } else { off };
            let error = Vec3::new(off.x, off.y, off.z) * 2.0;
            let wish = (error * 36.0 - g(rb.angvel()) * 10.0).clamp_length_max(60.0);
            let inertia = rb.mass_properties().effective_angular_inertia();
            // What the thrusts already do when the weight is off-centre is taken off first,
            // or it would settle at a lean.
            let already: Vec3 = jets
                .iter()
                .map(|(p, up, f)| (*p - com).cross(*up * *f))
                .sum();
            let wanted = g(inertia * v(wish)) - already;
            // Real drones lean by spinning some rotors faster: find the change in each
            // thrust that gives the wanted turn (least squares, two axes).
            let arms: Vec<Vec3> = jets
                .iter()
                .map(|(p, up, _)| (*p - com).cross(*up))
                .collect();
            let up = turn * Vec3::Y;
            let ex = up.any_orthonormal_vector();
            let ey = up.cross(ex);
            let (mut a, mut b, mut d) = (0.0, 0.0, 0.0);
            for r in &arms {
                let (x, y) = (r.dot(ex), r.dot(ey));
                a += x * x;
                b += x * y;
                d += y * y;
            }
            let det = a * d - b * b;
            if jets.len() >= 3 && det > 1e-9 && jets.iter().any(|j| j.2 > 0.0) {
                let (wx, wy) = (wanted.dot(ex), wanted.dot(ey));
                let sx = (d * wx - b * wy) / det;
                let sy = (a * wy - b * wx) / det;
                for (jet, r) in jets.iter_mut().zip(&arms) {
                    let most = jet.2 * 2.0;
                    // Leaning wastes some lift, so it is made up, as real controllers do.
                    let lean = up.y.clamp(0.5, 1.0);
                    let more = r.dot(ex) * sx + r.dot(ey) * sy;
                    jet.2 = (jet.2 / lean + more).clamp(0.0, most);
                }
                // Heading comes from the rotors' own drag, which is not modelled.
                torque = up * wanted.dot(up);
            } else {
                torque = wanted;
            }
        }
        let rb = &mut self.rapier.bodies[body.handle];
        for (at, up, force) in jets {
            rb.add_force_at_point(v(up * force), v(at), true);
        }
        rb.add_torque(v(torque), true);
    }

    fn is_sane(&self) -> bool {
        self.bodies.iter().all(|b| {
            let rb = &self.rapier.bodies[b.handle];
            let p = g(rb.translation());
            p.is_finite()
                && p.length() < MAX_AWAY
                && gq(*rb.rotation()).is_finite()
                && g(rb.linvel()).is_finite()
                && g(rb.angvel()).is_finite()
        })
    }

    /// Works out every part's place at time `t`.
    fn place(&mut self, model: &Model, t: f32) {
        let parts = &model.spec.parts;
        let mut poses: Vec<Mat4> = Vec::with_capacity(parts.len());
        for (i, part) in parts.iter().enumerate() {
            let m = &model.moves[i];
            let rest = maker::rest(part);
            if let Some((a, b)) = m.link {
                poses.push(match (poses.get(a), poses.get(b)) {
                    (Some(a), Some(b)) => {
                        stretched(parts, m, a.w_axis.truncate(), b.w_axis.truncate())
                    }
                    _ => rest,
                });
                continue;
            }
            let own = self.body_of[i].filter(|&b| self.bodies[b].owner == i);
            let mut at = match (own, m.parent) {
                (Some(b), _) => {
                    let p = self.rapier.bodies[self.bodies[b].handle].position();
                    Mat4::from_rotation_translation(gq(p.rotation), g(p.translation) * SCENE_RADIUS)
                }
                (None, Some(p)) => poses[p] * maker::rest(&parts[p]).inverse() * rest,
                (None, None) => rest,
            };
            if let Some(show) = &m.show {
                if let Some((axis, pivot, rate)) = show.spin {
                    let turn = Mat4::from_translation(pivot)
                        * Mat4::from_axis_angle(axis, rate * t)
                        * Mat4::from_translation(-pivot);
                    at = at * rest.inverse() * turn * rest;
                }
                if let Some(w) = show.pulse {
                    at *= Mat4::from_scale(Vec3::splat(1.0 + w.at(t)));
                }
            }
            poses.push(at);
        }
        self.poses = poses;
    }
}

/// Where a link sits when its two ends are at `a` and `b`: stretched along its length.
fn stretched(parts: &[crate::spec::PartSpec], m: &Move, a: Vec3, b: Vec3) -> Mat4 {
    let rest = |i: usize| Vec3::from(parts[i].position);
    let length = m
        .link
        .map_or(1.0, |(i, j)| (rest(j) - rest(i)).length())
        .max(1e-3);
    let span = b - a;
    let now = span.length().max(1e-3);
    Mat4::from_scale_rotation_translation(
        Vec3::new(1.0, now / length, 1.0),
        Quat::from_rotation_arc(Vec3::Y, span.normalize_or(Vec3::Y)),
        (a + b) * 0.5,
    )
}

fn joint_axis(kind: JointKind) -> Option<rp::JointAxis> {
    match kind {
        JointKind::Hinge => Some(rp::JointAxis::AngX),
        JointKind::Slide => Some(rp::JointAxis::LinX),
        JointKind::Ball => None,
    }
}

/// The weight each part's volume counts for: kilograms per cubic physics unit.
fn density(model: &Model, part: usize) -> f32 {
    model.moves[part].density * (model.metres * SCENE_RADIUS).powi(3)
}

/// The points that matter for the outline: the furthest one each way, looking all round every
/// axis (so wheels stay round) and close to it (so flat ends stay flat). A smooth shape has
/// a thousand points, and the solver would walk through them all on every step.
fn outline(points: &[Vec3]) -> Vec<Vec3> {
    if points.len() <= 64 {
        return points.to_vec();
    }
    let mut keep = HashSet::new();
    for (a, b, c) in [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::Z, Vec3::X, Vec3::Y),
    ] {
        for (count, along) in [(24, 0.15), (24, -0.15), (8, 12.0), (8, -12.0)] {
            for i in 0..count {
                let (sn, cs) = (i as f32 / count as f32 * std::f32::consts::TAU).sin_cos();
                let dir = b * cs + c * sn + a * along;
                let far = (0..points.len())
                    .max_by(|&i, &j| points[i].dot(dir).total_cmp(&points[j].dot(dir)));
                keep.extend(far);
            }
        }
    }
    let mut keep: Vec<usize> = keep.into_iter().collect();
    keep.sort_unstable(); // the same order every time, so every run is the same
    keep.into_iter().map(|i| points[i]).collect()
}

/// A convex outline round some points; a thin box round them when they are too flat.
fn hull(points: &[Vec3]) -> Option<rp::ColliderBuilder> {
    let bounds = Aabb::from_points(points.iter().copied());
    if points.len() < 4 || !bounds.radius().is_finite() || bounds.radius() <= 0.0 {
        return None;
    }
    let half = (bounds.max - bounds.min) * 0.5;
    // A ball stays a perfect ball, so it rolls.
    let c = bounds.center();
    let r = half.x;
    let round = (half - Vec3::splat(r)).abs().max_element() < r * 0.02
        && points.iter().all(|p| (p.distance(c) - r).abs() < r * 0.02);
    if round {
        return Some(rp::ColliderBuilder::ball(r).translation(v(c)));
    }
    let thick = half.min_element() > half.max_element() * 1e-3;
    if thick {
        let pts: Vec<rp::Vector> = outline(points).iter().map(|p| v(*p)).collect();
        if let Some(h) = rp::ColliderBuilder::convex_hull(&pts) {
            return Some(h);
        }
    }
    let half = half.max(Vec3::splat(half.max_element() * 2e-3));
    Some(rp::ColliderBuilder::cuboid(half.x, half.y, half.z).translation(v(c)))
}

#[cfg(test)]
mod tests;
