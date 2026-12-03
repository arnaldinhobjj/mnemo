//! Hand-built template models (PLAN.md §8.1 step 2). The AI picks and parameterizes one of
//! these when a template fits, which is far more reliable than a freeform spec.
//!
//! Units are centimetres. Axes: X = crankshaft axis (timing end at -X, flywheel at +X),
//! Y = up, Z = intake side (+Z) / exhaust side (-Z).

use glam::{Vec2, Vec3};

use crate::mesh::{circle_outline, convex_hull, gear_outline, rounded_rect};
use crate::spec::{AssemblySpec, ExplodeSpec, Finish, Material, PartSpec, Shape, SubShape};

mod detail;

// ---------------------------------------------------------------------------------------------
// Small builders
// ---------------------------------------------------------------------------------------------

/// Rotation that turns a shape's local Y axis into world X. For an extrusion, an outline point
/// (u, v) then lands at world (y = -u, z = v); use [`zy`] to write outlines as (z, y).
const ALONG_X: [f32; 3] = [0.0, 0.0, -90.0];
const NO_ROT: [f32; 3] = [0.0; 3];

fn zy(p: Vec2) -> [f32; 2] {
    [-p.y, p.x]
}
fn ring_zy(points: &[Vec2]) -> Vec<[f32; 2]> {
    points.iter().map(|p| zy(*p)).collect()
}
fn ring_xz(points: &[Vec2]) -> Vec<[f32; 2]> {
    points.iter().map(|p| p.to_array()).collect()
}

fn cyl(radius: f32, height: f32) -> Shape {
    Shape::Cylinder {
        radius,
        height,
        segments: 40,
    }
}
fn hex(radius: f32, height: f32) -> Shape {
    Shape::Lathe {
        profile: vec![[0.0, 0.0], [radius, 0.0], [radius, height], [0.0, height]],
        segments: 6,
    }
}
fn lathe(profile: &[[f32; 2]], segments: u32) -> Shape {
    Shape::Lathe {
        profile: profile.to_vec(),
        segments,
    }
}
fn rbox(size: [f32; 3], radius: f32) -> Shape {
    Shape::RoundedBox { size, radius }
}
fn bx(size: [f32; 3]) -> Shape {
    Shape::Box { size }
}
fn extrude(outline: Vec<[f32; 2]>, holes: Vec<Vec<[f32; 2]>>, height: f32) -> Shape {
    Shape::Extrude {
        outline,
        holes,
        height,
    }
}
fn tube(path: &[Vec3], radius: f32, sides: u32) -> Shape {
    Shape::Tube {
        path: path.iter().map(|p| p.to_array()).collect(),
        radius,
        sides,
        closed: false,
    }
}
fn at(shape: Shape, position: [f32; 3], rotation_deg: [f32; 3]) -> SubShape {
    SubShape {
        shape,
        position,
        rotation_deg,
        color: None,
    }
}
fn painted(shape: Shape, position: [f32; 3], rotation_deg: [f32; 3], color: [f32; 3]) -> SubShape {
    SubShape {
        shape,
        position,
        rotation_deg,
        color: Some(color),
    }
}

fn bezier(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, steps: usize) -> Vec<Vec3> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            p0 * u * u * u + p1 * 3.0 * u * u * t + p2 * 3.0 * u * t * t + p3 * t * t * t
        })
        .collect()
}

/// Material presets.
struct Mat {
    color: [f32; 3],
    metallic: f32,
    roughness: f32,
    finish: Finish,
}
const CAST_ALUMINIUM: Mat = Mat {
    color: [0.7, 0.71, 0.73],
    metallic: 0.55,
    roughness: 0.6,
    finish: Finish::Cast,
};
const MACHINED_ALUMINIUM: Mat = Mat {
    color: [0.74, 0.75, 0.77],
    metallic: 0.95,
    roughness: 0.38,
    finish: Finish::Brushed,
};
const POLISHED_STEEL: Mat = Mat {
    color: [0.62, 0.63, 0.65],
    metallic: 1.0,
    roughness: 0.2,
    finish: Finish::Smooth,
};
const FORGED_STEEL: Mat = Mat {
    color: [0.5, 0.51, 0.54],
    metallic: 1.0,
    roughness: 0.35,
    finish: Finish::Cast,
};
const DARK_STEEL: Mat = Mat {
    color: [0.3, 0.31, 0.33],
    metallic: 1.0,
    roughness: 0.38,
    finish: Finish::Brushed,
};
const RED_POWDERCOAT: Mat = Mat {
    color: [0.62, 0.05, 0.04],
    metallic: 0.1,
    roughness: 0.35,
    finish: Finish::Wrinkle,
};
const BLACK_PLASTIC: Mat = Mat {
    color: [0.07, 0.07, 0.08],
    metallic: 0.0,
    roughness: 0.5,
    finish: Finish::Moulded,
};
const RUBBER: Mat = Mat {
    color: [0.035, 0.035, 0.04],
    metallic: 0.0,
    roughness: 0.85,
    finish: Finish::Moulded,
};
const BLACK_SATIN: Mat = Mat {
    color: [0.1, 0.1, 0.11],
    metallic: 0.5,
    roughness: 0.45,
    finish: Finish::Smooth,
};
const HEAT_TINTED_STEEL: Mat = Mat {
    color: [0.52, 0.44, 0.38],
    metallic: 1.0,
    roughness: 0.42,
    finish: Finish::Cast,
};
const CERAMIC: Mat = Mat {
    color: [0.93, 0.92, 0.88],
    metallic: 0.0,
    roughness: 0.25,
    finish: Finish::Smooth,
};
const BLUE_PAINT: Mat = Mat {
    color: [0.08, 0.22, 0.55],
    metallic: 0.2,
    roughness: 0.35,
    finish: Finish::Smooth,
};
const GASKET: Mat = Mat {
    color: [0.3, 0.32, 0.31],
    metallic: 0.7,
    roughness: 0.4,
    finish: Finish::Brushed,
};

const STEEL_TINT: [f32; 3] = [0.6, 0.61, 0.63];
const BOLT_TINT: [f32; 3] = [0.28, 0.28, 0.3];

struct PartBuilder(PartSpec);

impl PartBuilder {
    fn new(id: impl Into<String>, name: impl Into<String>, description: &str, mat: &Mat) -> Self {
        Self(PartSpec {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            shape: None,
            shapes: vec![],
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: mat.color,
            material: Material {
                metallic: mat.metallic,
                roughness: mat.roughness,
                finish: mat.finish,
            },
            explode: ExplodeSpec::default(),
        })
    }
    fn placed(mut self, position: [f32; 3], rotation_deg: [f32; 3]) -> Self {
        self.0.position = position;
        self.0.rotation_deg = rotation_deg;
        self
    }
    fn with(mut self, shape: SubShape) -> Self {
        self.0.shapes.push(shape);
        self
    }
    fn with_all(mut self, shapes: impl IntoIterator<Item = SubShape>) -> Self {
        self.0.shapes.extend(shapes);
        self
    }
    fn explode(mut self, dir: [f32; 3], stage: u32, scale: f32) -> PartSpec {
        self.0.explode = ExplodeSpec { dir, stage, scale };
        self.0
    }
}

// ---------------------------------------------------------------------------------------------
// Four-cylinder engine
// ---------------------------------------------------------------------------------------------

/// Cylinder centres along the crank axis.
const CYL_X: [f32; 4] = [-13.5, -4.5, 4.5, 13.5];
/// Main bearing positions.
const MAIN_X: [f32; 5] = [-18.0, -9.0, 0.0, 9.0, 18.0];
const CRANK_RADIUS: f32 = 4.3;
const ROD_LENGTH: f32 = 14.0;
const BORE_RADIUS: f32 = 4.0;
const DECK_Y: f32 = 21.5;
/// Crank angle the model is posed at (degrees after top dead centre for cylinders 1 and 4).
const POSE_DEG: f32 = 50.0;
/// Valve geometry (see `valve_frame`).
const VALVE_TILT_DEG: f32 = 15.0;
const VALVE_SEAT_Y: f32 = 21.95;
const VALVE_LENGTH: f32 = 9.0;
const TAPPET_TOP: f32 = 9.8;
const CAM_BASE_RADIUS: f32 = 1.7;
const TIMING_X: f32 = -21.6;

fn throw_angle(cyl: usize) -> f32 {
    (POSE_DEG + if cyl == 0 || cyl == 3 { 0.0 } else { 180.0 }).to_radians()
}
/// Crankpin centre in the (z, y) plane.
fn crankpin(cyl: usize) -> Vec2 {
    let a = throw_angle(cyl);
    Vec2::new(a.sin(), a.cos()) * CRANK_RADIUS
}
/// Height of the wrist pin for a cylinder (slider-crank).
fn wrist_pin_y(cyl: usize) -> f32 {
    let c = crankpin(cyl);
    c.y + (ROD_LENGTH * ROD_LENGTH - c.x * c.x).sqrt()
}
/// Where valve `k` (0/1 across the cylinder) of a cylinder sits; `side` is +1 intake, -1 exhaust.
fn valve_frame(cyl: usize, side: f32, k: usize) -> ([f32; 3], [f32; 3]) {
    let x = CYL_X[cyl] + if k == 0 { -1.75 } else { 1.75 };
    (
        [x, VALVE_SEAT_Y, side * 2.0],
        [side * VALVE_TILT_DEG, 0.0, 0.0],
    )
}
/// Camshaft centre (z, y) so the base circle just touches the bucket tappets.
fn cam_centre(side: f32) -> Vec2 {
    let t = VALVE_TILT_DEG.to_radians();
    Vec2::new(
        side * (2.0 + TAPPET_TOP * t.sin()),
        VALVE_SEAT_Y + TAPPET_TOP * t.cos() + CAM_BASE_RADIUS,
    )
}

/// A detailed inline four-cylinder, double-overhead-cam engine (about 60 parts), posed
/// mid-stroke so pistons sit at different heights the way they do in a running engine.
pub fn engine_demo() -> AssemblySpec {
    let mut parts = Vec::new();
    parts.push(block());
    parts.push(head_gasket());
    parts.push(cylinder_head());
    parts.extend(valvetrain());
    parts.extend(camshafts());
    parts.push(valve_cover());
    parts.extend(ignition());
    parts.extend(rotating_assembly());
    parts.extend(timing_drive());
    parts.push(flywheel());
    parts.push(oil_pan());
    parts.push(intake_manifold());
    parts.push(exhaust_manifold());
    parts.push(oil_filter());
    parts.push(dipstick());
    detail::add_to(&mut parts, "block", detail::block_extras());
    detail::add_to(&mut parts, "head", detail::head_extras());
    detail::add_to(&mut parts, "valve_cover", detail::valve_cover_extras());
    detail::add_to(&mut parts, "intake", detail::intake_extras());
    detail::add_to(&mut parts, "exhaust", detail::exhaust_extras());
    detail::add_to(&mut parts, "oil_pan", detail::oil_pan_extras());
    detail::add_to(&mut parts, "oil_filter", detail::oil_filter_extras());
    parts.extend(detail::accessories());
    AssemblySpec {
        name: "Inline four-cylinder engine".into(),
        parts,
    }
}

fn block() -> PartSpec {
    let bores: Vec<Vec<[f32; 2]>> = CYL_X
        .iter()
        .map(|&x| ring_xz(&circle_outline(BORE_RADIUS + 0.05, 48, Vec2::new(x, 0.0))))
        .collect();
    let deck = extrude(
        ring_xz(&rounded_rect(40.0, 19.0, 1.5, 6)),
        bores,
        DECK_Y - 6.0,
    );
    // Crankcase skirt: a U-shaped section running the length of the engine.
    let u = [
        (-9.5, 6.5),
        (-9.5, -5.5),
        (-8.3, -5.5),
        (-8.3, 5.2),
        (8.3, 5.2),
        (8.3, -5.5),
        (9.5, -5.5),
        (9.5, 6.5),
    ];
    let skirt = extrude(
        u.iter().map(|&(z, y)| zy(Vec2::new(z, y))).collect(),
        vec![],
        38.0,
    );
    let bulkhead = || {
        let outline = [(-8.3, -3.2), (8.3, -3.2), (8.3, 6.0), (-8.3, 6.0)]
            .map(|(z, y)| zy(Vec2::new(z, y)))
            .to_vec();
        extrude(
            outline,
            vec![ring_zy(&circle_outline(2.65, 40, Vec2::ZERO))],
            1.6,
        )
    };
    PartBuilder::new(
        "block",
        "Engine block",
        "The main aluminium casting. Its four cylinder bores guide the pistons, and the crankcase \
         below holds the crankshaft in its main bearings.",
        &CAST_ALUMINIUM,
    )
    .with(at(deck, [0.0, (DECK_Y + 6.0) * 0.5, 0.0], NO_ROT))
    .with(at(skirt, [0.0; 3], ALONG_X))
    .with_all(
        MAIN_X
            .iter()
            .map(|&x| at(bulkhead(), [x, 0.0, 0.0], ALONG_X)),
    )
    .with_all(MAIN_X.iter().flat_map(|&x| {
        [-1.0f32, 1.0].map(|s| at(bx([0.9, 10.0, 0.6]), [x, 0.6, s * 9.75], NO_ROT))
    }))
    .with(at(cyl(2.3, 1.2), [6.0, 2.0, 10.0], [90.0, 0.0, 0.0]))
    .explode([0.0; 3], 0, 0.0)
}

fn head_gasket() -> PartSpec {
    let mut holes: Vec<Vec<[f32; 2]>> = CYL_X
        .iter()
        .map(|&x| ring_xz(&circle_outline(4.25, 48, Vec2::new(x, 0.0))))
        .collect();
    for x in [-18.0f32, -9.0, 0.0, 9.0, 18.0] {
        for z in [-8.2f32, 8.2] {
            holes.push(ring_xz(&circle_outline(0.45, 12, Vec2::new(x, z))));
        }
    }
    PartBuilder::new(
        "gasket",
        "Head gasket",
        "A thin multi-layer steel seal between block and head. It keeps combustion pressure in the \
         cylinders and keeps coolant and oil in their own passages.",
        &GASKET,
    )
    .with(at(extrude(ring_xz(&rounded_rect(40.0, 19.0, 1.5, 6)), holes, 0.25), [0.0, DECK_Y + 0.125, 0.0], NO_ROT))
    .explode([0.0, 1.0, 0.0], 5, 0.28)
}

fn cylinder_head() -> PartSpec {
    let mut b = PartBuilder::new(
        "head",
        "Cylinder head",
        "Closes the top of the cylinders. It contains the combustion chambers, the intake and \
         exhaust ports, the valves and, on top, the camshafts that open them.",
        &MACHINED_ALUMINIUM,
    )
    .with(at(
        rbox([40.0, 8.25, 19.0], 1.0),
        [0.0, 25.875, 0.0],
        NO_ROT,
    ));
    for side in [-1.0f32, 1.0] {
        let cam = cam_centre(side);
        for &x in &MAIN_X {
            b = b.with(at(
                bx([1.6, cam.y - 30.0, 3.2]),
                [x, 30.0 + (cam.y - 30.0) * 0.5, cam.x],
                NO_ROT,
            ));
        }
        for &x in &CYL_X {
            b = b.with(at(
                rbox([4.8, 2.8, 1.4], 0.5),
                [x, 25.5, side * 10.2],
                NO_ROT,
            ));
        }
    }
    b.explode([0.0, 1.0, 0.0], 5, 0.3)
}

fn valvetrain() -> Vec<PartSpec> {
    let valve_profile = [
        [0.0, 0.0],
        [1.55, 0.0],
        [1.55, 0.18],
        [1.2, 0.45],
        [0.7, 0.8],
        [0.42, 1.2],
        [0.3, 1.7],
        [0.28, 2.2],
        [0.28, 8.3],
        [0.24, 8.35],
        [0.24, 8.55],
        [0.28, 8.6],
        [0.28, VALVE_LENGTH],
        [0.0, VALVE_LENGTH],
    ];
    let helix: Vec<Vec3> = (0..=260)
        .map(|i| {
            let t = i as f32 / 260.0;
            let a = t * 6.5 * std::f32::consts::TAU;
            Vec3::new(0.95 * a.cos(), 5.6 + t * 2.6, 0.95 * a.sin())
        })
        .collect();
    let mut parts = Vec::new();
    for cyl in 0..4 {
        for (side, label, mat) in [
            (1.0f32, "Intake", &POLISHED_STEEL),
            (-1.0, "Exhaust", &HEAT_TINTED_STEEL),
        ] {
            for k in 0..2 {
                let (pos, rot) = valve_frame(cyl, side, k);
                let n = cyl * 2 + k + 1;
                let desc = if side > 0.0 {
                    "Opens to let the air-fuel mixture into the cylinder on the intake stroke, then \
                     seals the chamber for compression and combustion."
                } else {
                    "Opens near the end of the power stroke to let the burnt gases out into the \
                     exhaust manifold. It runs much hotter than the intake valves."
                };
                parts.push(
                    PartBuilder::new(
                        format!("{}_valve_{n}", label.to_lowercase()),
                        format!("{label} valve {n}"),
                        desc,
                        mat,
                    )
                    .placed(pos, rot)
                    .with(at(lathe(&valve_profile, 32), NO_ROT, NO_ROT))
                    .explode([0.0, 1.0, 0.0], 4, 0.62),
                );
                parts.push(
                    PartBuilder::new(
                        format!("{}_spring_{n}", label.to_lowercase()),
                        format!("{label} valve spring {n}"),
                        "The coil spring snaps the valve shut after the cam lobe passes. The bucket \
                         tappet on top is what the cam lobe actually pushes on.",
                        &DARK_STEEL,
                    )
                    .placed(pos, rot)
                    .with(at(tube(&helix, 0.16, 8), NO_ROT, NO_ROT))
                    .with(at(lathe(&[[0.25, 5.4], [1.25, 5.4], [1.25, 5.6], [0.25, 5.6]], 24), NO_ROT, NO_ROT))
                    .with(at(lathe(&[[0.3, 8.2], [1.2, 8.2], [1.2, 8.6], [0.3, 8.6]], 24), NO_ROT, NO_ROT))
                    .with(painted(
                        lathe(&[[0.0, 8.6], [1.45, 8.6], [1.45, TAPPET_TOP - 0.1], [1.35, TAPPET_TOP], [0.0, TAPPET_TOP]], 32),
                        NO_ROT,
                        NO_ROT,
                        [0.78, 0.79, 0.8],
                    ))
                    .explode([0.0, 1.0, 0.0], 3, 0.75),
                );
            }
        }
    }
    parts
}

fn camshafts() -> Vec<PartSpec> {
    // Firing order 1-3-4-2: each cylinder's lobes are a quarter turn of the cam apart.
    let phase = [0.0f32, 270.0, 90.0, 180.0];
    let mut parts = Vec::new();
    for (side, label) in [(1.0f32, "Intake"), (-1.0, "Exhaust")] {
        let c = cam_centre(side);
        let mut b = PartBuilder::new(
            format!("{}_cam", label.to_lowercase()),
            format!("{label} camshaft"),
            if side > 0.0 {
                "Turns at half crankshaft speed. Each egg-shaped lobe pushes an intake valve open \
                 at exactly the right moment in the four-stroke cycle."
            } else {
                "Turns at half crankshaft speed and opens the exhaust valves. Its lobes are timed \
                 differently from the intake cam so the two never fight."
            },
            &POLISHED_STEEL,
        )
        .placed([0.0, c.y, c.x], NO_ROT)
        .with(at(cyl(1.0, 41.4), [-0.4, 0.0, 0.0], ALONG_X))
        .with_all(
            MAIN_X
                .iter()
                .map(|&x| at(cyl(1.25, 1.5), [x, 0.0, 0.0], ALONG_X)),
        );
        for (cyl_i, &x) in CYL_X.iter().enumerate() {
            let a = (180.0 + phase[cyl_i] + side * 25.0).to_radians();
            let dir = Vec2::new(a.sin(), a.cos());
            let mut pts = circle_outline(CAM_BASE_RADIUS, 48, Vec2::ZERO);
            pts.extend(circle_outline(0.75, 24, dir * 1.85));
            let lobe = extrude(ring_zy(&convex_hull(&pts)), vec![], 1.4);
            for dx in [-1.75f32, 1.75] {
                b = b.with(at(lobe.clone(), [x + dx, 0.0, 0.0], ALONG_X));
            }
        }
        parts.push(b.explode([0.0, 1.0, 0.0], 2, 0.8));
    }
    parts
}

fn valve_cover() -> PartSpec {
    let mut b = PartBuilder::new(
        "valve_cover",
        "Valve cover",
        "Seals the top of the cylinder head so the oil splashing over the camshafts stays inside.",
        &RED_POWDERCOAT,
    )
    .with(at(rbox([39.0, 6.2, 18.5], 1.4), [0.0, 33.6, 0.0], NO_ROT))
    .with(at(rbox([39.8, 0.6, 20.2], 1.0), [0.0, 30.5, 0.0], NO_ROT))
    .with_all(
        [-7.2f32, -5.8, 5.8, 7.2].map(|z| at(rbox([30.0, 0.5, 0.6], 0.2), [0.0, 36.9, z], NO_ROT)),
    )
    .with(painted(
        lathe(
            &[
                [0.0, 0.0],
                [1.7, 0.0],
                [1.8, 0.3],
                [1.8, 0.9],
                [1.5, 1.1],
                [0.0, 1.1],
            ],
            40,
        ),
        [-8.0, 36.6, 4.6],
        NO_ROT,
        [0.04, 0.04, 0.045],
    ));
    for &x in &[-18.0f32, -9.0, 0.0, 9.0, 18.0] {
        for z in [-9.85f32, 9.85] {
            b = b.with(painted(hex(0.55, 0.45), [x, 30.75, z], NO_ROT, BOLT_TINT));
        }
    }
    b.explode([0.0, 1.0, 0.0], 1, 0.98)
}

fn ignition() -> Vec<PartSpec> {
    let mut parts = Vec::new();
    for (i, &x) in CYL_X.iter().enumerate() {
        parts.push(
            PartBuilder::new(
                format!("plug_{}", i + 1),
                format!("Spark plug {}", i + 1),
                "Screws into the combustion chamber. A high-voltage spark jumps its electrode gap \
                 and ignites the compressed air-fuel mixture.",
                &CERAMIC,
            )
            .placed([x, VALVE_SEAT_Y + 0.1, 0.0], NO_ROT)
            .with(painted(
                cyl(0.68, 1.9),
                [0.0, 0.95, 0.0],
                NO_ROT,
                STEEL_TINT,
            ))
            .with(painted(hex(1.05, 0.9), [0.0, 1.9, 0.0], NO_ROT, STEEL_TINT))
            .with(at(
                lathe(
                    &[
                        [0.0, 2.8],
                        [0.62, 2.8],
                        [0.62, 3.6],
                        [0.52, 3.8],
                        [0.62, 4.0],
                        [0.52, 4.2],
                        [0.62, 4.4],
                        [0.52, 4.6],
                        [0.55, 6.5],
                        [0.0, 6.5],
                    ],
                    32,
                ),
                NO_ROT,
                NO_ROT,
            ))
            .with(painted(cyl(0.3, 0.8), [0.0, 6.9, 0.0], NO_ROT, STEEL_TINT))
            .explode([0.0, 1.0, 0.0], 3, 0.62),
        );
        parts.push(
            PartBuilder::new(
                format!("coil_{}", i + 1),
                format!("Ignition coil {}", i + 1),
                "Turns the car's 12 volts into the roughly 30,000 volts the spark plug needs, \
                 one coil per cylinder.",
                &BLACK_PLASTIC,
            )
            .placed([x, 29.6, 0.0], NO_ROT)
            .with(at(cyl(0.95, 7.6), [0.0, 3.8, 0.0], NO_ROT))
            .with(at(rbox([3.2, 1.5, 2.5], 0.4), [0.0, 7.9, 0.0], NO_ROT))
            .with(painted(
                rbox([1.2, 1.0, 1.4], 0.2),
                [0.0, 7.9, 1.9],
                NO_ROT,
                [0.18, 0.18, 0.2],
            ))
            .explode([0.0, 1.0, 0.0], 0, 1.2),
        );
    }
    parts
}

fn rotating_assembly() -> Vec<PartSpec> {
    let mut parts = Vec::new();
    let piston_profile = [
        [0.0, 1.8],
        [3.3, 1.8],
        [3.3, -4.0],
        [3.95, -4.0],
        [3.95, 0.9],
        [3.6, 0.9],
        [3.6, 1.2],
        [3.95, 1.2],
        [3.95, 1.7],
        [3.6, 1.7],
        [3.6, 2.0],
        [3.95, 2.0],
        [3.95, 2.4],
        [3.6, 2.4],
        [3.6, 2.65],
        [3.95, 2.65],
        [3.95, 3.0],
        [3.0, 3.0],
        [2.6, 2.85],
        [0.0, 2.85],
    ];
    let mut rod_outline = circle_outline(3.1, 48, Vec2::ZERO);
    rod_outline.extend(circle_outline(1.85, 32, Vec2::new(0.0, ROD_LENGTH)));
    let rod_shape = extrude(
        ring_zy(&convex_hull(&rod_outline)),
        vec![
            ring_zy(&circle_outline(2.05, 40, Vec2::ZERO)),
            ring_zy(&circle_outline(1.05, 24, Vec2::new(0.0, ROD_LENGTH))),
        ],
        2.2,
    );
    for (i, &x) in CYL_X.iter().enumerate() {
        let n = i + 1;
        let pin_y = wrist_pin_y(i);
        let c = crankpin(i);
        parts.push(
            PartBuilder::new(
                format!("piston_{n}"),
                format!("Piston {n}"),
                "Slides up and down in its bore. Burning fuel pushes it down on the power stroke; \
                 the rings in its grooves seal against the cylinder wall.",
                &MACHINED_ALUMINIUM,
            )
            .placed([x, pin_y, 0.0], NO_ROT)
            .with(at(lathe(&piston_profile, 64), NO_ROT, NO_ROT))
            .explode([0.0, 1.0, 0.0], 6, 0.25),
        );
        parts.push(
            PartBuilder::new(
                format!("wrist_pin_{n}"),
                format!("Wrist pin {n}"),
                "A hardened steel pin that joins the piston to the small end of the connecting \
                 rod and lets the rod swing as the crank turns.",
                &POLISHED_STEEL,
            )
            .placed([x, pin_y, 0.0], NO_ROT)
            .with(at(cyl(1.0, 6.2), NO_ROT, ALONG_X))
            .explode([0.35, 1.0, 0.0], 6, 0.27),
        );
        let tilt = (-c.x).atan2(pin_y - c.y).to_degrees();
        parts.push(
            PartBuilder::new(
                format!("rod_{n}"),
                format!("Connecting rod {n}"),
                "Links the piston to the crankshaft. Its small end swings on the wrist pin while \
                 its big end goes round with the crankpin.",
                &FORGED_STEEL,
            )
            .placed([x, c.y, c.x], [tilt, 0.0, 0.0])
            .with(at(rod_shape.clone(), NO_ROT, ALONG_X))
            .explode([0.0, 1.0, 0.0], 6, 0.05),
        );
    }

    // Crankshaft: main journals, crankpins, and a counterweighted web either side of each pin.
    let mut crank = PartBuilder::new(
        "crankshaft",
        "Crankshaft",
        "Converts the pistons' up-and-down motion into rotation. Its offset crankpins work like \
         bicycle pedals, and the counterweights opposite them keep it balanced.",
        &POLISHED_STEEL,
    )
    .with_all(
        MAIN_X
            .iter()
            .map(|&x| at(cyl(2.6, 3.2), [x, 0.0, 0.0], ALONG_X)),
    )
    .with(at(cyl(1.7, 3.6), [-21.4, 0.0, 0.0], ALONG_X))
    .with(at(cyl(3.8, 1.0), [20.1, 0.0, 0.0], ALONG_X));
    for (i, &x) in CYL_X.iter().enumerate() {
        let c = crankpin(i);
        let a = throw_angle(i) + std::f32::consts::PI;
        let mut pts = circle_outline(2.7, 32, c);
        pts.extend(circle_outline(3.0, 32, Vec2::ZERO));
        pts.extend((0..=14).map(|k| {
            let ang = a + (-70.0 + 140.0 * k as f32 / 14.0).to_radians();
            Vec2::new(ang.sin(), ang.cos()) * 6.2
        }));
        let web = extrude(ring_zy(&convex_hull(&pts)), vec![], 1.6);
        crank = crank
            .with(at(cyl(2.0, 2.6), [x, c.y, c.x], ALONG_X))
            .with(at(web.clone(), [x - 2.1, 0.0, 0.0], ALONG_X))
            .with(at(web, [x + 2.1, 0.0, 0.0], ALONG_X));
    }
    parts.push(crank.explode([0.0, -1.0, 0.0], 6, 0.25));
    parts
}

fn timing_drive() -> Vec<PartSpec> {
    let crank_sprocket_r = 2.7;
    let cam_sprocket_r = 4.75;
    let tensioner = Vec2::new(-6.2, 15.0);
    let cams = [cam_centre(1.0), cam_centre(-1.0)];
    let hull_at = |extra: f32| {
        let mut pts = circle_outline(crank_sprocket_r + extra, 48, Vec2::ZERO);
        for c in cams {
            pts.extend(circle_outline(cam_sprocket_r + extra, 64, c));
        }
        pts.extend(circle_outline(1.6 + extra, 24, tensioner));
        convex_hull(&pts)
    };
    let belt = extrude(ring_zy(&hull_at(0.5)), vec![ring_zy(&hull_at(0.05))], 2.0);

    let mut parts = vec![PartBuilder::new(
        "timing_belt",
        "Timing belt",
        "A toothed rubber belt that keeps the camshafts turning exactly once for every two turns \
         of the crankshaft. If it slips, the valves open at the wrong time.",
        &RUBBER,
    )
    .with(at(belt, [TIMING_X, 0.0, 0.0], ALONG_X))
    .explode([-1.0, 0.0, 0.0], 0, 0.42)];

    parts.push(
        PartBuilder::new(
            "tensioner",
            "Belt tensioner",
            "A spring-loaded pulley that presses on the belt to keep it tight.",
            &MACHINED_ALUMINIUM,
        )
        .placed([TIMING_X, tensioner.y, tensioner.x], NO_ROT)
        .with(at(
            lathe(
                &[
                    [0.0, -1.1],
                    [1.85, -1.1],
                    [1.85, -0.8],
                    [1.6, -0.8],
                    [1.6, 0.8],
                    [1.85, 0.8],
                    [1.85, 1.1],
                    [0.0, 1.1],
                ],
                40,
            ),
            NO_ROT,
            ALONG_X,
        ))
        .explode([-1.0, 0.0, 0.0], 0, 0.25),
    );

    for (c, label) in [(cams[0], "Intake"), (cams[1], "Exhaust")] {
        let outline = gear_outline(32, cam_sprocket_r - 0.4, cam_sprocket_r);
        let mut holes: Vec<Vec<[f32; 2]>> = (0..5)
            .map(|k| {
                let a = k as f32 / 5.0 * std::f32::consts::TAU;
                ring_zy(&circle_outline(
                    0.85,
                    20,
                    Vec2::new(a.cos(), a.sin()) * 2.55,
                ))
            })
            .collect();
        holes.push(ring_zy(&circle_outline(0.95, 24, Vec2::ZERO)));
        parts.push(
            PartBuilder::new(
                format!("{}_sprocket", label.to_lowercase()),
                format!("{label} cam sprocket"),
                "Driven by the timing belt. It has twice as many teeth as the crank sprocket, \
                 which is what halves the camshaft's speed.",
                &DARK_STEEL,
            )
            .placed([TIMING_X, c.y, c.x], NO_ROT)
            .with(at(extrude(ring_zy(&outline), holes, 2.0), NO_ROT, ALONG_X))
            .with(at(cyl(1.7, 2.8), [0.4, 0.0, 0.0], ALONG_X))
            .explode([-1.0, 0.0, 0.0], 1, 0.12),
        );
    }

    let pulley = [
        [0.0, -1.5],
        [3.8, -1.5],
        [4.1, -1.2],
        [3.6, -0.85],
        [4.1, -0.5],
        [3.6, -0.15],
        [4.1, 0.2],
        [3.6, 0.55],
        [4.1, 0.9],
        [4.1, 1.2],
        [3.8, 1.5],
        [0.0, 1.5],
    ];
    parts.push(
        PartBuilder::new(
            "crank_pulley",
            "Crank pulley and sprocket",
            "Bolted to the nose of the crankshaft. The small sprocket drives the timing belt; the \
             grooved pulley drives the alternator and water pump belt.",
            &BLACK_SATIN,
        )
        .placed([TIMING_X, 0.0, 0.0], NO_ROT)
        .with(painted(
            gear_shape(18, crank_sprocket_r - 0.35, crank_sprocket_r, 2.0, 0.0),
            NO_ROT,
            ALONG_X,
            [0.35, 0.36, 0.38],
        ))
        .with(at(lathe(&pulley, 48), [-3.0, 0.0, 0.0], ALONG_X))
        .explode([-1.0, 0.0, 0.0], 0, 0.75),
    );
    parts
}

fn gear_shape(
    teeth: u32,
    root_radius: f32,
    tip_radius: f32,
    thickness: f32,
    bore_radius: f32,
) -> Shape {
    Shape::Gear {
        teeth,
        root_radius,
        tip_radius,
        thickness,
        bore_radius,
    }
}

fn flywheel() -> PartSpec {
    let disc = [
        [0.0, -0.9],
        [12.4, -0.9],
        [12.6, -0.7],
        [12.6, 0.7],
        [12.4, 0.9],
        [4.5, 0.9],
        [4.0, 1.5],
        [2.2, 1.5],
        [2.2, 0.9],
        [0.0, 0.9],
    ];
    let mut b = PartBuilder::new(
        "flywheel",
        "Flywheel",
        "A heavy disc that smooths out the separate power pulses from each cylinder. The starter \
         motor turns the engine over using the ring gear around its edge.",
        &FORGED_STEEL,
    )
    .placed([21.6, 0.0, 0.0], NO_ROT)
    .with(at(lathe(&disc, 96), NO_ROT, ALONG_X))
    .with(painted(
        gear_shape(110, 12.55, 13.15, 1.4, 12.3),
        NO_ROT,
        ALONG_X,
        [0.58, 0.59, 0.6],
    ));
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU;
        b = b.with(painted(
            hex(0.5, 0.5),
            [1.4, a.cos() * 3.2, a.sin() * 3.2],
            ALONG_X,
            BOLT_TINT,
        ));
    }
    b.explode([1.0, 0.0, 0.0], 1, 0.35)
}

fn oil_pan() -> PartSpec {
    let mut b = PartBuilder::new(
        "oil_pan",
        "Oil pan",
        "The sump at the bottom of the engine. It holds the oil that the pump circulates to the \
         bearings, cams and cylinder walls.",
        &BLACK_SATIN,
    )
    .with(at(
        extrude(
            ring_xz(&rounded_rect(38.6, 19.6, 1.5, 6)),
            vec![ring_xz(&rounded_rect(35.0, 16.0, 1.2, 6))],
            0.6,
        ),
        [0.0, -5.8, 0.0],
        NO_ROT,
    ))
    .with(at(rbox([36.0, 7.4, 16.6], 1.6), [0.0, -9.8, 0.0], NO_ROT))
    .with(at(rbox([15.0, 3.2, 12.0], 1.2), [7.0, -14.6, 0.0], NO_ROT))
    .with(painted(
        hex(0.9, 0.6),
        [7.0, -16.8, 0.0],
        NO_ROT,
        STEEL_TINT,
    ));
    for &x in &[-18.0f32, -9.0, 0.0, 9.0, 18.0] {
        for z in [-9.3f32, 9.3] {
            b = b.with(painted(hex(0.45, 0.4), [x, -6.5, z], NO_ROT, BOLT_TINT));
        }
    }
    b.explode([0.0, -1.0, 0.0], 1, 0.5)
}

fn intake_manifold() -> PartSpec {
    let plenum = [
        [0.0, -15.5],
        [2.2, -15.4],
        [3.0, -14.8],
        [3.2, -13.8],
        [3.2, 13.8],
        [3.0, 14.8],
        [2.2, 15.4],
        [0.0, 15.5],
    ];
    let throttle = [
        [0.0, -1.6],
        [2.6, -1.6],
        [2.6, -1.0],
        [2.2, -1.0],
        [2.2, 1.6],
        [0.0, 1.6],
    ];
    PartBuilder::new(
        "intake",
        "Intake manifold",
        "Air enters through the throttle body, collects in the plenum and is shared out to each \
         cylinder through four equal-length runners.",
        &BLACK_PLASTIC,
    )
    .with(at(rbox([37.0, 4.4, 0.7], 0.4), [0.0, 25.5, 11.25], NO_ROT))
    .with_all(CYL_X.iter().map(|&x| {
        let path = bezier(
            Vec3::new(x, 25.5, 11.4),
            Vec3::new(x, 25.5, 15.0),
            Vec3::new(x, 27.0, 18.6),
            Vec3::new(x, 30.6, 18.6),
            24,
        );
        at(tube(&path, 1.35, 20), NO_ROT, NO_ROT)
    }))
    .with(at(lathe(&plenum, 48), [0.0, 33.4, 18.6], ALONG_X))
    .with(painted(
        lathe(&throttle, 48),
        [-17.2, 33.4, 18.6],
        ALONG_X,
        [0.72, 0.73, 0.75],
    ))
    .explode([0.0, 0.0, 1.0], 0, 0.5)
}

fn exhaust_manifold() -> PartSpec {
    let collector_x = 5.0;
    let collector = [
        [0.0, -4.6],
        [2.9, -4.6],
        [2.9, -4.0],
        [1.9, -4.0],
        [1.9, 1.6],
        [2.6, 3.6],
        [2.0, 3.9],
        [0.0, 3.9],
    ];
    PartBuilder::new(
        "exhaust",
        "Exhaust manifold",
        "Collects the hot exhaust gas from all four cylinders and merges it into one pipe. The \
         heat discolours the steel over time.",
        &HEAT_TINTED_STEEL,
    )
    .with(at(rbox([37.0, 4.4, 0.7], 0.4), [0.0, 25.5, -11.25], NO_ROT))
    .with_all(CYL_X.iter().map(|&x| {
        let path = bezier(
            Vec3::new(x, 25.5, -11.4),
            Vec3::new(x, 25.5, -16.0),
            Vec3::new(collector_x + (x - collector_x) * 0.45, 17.0, -18.0),
            Vec3::new(collector_x + (x - collector_x) * 0.12, 12.0, -17.2),
            28,
        );
        at(tube(&path, 1.3, 20), NO_ROT, NO_ROT)
    }))
    .with(at(lathe(&collector, 48), [collector_x, 8.6, -17.2], NO_ROT))
    .explode([0.0, 0.0, -1.0], 0, 0.5)
}

fn oil_filter() -> PartSpec {
    PartBuilder::new(
        "oil_filter",
        "Oil filter",
        "Cleans the oil of metal particles and soot before it is pumped back to the bearings.",
        &BLUE_PAINT,
    )
    .placed([6.0, 2.0, 10.5], [90.0, 0.0, 0.0])
    .with(at(
        lathe(
            &[
                [0.0, 0.0],
                [3.4, 0.0],
                [3.6, 0.3],
                [3.6, 7.2],
                [3.3, 7.8],
                [2.0, 8.1],
                [0.0, 8.1],
            ],
            64,
        ),
        NO_ROT,
        NO_ROT,
    ))
    .explode([0.0, 0.0, 1.0], 0, 0.45)
}

fn dipstick() -> PartSpec {
    let path = bezier(
        Vec3::new(-9.5, 0.0, 9.9),
        Vec3::new(-9.5, 12.0, 10.2),
        Vec3::new(-9.5, 20.0, 13.5),
        Vec3::new(-9.5, 31.0, 14.2),
        30,
    );
    PartBuilder::new(
        "dipstick",
        "Oil dipstick",
        "Pull it out to check the oil level in the pan. Its bright handle makes it easy to find.",
        &POLISHED_STEEL,
    )
    .with(at(tube(&path, 0.35, 10), NO_ROT, NO_ROT))
    .with(painted(
        Shape::Torus {
            major_radius: 0.9,
            minor_radius: 0.24,
        },
        [-9.5, 32.1, 14.2],
        [90.0, 0.0, 0.0],
        [0.95, 0.72, 0.08],
    ))
    .explode([0.0, 0.6, 1.0], 0, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Scene;

    fn part_index(scene: &Scene, id: &str) -> usize {
        scene
            .parts
            .iter()
            .position(|p| p.id == id)
            .unwrap_or_else(|| panic!("no part {id}"))
    }

    #[test]
    fn engine_demo_is_valid_and_detailed() {
        let spec = engine_demo();
        spec.validate().unwrap();
        let scene = Scene::from_spec(&spec);
        assert!(scene.parts.len() >= 55, "only {} parts", scene.parts.len());
        assert!(scene
            .parts
            .iter()
            .all(|p| p.mesh.is_valid() && p.mesh.triangle_count() > 0));
        assert!(scene.triangle_count() > 50_000);
    }

    #[test]
    fn engine_spec_round_trips_through_json() {
        let spec = engine_demo();
        let json = serde_json::to_string(&spec).unwrap();
        assert_eq!(AssemblySpec::from_json(&json).unwrap(), spec);
    }

    /// Slider-crank geometry: each rod's length matches the distance from crankpin to wrist pin.
    #[test]
    fn connecting_rods_reach_their_pistons() {
        for cyl in 0..4 {
            let c = crankpin(cyl);
            let d = Vec2::new(0.0, wrist_pin_y(cyl)) - c;
            assert!((d.length() - ROD_LENGTH).abs() < 1e-3);
            // Piston crown stays below the deck at any pose.
            assert!(wrist_pin_y(cyl) + 3.0 < DECK_Y);
        }
    }

    /// Fully exploded, the top-end parts stack upwards without overlapping.
    #[test]
    fn exploded_top_end_is_separated() {
        let scene = Scene::from_spec(&engine_demo());
        let d = scene.default_explode_distance();
        let world_box = |id: &str| {
            let i = part_index(&scene, id);
            scene.parts[i]
                .mesh
                .aabb()
                .transformed(scene.part_matrix(i, 1.0, d))
        };
        let stack = [
            "head",
            "intake_valve_1",
            "intake_spring_1",
            "intake_cam",
            "valve_cover",
            "coil_1",
        ];
        for pair in stack.windows(2) {
            let (lower, upper) = (world_box(pair[0]), world_box(pair[1]));
            assert!(
                upper.min.y > lower.max.y,
                "{} overlaps {} when exploded",
                pair[1],
                pair[0]
            );
        }
        // The pan clears the crankshaft below the block.
        assert!(world_box("oil_pan").max.y < world_box("crankshaft").min.y);
    }
}
