---
name: engine-simulation
description: Required method for making a Mnemo 3D model run (moving parts driven by one crank angle), and for changing the engine run panel, stroke colours, combustion glow, cutaway, torque and power figures, running captions or the synthesised engine sound (spec Motion and Mechanism, scene posing, engine_run.rs, engine_captions.rs, engine_sound.rs, stroke.rs). Use whenever a request asks to animate a mechanism in 3D, run an engine, explain it while it runs, or change how it sounds.
---

# Running a mechanism: motion, captions and sound

How the demo inline-four was made to run: every moving part follows **one crank angle**,
and the run panel, piston colours, captions and sound all read that same angle, so they can
never disagree. Use this for any new mechanism (a two-stroke, a V-twin, a gearbox, a pump).
For the shapes of the parts themselves, follow the `3d-model-quality` skill too.

## Mandatory rules

1. **One driving angle.** Everything that moves is a function of the crank angle
   (0–`cycle_deg`, 720° for a four-stroke). No part gets its own clock.
2. **Use real kinematics.** Pistons and rods use slider-crank maths (`Motion::Piston`,
   `Motion::Rod` with a shared `Crank`); camshafts turn at `ratio: 0.5`; valves open in a
   smooth bump around their peak. A rod that leaves its crank pin is a bug users notice.
3. **Timing comes from the model.** Firing angles live in `Mechanism::firing_deg`; captions
   read valve timing from the valves' own motions; the sound fires on the same angles. Never
   hard-code timing in a second place (the 2D chat animations reuse the same order and
   colours from `stroke.rs`).
4. **Name parts by convention** so the panel can find them: `piston_<n>` for the piston of
   cylinder n (1-based), and valve ids the captions can match per cylinder.
5. **Slow motion is for the eye, not the physics.** Show the crank at a fraction of real
   speed (`Speed`), cap a frame's step (0.1 s) so a stalled frame never jumps half a cycle,
   but compute torque, power and the "Engine sound" note from the real rpm.
6. **Captions must be readable.** Hold each for at least `MIN_HOLD` (1.1 s) and hide them
   above `MAX_READABLE_DEG_PER_S`.
7. **Check it running**, not just in tests: run the snapshot example (assembled, cutaway,
   running poses) and drive the app with the `headless-app-verification` skill (Run, step
   ±10°, cutaway, captions, follow cylinder). Look at the images.

## The pieces

| Piece | Where | Role |
|---|---|---|
| `Mechanism` | `mnemo-3d/src/spec.rs` | `cycle_deg`, `firing_deg` per cylinder, bore, stroke, compression, idle and redline rpm; `displacement_cc()`. |
| `Motion` | same | Per part: `Rotate {axis, pivot, ratio}`, `Piston {crank}`, `Rod {crank}`, `Valve {dir, lift, peak_deg, duration_deg}`, `Spring {…}`, `Glow {start_deg, duration_deg, fill}`. |
| `Crank` | same | Axis, centre, `slide` direction, `radius` (half the stroke), `rod_length`, `phase_deg` of the throw. |
| Scene posing | `mnemo-3d/src/scene.rs` | Turns the crank angle into a matrix per part; `can_run()` is true when any part has a motion. |
| `Stroke` | `mnemo-app/src/stroke.rs` | `Stroke::at(fire_deg, crank_deg)`: Power for 180° after firing, then Exhaust, Intake, Compression; names, one-line explanations, colours. |
| `EngineRun` | `mnemo-app/src/engine_run.rs` | Crank angle, rpm, throttle, `Speed`, toggles; `advance(now)`; `performance()` (MEP model); `pistons`, `tints`; the panel UI. |
| Captions | `mnemo-app/src/engine_captions.rs` | `caption(scene, cylinder, crank_deg, deg_per_s)` and `CaptionHold`; outlines the part involved. |
| Sound | `mnemo-app/src/engine_sound.rs` | `Synth` renders exhaust pulses (one per firing, pitch = rpm × cylinders / 120); `EngineSound` plays it with cpal on its own thread; modes Off / Engine / InStep. |
| Glue | `main.rs` `sync_engine` | After every change, pushes `Params` to the sound and offers the next caption. `window::frames()` drives `EngineFrame` while running. |

## Making a new mechanism run, step by step

1. **Research it**: list each moving part, what drives it and at what ratio, and the
   timing (firing order, valve events). Write it down with real numbers.
2. **Fill in `Mechanism`**: `cycle_deg`, `firing_deg` in firing order positions (inline-four
   1-3-4-2 is `[0, 540, 180, 360]`), bore, stroke, compression ratio, idle and redline rpm.
3. **Give each moving part a `Motion`**: one `Crank` per cylinder (its `phase_deg` sets the
   throw), `Piston` and `Rod` sharing it; shafts and pulleys `Rotate` with their ratio;
   each valve a `Valve` centred on its peak, its spring a matching `Spring` (the demo uses
   `INTAKE_PEAK` 470° and `EXHAUST_PEAK` 250° after the cylinder fires, i.e. 110° after and
   before the gas-exchange top dead centre, with `VALVE_DURATION` 240°, in
   `mnemo-3d/src/templates/engine.rs`); a `Glow` per
   combustion chamber starting at the firing angle.
4. **Name parts by the conventions** (`piston_<n>`, per-cylinder valve ids) and give each
   moving part a description that says what it does while running.
5. **Test the kinematics**: rod ends meet the crank pin and wrist pin at several angles;
   pistons reach top dead centre at their firing angle; valves are shut during compression
   and power; the spec round-trips through JSON.
6. **Render**: the snapshot example writes running and cutaway poses; look at them.
7. **Run it in the app**: Run, step ±10°, every speed, cutaway, stroke colours, captions on
   each cylinder, the sound modes (the panel says "No audio output" in a container; the
   `engine_sound` example writes a WAV you can inspect instead).
8. **Run the checks** and update `TODO.md`, `PLAN.md` and the README.

## Mistakes made before (avoid them)

- Captions computed from fixed textbook timing disagreed with the model's valves; read the
  timing from the valve motions.
- Captions flickered at speed; hold them and hide them when the crank is too fast to read.
- The sound in slow motion sounded like nothing real; offer both the real note and an
  in-step pop per firing.
- A long frame (window dragged, app busy) jumped the crank half a cycle; cap the step.
