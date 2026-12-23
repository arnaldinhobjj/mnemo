//! 3D for Three.js: each part's geometry once, then where every part is, frame by frame.
//! The models, their physics and the palace are the Mac app's own (`mnemo-3d`); only the
//! drawing is the page's.

use glam::{Mat4, Vec3};
use mnemo_3d::templates::{
    item_floor, item_stand, item_view, items_through_floor, palace_with_roofs, sign_faces,
    PalaceHouse, PalaceObject, PalacePick, FLOORS,
};
use mnemo_3d::{Model, Pose, Scene, Sim};
use mnemo_core::palace::Palace;
use serde_json::{json, Value};

/// The front half of a cut-open part is taken away.
const CUT: (Vec3, f32) = (Vec3::Z, 0.0);

/// How fast the demo engine turns, in crank degrees a second: slow enough to follow.
const CRANK_SPEED: f32 = 150.0;

/// One thing on the 3D stage.
pub struct Stage {
    scene: Scene,
    /// A made model's physics.
    sim: Option<Sim>,
    crank: f32,
    ran: bool,
    pub explode: f32,
    /// What each part of the palace stands for: (house, object), or a house alone.
    picks: Vec<(usize, Option<usize>)>,
    view: Option<(f32, f32)>,
    /// The front of each house's sign.
    signs: Vec<Vec3>,
}

impl Stage {
    fn still(scene: Scene) -> Stage {
        Stage {
            scene,
            sim: None,
            crank: 0.0,
            ran: false,
            explode: 0.0,
            picks: Vec::new(),
            view: None,
            signs: Vec::new(),
        }
    }

    pub fn model(m: &Model) -> Stage {
        Stage {
            sim: Some(Sim::new(m)),
            view: m.view,
            ..Stage::still(m.scene())
        }
    }

    /// The four-cylinder engine Mnemo comes with.
    pub fn engine() -> Stage {
        Stage::still(Scene::from_spec(&mnemo_3d::templates::engine_demo()))
    }

    /// The street of houses; or one house with its roof off, and no floor above the object
    /// being looked at.
    pub fn palace(p: &Palace, house: Option<usize>, item: Option<usize>) -> Stage {
        let house = house.filter(|h| *h < p.houses.len());
        let keep = match item {
            Some(i) if house.is_some() => items_through_floor(item_floor(i)),
            _ => usize::MAX,
        };
        let houses: Vec<PalaceHouse> = p
            .houses
            .iter()
            .enumerate()
            .filter(|(h, _)| house.is_none_or(|only| only == *h))
            .map(|(_, h)| PalaceHouse {
                topic: h.topic.clone(),
                style: h.style,
                objects: h
                    .items
                    .iter()
                    .take(keep)
                    .map(|i| PalaceObject {
                        title: i.title.clone(),
                        base: i.object.base.clone(),
                        covering: i.object.covering.clone(),
                        on_top: i.object.on_top.clone(),
                        model: i.object.model.clone(),
                    })
                    .collect(),
            })
            .collect();
        let (spec, picks) = palace_with_roofs(&houses, house.is_none());
        let shift = house.unwrap_or(0);
        Stage {
            picks: picks
                .into_iter()
                .map(|p| match p {
                    PalacePick::Item { house, item } => (house + shift, Some(item)),
                    PalacePick::House(h) => (h + shift, None),
                })
                .collect(),
            view: item.filter(|_| house.is_some()).map(item_view),
            signs: sign_faces(&houses),
            ..Stage::still(Scene::from_spec(&spec))
        }
    }

    fn pose(&self) -> Pose {
        Pose {
            running: self.ran,
            ..Pose::new(
                self.explode,
                self.scene.default_explode_distance(),
                self.crank,
            )
        }
    }

    /// The parts, the controls that make sense, and the box round it all.
    pub fn info(&self) -> Value {
        let b = self.scene.bounds();
        let model = self.sim.as_ref().map(|s| s.model());
        let parts: Vec<Value> = self
            .scene
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                json!({
                    "name": p.name,
                    "note": p.description,
                    "metal": p.metallic,
                    "rough": p.roughness,
                    "cut": p.cutaway,
                    "moves": self.sim.as_ref().is_some_and(|s| s.speed(i).is_some()),
                    "house": self.picks.get(i).map(|p| p.0),
                    "item": self.picks.get(i).and_then(|p| p.1),
                    // Where to stand to look at this object, in VR.
                    "stand": self.picks.get(i).and_then(|p| p.1).map(|item| {
                        (p.rest.w_axis.truncate() + item_stand(item)).to_array()
                    }),
                })
            })
            .collect();
        json!({
            "title": model.map_or(self.scene.name.as_str(), |m| m.title.as_str()),
            "note": model.map(|m| &m.note),
            "canRun": model.map_or(self.scene.can_run(), |m| m.can_run()),
            "canCut": self.scene.has_cutaway(),
            "startCut": model.is_some_and(|m| m.is_cut()),
            "sliders": model.map(|m| m.sliders.iter().map(|s| json!({
                "name": s.name, "label": s.label, "min": s.min, "max": s.max,
                "value": s.value, "unit": s.unit,
            })).collect::<Vec<_>>()).unwrap_or_default(),
            "parts": parts,
            "min": b.min.to_array(),
            "max": b.max.to_array(),
            "view": self.view.map(|v| [v.0, v.1]),
            // The palace's floors, for walking on them in VR.
            "floors": (!self.picks.is_empty()).then_some([FLOORS.0, FLOORS.1]),
            "signs": self.signs.iter().map(|s| s.to_array()).collect::<Vec<_>>(),
        })
    }

    pub fn positions(&self, part: usize) -> Vec<f32> {
        self.scene.parts[part]
            .mesh
            .positions
            .as_flattened()
            .to_vec()
    }

    pub fn normals(&self, part: usize) -> Vec<f32> {
        self.scene.parts[part].mesh.normals.as_flattened().to_vec()
    }

    pub fn indices(&self, part: usize) -> Vec<u32> {
        self.scene.parts[part].mesh.indices.clone()
    }

    /// Each vertex's own colour, or the part's, in linear light.
    pub fn colours(&self, part: usize) -> Vec<f32> {
        let p = &self.scene.parts[part];
        (0..p.mesh.positions.len())
            .flat_map(|i| match p.mesh.colors.get(i) {
                Some([r, g, b, a]) if *a > 0.5 => [*r, *g, *b],
                _ => p.color,
            })
            .map(|c| c.max(0.0).powf(2.2))
            .collect()
    }

    /// Where every part is now, 16 numbers each, column by column.
    pub fn matrices(&self) -> Vec<f32> {
        let pose = self.pose();
        let moved: &[Mat4] = self.sim.as_ref().map_or(&[], |s| s.poses());
        (0..self.scene.parts.len())
            .flat_map(|i| {
                self.scene
                    .part_matrix_moved(i, &pose, moved)
                    .to_cols_array()
            })
            .collect()
    }

    /// For every part: how brightly it glows (-1: not shown now), and where its cut is.
    pub fn states(&self) -> Vec<f32> {
        let pose = self.pose();
        let moved: &[Mat4] = self.sim.as_ref().map_or(&[], |s| s.poses());
        (0..self.scene.parts.len())
            .flat_map(|i| {
                let glow = if self.scene.shown(i, &pose) {
                    self.scene.glow(i, self.crank)
                } else {
                    -1.0
                };
                let at = self.scene.part_matrix_moved(i, &pose, moved);
                [glow, self.scene.cut_offset(i, &at, CUT)]
            })
            .collect()
    }

    /// Runs it for `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        self.ran = true;
        match &mut self.sim {
            Some(s) => s.step(dt),
            None => {
                let cycle = self.scene.mechanism.as_ref().map_or(720.0, |m| m.cycle_deg);
                self.crank = (self.crank + dt * CRANK_SPEED) % cycle.max(1.0);
            }
        }
    }

    pub fn reset(&mut self) {
        self.ran = false;
        self.crank = 0.0;
        if let Some(s) = &mut self.sim {
            s.reset();
        }
    }

    /// Moves a slider. True when the parts' shapes have changed and must be read again.
    pub fn set(&mut self, slider: &str, value: f32) -> bool {
        let Some(s) = &mut self.sim else {
            return false;
        };
        let changed = s.set(slider, value);
        if changed {
            self.scene = s.model().scene();
        }
        changed
    }

    /// Knocks a part away from the viewer, at about its own size a second.
    pub fn nudge(&mut self, part: usize, away: Vec3) {
        if let Some(s) = &mut self.sim {
            if let Some(mass) = s.mass(part) {
                let speed = s.model().metres * mnemo_3d::maker::SCENE_RADIUS * 0.8;
                s.push(part, away * mass * speed);
            }
        }
    }

    /// How fast a part is going, in metres a second.
    pub fn speed(&self, part: usize) -> Option<f32> {
        self.sim.as_ref().and_then(|s| s.speed(part))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_model_gives_whole_geometry_and_moves() {
        let m = Model::parse(mnemo_3d::maker::samples::PENDULUM).unwrap();
        let mut s = Stage::model(&m);
        let parts = s.info()["parts"].as_array().unwrap().len();
        for i in 0..parts {
            let n = s.positions(i).len();
            assert_eq!(n, s.normals(i).len());
            assert_eq!(n, s.colours(i).len());
            assert!(s.indices(i).iter().all(|k| (*k as usize) < n / 3));
        }
        let before = s.matrices();
        assert_eq!(before.len(), parts * 16);
        assert_eq!(s.states().len(), parts * 2);
        for _ in 0..30 {
            s.step(1.0 / 60.0);
        }
        assert_ne!(before, s.matrices(), "the pendulum swings");
        s.reset();
        assert_eq!(before, s.matrices());
        assert!(s.set("length", 1.5));
    }

    #[test]
    fn the_engine_glows_only_while_it_runs() {
        let mut s = Stage::engine();
        assert!(s.states().chunks(2).any(|p| p[0] < 0.0), "glows are hidden");
        let mut lit = false;
        for _ in 0..200 {
            s.step(0.05);
            lit |= s.states().chunks(2).any(|p| p[0] > 0.0);
        }
        assert!(lit);
    }

    #[test]
    fn a_house_is_picked_by_its_place_in_the_street() {
        let mut p = Palace::default();
        for (topic, title) in [("Cars", "Lobe"), ("Physics", "Waves"), ("Physics", "Light")] {
            let block = format!(
                r#"{{"topic":"{topic}","items":[{{"title":"{title}","image":"a bed","base":"bed","content":"x"}}]}}"#
            );
            let lesson = mnemo_core::palace::parse_block(&block).unwrap();
            for i in lesson.items {
                p.add(&lesson.topic, i);
            }
        }
        let street = Stage::palace(&p, None, None);
        assert!(street.picks.contains(&(1, Some(1))));
        // What VR needs: where to stand for each object, the floors and the signs.
        let info = street.info();
        for part in info["parts"].as_array().unwrap() {
            assert_eq!(part["stand"].is_array(), part["item"].is_u64());
        }
        assert_eq!(info["signs"].as_array().unwrap().len(), 2);
        assert!(info["floors"].is_array() && Stage::engine().info()["floors"].is_null());
        let house = Stage::palace(&p, Some(1), Some(0));
        assert!(house.picks.iter().all(|(h, _)| *h == 1));
        assert!(house.view.is_some());
        assert!(Stage::palace(&Palace::default(), None, None).info()["parts"].is_array());
    }
}
