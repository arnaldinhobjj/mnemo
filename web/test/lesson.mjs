/**
 * Mnemo in a real browser (Chromium) against the stand-in Claude. Run it with
 *   npm run test            (after `npm run engine`)
 *   npm run test -- shots   (also saves a picture of every screen to web/test/shots/)
 * Nothing here needs a real key or costs anything.
 */
import { spawn, execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const web = join(dirname(fileURLToPath(import.meta.url)), "..");
const need = createRequire(import.meta.url);
let playwright;
try {
  playwright = need("playwright");
} catch {
  // Not one of the page's own packages: use the machine's.
  playwright = createRequire(execFileSync("npm", ["root", "-g"]).toString().trim() + "/")("playwright");
}

const KEY = "sk-ant-test-key-1234";
const [PORT, MOCK] = [4180, 8780];
const HOME = `http://127.0.0.1:${PORT}/`;
const shots = process.argv.includes("shots") && join(web, "test/shots");
if (shots) mkdirSync(shots, { recursive: true });

const vite = join(web, "node_modules/.bin/vite");
const env = { ...process.env, VITE_CLAUDE_URL: "/claude", MOCK_CLAUDE: `http://127.0.0.1:${MOCK}`, MOCK_THINK_SECS: "0.3", MOCK_CLAUDE_BUSY: "0" };
execFileSync(vite, ["build", "--outDir", "dist-test", "--logLevel", "warn"], { cwd: web, env, stdio: "inherit" });
const servers = [
  spawn("python3", [join(web, "../scripts/mock_claude.py"), String(MOCK), "/dev/null"], { env, stdio: "ignore" }),
  spawn(vite, ["preview", "--outDir", "dist-test", "--port", String(PORT), "--strictPort", "--bypass-lock", "--host", "127.0.0.1"], { cwd: web, env, stdio: "ignore" }),
];
process.on("exit", () => servers.forEach((s) => s.kill()));
for (let i = 0; ; i++) {
  if (await fetch(HOME).then((r) => r.ok, () => false)) break;
  if (i > 50) throw new Error("The page never came up");
  await new Promise((ok) => setTimeout(ok, 200));
}
const browser = await playwright.chromium.launch({ args: ["--enable-unsafe-swiftshader"] });

/** A new learner's browser, with ways to do what a learner does. */
async function learner({ key = KEY, days = 0, init, ...options } = {}) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 850 }, deviceScaleFactor: shots ? 2 : 1, ...options });
  const page = await context.newPage();
  page.setDefaultTimeout(20000);
  const errors = [];
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  page.on("pageerror", (e) => errors.push(String(e.stack ?? e)));
  if (key) await page.addInitScript((k) => window === top && localStorage.setItem("mnemo-claude-key", k), key);
  if (init) await page.addInitScript(init);
  const me = {
    page, context, errors,
    /** Comes back to a screen after some days. */
    async at(view = "learn", later = days) {
      if (later) await page.addInitScript((d) => { const now = Date.now.bind(Date); Date.now = () => now() + d * 864e5; }, later);
      await page.goto(`${HOME}#${view}`);
      await page.reload();
      await page.waitForSelector("nav");
    },
    button: (name) => page.getByRole("button", { name, exact: true }),
    see: (text) => page.getByText(text).first().waitFor(),
    async ask(text) {
      await page.getByLabel("Your question").fill(text);
      await page.keyboard.press("Enter");
      await me.replied();
    },
    async replied() {
      await page.waitForTimeout(150);
      await me.button("Stop").waitFor({ state: "detached" });
    },
    shot: async (name) => shots && page.screenshot({ path: join(shots, `${name}.png`) }),
  };
  await me.at("learn", 0);
  return me;
}

/** Whether anything but the background is drawn on a canvas. */
const drawn = (page, selector) =>
  page.locator(selector).evaluate((c) => {
    const copy = document.createElement("canvas");
    [copy.width, copy.height] = [c.width, c.height];
    const x = copy.getContext("2d");
    x.drawImage(c, 0, 0);
    return x.getImageData(0, 0, c.width, c.height).data.some((v, i) => i % 4 === 3 && v > 0);
  });

const tests = {
  async "a first lesson: connect, ask, see the picture, and find it again"() {
    const me = await learner({ key: null });
    await me.see("What do you want to understand?");
    await me.shot("home");
    await me.page.getByLabel("Your question").fill("How does the heart pump blood?");
    await me.page.keyboard.press("Enter");
    await me.page.getByLabel("Your key").fill("nonsense");
    await me.see("Claude keys start with sk-ant-.");
    await me.shot("connect");
    await me.page.getByLabel("Your key").fill(KEY);
    await me.button("Connect").click();
    await me.replied();
    await me.see(/Step \d of 4/);
    assert(await drawn(me.page, ".canvas canvas"));
    await me.page.getByLabel(/^Step 2:/).click();
    await me.see("Step 2 of 4");
    await me.page.waitForTimeout(1500);
    await me.shot("lesson");
    await me.at("lessons");
    await me.see("How does the heart pump blood?");
    await me.shot("lessons");
    await me.page.locator(".open").first().click();
    await me.see("Which side do you think has the thicker wall");
    return me;
  },

  async "a wrong answer is explained, and comes back in a review days later"() {
    const me = await learner();
    await me.ask("How does a camshaft work?");
    await me.see("Made 3 memory cards");
    await me.page.getByRole("radio", { name: "200" }).click();
    await me.button("Sure").click();
    await me.shot("check");
    await me.button("Check").click();
    await me.replied();
    await me.see("Not this time");
    await me.see("The right answer is");
    await me.at("review", 3);
    await me.see("1 quick check and 3 memory cards");
    await me.shot("review-start");
    await me.button("Start").click();
    let [turned, picked] = [0, 0];
    for (let i = 0; i < 12 && !(await me.button("Done").count()); i++) {
      if (await me.button("Show the answer").count()) {
        await me.button("Show the answer").click();
        await me.see("How well did you remember it?");
        if (!turned++) await me.shot("review");
        await me.button("I remembered it").click();
      } else {
        await me.page.getByRole("radio", { name: "50", exact: true }).click();
        await me.button("Check").click();
        await me.see("Right answer");
        picked++;
        await me.button("Next").click();
      }
      await me.page.waitForTimeout(80);
    }
    assert.deepEqual([turned, picked], [3, 1]);
    await me.see("4 of 4 remembered");
    await me.shot("review-done");
    await me.button("Done").click();
    await me.at("you");
    await me.see("Remembered");
    await me.shot("you");
    await me.at("map");
    await me.page.locator(".node", { hasText: "Not taught yet" }).click();
    await me.button("Learn it").waitFor();
    await me.shot("map");
    return me;
  },

  async "the memory palace is walked and an object remembered"() {
    const me = await learner();
    await me.ask("How does a camshaft work?");
    await me.at("palace");
    await me.page.locator(".gl canvas").waitFor();
    await me.page.waitForTimeout(1200);
    await me.shot("palace");
    await me.button("Revisit 3 objects").click();
    await me.see("What does this stand for?");
    await me.page.waitForTimeout(1200);
    await me.shot("palace-object");
    await me.button("Show me").click();
    await me.button("I remembered it").click();
    await me.see("What does this stand for?");
    await me.at("palace");
    await me.button("Revisit 2 objects").waitFor();
    return me;
  },

  async "3D models run, come apart and are cut open"() {
    const me = await learner();
    await me.at("models");
    await me.button("Cut it open").click();
    await me.button("Run").click();
    await me.page.waitForTimeout(1500);
    await me.shot("engine-cut");
    await me.button("Pause").click();
    await me.button("Close it up").click();
    await me.page.getByLabel("Pull apart").fill("0.6");
    await me.page.waitForTimeout(800);
    await me.shot("engine-apart");
    await me.page.getByRole("button", { name: "Walking spider robot" }).click();
    await me.button("Run").click();
    await me.page.waitForTimeout(1500);
    await me.shot("spider");
    await me.at("learn");
    await me.ask("Show me a pendulum");
    await me.page.locator(".gl canvas").waitFor();
    await me.button("Run").click();
    await me.page.getByLabel(/^Length/).fill("1.5");
    await me.page.waitForTimeout(600);
    await me.shot("lesson-model");
    return me;
  },

  async "every kind of check and block works"() {
    const me = await learner();
    await me.ask("Test me with a blank");
    await me.button("Give me a hint").first().click();
    await me.page.getByLabel("The missing words").fill("half");
    await me.button("Check").click();
    await me.replied();
    await me.see("Exactly:");
    await me.ask("Put the strokes in order");
    for (const s of ["Intake", "Compression", "Power", "Exhaust"]) await me.page.locator(".option.step", { hasText: new RegExp(s, "i") }).click();
    await me.shot("order");
    await me.button("Check").click();
    await me.replied();
    await me.see("Exactly right: in, squeeze, bang, out.");
    await me.ask("Draw a parabola");
    await me.page.locator(".plot input").fill("-2");
    await me.see("c = -2");
    await me.shot("graph");
    await me.ask("Teach me loops in JavaScript");
    await me.button("Run").click();
    await me.page.locator("pre", { hasText: "4 10" }).waitFor();
    await me.shot("code");
    await me.ask("Give me a problem to work out step by step");
    await me.page.getByLabel("Your steps, one on each line").fill("100 / 2 = 50");
    await me.button("Check my steps").click();
    await me.replied();
    await me.button("Teach it back").first().click();
    await me.page.getByLabel(/^Explain /).fill("The crank drives the cam at half speed.");
    await me.button("Send").click();
    await me.replied();
    await me.see("Your explanation:");
    return me;
  },

  async "code from a lesson can't reach the page, the key or the network"() {
    const me = await learner();
    await me.ask("Teach me loops in JavaScript");
    const run = async (code) => {
      await me.page.getByLabel("JavaScript").fill(code);
      await me.button("Run").click();
      await me.page.locator(".code pre").waitFor();
      return me.page.locator(".code pre").textContent();
    };
    assert.equal(await run("console.log(typeof localStorage, typeof document, typeof parent)"), "undefined undefined undefined");
    assert.match(await run("fetch('/').then(() => console.log('got out'), () => console.log('blocked')); const t = Date.now(); while (Date.now() - t < 50);"), /^(?!.*got out)/);
    assert.match(await run("while (true) {}"), /Stopped after 3 seconds/);
    assert.match(await run("nope()"), /nope is not defined/);
    // The refused request is the point of this one.
    me.errors = me.errors.filter((e) => !/Content Security Policy|connect-src/.test(e));
    return me;
  },

  async "a reply's HTML never runs"() {
    const me = await learner();
    await me.page.route("**/claude/v1/messages", (r) => {
      const d = (v) => `data: ${JSON.stringify(v)}\n\n`;
      const text = `Safe <img src=x onerror="window.hacked=1"><script>window.hacked=1</script> [a](javascript:window.hacked=1) <b>bold</b>`;
      return r.fulfill({ contentType: "text/event-stream", body: d({ type: "message_start", message: { model: "x", usage: {} } }) + d({ type: "content_block_delta", delta: { type: "text_delta", text } }) + d({ type: "message_delta", delta: { stop_reason: "end_turn" }, usage: {} }) + d({ type: "message_stop" }) });
    });
    await me.ask("Hello");
    await me.see("bold");
    assert.equal(await me.page.locator(".md img, .md script, .md a[href^=javascript]").count(), 0);
    assert.equal(await me.page.evaluate(() => window.hacked), undefined);
    return me;
  },

  async "a busy Claude is waited for, and a bad key is asked for again"() {
    const me = await learner({ key: "sk-ant-wrong" });
    let busy = 1;
    await me.page.route("**/claude/v1/messages", (r) => (busy-- > 0 ? r.fulfill({ status: 529, contentType: "application/json", body: "{}" }) : r.continue()));
    await me.page.getByLabel("Your question").fill("Why does the Moon change shape?");
    await me.page.keyboard.press("Enter");
    await me.see("Claude is busy right now");
    await me.see("Change your Claude key");
    await me.page.getByLabel("Your key").fill(KEY);
    await me.button("Connect").click();
    await me.button("Ask again").click();
    await me.replied();
    await me.see("The Moon makes no light of its own");
    // The browser itself logs the refusals.
    me.errors = me.errors.filter((e) => !/status of (401|529)/.test(e));
    return me;
  },

  async "talking: it reads aloud, hears a question, and can be broken into"() {
    const me = await learner({
      init: () => {
        window.said = [];
        const synth = { speak: (u) => { said.push(u.text); window.saying = u; }, cancel: () => (window.saying = null) };
        Object.defineProperty(window, "speechSynthesis", { value: synth });
        window.SpeechSynthesisUtterance = class { constructor(t) { this.text = t; } };
        window.webkitSpeechRecognition = window.SpeechRecognition = class { start() { window.ear = this; } abort() {} };
        window.hear = (t) => ear.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: t }], { isFinal: true })] });
      },
    });
    const { page } = me;
    await me.button("Talk").click();
    await me.see("Listening.");
    await page.evaluate(() => hear("How does the heart pump blood"));
    await page.waitForFunction(() => said.length === 1);
    assert.match(await page.evaluate(() => said[0]), /^Your heart is two pumps/);
    await me.replied();
    await me.shot("talking");
    // Its own voice in the microphone is not the learner.
    await page.evaluate(() => hear("your heart is two pumps side by side"));
    await page.waitForTimeout(1200);
    assert.equal(await page.locator(".mine").count(), 1);
    await page.evaluate(() => hear("wait"));
    await me.button("Carry on").waitFor();
    await page.evaluate(() => hear("carry on"));
    await me.button("Pause").waitFor();
    const sent = page.waitForRequest("**/claude/v1/messages");
    await page.evaluate(() => hear("what is a valve"));
    assert.match((await sent).postData(), /what is a valve/);
    await me.see("A valve is a one-way door");
    return me;
  },

  async "one tab at a time, and a phone fits"() {
    const me = await learner({ viewport: { width: 390, height: 844 } });
    await me.ask("Why does the Moon change shape?");
    await me.page.waitForTimeout(1200);
    await me.shot("phone");
    const wide = await me.page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
    assert(!wide, "nothing sticks out sideways");
    const second = await me.context.newPage();
    await second.goto(HOME);
    await second.getByText("Mnemo is open in another tab").waitFor();
    return me;
  },
};

const only = process.argv.slice(2).filter((a) => a !== "shots");
const list = Object.entries(tests).filter(([name]) => !only.length || only.some((o) => name.includes(o)));
let failed = 0;
// Three at a time: each has a browser page drawing pictures.
const next = async () => {
  for (let t; (t = list.shift()); ) {
    const [name, run] = t;
    const began = Date.now();
    try {
      const me = await run();
      assert.deepEqual(me.errors, [], "errors in the console");
      await me.context.close();
      console.log(`ok    ${name} (${((Date.now() - began) / 1000).toFixed(1)} s)`);
    } catch (e) {
      failed++;
      console.log(`FAIL  ${name}\n${e.stack ?? e}`);
    }
  }
};
await Promise.all([next(), next(), next()]);
await browser.close();
console.log(failed ? `${failed} failed` : "All passed");
process.exit(failed ? 1 : 0);
