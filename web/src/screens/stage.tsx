/** The stage: the lesson's picture, what is being said, and the talking controls. */

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { app, ask, bump, call, message, model, narrator, newLesson, onStage, palaceStage, picture, setAloud } from "../engine";
import { canSpeak } from "../narrator";
import type { Block, Chat } from "../types";
import { Button } from "../ui";
import { Plot } from "./blocks";
import { ThreeD } from "./three";

const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

export function Stage({ chat }: { chat: Chat }) {
  const s = onStage(chat);
  const key = s && `${chat.id}/${s.m}/${s.b}`;
  const msg = s && message(chat, s.m);
  const block = s && msg?.who === "mnemo" ? msg.blocks[s.b] : undefined;
  const latest = s?.m === chat.count - 1;

  // How much had been said when the picture came up, so its steps fit the lines after it.
  useEffect(() => {
    if (!s || !latest) return;
    const { lines, known } = call("lines", { i: s.m, b: s.b });
    narrator.known = Math.min(known, lines.length);
  }, [key, chat.streaming]);

  const title = (block && "title" in block && block.title) || chat.title;
  const beats = block?.type === "picture" ? block.beats : [];
  const waiting = chat.streaming && !narrator.lines.length;
    return (
    <section class={`stage ${block ? "" : "words"}`} aria-label="The board">
      <header>
        <h2>{title}</h2>
        <span class="space" />
        <Button class="square" icon="plus" title="New lesson" aria-label="New lesson" onClick={newLesson} />
        {canSpeak && (
          <Button class="square" icon={narrator.aloud ? "sound" : "mute"} title={narrator.aloud ? "Stop reading aloud" : "Read aloud"}
            aria-label="Read aloud" aria-pressed={narrator.aloud} onClick={() => setAloud(!narrator.aloud)} />
        )}
      </header>
      <div class="picture">
        {!s || !block ? (
          <div class="empty" aria-hidden="true">{waiting && <span class="pulse" />}</div>
        ) : block.type === "picture" ? (
          <Picture key={key!} m={s.m} b={s.b} block={block} follow={latest} />
        ) : block.type === "model" ? (
          <ThreeD key={key!} make={() => model(s.m, s.b)} />
        ) : block.type === "plot" ? (
          <Plot key={key!} p={block} />
        ) : (
          <PalaceHere key={key!} topic={(block as Extract<Block, { type: "palace" }>).topic} />
        )}
      </div>
      <footer>
        <p class="caption" aria-live="polite">
          {app.waiting || narrator.current || (waiting ? (chat.thinking ? "Thinking about how to explain it…" : "One moment…") : "")}
        </p>
        <div class="controls">
          {narrator.lines.length > 0 && (
            <>
              {narrator.finished ? null : narrator.paused ? (
                <Button icon="play" onClick={() => narrator.resume()}>Carry on</Button>
              ) : (
                <Button icon="pause" onClick={() => narrator.pause()}>Pause</Button>
              )}
              <Button icon="again" onClick={() => narrator.again()}>{narrator.finished ? "From the start" : "Say that again"}</Button>
              <Button kind="quiet" aria-pressed={narrator.rate < 1} onClick={() => narrator.setRate(narrator.rate < 1 ? 1 : 0.8)}>
                {narrator.rate < 1 ? "Normal speed" : "Slower"}
              </Button>
            </>
          )}
          <span class="space" />
          {beats.length > 1 && latest && <StepBar beats={beats} />}
        </div>
      </footer>
    </section>
  );
}

function StepBar({ beats }: { beats: string[] }) {
  const at = narrator.beat(beats.length);
  return (
    <div class="steps">
      <span class="quiet">Step {at + 1} of {beats.length}</span>
      <div class="bars">
        {beats.map((b, k) => (
          <button type="button" class={k <= at ? "on" : ""} title={b} aria-label={`Step ${k + 1}: ${b}`} onClick={() => narrator.goTo(k, beats.length)} />
        ))}
      </div>
    </div>
  );
}

const W = 320, H = 200;

function Picture({ m, b, block, follow }: { m: number; b: number; block: Extract<Block, { type: "picture" }>; follow: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [covered, setCovered] = useState(block.predict);
  const [picked, setPicked] = useState<string | null>(null);
  const pic = useMemo(() => picture(m, b), []);
  const beats = Math.max(1, block.beats.length);
  // When this step came on, and how long the one before it was up.
  const at = useRef({ beat: 0, since: performance.now(), before: 0 });
  const pickedRef = useRef(picked);
  pickedRef.current = picked;
  const [own, setOwn] = useState(0);
  const ownRef = useRef(own);
  ownRef.current = own;

  useEffect(() => () => pic?.free(), []);
  useEffect(() => {
    if (!pic || covered) return;
    const c = canvas.current!;
    const ctx = c.getContext("2d")!;
    let frame = 0;
    const draw = () => {
      frame = requestAnimationFrame(draw);
      const { clientWidth: w = 0, clientHeight: h = 0 } = box.current ?? {};
      if (!w || !h) return;
      const dpr = Math.min(2, devicePixelRatio);
      const scale = Math.min(w / W, h / H);
      const [cw, ch] = [Math.round(W * scale * dpr), Math.round(H * scale * dpr)];
      if (c.width !== cw || c.height !== ch) {
        c.width = cw;
        c.height = ch;
        c.style.width = `${W * scale}px`;
        c.style.height = `${H * scale}px`;
      }
      const now = performance.now();
      const beat = follow ? narrator.beat(beats) : ownRef.current;
      const a = at.current;
      if (beat !== a.beat) at.current = { beat, before: beat === a.beat + 1 ? (now - a.since) / 1000 : 0, since: now };
      const secs = still() ? 6 : (now - at.current.since) / 1000;
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, cw, ch);
      ctx.scale(cw / W, ch / H);
      pic.draw(ctx, at.current.beat, secs, at.current.before, pickedRef.current);
    };
    draw();
    return () => cancelAnimationFrame(frame);
  }, [covered, follow]);

  if (covered) {
    return (
      <div class="covered">
        <h3>What do you think will happen?</h3>
        <p class="quiet">Say it to yourself first. Guessing makes the answer stick, right or wrong.</p>
        <Button kind="main" onClick={() => setCovered(false)}>Show me</Button>
      </div>
    );
  }
  const step = follow ? narrator.beat(beats) : own;
  return (
    <div class="canvas" ref={box}>
      <canvas
        ref={canvas}
        role="img"
        aria-label={`${block.title}. ${block.beats[step] ?? ""}`}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          const a = at.current;
          setPicked(pic?.thing_at(a.beat, (performance.now() - a.since) / 1000, ((e.clientX - r.left) / r.width) * W, ((e.clientY - r.top) / r.height) * H) ?? null);
        }}
      />
      {picked && (
        <div class="pick">
          <b>{picked}</b>
          <Button onClick={() => { ask(`What does “${picked}” do in this picture?`); setPicked(null); }}>Ask about it</Button>
          <Button kind="quiet" class="square" icon="close" aria-label="Close" onClick={() => setPicked(null)} />
        </div>
      )}
      {block.beats[step] && <p class="beat">{block.beats[step]}</p>}
      {!follow && beats > 1 && (
        <div class="older">
          <Button kind="quiet" disabled={own === 0} onClick={() => setOwn(own - 1)}>Back</Button>
          <span class="quiet">Step {own + 1} of {beats}</span>
          <Button kind="quiet" disabled={own + 1 >= beats} onClick={() => setOwn(own + 1)}>Next</Button>
        </div>
      )}
    </div>
  );
}

function PalaceHere({ topic }: { topic: string }) {
  const house = call("palace").houses.findIndex((h: { topic: string }) => h.topic.toLowerCase() === topic.toLowerCase());
  if (house < 0) return <div class="empty" />;
  return <ThreeD make={() => palaceStage(house)} bare onPick={() => { app.view = "palace"; bump(); }} />;
}
