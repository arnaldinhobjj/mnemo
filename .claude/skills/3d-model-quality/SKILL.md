---
name: 3d-model-quality
description: Required method, step-by-step process and quality bar for creating or changing any 3D model, assembly template, reusable library part or glTF asset in Mnemo, and for any change to the wgpu renderer, its shaders, the parts library or the engine editor. Use whenever a request asks to build, add detail to, fix, restyle, animate, explode or make reusable a 3D model, or touches templates, library.rs, editor.rs, renderer.rs, shader.wgsl, ao.wgsl or composite.wgsl.
---

# Building high-quality 3D models in Mnemo

How to take a request like "make a 3D model of X" to the quality of the engine template
(`crates/mnemo-3d/src/templates/engine.rs`, with shared builders and materials in
`templates.rs`). It covers how to plan the
model, the step-by-step process that produced the engine, how to add detail in layers, how
to choose materials, how to make it move, how to make its parts reusable in the editor, what
the renderer does, and how to check the result. Follow it for new templates, for changes to
existing ones, for library parts and for any work on the renderer.

## Mandatory rules

These are required, not suggestions. The sections below explain each one.

1. **Research the real object first** and list its real parts, connections and
   proportions before writing code.
2. **Fix units and axes** in the template's module comment, and derive positions from
   named constants rather than repeated literals.
3. **Build in layers:** primary forms → secondary forms (lips, ribs, bosses, flanges) →
   accessories as separate selectable parts → small hardware (bolts, nuts, sensors,
   connectors, clamps) → surface finish. No large flat face without features.
4. **Never ship plain boxes and cylinders as final shapes.** Use rounded boxes, stepped
   lathe profiles, extrusions with holes, tubes along curves, gears and tori.
5. **Every part** gets a real name, a plain-language educational description, a material
   preset with a `Finish`, and an explode direction, stage and scale that follow how it
   really comes apart.
6. **Use contrast:** several distinct materials plus at least one painted accent and
   colour-coded service parts. No all-grey models.
7. **Keep parts from intersecting:** write down the space each neighbour occupies before
   placing a new part.
8. **Verify visually after every layer** with the snapshot example (assembled, half,
   exploded, close-up and rear views), and look at every image. Then run the app once and
   hover and click new parts. Never claim quality you have not seen in a render.
9. **Renderer changes must keep** PBR shading, shadows, SSAO, procedural finishes, MSAA,
   tone mapping, outlines, auto-framing, the cutaway plane and emissive glow, and must
   stay within two bind groups per pipeline (iced's limit).
10. **Keep template tests passing,** and raise the detail floor (part and triangle counts)
    when a model grows.
11. **Keep parts reusable:** one part per physical component, ids `<family>_<n>` for parts
    repeated per cylinder (or per wheel, per blade…), each copy modelled in its own pose,
    so the parts library (`library.rs`) and the engine editor can reuse them (§8).

The core lesson: **a model looks low quality for two separate reasons, and both must be
fixed.** One is *geometry*: too few parts, big plain surfaces and no small features. The
other is *shading*: flat lighting with no occlusion and perfectly smooth surfaces. Rich
geometry under flat lighting still looks like a toy, and good lighting on a few boxes still
looks like boxes.

---

## 0. The step-by-step process

This is the order the engine template was actually built in, and the order to follow for
any new model. Each step ends with a check; do not start the next step until it passes.
Expect several passes: renders kept showing problems (overlaps, a clumped explode, parts
that didn't move right) that code review missed.

### Step 1: Research the real object (no code yet)

1. Pick one real reference model and use its published numbers. The engine is a Honda
   K20-class 2.0 L inline-four: 86 mm bore, 86 mm stroke, 139 mm rods, 212 mm deck height,
   16 valves at a 35° included angle, firing order 1-3-4-2, chain-driven twin cams, 8000 rpm
   redline.
2. Collect reference images from at least three angles, plus cutaways of the internals
   (Wikimedia Commons museum photos, sectioned pistons, valvetrain renders).
3. Write the parts list grouped by system, with how each part connects to its neighbours:
   block and crankcase, rotating assembly, head and valvetrain, timing drive, accessories,
   intake and fuel, exhaust, ignition, lubrication, cooling, sensors and wiring, mounts.
4. Write how it works, in plain words, and put it in the module comment (the engine's
   four strokes, firing order, cams at half speed). Descriptions and captions come from it.

*Check:* every part on the list has a size, a material and a neighbour it touches.

### Step 2: Fix units, axes and key dimensions

1. State units and axes at the top of the template (`templates/engine.rs`): centimetres,
   X along the crankshaft, Y up with the crank centre at 0, Z intake (+) / exhaust (−).
2. Turn the reference numbers into named constants (`BORE_R`, `CRANK_R`, `ROD_L`, `DECK_Y =
   CRANK_R + ROD_L + COMP_H`, `PITCH`, `CYL_X`, `MAIN_X`…). Derive everything else from them.
3. Add compile-time asserts for clearances that must hold
   (`const _: () = assert!(ROD_L - CRANK_R - SKIRT > WEB_R + 0.5);`).
4. Write small geometry helpers in terms of the constants (`seat(cyl, side)`,
   `cam_centre(side)`, `crank(cyl)`, `wrist_y(cyl)`), so every part asks the same function.

*Check:* the module comment's layout section lists where each system sits (x, y, z ranges).

### Step 3: Clearance map

Before placing anything outside the core, write down the space each neighbour takes:
timing chain at x −21.35, cover to −23.0, belt at −24.9; flywheel from +21.35; intake flange
z 7.8–8.7 with the plenum at z 17.5; exhaust collector at z −15.5. Keep it in the module
comment and update it as parts are added.

*Check:* no two entries overlap.

### Step 4: Primary forms

Build the big masses first, each as its own `PartSpec` from shaped primitives: the block as
an extrusion with bore holes plus a crankcase U-section, the head slab, the crank with
journals and webs, lathe-profiled pistons, the flywheel, the pan. Use `PartBuilder::new(id,
name, description, &MATERIAL)` from `templates.rs`, then `.with(...)` sub-shapes and
`.explode(dir, stage, scale)`.

*Check:* render the snapshots (§6); the silhouette reads as the real object from the front,
side and rear.

### Step 5: Secondary forms

Add what makes it look manufactured: barrels bulging through the block walls, bolt bosses,
the deck lip, pan rail, ribs, port bosses, cam towers and caps, bearing caps, valve
reliefs in the pistons, ring grooves, counterweights. Break every hard edge (rounded boxes,
chamfered lathe profiles).

*Check:* no face larger than ~15% of the model is plain.

### Step 6: Accessories as separate parts

Every component a real engine carries is its own selectable part with a real name and an
educational description: timing chain, guides and tensioner, timing cover, crank pulley,
belt, water pump and pulley, alternator and pulley, starter, intake manifold with curved
runners and plenum, throttle body, fuel rail and injectors, 4-into-1 header, coils, spark
plugs, oil filter, pickup, dipstick, thermostat housing. Place each one in free space from
the clearance map.

*Check:* the rear and close-up snapshots show no part poking through another.

### Step 7: Small hardware

Bolts with washers (the `bolt()` helper), nuts on every runner flange, core plugs, sensors,
connectors, clamps. Use `painted(...)` sub-shapes so hardware has its own colour without
becoming its own part.

*Check:* the close-up snapshot shows crisp, repeated hardware.

### Step 8: Materials, colour and finish

Assign a material preset to every part (§3): cast metal for the block and head, machined
aluminium for pistons and pulleys, polished steel for valves, red wrinkle paint on the
valve cover, a blue oil filter, a yellow dipstick handle, black plastic, rubber belts.

*Check:* the assembled snapshot has clear contrast and no all-grey areas.

### Step 9: Explode layout

Give each part a direction, stage and scale that follow the real teardown (§5): covers
and accessories first, then the head, then the internals out of their housings (pistons
up, crank down). Test that stacked parts separate.

*Check:* the exploded snapshot shows every part apart and the framing is not shrunk.

### Step 10: Motion and mechanism

1. Add the assembly's `Mechanism` (cycle 720°, firing angles, bore, stroke, compression,
   idle and redline).
2. Give every moving part a `Motion` (§1.5): `Rotate` for the crank (ratio 1), cams (0.5)
   and pulleys (their belt ratio); `Piston` and `Rod` with each cylinder's `Crank`; `Valve`
   and `Spring` with the lift, peak and duration from the cam timing; `Glow` for combustion.
3. Model every moving part **in its own pose at crank angle 0** (piston 2 at the bottom of
   its stroke). Motions are applied on top of that pose.
4. Mark housings `cutaway` so the cutaway view shows the mechanism.
5. Write kinematics tests: pistons at top dead centre when their cylinder fires, rods stay
   on crank pin and wrist pin at every angle, cams point at the buckets at full lift, valves
   open in the right stroke and never touch a piston, the glow follows the crown.

*Check:* the `engine_running` and `engine_cutaway` snapshots, then the app (Run engine,
slow motion, step ±10°).

### Step 11: Run controls, captions and sound (app side)

These read the model; they do not change it. `engine_run.rs` (Run/Pause, speed, throttle,
cutaway, stroke colours, torque and power), `engine_captions.rs` (one cylinder followed
through its strokes, timed from the valves' own `Motion`, outlining the part involved) and
`engine_sound.rs` (exhaust pulses at the firing frequency). Captions find parts by id
(`intake_valves_<n>`, `piston_<n>`), which is one more reason ids must follow
`<family>_<n>`.

*Check:* run the app, follow each cylinder, step while paused.

### Step 12: Make the parts reusable

Check the parts work in the editor (§9): every family appears once in the library, and
per-cylinder families carry every cylinder's timing. Add any new family to `FAMILIES` in
`library.rs`.

*Check:* the library tests pass, and in the app you can rebuild the rotating assembly from
library parts and run it in the explorer.

### Step 13: Tests, docs, commit

Raise the detail floor in the template test, run `cargo fmt`, `cargo clippy --workspace
--all-targets` (zero warnings) and `cargo test --workspace`, update `TODO.md`, `README.md`
and `PLAN.md`, and commit with a message saying what changed and what was verified.

---

## 1. Plan before you build

1. **Research the real object.** List its real parts and how they connect, and pick a size
   for each part using real proportions. Write the list down before writing code. For an
   engine that means the block, head, valvetrain, rotating assembly, timing drive,
   accessories, intake, exhaust, fluids, sensors, wiring and mounts.
2. **Fix units and axes first**, and state them in the template's module comment. The
   engine uses centimetres; X along the crankshaft (timing end −X, flywheel +X); Y up;
   Z = intake (+Z) and exhaust (−Z). Every later coordinate depends on this.
3. **Name the key dimensions as constants** (`CYL_X`, `DECK_Y`, `BORE_RADIUS`, `TIMING_X`, …)
   and derive positions from them, never from repeated literals. Use real mechanics where it
   matters, for example slider-crank maths for piston height and rod angle. A rod that
   doesn't reach its piston is the kind of error users notice.
4. **Build a clearance map.** Before adding an accessory, write down the space each
   neighbour occupies (centre, radius, extent along each axis) and place the new part in
   the free space. Note the clearances in the code (see the constants block at the top of
   `engine.rs`). Overlapping parts are the most common visual bug.
5. **Make mechanisms move for real.** Give moving parts a `motion` (spec.rs: `Rotate`,
   `Piston`, `Rod`, `Valve`, `Spring`, `Glow`) and the assembly a `mechanism`, model each
   moving part at crank angle 0, and test the kinematics (rods stay on their pins, valves
   open in the right stroke and never touch a piston, cams point at the followers at full
   lift). Then check running frames, not only the parked pose. Mark outer shells
   `cutaway` so the cutaway view shows the mechanism inside.

## 2. Add detail in layers

Work from the outside in, and from large shapes to small. Each layer should be visible in a
render before you start the next.

| Layer | What it adds | Engine examples |
|---|---|---|
| **1. Primary forms** | The silhouette and the main masses, built from shaped primitives, not boxes. | Block with bores (extrude with holes), crankcase U-section, lathe-profiled pistons and pulleys. |
| **2. Secondary forms** | Shapes that make it read as *manufactured*: lips, flanges, ribs, bosses, bulges, fillets. | Cylinder barrels bulging through the walls, bolt bosses, deck lip, pan rail, diagonal ribs, head port ribs. |
| **3. Functional accessories** | Every part a real one carries, each a separate selectable part with a description. | Alternator, starter, water pump, belts, timing cover, fuel rail and injectors, harness, hoses, mounts, heat shield. |
| **4. Small hardware** | Bolts with washers, nuts, studs, plugs, sensors, connectors, clamps, cable ties. Small, numerous and cheap to add. | Flange nuts at every runner, core plugs, knock sensor, connector boxes, hose clamps, loom ties. |
| **5. Surface finish** | Grain or streaks per material (see §3). | Cast grain on the block, crinkle paint on the valve cover. |

Rules of thumb:

- **No large flat surface without features.** If a face is bigger than about 15% of the
  model and has nothing on it, add ribs, bosses, plugs, a flange or a label plate.
- **Repetition with purpose.** Real objects repeat features: bolts on a flange, fins, ribs
  between cylinders. Generate them in loops from the named constants.
- **Break hard edges.** Prefer `RoundedBox` over `Box`, and add chamfers to lathe profiles
  (an extra point 0.15–0.3 units in). Sharp CG edges catch no highlight and look fake.
- **Real cross-sections.** Pulleys get V-grooves, gears get teeth, filters get grip flutes,
  hoses get bead rings, and alternators get vent slots. Use `lathe` profiles with steps
  rather than plain cylinders.
- **Contrast in colour and material.** Mix cast aluminium, machined aluminium, dark steel,
  black plastic, rubber, zinc-plated fasteners, a painted accent (the red valve cover) and a
  brightly coloured service part (the blue oil filter, the yellow dipstick handle). An
  all-grey model reads as low detail even when it is detailed.
- **Per-subshape colour** (`painted(...)`) keeps fasteners, sensors and gaskets distinct
  inside one selectable part, without making each of them a part of its own.

## 3. Materials and finishes

Every part has `metallic`, `roughness` and a `finish` (`spec::Finish`). Use the material
presets in `templates.rs` and add new ones rather than writing numbers inline.

| Real surface | metallic | roughness | finish |
|---|---|---|---|
| Sand-cast aluminium / cast iron | 0.55–1.0 | 0.42–0.6 | `Cast` |
| Machined / turned aluminium | 0.95 | 0.35–0.4 | `Brushed` |
| Polished steel (valves, pins) | 1.0 | 0.2 | `Smooth` |
| Forged / dark steel | 1.0 | 0.35–0.4 | `Cast` / `Brushed` |
| Wrinkle or powder-coat paint | 0.1 | 0.35 | `Wrinkle` |
| Moulded plastic, rubber | 0.0 | 0.5–0.85 | `Moulded` |
| Gloss paint, ceramic | 0.0–0.2 | 0.25–0.35 | `Smooth` |

- Colours are authored in sRGB. Keep bare metals in the 0.5–0.75 range; near-white metal
  looks like plastic and near-black metal disappears.
- Avoid pure black (use about 0.04–0.07) so shapes still read in shadow.

## 4. The renderer's job

The renderer (`crates/mnemo-app/src/renderer.rs`, `shader.wgsl`, `ao.wgsl`,
`composite.wgsl`) must keep all of these. Removing any one makes models look flat again.

- **Physically based shading** (GGX, metal/roughness) with a procedural studio environment
  for reflections. Metals need something to reflect: a dark environment makes metals black.
- **Key, fill and rim lights**, with a soft shadow map (5×5 PCF) and a ground plane that
  catches the shadow.
- **Screen-space ambient occlusion**, blurred with a depth-aware filter. This is what makes
  creases, joints and contact points read.
- **Procedural surface finishes** computed from the part's *local* position, so the texture
  stays attached while parts explode.
- **4× MSAA, HDR and ACES tone mapping**, plus selection and hover outlines.
- **A camera that keeps the model framed** at every explode amount (`fitted_camera` fits
  every part's box projected for the view's aspect ratio).
- **Cutaway, glow and visibility:** the cut plane discards fragments in the scene and
  shadow passes and paints back faces as hatched section faces; emissive parts glow;
  hidden parts are skipped. Picking must agree with what is drawn.
- **At most two bind groups per pipeline.** iced creates its device with that limit; the
  snapshot example requests the same limit so a violation fails there, not only in the app.

## 5. Explode behaviour

- Give every part an explode direction that follows how it is really taken apart: covers
  and accessories outward first (stage 0), then the head, then internals.
- `scale` sets how far a part travels. Large outer parts that fly too far shrink the
  framing of the whole model, so keep scales roughly between 0.3 and 1.2, and check the
  exploded snapshot.
- Fixed anchors (the block) use `scale: 0`.

## 6. Check every step with renders

Never judge quality from the code. After each layer:

```bash
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
  cargo run -q -p mnemo-app --example snapshot -- <out_dir>
```

This writes `engine_assembled`, `engine_half`, `engine_exploded`, `engine_closeup`,
`engine_rear`, `engine_cutaway`, `engine_running` and `engine_running_closeup` PNGs. Look
at all of them, and specifically check:

1. **Silhouette:** recognisable from both sides, not a box.
2. **Flat areas:** no large plain faces (§2).
3. **Overlaps:** no parts poking through each other (check the rear view and the close-up).
4. **Close-up:** finishes look like material, not noise; hardware is crisp.
5. **Exploded:** every part separated and understandable; framing not shrunk by one part
   flying away.
6. **Lighting:** creases darken; metals are neither black nor white.
7. **Cutaway and running:** section faces are red and hatched, the moving parts sit where
   the mechanism says (pistons at different heights, a valve open on the right stroke), and
   the combustion glow fills the firing cylinder down to its piston.

Then run the real app once (see `README.md`) and hover and click a few new parts, to check
that picking and outlines still work. Finally run the tests and clippy.

## 7. Tests that protect quality

Keep or add template tests for the things that regress silently:

- The spec validates, round-trips through JSON, and stays above a detail floor (the engine
  test requires at least 60 parts and more than 60,000 triangles; raise it as models grow).
- Mechanical fit at every crank angle: connected parts meet (rod ends on the crank pin and
  wrist pin), moving parts clear each other, timing matches the real cycle.
- The exploded layout actually separates stacked parts, and nothing clips through the floor
  or its neighbours.

## 8. Making parts reusable (library and editor)

The engine editor (`crates/mnemo-app/src/editor.rs`) builds assemblies from the parts
library (`crates/mnemo-3d/src/library.rs`). A template's parts become library parts
automatically if they follow these rules:

- **One physical component per part**, with a real name and description. A part that
  merges unrelated components can't be reused on its own.
- **Ids `<family>_<n>`** for parts repeated per cylinder (`piston_3`, `intake_valves_2`);
  plain ids for single parts (`alternator`). `library::family()` strips the number, and the
  library keeps one entry per family, listed in `FAMILIES` with its category and name.
- **Each copy modelled in its own pose at crank angle 0.** The library stores every
  cylinder's timing (`Timing { home, motion }`), so an editor copy can take any cylinder's
  timing and moves to that cylinder's height and depth.
- **Motions in world space** (pivots, crank centres, spring bases). `Motion::translated`
  moves them with the part, so a moved copy still runs. Turning or resizing a moving part
  removes its motion, because it no longer fits the crank.
- **Geometry may be authored in world coordinates.** `library::recentred` moves each part's
  local origin to the middle of its geometry without moving it in the world, so the editor
  can turn and resize it about its centre. Its old position is kept as `home`.
- **Uniform `scale`** on `PartSpec` (default 1) is the only resizing; it is applied before
  the rotation, and validation keeps it between 0.05 and 20.
- User parts saved from the editor go to `~/Mnemo/Parts/<key>.part.json`; designs go to the
  open project's `models/` folder, or `~/Mnemo/Designs`, as `*.assembly.json`.

Tests to keep: every engine family has a library entry, recentring keeps every part in
place (also turned and resized), a copy at home runs exactly like the original, and pistons
and rods rebuilt from the library match the engine's cylinders 1–4 at every crank angle.

## 9. Mistakes made before (avoid them)

- Judging the model from code or from one angle: overlaps showed up only in the rear view.
- Fixing geometry but not shading, or the other way round (see the top of this guide).
- A dark studio environment made every metal look black; brighten it before lowering
  metalness.
- Over-strong noise: cast grain at full strength looked like sandpaper. Keep the
  bump subtle and the albedo variation within about ±7%.
- Rotations: `ALONG_X = [0, 0, -90]` maps local +Y to world +X; `ALONG_Z = [90, 0, 0]` maps
  local +Y to world +Z. Lathes, cylinders and extrusions are all built along local Y.
  Cylinders and extrusions are centred on the origin; a lathe runs from the height of its
  first profile point to its last. Write outlines for extrusions along X in (z, y) using
  `zy()`.
- Adding a render target or bind group without checking iced's device limits.
- The first engine exploded into a clump: the crank, rods and pistons never left the block,
  and the camera fitted a sphere, so the layout looked tiny. Explode internals out of their
  housings (pistons up, crank down), test the separation, and fit the camera to the
  projected boxes.
- A static engine model is not an engine: users expect to see it run. Plan motion from the
  start, with real proportions, so the kinematics work without fudging.
- Copies of a per-cylinder part all kept cylinder 1's timing, so four pistons rose and fell
  together. Library parts now carry every cylinder's timing, and copies take the next
  cylinder in turn.
- A rod copied 9.4 cm along X sat at the wrong height for cylinder 2, because each
  cylinder's parts are modelled in their own pose. Retiming a part moves it to the new
  cylinder's height and depth; only the position along the crank is kept.
