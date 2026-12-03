//! Assembly Spec: the constrained JSON the AI writes to describe a model (PLAN.md §8.1).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_PARTS: usize = 2000;
pub const MAX_SUBSHAPES: usize = 256;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblySpec {
    pub name: String,
    pub parts: Vec<PartSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Single shape at the part origin (shortcut for simple parts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// Shapes merged into this part (journals, ribs, bolts, ...), each placed in the part's
    /// local space with an optional colour. A part needs `shape`, `shapes`, or both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<SubShape>,
    #[serde(default)]
    pub position: [f32; 3],
    /// Euler rotation in degrees, applied X then Y then Z.
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_color")]
    pub color: [f32; 3],
    #[serde(default)]
    pub material: Material,
    #[serde(default)]
    pub explode: ExplodeSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubShape {
    pub shape: Shape,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// 0 = paint/plastic/rubber, 1 = bare metal.
    #[serde(default)]
    pub metallic: f32,
    /// 0 = mirror, 1 = fully matte.
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Surface texture the renderer adds procedurally (no image textures needed).
    #[serde(default)]
    pub finish: Finish,
}

/// Procedural surface finish, so large surfaces do not look like flat plastic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    /// Perfectly smooth (paint, polished metal, glass).
    #[default]
    Smooth,
    /// Sand-cast metal: fine, even grain.
    Cast,
    /// Brushed or turned metal: fine streaks.
    Brushed,
    /// Wrinkle/crinkle paint, as on valve covers.
    Wrinkle,
    /// Moulded plastic or rubber: very soft texture.
    Moulded,
}

impl Finish {
    pub fn code(self) -> f32 {
        match self {
            Finish::Smooth => 0.0,
            Finish::Cast => 1.0,
            Finish::Brushed => 2.0,
            Finish::Wrinkle => 3.0,
            Finish::Moulded => 4.0,
        }
    }
}

impl Default for Material {
    fn default() -> Self {
        Self {
            metallic: 0.0,
            roughness: default_roughness(),
            finish: Finish::Smooth,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExplodeSpec {
    /// Direction the part moves when the assembly is pulled apart (any length; normalized later).
    /// All zeros = move away from the model centre.
    #[serde(default)]
    pub dir: [f32; 3],
    /// Assembly stage. Stage 0 separates first.
    #[serde(default)]
    pub stage: u32,
    /// How far this part travels relative to the others. 0 keeps it in place.
    #[serde(default = "one")]
    pub scale: f32,
}

impl Default for ExplodeSpec {
    fn default() -> Self {
        Self {
            dir: [0.0; 3],
            stage: 0,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    Box {
        size: [f32; 3],
    },
    /// Box with rounded vertical edges and bevelled rims.
    RoundedBox {
        size: [f32; 3],
        radius: f32,
    },
    /// Along Y, centred.
    Cylinder {
        radius: f32,
        height: f32,
        #[serde(default = "default_segments")]
        segments: u32,
    },
    Sphere {
        radius: f32,
    },
    /// Revolve a (radius, y) profile around Y. Walk the profile with the material on the left.
    Lathe {
        profile: Vec<[f32; 2]>,
        #[serde(default = "default_lathe_segments")]
        segments: u32,
    },
    /// Extrude an outline in the XZ plane along Y (centred), optionally with holes.
    Extrude {
        outline: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f32; 2]>>,
        height: f32,
    },
    /// Circular tube swept along a 3D path (springs, pipes, belts).
    Tube {
        path: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default = "default_sides")]
        sides: u32,
        #[serde(default)]
        closed: bool,
    },
    Torus {
        major_radius: f32,
        minor_radius: f32,
    },
    /// Spur gear / sprocket in the XZ plane, thickness along Y.
    Gear {
        teeth: u32,
        root_radius: f32,
        tip_radius: f32,
        thickness: f32,
        #[serde(default)]
        bore_radius: f32,
    },
}

fn default_color() -> [f32; 3] {
    [0.7, 0.7, 0.75]
}
fn default_roughness() -> f32 {
    0.6
}
fn default_segments() -> u32 {
    32
}
fn default_lathe_segments() -> u32 {
    48
}
fn default_sides() -> u32 {
    12
}
fn one() -> f32 {
    1.0
}

#[derive(Debug, Error, PartialEq)]
pub enum SpecError {
    #[error("spec has no parts")]
    Empty,
    #[error("too many parts ({0}, max {MAX_PARTS})")]
    TooManyParts(usize),
    #[error("duplicate part id `{0}`")]
    DuplicateId(String),
    #[error("part `{0}` has an empty name")]
    EmptyName(String),
    #[error("part `{0}`: {1}")]
    BadValue(String, &'static str),
}

fn finite3(a: &[f32; 3]) -> bool {
    a.iter().all(|v| v.is_finite())
}

fn size_ok(v: f32) -> bool {
    v.is_finite() && v > 0.0 && v < 1.0e4
}

impl Shape {
    /// Checks a single shape. Returns a short reason on failure.
    pub fn check(&self) -> Result<(), &'static str> {
        match self {
            Shape::Box { size } => size
                .iter()
                .all(|&s| size_ok(s))
                .then_some(())
                .ok_or("box size must be positive"),
            Shape::RoundedBox { size, radius } => {
                if !size.iter().all(|&s| size_ok(s)) {
                    return Err("box size must be positive");
                }
                (radius.is_finite() && *radius >= 0.0)
                    .then_some(())
                    .ok_or("radius must be >= 0")
            }
            Shape::Cylinder {
                radius,
                height,
                segments,
            } => {
                if !size_ok(*radius) || !size_ok(*height) {
                    return Err("cylinder size must be positive");
                }
                (3..=256)
                    .contains(segments)
                    .then_some(())
                    .ok_or("segments must be 3..=256")
            }
            Shape::Sphere { radius } => size_ok(*radius)
                .then_some(())
                .ok_or("sphere radius must be positive"),
            Shape::Lathe { profile, segments } => {
                if !(2..=1024).contains(&profile.len()) {
                    return Err("lathe profile needs 2..=1024 points");
                }
                if !profile
                    .iter()
                    .all(|p| p[0].is_finite() && p[1].is_finite() && p[0] >= 0.0 && p[0] < 1e4)
                {
                    return Err("lathe profile radii must be finite and >= 0");
                }
                (3..=256)
                    .contains(segments)
                    .then_some(())
                    .ok_or("segments must be 3..=256")
            }
            Shape::Extrude {
                outline,
                holes,
                height,
            } => {
                if !(3..=4096).contains(&outline.len()) || holes.len() > 64 {
                    return Err("extrude needs 3..=4096 outline points and at most 64 holes");
                }
                let ok =
                    |pts: &Vec<[f32; 2]>| pts.iter().all(|p| p[0].is_finite() && p[1].is_finite());
                if !ok(outline)
                    || !holes
                        .iter()
                        .all(|h| h.len() >= 3 && h.len() <= 4096 && ok(h))
                {
                    return Err("extrude points must be finite; holes need 3..=4096 points");
                }
                size_ok(*height)
                    .then_some(())
                    .ok_or("extrude height must be positive")
            }
            Shape::Tube {
                path,
                radius,
                sides,
                ..
            } => {
                if !(2..=8192).contains(&path.len()) || !path.iter().all(finite3) {
                    return Err("tube path needs 2..=8192 finite points");
                }
                if !size_ok(*radius) || !(3..=64).contains(sides) {
                    return Err("tube radius must be positive and sides 3..=64");
                }
                Ok(())
            }
            Shape::Torus {
                major_radius,
                minor_radius,
            } => (size_ok(*major_radius) && size_ok(*minor_radius))
                .then_some(())
                .ok_or("torus radii must be positive"),
            Shape::Gear {
                teeth,
                root_radius,
                tip_radius,
                thickness,
                bore_radius,
            } => {
                if !(3..=512).contains(teeth) {
                    return Err("gear teeth must be 3..=512");
                }
                if !size_ok(*root_radius)
                    || !size_ok(*thickness)
                    || !(tip_radius > root_radius && tip_radius.is_finite())
                {
                    return Err("gear needs 0 < root_radius < tip_radius and positive thickness");
                }
                (bore_radius.is_finite() && *bore_radius >= 0.0 && bore_radius < root_radius)
                    .then_some(())
                    .ok_or("gear bore must be smaller than the root radius")
            }
        }
    }
}

impl AssemblySpec {
    pub fn from_json(json: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let spec: AssemblySpec = serde_json::from_str(json)?;
        spec.validate()?;
        Ok(spec)
    }

    /// Checks everything a mesh builder or the renderer would otherwise choke on.
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.parts.is_empty() {
            return Err(SpecError::Empty);
        }
        if self.parts.len() > MAX_PARTS {
            return Err(SpecError::TooManyParts(self.parts.len()));
        }
        let mut seen = HashSet::new();
        for p in &self.parts {
            let bad = |why: &'static str| SpecError::BadValue(p.id.clone(), why);
            if !seen.insert(p.id.as_str()) {
                return Err(SpecError::DuplicateId(p.id.clone()));
            }
            if p.name.trim().is_empty() {
                return Err(SpecError::EmptyName(p.id.clone()));
            }
            if !finite3(&p.position) || !finite3(&p.rotation_deg) || !finite3(&p.explode.dir) {
                return Err(bad("non-finite number"));
            }
            let colour_ok = |c: &[f32; 3]| finite3(c) && c.iter().all(|v| (0.0..=1.0).contains(v));
            if !colour_ok(&p.color) {
                return Err(bad("color must be 0..=1"));
            }
            let m = p.material;
            if !(0.0..=1.0).contains(&m.metallic) || !(0.0..=1.0).contains(&m.roughness) {
                return Err(bad("metallic and roughness must be 0..=1"));
            }
            if !(p.explode.scale.is_finite() && (0.0..=10.0).contains(&p.explode.scale)) {
                return Err(bad("explode scale must be 0..=10"));
            }
            if p.shape.is_none() && p.shapes.is_empty() {
                return Err(bad("part has no shape"));
            }
            if let Some(shape) = &p.shape {
                shape.check().map_err(bad)?;
            }
            if p.shapes.len() > MAX_SUBSHAPES {
                return Err(bad("too many shapes"));
            }
            for s in &p.shapes {
                s.shape.check().map_err(bad)?;
                if !finite3(&s.position)
                    || !finite3(&s.rotation_deg)
                    || !s.color.as_ref().is_none_or(colour_ok)
                {
                    return Err(bad("shape has a bad position, rotation or colour"));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str) -> PartSpec {
        PartSpec {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            shape: Some(Shape::Box {
                size: [1.0, 1.0, 1.0],
            }),
            shapes: vec![],
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: default_color(),
            material: Material::default(),
            explode: ExplodeSpec::default(),
        }
    }

    fn spec(parts: Vec<PartSpec>) -> AssemblySpec {
        AssemblySpec {
            name: "x".into(),
            parts,
        }
    }

    #[test]
    fn rejects_empty_and_duplicate() {
        assert_eq!(spec(vec![]).validate(), Err(SpecError::Empty));
        assert_eq!(
            spec(vec![part("a"), part("a")]).validate(),
            Err(SpecError::DuplicateId("a".into()))
        );
    }

    #[test]
    fn rejects_nan_and_zero_size() {
        let mut p = part("a");
        p.position = [f32::NAN, 0.0, 0.0];
        assert!(spec(vec![p]).validate().is_err());
        let mut p = part("b");
        p.shape = Some(Shape::Box {
            size: [1.0, 0.0, 1.0],
        });
        assert!(spec(vec![p]).validate().is_err());
    }

    #[test]
    fn rejects_bad_new_shapes() {
        let bad_shapes = [
            Shape::Lathe {
                profile: vec![[0.0, 0.0]],
                segments: 32,
            },
            Shape::Lathe {
                profile: vec![[-1.0, 0.0], [1.0, 1.0]],
                segments: 32,
            },
            Shape::Extrude {
                outline: vec![[0.0, 0.0], [1.0, 0.0]],
                holes: vec![],
                height: 1.0,
            },
            Shape::Tube {
                path: vec![[0.0; 3]],
                radius: 1.0,
                sides: 8,
                closed: false,
            },
            Shape::Gear {
                teeth: 20,
                root_radius: 2.0,
                tip_radius: 1.0,
                thickness: 1.0,
                bore_radius: 0.0,
            },
            Shape::Gear {
                teeth: 20,
                root_radius: 2.0,
                tip_radius: 3.0,
                thickness: 1.0,
                bore_radius: 2.5,
            },
        ];
        for s in bad_shapes {
            let mut p = part("a");
            p.shape = Some(s.clone());
            assert!(spec(vec![p]).validate().is_err(), "accepted {s:?}");
        }
        let mut p = part("a");
        p.shapes.push(SubShape {
            shape: Shape::Sphere { radius: -1.0 },
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
        });
        assert!(spec(vec![p]).validate().is_err());
        let mut p = part("a");
        p.shape = None;
        assert!(
            spec(vec![p]).validate().is_err(),
            "part without shapes accepted"
        );
        let mut p = part("a");
        p.material.metallic = 2.0;
        assert!(spec(vec![p]).validate().is_err());
    }

    #[test]
    fn parses_json_with_defaults() {
        let json = r#"{"name":"t","parts":[{"id":"p","name":"Piston",
            "shape":{"type":"cylinder","radius":1.0,"height":2.0}}]}"#;
        let spec = AssemblySpec::from_json(json).unwrap();
        assert!(matches!(
            spec.parts[0].shape,
            Some(Shape::Cylinder { segments: 32, .. })
        ));
        assert_eq!(spec.parts[0].explode.scale, 1.0);
        assert_eq!(spec.parts[0].material.roughness, 0.6);
    }

    #[test]
    fn garbage_json_is_an_error_not_a_panic() {
        assert!(AssemblySpec::from_json("{not json").is_err());
        assert!(AssemblySpec::from_json(r#"{"name":"t","parts":[{"id":"p"}]}"#).is_err());
    }
}
