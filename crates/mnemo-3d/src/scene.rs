//! A renderable, explodable scene built from an Assembly Spec or an imported glTF.

use glam::{Mat4, Vec3};

use crate::mesh::{self, Mesh};
use crate::pick::{ray_mesh, Aabb, Ray};
use crate::spec::{AssemblySpec, Shape};

#[derive(Debug, Clone)]
pub struct ScenePart {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Mesh in the part's local space.
    pub mesh: Mesh,
    /// Cached bounds of `mesh` (local space).
    pub bounds: Aabb,
    /// Local-to-world matrix when the assembly is fully assembled.
    pub rest: Mat4,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub finish: crate::spec::Finish,
    /// Unit direction the part travels when exploded.
    pub explode_dir: Vec3,
    /// Multiplier on the travel distance (0 = the part stays put).
    pub explode_scale: f32,
    pub stage: u32,
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub name: String,
    pub parts: Vec<ScenePart>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickHit {
    pub index: usize,
    pub distance: f32,
}

/// Fraction of the explode range spent staggering stages (0 = all parts move together).
const STAGGER: f32 = 0.5;

/// Builds the mesh for one spec shape, in its own local space.
pub fn build_shape(shape: &Shape) -> Mesh {
    match shape {
        Shape::Box { size } => mesh::box_mesh(*size),
        Shape::RoundedBox { size, radius } => mesh::rounded_box_mesh(*size, *radius),
        Shape::Cylinder {
            radius,
            height,
            segments,
        } => mesh::cylinder_mesh(*radius, *height, *segments),
        Shape::Sphere { radius } => mesh::sphere_mesh(*radius, 16, 32),
        Shape::Lathe { profile, segments } => mesh::lathe_mesh(profile, *segments, 30.0),
        Shape::Extrude {
            outline,
            holes,
            height,
        } => mesh::extrude_mesh(outline, holes, *height),
        Shape::Tube {
            path,
            radius,
            sides,
            closed,
        } => {
            let pts: Vec<Vec3> = path.iter().map(|p| Vec3::from(*p)).collect();
            mesh::tube_mesh(&pts, *radius, *sides, *closed)
        }
        Shape::Torus {
            major_radius,
            minor_radius,
        } => mesh::torus_mesh(*major_radius, *minor_radius),
        Shape::Gear {
            teeth,
            root_radius,
            tip_radius,
            thickness,
            bore_radius,
        } => mesh::gear_mesh(*teeth, *root_radius, *tip_radius, *thickness, *bore_radius),
    }
}

impl Scene {
    pub fn from_spec(spec: &AssemblySpec) -> Scene {
        let mut parts: Vec<ScenePart> = spec
            .parts
            .iter()
            .map(|p| {
                let mut mesh = p.shape.as_ref().map(build_shape).unwrap_or_default();
                for sub in &p.shapes {
                    mesh.append(
                        &build_shape(&sub.shape),
                        mesh::transform(sub.position, sub.rotation_deg),
                        sub.color,
                    );
                }
                ScenePart {
                    bounds: mesh.aabb(),
                    id: p.id.clone(),
                    name: p.name.clone(),
                    description: p.description.clone(),
                    mesh,
                    rest: mesh::transform(p.position, p.rotation_deg),
                    color: p.color,
                    metallic: p.material.metallic,
                    roughness: p.material.roughness,
                    finish: p.material.finish,
                    explode_dir: Vec3::from(p.explode.dir).normalize_or_zero(),
                    explode_scale: p.explode.scale,
                    stage: p.explode.stage,
                }
            })
            .collect();
        fill_missing_explode_dirs(&mut parts);
        Scene {
            name: spec.name.clone(),
            parts,
        }
    }

    pub fn max_stage(&self) -> u32 {
        self.parts.iter().map(|p| p.stage).max().unwrap_or(0)
    }

    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    /// Bounds of the assembled (t = 0) model.
    pub fn bounds(&self) -> Aabb {
        self.bounds_at(0.0, 0.0)
    }

    /// Bounds with every part at explode amount `t`.
    pub fn bounds_at(&self, t: f32, distance: f32) -> Aabb {
        (0..self.parts.len())
            .map(|i| {
                self.parts[i]
                    .bounds
                    .transformed(self.part_matrix(i, t, distance))
            })
            .fold(Aabb::EMPTY, |a, b| a.union(&b))
    }

    /// A good default for how far parts travel at t = 1 (before each part's own scale).
    pub fn default_explode_distance(&self) -> f32 {
        self.bounds().radius() * 0.9
    }

    /// Eased, stage-staggered explosion progress for one part, in 0..=1.
    pub fn part_progress(&self, index: usize, t: f32) -> f32 {
        let max = self.max_stage();
        let stage = self.parts[index].stage.min(max);
        let (stagger, start) = if max == 0 {
            (0.0, 0.0)
        } else {
            (STAGGER, STAGGER * stage as f32 / max as f32)
        };
        let local = ((t.clamp(0.0, 1.0) - start) / (1.0 - stagger)).clamp(0.0, 1.0);
        local * local * (3.0 - 2.0 * local) // smoothstep
    }

    pub fn part_offset(&self, index: usize, t: f32, distance: f32) -> Vec3 {
        let p = &self.parts[index];
        p.explode_dir * distance * p.explode_scale * self.part_progress(index, t)
    }

    /// Local-to-world matrix of a part at explode amount `t`.
    pub fn part_matrix(&self, index: usize, t: f32, distance: f32) -> Mat4 {
        Mat4::from_translation(self.part_offset(index, t, distance)) * self.parts[index].rest
    }

    /// Nearest part under `ray` at explode amount `t`.
    pub fn pick(&self, ray: &Ray, t: f32, distance: f32) -> Option<PickHit> {
        let mut best: Option<PickHit> = None;
        for (index, part) in self.parts.iter().enumerate() {
            let world = self.part_matrix(index, t, distance);
            // Cheap reject with the world-space box before testing triangles.
            let Some(box_t) = part.bounds.transformed(world).intersect(ray) else {
                continue;
            };
            if best.is_some_and(|b| box_t > b.distance) {
                continue;
            }
            let local_ray = ray.transformed(world.inverse());
            if let Some(local_t) = ray_mesh(&local_ray, &part.mesh) {
                // The local ray direction is not unit length, but t is in the same parametrization.
                if best.is_none_or(|b| local_t < b.distance) {
                    best = Some(PickHit {
                        index,
                        distance: local_t,
                    });
                }
            }
        }
        best
    }
}

/// Parts without an explicit direction move away from the model centre.
fn fill_missing_explode_dirs(parts: &mut [ScenePart]) {
    let centres: Vec<Vec3> = parts
        .iter()
        .map(|p| p.bounds.transformed(p.rest).center())
        .collect();
    if centres.is_empty() {
        return;
    }
    let model_centre = centres.iter().copied().sum::<Vec3>() / centres.len() as f32;
    for (p, c) in parts.iter_mut().zip(centres) {
        if p.explode_dir.length_squared() < 0.5 {
            let away = (c - model_centre).normalize_or_zero();
            p.explode_dir = if away == Vec3::ZERO { Vec3::Y } else { away };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{ExplodeSpec, PartSpec};

    fn boxed(id: &str, pos: [f32; 3], dir: [f32; 3], stage: u32) -> PartSpec {
        PartSpec {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            shape: Some(Shape::Box { size: [1.0; 3] }),
            position: pos,
            rotation_deg: [0.0; 3],
            color: [0.5; 3],
            shapes: vec![],
            material: Default::default(),
            explode: ExplodeSpec {
                dir,
                stage,
                scale: 1.0,
            },
        }
    }

    fn two_part_scene() -> Scene {
        Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![
                boxed("a", [0.0; 3], [0.0, 1.0, 0.0], 0),
                boxed("b", [0.0, 0.0, 3.0], [0.0, 0.0, 1.0], 1),
            ],
        })
    }

    #[test]
    fn explode_progress_is_monotonic_and_bounded() {
        let s = two_part_scene();
        for i in 0..2 {
            let mut last = -1.0;
            for k in 0..=100 {
                let p = s.part_progress(i, k as f32 / 100.0);
                assert!((0.0..=1.0).contains(&p));
                assert!(p >= last - 1e-6, "not monotonic");
                last = p;
            }
            assert_eq!(s.part_progress(i, 0.0), 0.0);
            assert!((s.part_progress(i, 1.0) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn later_stages_start_later() {
        let s = two_part_scene();
        let t = 0.25;
        assert!(s.part_progress(0, t) > 0.0);
        assert_eq!(s.part_progress(1, t), 0.0);
    }

    #[test]
    fn assembled_state_is_exact() {
        let s = two_part_scene();
        for i in 0..2 {
            assert_eq!(s.part_matrix(i, 0.0, 10.0), s.parts[i].rest);
        }
    }

    #[test]
    fn zero_scale_parts_stay_put_and_bounds_grow_when_exploded() {
        let mut spec = AssemblySpec {
            name: "t".into(),
            parts: vec![
                boxed("fixed", [0.0; 3], [0.0, 1.0, 0.0], 0),
                boxed("moving", [0.0, 2.0, 0.0], [0.0, 1.0, 0.0], 0),
            ],
        };
        spec.parts[0].explode.scale = 0.0;
        let s = Scene::from_spec(&spec);
        assert_eq!(s.part_matrix(0, 1.0, 10.0), s.parts[0].rest);
        assert!(s.bounds_at(1.0, 10.0).max.y > s.bounds().max.y + 9.0);
    }

    #[test]
    fn missing_direction_points_away_from_centre() {
        let s = Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![
                boxed("l", [-2.0, 0.0, 0.0], [0.0; 3], 0),
                boxed("r", [2.0, 0.0, 0.0], [0.0; 3], 0),
            ],
        });
        assert!(s.parts[0].explode_dir.x < -0.9);
        assert!(s.parts[1].explode_dir.x > 0.9);
    }

    #[test]
    fn picking_hits_nearest_part_and_follows_explosion() {
        let s = two_part_scene();
        // Looking down -Z at x=0,y=0 from far away: part b (z=3) is in front of part a (z=0).
        let ray = Ray {
            origin: Vec3::new(0.0, 0.0, 10.0),
            dir: -Vec3::Z,
        };
        assert_eq!(s.pick(&ray, 0.0, 5.0).unwrap().index, 1);
        // Fully exploded: b moved to z = 3 + 5, a moved up by 5 in Y, so the ray now hits only b.
        assert_eq!(s.pick(&ray, 1.0, 5.0).unwrap().index, 1);
        // A ray through where `a` ended up (y = 5) hits `a`, not `b`.
        let ray_a = Ray {
            origin: Vec3::new(0.0, 5.0, 10.0),
            dir: -Vec3::Z,
        };
        assert_eq!(s.pick(&ray_a, 1.0, 5.0).unwrap().index, 0);
        assert!(s.pick(&ray_a, 0.0, 5.0).is_none());
    }
}
