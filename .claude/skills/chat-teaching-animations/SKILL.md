---
name: chat-teaching-animations
description: Required method for adding, changing or checking the small looping teaching animations shown inside Mnemo chat replies (animations.rs, the ```animation fenced blocks, the animation card in chat.rs, prompt_catalog). Use whenever a request asks for a new "how it works" animation or diagram in the chat, changes an existing one, or touches how replies pick or show animations.
---

# Teaching animations in the chat

A reply can show a short looping 2D animation of a mechanism, with a caption that says what
is happening at each moment. This guide is how the five existing ones were built (four-stroke
cycle, crank and connecting rod, cam and valve, firing order, timing chain) and how to add
more at the same quality.

## Mandatory rules

1. **Get the mechanics right before drawing.** Write down the motion as a function of one
   angle (crank or cam degrees) with real proportions. Reuse the shared functions in
   `animations.rs` (`slider`, `bump`, `cam_lift`, `stroke_of`) and the shared stroke names and
   colours in `stroke.rs`. Never invent timing that disagrees with the 3D engine: firing
   order 1-3-4-2 (`FIRE_DEG = [0, 540, 180, 360]`), cams at half crank speed, valves open
   only in their own strokes.
2. **Draw with the `Pen`, in the 320 × 200 design box** (y down). Never draw outside it.
   The `every_frame_stays_in_the_design_box` test enforces this at 96 moments per loop.
3. **Every animation has a caption for each phase** that says, in plain words, what is
   happening now and why. Captions must change through the loop (a test checks this).
4. **Use the palette in `animations.rs`** (`INK`, `MUTED`, `METAL`, `DARK_METAL`, `CASTING`,
   `SPARK`) and the stroke colours. Moving parts are darker than fixed ones; gas is
   translucent and coloured by stroke.
5. **Look at the frames before you say it works.** Render contact sheets with the
   `animation_frames` example (below) and check every frame, then check the card once in the
   running app.
6. **Add tests** for the mechanics (endpoints, timing, which stroke is when) and keep the
   existing ones passing.

## How it fits together

| Piece | Where | What it does |
|---|---|---|
| `Animation` enum | `crates/mnemo-app/src/animations.rs` | Name (`four-stroke`…), `title`, `summary`, `period` (s per loop), `caption(t)`. |
| `draw(anim, t) -> Vec<Shape>` | same | Pure function: one frame as a display list (paths and text) in design units. |
| `Diagram` | same | iced `canvas::Program` that scales `draw`'s shapes into the card. |
| `to_svg`, `svg_elements` | same | The same shapes as SVG, for files, previews and tests. |
| `split(reply)` | same | Splits reply text at ```` ```animation ```` blocks; hides a block still streaming. |
| `for_question(q)` | same | Placeholder replies: picks up to two animations by keywords. |
| `prompt_catalog()` | same | Text for an AI model's system prompt: the block format and every name with its summary. |
| `ReplyBlock`, `AnimClock`, `animation_card` | `chat.rs` | Card with title, Pause/Play, Restart, canvas (210 px high) and live caption. |
| `chat_blocks`, `anim_clocks`, `AnimFrame` | `main.rs` | Blocks per message; a clock per (message, block); `window::frames()` while any card plays. |

A reply asks for an animation like this (one name per block, at most two per reply):

````text
```animation
cam-valve
```
````

## Adding a new animation, step by step

1. **Research the mechanism** and list its parts and how each one moves with the driving
   angle. Pick the angle range of one loop (360° for a crank or cam turn, 720° for a full
   four-stroke cycle, several turns for a gear ratio to show).
2. **Add the variant** to `Animation`, `Animation::ALL`, and fill in `name` (kebab-case),
   `title`, `summary`, `period` (4–8 s: slow enough to follow) and `caption`.
3. **Write the motion maths** as small pure functions with doc comments, next to `slider`
   and `bump`. Add tests for their endpoints (for example piston at the top at 0° and at
   the bottom at 180°).
4. **Plan the layout** in the 320 × 200 box: the mechanism on the left (about x 20–160),
   a graph or labels on the right (about x 170–310). Leave about 8 units of margin.
5. **Write the draw function** `fn my_anim(p: &mut Pen, angle: f32)` and call it from
   `draw`. Draw back to front: fixed casting → gas → moving parts → highlights (spark,
   flashes) → labels. Use `p.rect`, `p.rrect`, `p.disc`, `p.ring`, `p.line`, `p.dashed`,
   `p.fill_poly`, `p.stroke_poly`, `p.gear`, `p.burst` and `p.text`.
6. **Show the state, not just the motion:** a dot on a graph at the current angle, the
   current item highlighted in a list, a turn counter, a flash at the moment something
   happens. This is what makes it teach.
7. **Hook it into replies:** add keywords to `for_question`'s rules if placeholder replies
   should pick it. `prompt_catalog` picks it up from `summary` automatically.
8. **Render the frames and look at them** (next section). Fix anything that reads wrong:
   parts that don't touch where they should, a direction of rotation that disagrees with
   the timing, text cut off, labels overlapping.
9. **Check in the app**: ask a question that picks it and look at the card (see the
   `headless-app-verification` skill). Check Pause/Play and Restart.
10. **Run the checks**: `cargo fmt`, `cargo clippy --workspace --all-targets` (zero
    warnings), `cargo test --workspace`. Update `TODO.md`, `PLAN.md` §11 and the README
    list if the set of animations changed.

## Checking frames without a window

```bash
cargo run -q -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]
# e.g. 8 frames of the cam: cargo run -q -p mnemo-app --example animation_frames -- out 8 cam-valve
```

It writes `<name>.png` (a contact sheet with the time and caption under each frame) and
`<name>_<k>.svg` for every frame. No GPU or display is needed. Look at every frame and check:

- the moving parts are where the maths says (compare with the graph dot);
- contacts stay in contact (cam on bucket, rod on crank pin and wrist pin);
- the direction of rotation matches the timing (a lobe points at the follower at peak lift);
- the caption matches the picture in that frame;
- nothing is clipped at the edges and no text overlaps.

## Mistakes made before (avoid them)

- **A cam drawn 180° out of phase:** the lobe pointed away from the bucket at full lift. The
  lift function and the drawn outline must use the same angle convention; check the frame
  at peak lift.
- **Labels placed at the edge of the box** were cut off in the app. Keep text centres at
  least 8 units inside, and use centred text near the right edge.
- **Rounding that misleads:** "0.7 turns" for 0.75. Show enough decimals for the ratio to
  read right.
- **Ambiguous float types** (`(a / b).asin()` on untyped literals) fail to compile; annotate
  the tuple (`let (x, r): (f32, f32) = …`).
- **Judging speed from a headless run:** software rendering gives a few frames per second, so
  the clock advances slower than real time there (each step is capped at 0.25 s). Judge
  timing from the contact sheet, not the live app.
