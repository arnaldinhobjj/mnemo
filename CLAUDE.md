# Mnemo — instructions for Claude

Native macOS AI tutor in Rust. Product design: `PLAN.md`. Open work: `TODO.md` (update it
when you finish or discover work). `AGENTS.md` is the same guide for every AI assistant
(tools and functions to run, skills index); keep the two in step when either changes.
Evidence for how to teach: `docs/research/` (a review of the learning-science research,
and why lessons are conversations with a picture: `learning-by-conversation-and-pictures.md`;
read its two tables before adding or changing a way Mnemo teaches).

## Workspace

- `crates/mnemo-3d`: assembly spec, mesh builders, scene, picking, camera, glTF import,
  templates (engine; memory palace houses and objects), reusable parts library (`library.rs`),
  models the tutor makes (`maker.rs`: the ```` ```model ```` block, its guide in `maker/guide.md`, samples in `maker/samples/`;
  `physics.rs`: running them with rapier3d).
- `crates/mnemo-app`: iced 0.14 app, wgpu renderer, `board.rs` (the window's shape: the
  sidebar, the drawer and the stage, which shows the lesson's picture, what is being said and the talking controls), `sketch.rs` (drawing on the picture to
  ask about it), `mascot.rs` and `pixel.rs` (an earlier pixel-art look, not used on screen),
  `narration.rs` (which line of a reply is being said and the picture's step that goes with
  it), `model_view.rs` (a 3D model the tutor made, on the board),
  sidebar (Files / Activity / You / Part),
  engine run panel, captions, sound, the engine editor (`editor.rs`), the memory palace view
  (`palace_view.rs`), the chat's teaching animations (`animations.rs`; the scene the tutor
  draws for every explanation is `scenes.rs`; both are smooth shapes on the dark stage) and the keyboard
  shortcuts, their sheet and the ⌘K search panel (`shortcuts.rs`).
- `crates/mnemo-core`: projects, chats, the activity log, the stored memory palace and its
  review reminders, explainer video storyboards (`video.rs`) and adaptive teaching
  (`teaching.rs`: approaches, the reply's `teaching` block, the learner profile; `quiz.rs`
  and `checks.rs`: quick checks and their reviews; `flash.rs`: memory cards (and picture cards, edited in `mnemo-app`'s `occlude.rs`), kept in the
  same review deck (the Cards panel and the card's faces are `mnemo-app`'s `cards.rs`);
  `diagnosis.rs`: the questions asked before a lesson; `feedback.rs`: teaching it back;
  `mastery.rs`: what the learner knows; `steps.rs`: Step check; `stats.rs`: review stats; `fsrs.rs`: the FSRS schedule option and how well it predicts;
  `spend.rs`: the monthly limit for Claude; `plan.rs`: the study plan with a goal date, its ready checks and course placement; `sources.rs`: teaching from the project's
  `sources/` files, with citations; `focus.rs`: focus sessions; `daily.rs`: today's learning note; `search.rs`: search everything; `share.rs`: card packs as files; `character.rs`: the tutor's tone and voice per project, kept in `mnemo-project.json`; `display.rs`: text size and reduced motion; `anki.rs`: Anki's text notes in and out; `matching.rs`: Quick match; `welcome.rs`: the first-run welcome; `plot.rs`: graphs (the `plot` block and its expressions), drawn by `mnemo-app`'s `graph.rs`; `pronounce.rs`: the `say` block and marking a spoken try word by word; `roleplay.rs`: roleplay practice and its notes; `recap.rs`: the two-voice spoken recap (played by `mnemo-app`'s `recap_play.rs`); `playground.rs`: running JavaScript in a QuickJS sandbox (the card is `mnemo-app`'s `playground_ui.rs`); `ideas.rs`: each idea's linked page and the `mnemo://idea/…` and `mnemo://file/…` links; `transfer.rs`: Use it somewhere new; `mixups.rs`: the wrong ideas a learner has held; `idea_map.rs`: the mind map's layout, drawn by `mnemo-app`'s `mind_map.rs`).
  `paper.rs`: research papers (Research first: a research agent writes a cited paper, a
  separate reviewer marks it, and only a passing one reaches the tutor; the requests are in
  `mnemo-app`'s `research.rs`). Test it only against the mock: real runs search the web on
  the user's key.
  `mnemo-llm`: Claude (Messages API over SSE, with pictures on a turn: `anthropic::Image`), a local AI (`local.rs`: any OpenAI-compatible
  server such as Ollama or LM Studio; `Backend` is either one), Gemini's video model
  (Interactions API), and the per-provider API key store. `mnemo-brain`: stub.
  The AI team: `mnemo_core::team` (the specialists, reading the orchestrator's `route` and
  `check` answers, the note kept on a reply, `ai.json`), `mnemo_app::team` (the
  orchestrator's prompt, each specialist's brief, the background run) and `ai_ui.rs` (the
  **AI team** card). A reply goes back at most `MAX_REDOS` times: never add a path that
  checks or rewrites outside that loop. Test it only against the mock.
- `crates/mnemo-voice`: local speech-to-text (Whisper through `whisper-rs`; needs cmake and a
  C++ compiler to build): the model list, the one-time model download, audio conversion and
  `transcribe`. Talking with Mnemo: `speech.rs` (speaking voices: Supertonic through
  sherpa-onnx, or the Mac's `say`), `listen.rs` (Silero voice activity detection, talking
  over the voice, how long to wait), `intent.rs` (what a few words mean while Mnemo talks: carry on, wait, repeat, slower) and `sentences.rs` (a streaming reply as sentences to say). The microphone
  and the background work are `mnemo_app::voice`, the conversation is `mnemo_app::talk`; the
  composer's microphone and wave button and the **Voice input** card are `voice_ui.rs`.
  Never download a real model in a check: point `MNEMO_WHISPER_URL` and `MNEMO_VOICES_URL`
  at local servers and set `MNEMO_VOICE_MOCK` (see the `headless-app-verification` skill).
  Its build downloads sherpa-onnx's shared libraries from GitHub; where a proxy breaks that,
  curl the archive into a folder and set `SHERPA_ONNX_ARCHIVE_DIR`.
- Explainer videos: `video_jobs.rs` (background clips) and the video card in `chat.rs`.
  Test them only against `scripts/mock_claude.py` (see the `headless-app-verification`
  skill); real clips cost the user money, and nothing paid may start before the learner agrees to
  the price shown on the card. Describe the art style in words, never by a
  studio's name.
- `crates/mnemo-lesson`: the lesson code with no window in it, shared by the Mac app and the
  web version: the tutor's prompt (`tutor.rs`), a reply's blocks (`reply.rs`), scenes and
  animations as shapes, reviews (`review.rs`), breaking in (`interruption.rs`). Keep it free
  of iced's window, threads and files: it must build for `wasm32-unknown-unknown`.
- The web version: `crates/mnemo-web` (the engine: lessons, checks, reviews, cards and the
  palace, called by name with JSON; `three.rs`: 3D as plain arrays; `bindings.rs`: what
  JavaScript sees) and the page in `web/` (TypeScript, Preact, Three.js, the Graphite look in
  `web/src/style.css`). No server: everything is kept in the browser, and the learner's
  Claude key goes from the page straight to Anthropic, never into the engine. Code from a
  lesson runs only in `web/public/sandbox.html`. Build and check it: `web/README.md`.
- **VR** (`web/src/vr.ts`, opened by `xr.ts`): the palace at life size and any 3D model in the
  hands, through the browser's WebXR, made for Meta Quest. One press does everything, so
  controllers and bare hands both work. Checked in Meta's own emulator (`iwer`, only in
  `web/test/`): `npm test -- "in VR"`.
- Before finishing: `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings),
  `cargo test --workspace`; and for anything the web version uses, `npm run engine`,
  `npm run check` and `npm test` in `web/`.

## Skills: check them on every request

Project skills live in `.claude/skills/<name>/SKILL.md`. At the start of **every** request,
list `.claude/skills/` and read the `description` of each skill. If a request could fall
under a skill, even partly, read that whole `SKILL.md` and follow it before planning or
writing any code. A skill's rules are mandatory. When unsure whether one applies, read it.

Current skills:

- `3d-model-quality`: required for creating or changing any 3D model on any subject, its
  library parts or glTF assets, and for any change to the renderer, its shaders, the parts
  library or the assembly editor. Step-by-step process, with the engine as a worked example.
- `mechanism-simulation`: making any model move from one driver value (engine, gearbox,
  clock, pump, heart…), and the controls, captions, phase colours and sound that explain it.
- `chat-teaching-animations`: looping "how it works" animations in chat replies, on any
  subject.
- `adaptive-teaching`: adding or changing ways of explaining (song, story, abstract rule…),
  how confusion is spotted and the next approach chosen, the learner profile, the
  one-click quick checks and their spaced reviews, memory cards (front and back, with a
  hint from the memory palace), teaching it back (`feedback` blocks),
  what the learner knows (the You tab, grouped by subject), proof of learning (landed,
  then solid only on a later right answer from memory), hints, Rule one out, Sure / Guessing confidence
  and calibration, prerequisites (`builds_on`), fill-in-the-blank and put-in-order checks, Wrap up (free recall), Mixed practice
  (interleaving), Use it somewhere new, old mix-ups, Coming back (days with a review in the You tab), the "I get it" / "Teach it back" / "Explain it another way" controls,
  the Teach it back offer when an idea lands, the questions asked before a lesson (the
  Before we start card), and the composer's slash commands.
- `mnemo-ui-conventions`: palette, style helpers, layout rules and iced 0.14 pitfalls for
  any screen, panel, card or button.
- `headless-app-verification`: running and screenshotting the app headless before saying a
  visible change works (`scripts/headless.sh`).

The skills are generic; the demo engine appears in them only as a worked example.

When you work out a repeatable method for a new kind of task, offer to save it as a new
skill in that folder.

## Rendering snapshots

Render command (software Vulkan works headless):

```bash
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -q -p mnemo-app --example snapshot -- <out_dir>
```

Add `model` (every made model, or then a sample's name or a file), `palace` (sample memory palace) or `object` (every palace object on a grid) after
`<out_dir>` to render those instead of the engine.

Chat animations, without a window or GPU:

```bash
cargo run -q -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]
```

Teaching checked against real Claude (24 paid requests on the user's key, so only when they
ask; `live_check.rs`):

```bash
cargo test -p mnemo-app --bin mnemo-app live_check -- --ignored --nocapture
```

## Running the app headless (Linux containers)

`source scripts/headless.sh`, then `mnemo_start`, `mnemo_ask`, `mnemo_shot`, `mnemo_frames`
(see the `headless-app-verification` skill). Underneath: run it under Xvfb with
`WINIT_UNIX_BACKEND=x11` and the same `VK_ICD_FILENAMES`. Give the window focus with
`xdotool windowfocus --sync <id>` before typing. Scrolling up (button 4) explodes the model;
scrolling down (button 5) pulls it back together.

## Git

- The remote `arnaldinhobjj/mnemo` uses SHA-256 objects, so clone it rather than adding
  it as a remote to a SHA-1 repository.
- Push only when asked.
