# Mnemo

Native macOS AI tutor in Rust. Full design: [PLAN.md](PLAN.md).

## Status: Milestone 0 spike (3D explorer)

| Crate | State |
|---|---|
| `mnemo-3d` | Assembly spec + validation, primitive meshes, staged explode math, ray picking, orbit camera, glTF/GLB import, demo engine template. 22 unit tests. |
| `mnemo-app` | `iced` window with a `wgpu` viewer: drag = orbit, scroll = explode, Cmd/Ctrl+scroll = zoom, hover highlight, click to select a part and open its own side-chat thread (no AI attached yet). |
| `mnemo-core`, `mnemo-llm`, `mnemo-brain` | Stubs with the first real types only. |

## Run

```bash
cargo run -p mnemo-app                 # demo engine
cargo run -p mnemo-app -- model.glb    # your own glTF/GLB (one node per part works best)
cargo test --workspace
```

Headless render check (writes PNGs, works with software Vulkan such as Mesa lavapipe):

```bash
cargo run -p mnemo-app --example snapshot -- out/
```

## Not built yet

Hand tracking, voice, the Brain, memory palace, LLM providers, Blender bridge, real part-chat AI, outline post-pass.
Not yet run on macOS/Metal; everything so far was verified on Linux with software Vulkan.
