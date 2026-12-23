# Mnemo on the web

The same tutor as the Mac app, in a browser. The teaching is Mnemo's own Rust code
(`crates/mnemo-web`, compiled to WebAssembly); the page draws it, with Three.js for 3D.

There is no server. Lessons, cards and the palace are kept in the browser (IndexedDB), and the
learner's own Claude key (localStorage) is sent only to `api.anthropic.com`.

## Build

Once:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # the wasm-bindgen version in Cargo.lock
cd web && npm install
```

Then, in `web/`:

```bash
npm run engine    # the Rust part, into src/engine/ (again after changing any crate)
npm run dev       # the page while working on it
npm run build     # the finished page, into dist/: put it on any static host over https
npm run preview   # look at the finished page
```

Opening `dist/index.html` straight from the disk doesn't work: browsers load modules and
WebAssembly only from a server.

## Check

```bash
npm run check           # types
npm test                # every screen in Chromium against the stand-in Claude (needs Playwright)
npm test -- shots       # the same, with a picture of each screen in test/shots/
npm test -- palace      # only the tests with "palace" in their name
cargo test -p mnemo-web # the engine alone
```

To try lessons by hand without a real key: `python3 scripts/mock_claude.py 8765 /tmp/mock.log`,
then `VITE_CLAUDE_URL=/claude npm run dev` and connect with `sk-ant-test-key-1234`.

## VR

In a headset's own browser (Meta Quest first), **Memory palace** has **Walk there in VR** and
every 3D model has **See it in VR**. The buttons show only where the browser says it can do VR,
and VR needs the page on https.

To try it without a headset, add Meta's Immersive Web Emulator to Chrome, turn it on for the
page and reload. `npm test -- "in VR"` does the same with the emulator's own code (`iwer`).

## Keep it safe

- Claude's words are shown through `src/md.ts` only (DOMPurify); never set HTML any other way.
- The page's policy (`vite.config.ts`) allows connections to Anthropic and itself, nothing else.
- Code from a lesson runs in `public/sandbox.html`, framed with `sandbox="allow-scripts"` and
  nothing more, so it can't see the key. Never add `allow-same-origin`.
