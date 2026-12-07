# Mnemo

Native macOS AI tutor in Rust. Full design: [PLAN.md](PLAN.md).

## Status: Milestone 0 spike (3D explorer)

| Crate | State |
|---|---|
| `mnemo-3d` | Assembly spec + validation, shape builders (lathe, extrude, tubes, gears…), staged explode, ray picking, orbit camera, glTF/GLB import, motion (crank-driven parts: slider-crank pistons and rods, cam-timed valves, gear ratios, combustion glow) and a detailed 65-part DOHC inline-four engine template built from real dimensions, the memory palace builder (houses per topic, objects from a furniture × covering × topper catalogue), and the reusable parts library the editor uses. 51 unit tests. |
| `mnemo-app` | `iced` window in a light theme like claude.ai's. It opens on the **chat**, filling the window next to the **Activity** panel; every conversation is saved, and the **Chats** button lists past ones to search, reopen, rename or delete. Hover any of your messages and press **Edit** to change it and ask again from there. The **3D** button opens the 3D workspace beside the chat. The chat has streamed Markdown replies with inline **teaching animations** such as the four-stroke cycle, a cam opening a valve and the firing order, depth and model pickers, stop, new chat. Replies come from **Claude** once you press **Connect Claude** under the message box and paste an Anthropic API key (kept in the macOS Keychain); they teach at the chosen depth, use the 3D model and the selected part as context, show animations where they help, and end lessons with a **memory palace** and a check question. Teaching **adapts**: when you're lost, Mnemo explains the same idea a different way (an analogy, a picture, steps, examples, a story, an original **song**, the abstract rule, something hands-on, guiding questions, a contrast, or back to basics), never repeating a way that didn't work, and remembers which ways work for you across chats (`~/Mnemo/Learner`). Each reply shows how it explained ("Explained as a song"), and under the latest one **I get it** and **Explain it another way** let you steer. Lessons end with a **quick check** you answer with one click: you see straight away whether you were right and why, and a wrong pick tells Mnemo exactly which misunderstanding to fix next. Those checks **come back** a day, then 3, 7, 14… days later (a missed one in an hour): the empty chat shows how many are due and reviews them one by one, with the options shuffled and, after a miss, **Ask Mnemo about it** or **Open the lesson** (kept in `~/Mnemo/Learner/checks.json`; reviews need no AI). **Teach it back** under a reply asks you to explain the idea in your own words, as if to a friend: Mnemo answers with a card showing what you got right, what's missing and what's mixed up, then fixes the most important gap. Lessons in school subjects (Maths, the sciences, History, Geography and the rest; not English) also get a short **explainer video** in a flat, colourful vector style: press **Connect** in the video card and paste a Gemini API key (the clips are made by Gemini Omni 1.2 Flash); the clips are made in the background, saved in `~/Mnemo/Videos`, joined into one video (needs `ffmpeg`, e.g. `brew install ffmpeg`) and play right in the card with **Play video** (pause, seek, or open in your own player; **Cancel** stops a video while it is being made; if Gemini is busy, Mnemo waits and tries again by itself; **Video AI** can set a monthly limit, and videos that would pass it aren't made, and can turn the spoken narration off for music-only clips; every scene shares one recurring character and palette, and with ffmpeg the first scene is made first and shown to Gemini as a reference for the rest). Video files in a project play in their tab too. Each clip costs money on your Gemini account (up to 3 × 8 s per lesson, about $0.07 a second by news reports in December 2026): the card shows the estimate, nothing is made until you press **Make video** the first time, and **Video AI** shows this month's estimated total. Without a key, replies are placeholders. The **Palace** button (or the **Memory palace** tab) shows your **3D memory palace**: one crazy house per topic (candy cottage, mushroom, teapot, wizard tower) with one strange object per idea Claude taught you, such as *a bed covered in chocolate with a radio on top* for radio waves. Hover an object for its title; click it for the lesson, and **Edit** there to change its words, object, lesson or house (the pencil on a house card renames it or picks its style). Houses grow a room per four ideas and a floor per four rooms; scroll to lift the roofs off; click a house to go closer. Press **Walk & recall** on a house to be quizzed object by object: the camera glides from object to object, asks what it stands for, shows the answer and lesson (if you typed an answer and Claude is connected, Claude marks it: *Remembered*, *Half* or *Missed* with one sentence on what you got, and that grade becomes the highlighted button; one small, cheap Haiku request per typed answer, and you still choose the grade), and keeps your score per object (with **Walk the missed ones** at the end). Reviews are **spaced**: each object you remember comes back later (1, 3, 7, 14… days), one you only half remember comes back after the same wait again, each one you miss comes back at once, and **Review N due** walks just the due ones across every house. A badge on the **Palace** button and the **Memory palace** tab shows how many are due, and while Mnemo is in the background a notification reminds you (about once a day; the bell in the palace turns it off). Ideas arrive from Claude's replies and are kept in `~/Mnemo/Palace`. In the 3D workspace, a `wgpu` viewer (PBR, shadows, MSAA, outlines): drag = orbit, scroll = explode, Cmd/Ctrl+scroll = zoom, click a part for its own side chat (no AI attached yet). Under it, **run the engine**: Run/Pause, engine speed, throttle, slow motion, a cutaway that slices the block and head open, pistons coloured by stroke, combustion glow, approximate torque and power, **captions** that follow a chosen cylinder through each stroke and outline the part involved, and a synthesised **engine sound** (real pitch, or one pop per firing in slow motion). The **Open editor** button under the view opens an **Engine editor** tab (hidden until then, closable) that builds engines from a reusable **parts library** (every part of the demo engine plus your own saved parts): add parts in place, move, turn, resize, re-colour, repeat them per cylinder, save designs, and open them in the explorer to explode and run. Right sidebar with **Files** (all projects as a filterable tree; click a file to open it in a tab, with syntax highlighting for text) and **Activity** (project, a breakdown of steps by kind, expandable step lists and the files Mnemo wrote). |
| `mnemo-core` | Projects (folder per topic, file tree, path containment), saved chats, the activity log, the stored memory palace (with recall results and the spaced-repetition schedule), review reminders, video storyboards (subjects, style, settings) and adaptive teaching (approaches, the learner profile, quick checks and their reviews, teach-back feedback). |
| `mnemo-llm` | Claude through Anthropic's Messages API (streamed over SSE), Gemini's video model (Omni Flash, through the Interactions API), and where each provider's API key is kept (macOS Keychain). |
| `mnemo-brain` | Stub with the first real types only. |

## Run

```bash
cargo run -p mnemo-app                 # demo engine
cargo run -p mnemo-app -- model.glb    # your own glTF/GLB (one node per part works best)
cargo run -p mnemo-app -- --project ~/Mnemo/Projects/"How engines work"
cargo run -p mnemo-app -- --projects-dir /some/folder   # where new projects go (default ~/Mnemo/Projects)
cargo test --workspace
```

**Real answers:** press **Connect Claude** under the message box and paste an Anthropic API
key (create one at console.anthropic.com, under API keys). Or set `ANTHROPIC_API_KEY` before
starting the app. Pick Opus, Sonnet or Haiku 5.5 in the composer; the depth picker also sets
how hard Claude thinks. Each reply uses your API account.

On Linux, building needs the ALSA headers for audio (`sudo apt-get install libasound2-dev`).
To hear the engine sound without the app: `cargo run -p mnemo-app --example engine_sound -- engine.wav`.

Headless render check (writes PNGs, works with software Vulkan such as Mesa lavapipe):

```bash
cargo run -p mnemo-app --example snapshot -- out/
cargo run -p mnemo-app --example snapshot -- out/ palace   # the sample memory palace
cargo run -p mnemo-app --example snapshot -- out/ object   # every palace object on a grid
```

## For AI coding assistants

Start with [AGENTS.md](AGENTS.md): the written methods in `.claude/skills/` (3D models of any subject, making them move, chat animations, UI conventions, checking the app headless), the tools that render and screenshot results without a screen, and the checks to run before finishing.

## Not built yet

See [TODO.md](TODO.md). In short: more LLM providers (Claude is connected; OpenAI and local models are next), the Brain, palace editing, first-person walks and review reminders, voice, video, Blender bridge, hand tracking.
Not yet run on macOS/Metal; everything so far was verified on Linux with software Vulkan.
