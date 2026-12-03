# Mnemo — instructions for Claude

Native macOS AI tutor in Rust. Product design: `PLAN.md`. Open work: `TODO.md` (update it
when you finish or discover work).

## Workspace

- `crates/mnemo-3d`: assembly spec, mesh builders, scene, picking, camera, glTF import,
  templates.
- `crates/mnemo-app`: iced 0.14 app, wgpu renderer, sidebar (Files / Activity / Part).
- `crates/mnemo-core`: projects and the activity log. `mnemo-llm`, `mnemo-brain`: stubs.
- Before finishing: `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings),
  `cargo test --workspace`.

## 3D models: required quality bar

Any request to create or change a 3D model or template, or the renderer, must follow
`docs/3d-model-quality.md`. The rules below are mandatory, not suggestions:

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
   tone mapping, outlines and auto-framing, and must stay within two bind groups per
   pipeline (iced's limit).
10. **Keep template tests passing,** and raise the detail floor (part and triangle counts)
    when a model grows.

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
