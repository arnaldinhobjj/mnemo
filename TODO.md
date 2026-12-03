# Mnemo — to-do

Working list of everything still to build or check. Sections follow the milestones in
[PLAN.md §13](PLAN.md#13-milestones). `[x]` = done, `[ ]` = open, `[?]` = done but not verified.

## Now (open items from the current work)

- [x] Push the repository to `arnaldinhobjj/mnemo` (SHA-256 repository).
- [x] Light theme like claude.ai: warm off-white chrome, white panels, light code theme, light 3D studio background and floor.
- [x] Main chat screen like claude.ai's: left column with title, new chat, suggestions, streamed Markdown replies, composer (Enter sends, Shift+Enter new line), depth and model pickers, stop; each reply logged in Activity. Replies are placeholders until a provider is connected.
- [ ] Chat: connect a real provider (Anthropic first; key via Keychain) so replies are real answers.
- [ ] Chat: save conversations per project and list past chats; copy / retry buttons on replies; code blocks with syntax highlighting and a copy button.
- [ ] Chat: drag the divider to resize the chat column; collapse it automatically on narrow windows.
- [x] 3D model quality guide saved as the `3d-model-quality` skill; `CLAUDE.md` points to the skills folder.
- [x] Scroll-to-explode verified in the app (the earlier failed check scrolled the wrong direction).
- [x] Typing in the part chat verified (the earlier failed check never gave the window keyboard focus).
- [ ] Scroll step is coarse (12% per mouse-wheel notch); tune for a Mac trackpad's pixel deltas.
- [ ] Run the app on macOS / Metal for the first time (everything so far ran on Linux with software Vulkan).
- [ ] Selection dimming of other parts is weak in exploded views; tune.
- [ ] Engine detail still missing: lettering/decals on the valve cover, hose clamps with screws, cable ties, a dipstick tube bracket, and the intake air box/hose.
- [ ] Bake per-vertex ambient occlusion at load time as well, so tight creases stay dark on low-end GPUs where SSAO may be turned off.
- [ ] Quality setting (SSAO samples, shadow-map size, MSAA) and a GPU timing check on a real Mac.
- [ ] Exploded view still leaves empty space around the model; fit the camera to the projected bounds instead of the bounding sphere.
- [ ] Files sidebar: replace the 2-second rescan with file-system events (`notify` crate).
- [ ] Files sidebar: rename, delete to Trash, reveal a file in Finder, drag files in, recent projects outside `~/Mnemo/Projects`.
- [ ] Files sidebar: right-click menu (open, rename, reveal, copy path); keyboard navigation.
- [ ] Opened files: rendered Markdown view (it shows highlighted source now), editing and saving notes, tab overflow scrolling.
- [ ] Theme: add the dark theme back as an option and follow the macOS appearance setting (light is the only theme now).
- [ ] Theme: the selection tint makes the red valve cover look pink on the light background; use only the outline, or a subtler tint.
- [ ] Theme: the "Reset view" button and explode slider are filled orange; make them quieter like claude.ai's secondary buttons.
- [ ] 3D viewer: the light floor's contact shadow is faint under the model in the rear view; strengthen it a little.
- [ ] Code view: Rust names (modules, types) are not coloured by the current grammar; try a richer syntax set.
- [ ] Opened files: in-app video/audio player and PDF viewer (currently "Open in default app").
- [ ] Activity panel: persist steps and Outputs per project (Outputs only lists this session's files now), filter by clicking a legend kind, copy details, "running" spinner animation, link a step to the file it wrote.
- [ ] Save the current model as GLB into the project (export, not just the assembly JSON).
- [ ] Remember explorer camera/explode state per model file.

## Milestone 0 — spikes

- [x] Workspace scaffold (core, llm, brain, 3d, app).
- [x] 3D explorer: assembly spec, shape builders, staged explode, picking, orbit camera, glTF import.
- [x] Detailed ~60-part inline-4 engine template.
- [x] Renderer: PBR materials, shadows, floor, 4× MSAA, tone mapping, selection outlines, auto-fit camera.
- [x] Renderer: screen-space ambient occlusion and procedural surface finishes (cast, brushed, wrinkle, moulded).
- [x] Engine exterior detail: ribs, bosses, core plugs, flange nuts, alternator, starter, water pump, accessory belt, timing cover, fuel rail, wiring, hoses, mounts, heat shield.
- [x] Headless snapshot render check.
- [x] Projects, Files sidebar, Activity panel (first version).
- [x] Files sidebar and Activity panel restyled after claude.ai (filter, project roots, icons, guides, file tabs, path bar, syntax highlighting; Activity sections, kind bar, groups, Outputs).
- [x] Streamed Markdown rendering inside iced (the other half of the UI spike).
- [ ] whisper-rs + AVSpeechSynthesizer round trip.

## Milestone 1 — chat core

- [ ] SQLite store (conversations, projects index, settings).
- [ ] Keychain storage for API keys.
- [ ] Provider trait; Anthropic, OpenAI, Ollama, LM Studio / llama.cpp backends.
- [x] Streaming chat UI with model picker and depth picker (placeholder replies for now).
- [x] Main chat panel in the app layout (left of the explorer), separate from part chats.
- [ ] Real AI answers in the part side chat (fast model, part + neighbours as context).
- [ ] Activity entries for every model call and tool call (tokens, latency, provider).
- [ ] Provider settings tab; "which provider sees what" view.

## Milestone 2 — teaching and depth

- [ ] LessonSpec, the five depth levels, quizzes.
- [ ] Rich lesson cards, diagrams, images in chat.
- [ ] Lesson notes saved to the project's `notes/`.

## Milestone 3 — Brain

- [ ] Concept graph, extractor, FSRS scheduling, mastery states.
- [ ] Automatic learned/forgotten updates and the changelog.
- [ ] Brain view and review queue.

## Milestone 4 — memory palace

- [ ] Palace model, loci and mnemonic images, palace view, walk/recall mode.
- [ ] Brain ↔ palace linking; 3D parts as loci.

## Milestone 5 / 5b — voice

- [ ] Conversation mode with barge-in and synced visuals.
- [ ] Rolling 5 s RAM-only buffer, VAD, voiceprint enrollment and speaker check.
- [ ] Wake word "Mnemo" (me-ne-mo); stop phrases; Standby default; the two-question "stop listening" flow.
- [ ] Fast-stop for "Be quiet." / "Quiet." under 90 ms, with latency tests.
- [ ] Menu bar agent and privacy view.

## Milestone 6 — video

- [ ] Script/storyboard, local explainer renderer, TTS narration, MP4 export, player; saved to `media/`.

## Milestone 7 / 7b / 7c — 3D

- [ ] AI-generated assembly specs (LLM writes the spec; validator feeds errors back).
- [ ] Template library beyond the engine (cell, atom/molecule, circuit).
- [ ] Animation (running engine), AI scene commands from the main chat, glTF export.
- [ ] Blender bridge: bundled add-on, detection, first-run modal linking to blender.org, socket client, screenshot feedback loop, GLB export into `models/`.
- [ ] Hand control: camera capture, Vision hand tracking, gestures, live on-screen feedback, calibration.

## Milestone 8 — ship

- [ ] Onboarding, accessibility, notarization, Sparkle auto-update, opt-in crash reports, beta.

## Open questions for the user (PLAN.md §16)

- [ ] Pricing model.
- [ ] First 3D template set.
- [ ] Whether part side chats feed the Brain.
- [ ] Whether always-on voice works during calls.
