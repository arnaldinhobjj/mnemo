//! Exterior detail for the engine template: the castings' ribs, bosses and lips, and the
//! accessories a real engine carries (water pump, alternator, starter, belts, covers, fuel
//! rail, wiring, mounts, heat shield). Without these the model reads as a few plain boxes.

use glam::{Vec2, Vec3};

use super::*;

const ALONG_Z: [f32; 3] = [90.0, 0.0, 0.0];
const BLACK: [f32; 3] = [0.05, 0.05, 0.055];
const ZINC: [f32; 3] = [0.72, 0.7, 0.62];

/// Accessory-drive layout in the (z, y) plane, all pulleys in one plane at `ACC_X`.
const ACC_X: f32 = TIMING_X - 3.0;
const PUMP: Vec2 = Vec2::new(-9.0, 8.0);
const PUMP_R: f32 = 3.0;
const ALT: Vec2 = Vec2::new(14.5, 16.0);
const ALT_R: f32 = 2.2;
const CRANK_PULLEY_R: f32 = 4.1;
const STARTER: Vec2 = Vec2::new(13.6, -4.0);

fn torus(major: f32, minor: f32) -> Shape {
    Shape::Torus {
        major_radius: major,
        minor_radius: minor,
    }
}

/// A multi-V-groove pulley along X, `width` wide, outer radius `r`.
fn grooved_pulley(r: f32, width: f32, grooves: u32) -> Shape {
    let h = width * 0.5;
    let mut p = vec![[0.0, -h], [r - 0.15, -h], [r, -h + 0.15]];
    let step = (width - 0.3) / grooves as f32;
    for g in 0..grooves {
        let y0 = -h + 0.15 + step * g as f32;
        p.push([r - 0.28, y0 + step * 0.5]);
        p.push([r, y0 + step]);
    }
    p.extend([[r - 0.15, h], [0.0, h]]);
    lathe(&p, 56)
}

/// Hex bolt head with a washer, standing on local +Y.
fn bolt(r: f32) -> [SubShape; 2] {
    [
        painted(cyl(r * 1.35, 0.12), [0.0, 0.06, 0.0], NO_ROT, ZINC),
        painted(hex(r, r * 0.8), [0.0, 0.12, 0.0], NO_ROT, BOLT_TINT),
    ]
}

/// Bolt placed at `pos` with its axis turned by `rot`.
fn bolt_at(pos: [f32; 3], rot: [f32; 3], r: f32) -> Vec<SubShape> {
    bolt(r)
        .into_iter()
        .map(|mut s| {
            // Offsets inside `bolt` are along local Y; rotate them with the bolt.
            let m = glam::Mat3::from_euler(
                glam::EulerRot::XYZ,
                rot[0].to_radians(),
                rot[1].to_radians(),
                rot[2].to_radians(),
            );
            let o = m * Vec3::from(s.position);
            s.position = (Vec3::from(pos) + o).to_array();
            s.rotation_deg = rot;
            s
        })
        .collect()
}

/// Appends shapes to the part with `id`.
pub(super) fn add_to(parts: &mut [PartSpec], id: &str, shapes: Vec<SubShape>) {
    if let Some(p) = parts.iter_mut().find(|p| p.id == id) {
        p.shapes.extend(shapes);
    }
}

// ---------------------------------------------------------------------------------------------
// Castings
// ---------------------------------------------------------------------------------------------

pub(super) fn block_extras() -> Vec<SubShape> {
    let mut s = Vec::new();
    // Siamesed cylinder barrels showing through the side walls.
    for &x in &CYL_X {
        for side in [-1.0f32, 1.0] {
            s.push(at(
                Shape::Cylinder {
                    radius: 4.55,
                    height: 14.4,
                    segments: 64,
                },
                [x, 13.7, side * 5.5],
                NO_ROT,
            ));
        }
    }
    // Head-bolt bosses running up the sides between the barrels.
    for &x in &MAIN_X {
        for side in [-1.0f32, 1.0] {
            s.push(at(cyl(1.05, 14.8), [x, 13.6, side * 9.45], NO_ROT));
        }
    }
    // Deck lip, skirt ledge and pan rail.
    s.push(at(rbox([40.8, 1.0, 20.2], 0.35), [0.0, 21.0, 0.0], NO_ROT));
    s.push(at(rbox([40.4, 0.9, 20.4], 0.35), [0.0, 6.3, 0.0], NO_ROT));
    s.push(at(rbox([40.6, 0.9, 20.6], 0.35), [0.0, -5.1, 0.0], NO_ROT));
    // Diagonal stiffening ribs on the crankcase.
    for &x in &MAIN_X[1..4] {
        for side in [-1.0f32, 1.0] {
            s.push(at(
                bx([0.7, 7.5, 0.55]),
                [x - 2.2, 1.6, side * 9.75],
                [0.0, 0.0, side * 0.0 + 32.0],
            ));
            s.push(at(
                bx([0.7, 7.5, 0.55]),
                [x + 2.2, 1.6, side * 9.75],
                [0.0, 0.0, -32.0],
            ));
        }
    }
    // Core (freeze) plugs between the barrels.
    for &x in &[-9.0f32, 0.0, 9.0] {
        for side in [-1.0f32, 1.0] {
            s.push(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [1.2, 0.0],
                        [1.2, 0.35],
                        [1.05, 0.45],
                        [0.0, 0.3],
                    ],
                    40,
                ),
                [x, 12.5, side * 9.45],
                [side * 90.0, 0.0, 0.0],
                [0.66, 0.6, 0.45],
            ));
        }
    }
    // Bellhousing adapter face behind the flywheel, with dowels and bolt bosses.
    s.push(at(rbox([1.0, 27.0, 25.0], 1.8), [20.4, 7.0, 0.0], NO_ROT));
    for (z, y) in [
        (-11.0f32, 18.0f32),
        (11.0, 18.0),
        (-11.5, -4.0),
        (11.5, -4.0),
        (0.0, 20.0),
        (-12.0, 7.0),
    ] {
        s.push(at(cyl(1.0, 1.0), [20.6, y, z], ALONG_X));
    }
    // Front face bosses: water pump mount and oil pump body.
    s.push(at(
        rbox([1.0, 5.0, 5.0], 1.2),
        [-20.3, PUMP.y, PUMP.x],
        NO_ROT,
    ));
    s.push(at(rbox([1.4, 7.0, 11.0], 1.5), [-20.4, -2.5, 0.0], NO_ROT));
    // Knock sensor and oil-pressure sender on the intake side.
    s.push(painted(
        cyl(1.0, 0.7),
        [0.0, 9.0, 9.85],
        ALONG_Z,
        [0.12, 0.12, 0.13],
    ));
    s.push(painted(
        hex(0.75, 0.6),
        [0.0, 9.0, 10.5],
        ALONG_Z,
        STEEL_TINT,
    ));
    s.push(painted(
        hex(0.6, 0.7),
        [13.0, 3.5, 9.95],
        ALONG_Z,
        [0.7, 0.62, 0.35],
    ));
    s.push(painted(
        cyl(0.55, 1.4),
        [13.0, 3.5, 10.9],
        ALONG_Z,
        [0.75, 0.75, 0.77],
    ));
    // Main-bearing cap bolts visible along the skirt bottom ends.
    for &x in &MAIN_X {
        for side in [-1.0f32, 1.0] {
            s.extend(bolt_at([x, -5.55, side * 7.5], [180.0, 0.0, 0.0], 0.42));
        }
    }
    s
}

pub(super) fn head_extras() -> Vec<SubShape> {
    let mut s = Vec::new();
    s.push(at(rbox([40.6, 0.7, 19.8], 0.25), [0.0, 22.1, 0.0], NO_ROT));
    s.push(at(rbox([40.4, 0.6, 19.6], 0.25), [0.0, 29.75, 0.0], NO_ROT));
    // Casting ribs between the ports on both sides.
    for &x in &MAIN_X {
        for side in [-1.0f32, 1.0] {
            s.push(at(
                rbox([0.9, 7.0, 0.8], 0.25),
                [x, 25.9, side * 9.6],
                NO_ROT,
            ));
        }
    }
    // Lifting eyes at opposite corners.
    let eye = extrude(
        [
            (-1.6f32, 0.0f32),
            (1.6, 0.0),
            (1.6, 2.8),
            (0.0, 4.2),
            (-1.6, 2.8),
        ]
        .iter()
        .map(|&(z, y)| zy(Vec2::new(z, y)))
        .collect(),
        vec![ring_zy(&circle_outline(0.75, 24, Vec2::new(0.0, 2.6)))],
        0.6,
    );
    s.push(at(eye.clone(), [-19.6, 29.4, -6.5], ALONG_X));
    s.push(at(eye, [19.6, 29.4, 6.5], ALONG_X));
    // Thermostat housing and coolant outlet on the flywheel end.
    s.push(at(rbox([2.2, 3.4, 3.6], 0.6), [21.0, 26.5, -4.0], NO_ROT));
    s.push(at(
        lathe(
            &[
                [0.0, 0.0],
                [1.15, 0.0],
                [1.15, 2.2],
                [1.4, 2.4],
                [1.15, 2.7],
                [0.0, 2.7],
            ],
            40,
        ),
        [22.1, 26.5, -4.0],
        ALONG_X,
    ));
    s.extend(bolt_at([22.1, 28.4, -5.6], [0.0, 0.0, -90.0], 0.35));
    s.extend(bolt_at([22.1, 24.6, -2.4], [0.0, 0.0, -90.0], 0.35));
    // Coolant temperature sender.
    s.push(painted(
        hex(0.6, 0.6),
        [21.0, 26.5, -1.8],
        ALONG_Z,
        [0.7, 0.62, 0.35],
    ));
    s.push(painted(
        rbox([1.2, 1.0, 1.0], 0.2),
        [21.0, 26.5, -0.9],
        NO_ROT,
        [0.1, 0.1, 0.11],
    ));
    s
}

pub(super) fn valve_cover_extras() -> Vec<SubShape> {
    let mut s = Vec::new();
    // Raised centre strip around the coil wells, with its own bolts.
    s.push(painted(
        rbox([36.5, 0.5, 6.4], 0.6),
        [0.0, 36.95, 0.0],
        NO_ROT,
        [0.06, 0.06, 0.065],
    ));
    for &x in &[-18.0f32, -9.0, 0.0, 9.0, 18.0] {
        s.extend(bolt_at([x, 37.2, 0.0], NO_ROT, 0.42));
    }
    // Transverse stiffening ribs on the slopes.
    for &x in &[-16.0f32, -11.0, -6.5, -2.0, 2.0, 6.5, 11.0, 16.0] {
        for side in [-1.0f32, 1.0] {
            s.push(at(
                rbox([0.45, 0.55, 2.8], 0.15),
                [x, 36.6, side * 5.0],
                [side * -8.0, 0.0, 0.0],
            ));
        }
    }
    // Rubber gasket line at the base.
    s.push(painted(
        rbox([39.4, 0.25, 19.0], 0.6),
        [0.0, 30.3, 0.0],
        NO_ROT,
        BLACK,
    ));
    // PCV valve with its grommet.
    s.push(painted(
        torus(0.75, 0.22),
        [11.0, 36.75, 6.4],
        NO_ROT,
        BLACK,
    ));
    s.push(painted(
        cyl(0.55, 1.4),
        [11.0, 37.3, 6.4],
        NO_ROT,
        [0.55, 0.56, 0.58],
    ));
    s
}

pub(super) fn intake_extras() -> Vec<SubShape> {
    let mut s = Vec::new();
    // Ribs around the plenum.
    for &x in &[-11.0f32, -4.0, 3.0, 10.0] {
        s.push(at(torus(3.2, 0.2), [x, 33.4, 18.6], ALONG_X));
    }
    // Flange nuts.
    for &x in &CYL_X {
        for dx in [-2.6f32, 2.6] {
            for y in [23.6f32, 27.4] {
                s.extend(bolt_at([x + dx, y, 11.6], ALONG_Z, 0.38));
            }
        }
    }
    // Throttle body detail: butterfly, cable cam, position sensor, inlet bead.
    s.push(painted(
        cyl(2.15, 0.12),
        [-18.0, 33.4, 18.6],
        [0.0, 0.0, -70.0],
        [0.6, 0.6, 0.62],
    ));
    s.push(painted(
        cyl(0.18, 4.6),
        [-17.4, 33.4, 18.6],
        ALONG_Z,
        STEEL_TINT,
    ));
    s.push(painted(
        lathe(&[[0.0, 0.0], [1.6, 0.0], [1.6, 0.35], [0.0, 0.35]], 40),
        [-17.4, 33.4, 21.05],
        ALONG_Z,
        [0.66, 0.67, 0.69],
    ));
    s.push(painted(
        torus(0.9, 0.12),
        [-17.4, 33.4, 21.6],
        ALONG_Z,
        STEEL_TINT,
    ));
    s.push(painted(
        rbox([1.9, 2.3, 0.9], 0.3),
        [-17.4, 33.4, 15.7],
        NO_ROT,
        [0.08, 0.08, 0.09],
    ));
    s.push(painted(
        torus(2.45, 0.22),
        [-18.75, 33.4, 18.6],
        ALONG_X,
        [0.7, 0.71, 0.73],
    ));
    // Idle air control valve on the plenum.
    s.push(painted(
        rbox([3.0, 2.0, 2.2], 0.4),
        [-12.5, 36.6, 18.6],
        NO_ROT,
        [0.62, 0.63, 0.65],
    ));
    s.push(painted(
        rbox([1.4, 1.2, 1.4], 0.2),
        [-12.5, 37.9, 18.6],
        NO_ROT,
        BLACK,
    ));
    // Vacuum port and line on the plenum top.
    s.push(at(cyl(0.3, 1.2), [6.0, 37.0, 18.6], NO_ROT));
    s
}

pub(super) fn exhaust_extras() -> Vec<SubShape> {
    let mut s = Vec::new();
    for &x in &CYL_X {
        for dx in [-2.6f32, 2.6] {
            for y in [23.6f32, 27.4] {
                s.extend(bolt_at([x + dx, y, -11.6], [-90.0, 0.0, 0.0], 0.38));
            }
        }
    }
    // Collector outlet flange with studs, and the oxygen sensor.
    s.push(at(
        extrude(
            ring_xz(&rounded_rect(8.4, 5.2, 1.6, 6)),
            vec![ring_xz(&circle_outline(1.9, 32, Vec2::ZERO))],
            0.6,
        ),
        [5.0, 4.4, -17.2],
        NO_ROT,
    ));
    for dz in [-3.2f32, 3.2] {
        s.extend(bolt_at(
            [5.0, 4.1, -17.2 + dz * 0.0 + dz],
            [180.0, 0.0, 0.0],
            0.42,
        ));
    }
    s.push(painted(
        hex(0.75, 0.6),
        [5.0, 9.0, -14.6],
        [-60.0, 0.0, 0.0],
        STEEL_TINT,
    ));
    s.push(painted(
        cyl(0.5, 2.4),
        [5.0, 10.0, -13.1],
        [-60.0, 0.0, 0.0],
        [0.7, 0.7, 0.72],
    ));
    s
}

pub(super) fn oil_pan_extras() -> Vec<SubShape> {
    let mut s = Vec::new();
    for y in [-8.2f32, -10.4, -12.4] {
        for side in [-1.0f32, 1.0] {
            s.push(at(
                rbox([33.0, 0.4, 0.4], 0.15),
                [0.0, y, side * 8.35],
                NO_ROT,
            ));
        }
    }
    for k in 0..7 {
        s.push(at(
            rbox([0.45, 0.8, 11.0], 0.15),
            [1.0 + k as f32 * 2.0, -16.4, 0.0],
            NO_ROT,
        ));
    }
    // Oil level sensor.
    s.push(painted(
        cyl(1.1, 0.9),
        [-10.0, -11.0, -8.8],
        ALONG_Z,
        [0.1, 0.1, 0.11],
    ));
    s
}

pub(super) fn oil_filter_extras() -> Vec<SubShape> {
    // Grip flutes around the closed end (local Y is the filter axis).
    (0..28)
        .map(|k| {
            let a = k as f32 / 28.0 * std::f32::consts::TAU;
            at(
                rbox([0.5, 1.6, 0.35], 0.12),
                [a.cos() * 3.55, 7.0, a.sin() * 3.55],
                [0.0, -a.to_degrees(), 0.0],
            )
        })
        .chain([
            at(torus(3.45, 0.2), [0.0, 0.5, 0.0], NO_ROT),
            painted(torus(3.0, 0.25), [0.0, -0.05, 0.0], NO_ROT, BLACK),
        ])
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Accessory parts
// ---------------------------------------------------------------------------------------------

/// Same outline the timing belt uses, grown by `extra`.
fn timing_hull(extra: f32) -> Vec<Vec2> {
    let mut pts = circle_outline(2.7 + extra, 48, Vec2::ZERO);
    for side in [1.0f32, -1.0] {
        pts.extend(circle_outline(4.75 + extra, 64, cam_centre(side)));
    }
    pts.extend(circle_outline(1.6 + extra, 24, Vec2::new(-6.2, 15.0)));
    convex_hull(&pts)
}

pub(super) fn accessories() -> Vec<PartSpec> {
    let mut parts = Vec::new();

    // Timing cover.
    let face = extrude(
        ring_zy(&timing_hull(1.3)),
        vec![ring_zy(&circle_outline(2.4, 40, Vec2::ZERO))],
        0.4,
    );
    let rim = extrude(
        ring_zy(&timing_hull(1.3)),
        vec![ring_zy(&timing_hull(0.95))],
        2.6,
    );
    let mut cover = PartBuilder::new(
        "timing_cover",
        "Timing belt cover",
        "A moulded plastic cover that keeps dirt, water and fingers away from the timing belt. \
         Take it off and the belt and sprockets behind it are visible.",
        &BLACK_PLASTIC,
    )
    .with(at(face, [TIMING_X - 1.4, 0.0, 0.0], ALONG_X))
    .with(at(rim, [TIMING_X - 0.1, 0.0, 0.0], ALONG_X));
    for y in [9.0f32, 14.0, 19.0, 24.0, 29.0] {
        cover = cover.with(at(
            rbox([0.5, 0.5, 9.0], 0.2),
            [TIMING_X - 1.75, y, 0.0],
            NO_ROT,
        ));
    }
    cover = cover.with(at(
        rbox([0.5, 9.0, 0.5], 0.2),
        [TIMING_X - 1.75, 24.0, 0.0],
        NO_ROT,
    ));
    for (z, y) in [
        (-7.5f32, 30.0f32),
        (7.5, 30.0),
        (-6.0, 12.0),
        (6.0, 12.0),
        (0.0, 38.5),
    ] {
        cover = cover.with_all(bolt_at([TIMING_X - 1.6, y, z], [0.0, 0.0, 90.0], 0.4));
    }
    parts.push(cover.explode([-1.0, 0.0, 0.0], 0, 1.0));

    // Water pump.
    let mut pump = PartBuilder::new(
        "water_pump",
        "Water pump",
        "Driven by the accessory belt, its impeller pushes coolant through the passages in the \
         block and head and on to the radiator.",
        &CAST_ALUMINIUM,
    )
    .placed([0.0, PUMP.y, PUMP.x], NO_ROT)
    .with(at(rbox([0.8, 5.6, 5.6], 1.4), [-21.2, 0.0, 0.0], NO_ROT))
    .with(at(
        lathe(
            &[
                [0.0, 0.0],
                [2.2, 0.0],
                [2.2, 0.6],
                [1.5, 1.6],
                [1.0, 2.6],
                [0.0, 2.6],
            ],
            40,
        ),
        [-21.6, 0.0, 0.0],
        [0.0, 0.0, 90.0],
    ))
    .with(at(cyl(1.2, 2.4), [-21.4, -2.6, 0.9], [0.0, 0.0, 0.0]))
    .with(painted(
        grooved_pulley(PUMP_R, 1.8, 5),
        [ACC_X, 0.0, 0.0],
        ALONG_X,
        [0.32, 0.33, 0.35],
    ));
    for k in 0..4 {
        let a = k as f32 / 4.0 * std::f32::consts::TAU + 0.4;
        pump = pump.with_all(bolt_at(
            [ACC_X - 0.9, a.sin() * 1.4, a.cos() * 1.4],
            [0.0, 0.0, 90.0],
            0.3,
        ));
    }
    parts.push(pump.explode([-1.0, 0.0, -0.4], 1, 0.6));

    // Alternator.
    let body = [
        [0.0, 0.0],
        [3.0, 0.0],
        [3.35, 0.3],
        [3.35, 1.0],
        [3.1, 1.15],
        [3.35, 1.3],
        [3.35, 2.0],
        [3.1, 2.15],
        [3.35, 2.3],
        [3.35, 3.9],
        [3.5, 4.0],
        [3.5, 4.4],
        [3.3, 4.5],
        [3.3, 6.6],
        [3.1, 6.75],
        [3.3, 6.9],
        [3.3, 7.6],
        [2.6, 8.0],
        [2.4, 8.4],
        [0.0, 8.4],
    ];
    let mut alt = PartBuilder::new(
        "alternator",
        "Alternator",
        "A small generator spun by the accessory belt. It charges the battery and powers the \
         car's electrics while the engine runs.",
        &CAST_ALUMINIUM,
    )
    .placed([0.0, ALT.y, ALT.x], NO_ROT)
    .with(at(lathe(&body, 64), [-23.0, 0.0, 0.0], [0.0, 0.0, -90.0]))
    .with(painted(
        grooved_pulley(ALT_R, 1.8, 5),
        [ACC_X, 0.0, 0.0],
        ALONG_X,
        [0.32, 0.33, 0.35],
    ))
    .with(painted(
        gear_shape(12, 1.6, 3.1, 0.45, 0.6),
        [-23.45, 0.0, 0.0],
        ALONG_X,
        [0.35, 0.36, 0.38],
    ))
    .with(painted(
        hex(0.6, 0.6),
        [-25.7, 0.0, 0.0],
        ALONG_X,
        BOLT_TINT,
    ));
    // Cooling slots in the case.
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        alt = alt.with(painted(
            bx([2.2, 0.35, 0.5]),
            [-20.3, a.sin() * 3.3, a.cos() * 3.3],
            [-a.to_degrees(), 0.0, 0.0],
            BLACK,
        ));
    }
    alt = alt
        .with(painted(
            rbox([1.4, 1.4, 1.6], 0.3),
            [-14.9, 2.2, 1.0],
            NO_ROT,
            BLACK,
        ))
        .with(painted(
            cyl(0.3, 1.0),
            [-14.4, 2.2, 2.0],
            ALONG_X,
            [0.78, 0.55, 0.25],
        ))
        // Mounting ears and bracket down to the block.
        .with(at(rbox([1.4, 2.2, 5.2], 0.5), [-21.5, -3.3, -2.4], NO_ROT))
        .with(at(rbox([1.4, 2.2, 5.2], 0.5), [-16.0, -3.3, -2.4], NO_ROT))
        .with(painted(cyl(0.45, 7.2), [-18.75, -3.5, -2.4], ALONG_X, ZINC))
        .with(painted(
            rbox([7.0, 1.0, 4.6], 0.3),
            [-18.75, -4.7, -3.2],
            NO_ROT,
            [0.25, 0.26, 0.28],
        ));
    parts.push(alt.explode([-0.5, 0.2, 1.0], 1, 0.6));

    // Accessory (serpentine) belt round crank, pump and alternator pulleys.
    let acc_hull = |extra: f32| {
        let mut pts = circle_outline(CRANK_PULLEY_R + extra, 64, Vec2::ZERO);
        pts.extend(circle_outline(PUMP_R + extra, 48, PUMP));
        pts.extend(circle_outline(ALT_R + extra, 48, ALT));
        convex_hull(&pts)
    };
    parts.push(
        PartBuilder::new(
            "accessory_belt",
            "Accessory belt",
            "A ribbed belt driven by the crankshaft pulley. It turns the water pump and the \
             alternator.",
            &RUBBER,
        )
        .with(at(
            extrude(ring_zy(&acc_hull(0.45)), vec![ring_zy(&acc_hull(0.0))], 1.6),
            [ACC_X, 0.0, 0.0],
            ALONG_X,
        ))
        .explode([-1.0, 0.0, 0.0], 0, 1.2),
    );

    // Starter motor.
    let body = [
        [0.0, 0.0],
        [2.2, 0.0],
        [2.5, 0.3],
        [2.5, 7.2],
        [2.3, 7.5],
        [2.3, 8.2],
        [2.0, 8.5],
        [0.0, 8.5],
    ];
    let nose = [
        [0.0, 0.0],
        [2.6, 0.0],
        [2.6, 0.5],
        [1.9, 0.9],
        [1.6, 2.2],
        [0.0, 2.2],
    ];
    let starter = PartBuilder::new(
        "starter",
        "Starter motor",
        "An electric motor that spins the engine to start it. Its small pinion gear slides out \
         and meshes with the ring gear on the flywheel, then pulls back once the engine runs.",
        &BLACK_SATIN,
    )
    .placed([0.0, STARTER.y, STARTER.x], NO_ROT)
    .with(at(lathe(&body, 56), [9.6, 0.0, 0.0], [0.0, 0.0, -90.0]))
    .with(painted(
        lathe(&nose, 48),
        [18.1, 0.0, 0.0],
        [0.0, 0.0, -90.0],
        [0.66, 0.67, 0.69],
    ))
    .with(painted(
        rbox([0.6, 4.6, 6.0], 0.8),
        [19.6, 0.0, 0.0],
        NO_ROT,
        [0.66, 0.67, 0.69],
    ))
    .with(painted(
        Shape::Cylinder {
            radius: 1.25,
            height: 6.0,
            segments: 40,
        },
        [15.0, 3.5, 0.0],
        ALONG_X,
        [0.75, 0.75, 0.78],
    ))
    .with(painted(
        cyl(0.35, 1.0),
        [12.4, 4.7, 0.6],
        NO_ROT,
        [0.78, 0.55, 0.25],
    ))
    .with(painted(
        cyl(0.3, 1.0),
        [12.4, 4.7, -0.6],
        NO_ROT,
        [0.78, 0.55, 0.25],
    ))
    .with_all([2.0f32, 4.5, 6.8].map(|x| {
        painted(
            torus(2.52, 0.1),
            [9.6 + x, 0.0, 0.0],
            ALONG_X,
            [0.2, 0.2, 0.22],
        )
    }));
    parts.push(starter.explode([0.0, -0.3, 1.0], 1, 0.7));

    // Fuel rail and injectors.
    let mut rail = PartBuilder::new(
        "fuel_rail",
        "Fuel rail and injectors",
        "The rail holds fuel under pressure. Each injector is an electrically opened valve that \
         sprays a precise squirt of fuel into its intake runner just before the intake valve.",
        &MACHINED_ALUMINIUM,
    )
    .with(at(rbox([33.0, 1.3, 1.5], 0.5), [0.0, 30.2, 13.6], NO_ROT))
    .with(painted(
        cyl(0.9, 1.8),
        [17.4, 30.2, 13.6],
        ALONG_X,
        [0.68, 0.68, 0.7],
    ))
    .with(painted(
        lathe(
            &[
                [0.0, 0.0],
                [0.45, 0.0],
                [0.45, 1.6],
                [0.6, 1.8],
                [0.45, 2.0],
                [0.0, 2.0],
            ],
            24,
        ),
        [-16.5, 30.2, 13.6],
        [0.0, 0.0, 90.0],
        STEEL_TINT,
    ));
    for &x in &[-9.0f32, 9.0] {
        rail = rail.with(at(rbox([1.6, 0.6, 4.2], 0.2), [x, 30.3, 11.6], NO_ROT));
    }
    for &x in &CYL_X {
        rail = rail
            .with(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [0.5, 0.0],
                        [0.5, 0.6],
                        [0.62, 0.7],
                        [0.62, 2.3],
                        [0.5, 2.4],
                        [0.5, 2.8],
                        [0.0, 2.8],
                    ],
                    32,
                ),
                [x, 26.8, 13.6],
                NO_ROT,
                [0.12, 0.12, 0.13],
            ))
            .with(painted(
                torus(0.52, 0.1),
                [x, 27.2, 13.6],
                NO_ROT,
                [0.75, 0.3, 0.15],
            ))
            .with(painted(
                rbox([1.0, 0.9, 1.0], 0.2),
                [x, 28.6, 14.6],
                NO_ROT,
                [0.12, 0.12, 0.13],
            ));
    }
    parts.push(rail.explode([0.0, 0.7, 1.0], 1, 0.75));

    // Wiring harness: a loom along the top to every coil, then down the side to the injectors.
    let mut harness = PartBuilder::new(
        "harness",
        "Wiring harness",
        "Bundles the wires from the engine computer to the coils, injectors and sensors, so \
         each one gets its signal at the right moment.",
        &RUBBER,
    )
    .with(at(
        tube(
            &[Vec3::new(-17.0, 38.0, 3.9), Vec3::new(18.6, 38.0, 3.9)],
            0.42,
            14,
        ),
        NO_ROT,
        NO_ROT,
    ))
    .with(at(
        tube(
            &bezier(
                Vec3::new(18.6, 38.0, 3.9),
                Vec3::new(20.2, 38.4, 8.0),
                Vec3::new(20.2, 33.5, 12.6),
                Vec3::new(18.0, 31.6, 15.4),
                20,
            ),
            0.42,
            14,
        ),
        NO_ROT,
        NO_ROT,
    ))
    .with(at(
        tube(
            &[Vec3::new(18.0, 31.6, 15.4), Vec3::new(-16.0, 31.6, 15.4)],
            0.36,
            12,
        ),
        NO_ROT,
        NO_ROT,
    ));
    for &x in &CYL_X {
        harness = harness
            .with(at(
                tube(
                    &[Vec3::new(x, 38.0, 3.9), Vec3::new(x, 38.0, 2.9)],
                    0.22,
                    10,
                ),
                NO_ROT,
                NO_ROT,
            ))
            .with(painted(
                rbox([1.0, 0.9, 0.7], 0.2),
                [x, 37.9, 2.8],
                NO_ROT,
                [0.55, 0.5, 0.4],
            ))
            .with(at(
                tube(
                    &[Vec3::new(x, 31.6, 15.4), Vec3::new(x, 29.4, 15.1)],
                    0.2,
                    10,
                ),
                NO_ROT,
                NO_ROT,
            ))
            .with(painted(
                rbox([0.9, 0.6, 0.9], 0.2),
                [x, 29.2, 15.1],
                NO_ROT,
                [0.55, 0.5, 0.4],
            ));
    }
    for k in 0..12 {
        harness = harness.with(painted(
            torus(0.44, 0.05),
            [-15.0 + k as f32 * 3.0, 38.0, 3.9],
            [0.0, 0.0, 90.0],
            [0.16, 0.16, 0.17],
        ));
    }
    parts.push(harness.explode([0.0, 1.0, 0.4], 0, 0.9));

    // Coolant hose from the thermostat outlet.
    parts.push(
        PartBuilder::new(
            "upper_hose",
            "Upper radiator hose",
            "Carries hot coolant from the thermostat to the radiator. The thermostat only opens \
             once the engine is warm.",
            &RUBBER,
        )
        .with(at(
            tube(
                &bezier(
                    Vec3::new(24.4, 26.5, -4.0),
                    Vec3::new(28.5, 26.5, -4.0),
                    Vec3::new(29.5, 30.0, -4.0),
                    Vec3::new(29.5, 34.5, -4.0),
                    24,
                ),
                1.35,
                24,
            ),
            NO_ROT,
            NO_ROT,
        ))
        .with(painted(
            torus(1.42, 0.16),
            [25.0, 26.5, -4.0],
            [0.0, 0.0, 90.0],
            ZINC,
        ))
        .with(painted(torus(1.42, 0.16), [29.5, 33.8, -4.0], NO_ROT, ZINC))
        .explode([1.0, 0.3, 0.0], 0, 0.6),
    );

    // Engine mounts.
    for (side, label) in [(1.0f32, "Intake-side"), (-1.0, "Exhaust-side")] {
        parts.push(
            PartBuilder::new(
                format!("mount_{}", if side > 0.0 { "intake" } else { "exhaust" }),
                format!("{label} engine mount"),
                "Bolts the engine to the car's frame through a rubber block that soaks up \
                 vibration.",
                &DARK_STEEL,
            )
            .with(at(
                rbox([5.0, 6.0, 0.8], 0.4),
                [-3.0, 2.0, side * 10.0],
                NO_ROT,
            ))
            .with(at(
                rbox([5.0, 0.9, 4.0], 0.3),
                [-3.0, -0.4, side * 12.0],
                NO_ROT,
            ))
            .with(painted(
                cyl(1.9, 4.4),
                [-3.0, -2.6, side * 14.2],
                ALONG_X,
                BLACK,
            ))
            .with(at(
                lathe(&[[1.9, -2.3], [2.4, -2.3], [2.4, 2.3], [1.9, 2.3]], 40),
                [-3.0, -2.6, side * 14.2],
                ALONG_X,
            ))
            .with(at(
                rbox([5.6, 0.8, 5.0], 0.3),
                [-3.0, -5.3, side * 14.6],
                NO_ROT,
            ))
            .with_all(bolt_at(
                [-4.6, 1.0, side * 10.4],
                [side * 90.0, 0.0, 0.0],
                0.42,
            ))
            .with_all(bolt_at(
                [-1.4, 3.6, side * 10.4],
                [side * 90.0, 0.0, 0.0],
                0.42,
            ))
            .explode([0.0, -0.3, side], 1, 0.55),
        );
    }

    // Exhaust heat shield, following the runners at a gap.
    let curve = bezier(
        Vec3::new(-11.6, 28.0, 0.0),
        Vec3::new(-20.4, 28.0, 0.0),
        Vec3::new(-21.6, 19.0, 0.0),
        Vec3::new(-20.6, 12.4, 0.0),
        24,
    );
    let mut outline: Vec<[f32; 2]> = curve.iter().map(|p| zy(Vec2::new(p.x, p.y))).collect();
    outline.extend(curve.iter().rev().map(|p| {
        let c = Vec2::new(p.x, p.y);
        let n = (c - Vec2::new(-14.0, 20.0)).normalize_or_zero();
        zy(c + n * 0.3)
    }));
    let mut shield = PartBuilder::new(
        "heat_shield",
        "Exhaust heat shield",
        "A thin pressed-steel shell over the exhaust manifold. It reflects heat away from the \
         wiring and hoses nearby.",
        &Mat {
            color: [0.74, 0.74, 0.72],
            metallic: 0.9,
            roughness: 0.42,
            finish: Finish::Brushed,
        },
    )
    .with(at(
        extrude(outline, vec![], 30.0),
        [-1.5, 0.0, 0.0],
        ALONG_X,
    ));
    for &x in &[-13.5f32, -9.0, -4.5, 0.0, 4.5, 9.0, 13.5] {
        let rib: Vec<Vec3> = curve
            .iter()
            .map(|p| {
                let c = Vec2::new(p.x, p.y);
                let n = (c - Vec2::new(-14.0, 20.0)).normalize_or_zero();
                let q = c + n * 0.3;
                Vec3::new(x, q.y, q.x)
            })
            .collect();
        shield = shield.with(at(tube(&rib, 0.22, 8), NO_ROT, NO_ROT));
    }
    for &x in &[-12.0f32, 0.0, 12.0] {
        shield = shield.with_all(bolt_at([x, 27.9, -12.4], [-90.0, 0.0, 0.0], 0.38));
    }
    parts.push(shield.explode([0.0, 0.25, -1.0], 0, 0.85));

    parts
}
