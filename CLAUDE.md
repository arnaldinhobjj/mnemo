# Mnemo — instructions for Claude

Native macOS AI tutor in Rust. Product design: `PLAN.md`. Open work: `TODO.md` (update it
when you finish or discover work).

## Workspace

- `crates/mnemo-3d`: assembly spec, mesh builders, scene, picking, camera, glTF import,
  templates, reusable parts library (`library.rs`).
- `crates/mnemo-app`: iced 0.14 app, wgpu renderer, sidebar (Files / Activity / Part),
  engine run panel, captions, sound, the engine editor (`editor.rs`) and the chat's
  teaching animations (`animations.rs`).
- `crates/mnemo-core`: projects and the activity log. `mnemo-llm`, `mnemo-brain`: stubs.
- Before finishing: `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings),
  `cargo test --workspace`.

## Skills: check them on every request

Project skills live in `.claude/skills/<name>/SKILL.md`. At the start of **every** request,
list `.claude/skills/` and read the `description` of each skill. If a request could fall
under a skill, even partly, read that whole `SKILL.md` and follow it before planning or
writing any code. A skill's rules are mandatory. When unsure whether one applies, read it.

Current skills:

- `3d-model-quality`: required for creating or changing any 3D model, template, library
  part or glTF asset, and for any change to the renderer, its shaders, the parts library
  or the engine editor. Has the step-by-step process the engine was built with.

When you work out a repeatable method for a new kind of task, offer to save it as a new
skill in that folder.

## Rendering snapshots

Render command (software Vulkan works headless):

```bash
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -q -p mnemo-app --example snapshot -- <out_dir>
```

## Running the app headless (Linux containers)

Run it under Xvfb with `WINIT_UNIX_BACKEND=x11` and the same `VK_ICD_FILENAMES`. Give the
window focus with `xdotool windowfocus --sync <id>` before typing. Scrolling up (button 4)
explodes the model; scrolling down (button 5) pulls it back together.

## Git

- The remote `arnaldinhobjj/mnemo` uses SHA-256 objects, so clone it rather than adding
  it as a remote to a SHA-1 repository.
- Push only when asked.
