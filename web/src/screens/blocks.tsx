/** The blocks of a reply, in the conversation. */

import { useEffect, useRef, useState } from "preact/hooks";
import { answer, app, ask, bump, call, go, toast } from "../engine";
import { canSpeak } from "../narrator";
import { canListen, listenOnce } from "../talk";
import type { Block } from "../types";
import { Button, Icon, Md } from "../ui";
import { Gap, Options, OrderGiven, Ordering, Sureness, Verdict } from "./checks";

type Of<T extends Block["type"]> = Extract<Block, { type: T }>;
type Where = { m: number; b: number };

export function BlockView({ block, m, b, live }: Where & { block: Block; live: boolean }) {
  switch (block.type) {
    case "text":
      return <Md text={block.text} />;
    case "picture":
      return <Show m={m} b={b} icon="picture" title={block.title} note={block.beats.length > 1 ? `Picture in ${block.beats.length} steps` : "Moving picture"} />;
    case "model":
      return <Show m={m} b={b} icon="models" title={block.title} note="3D model" />;
    case "palace":
      return (
        <Show m={m} b={b} icon="palace" title={`${block.topic} house`}
          note={block.items.length === 1 ? "1 new object in your memory palace" : `${block.items.length} new objects in your memory palace`} />
      );
    case "quiz":
      return <Quiz q={block} m={m} b={b} live={live} />;
    case "blank":
      return <Blank q={block} live={live} />;
    case "order":
      return <Order q={block} m={m} b={b} live={live} />;
    case "diagnose":
      return <Diagnose d={block} m={m} b={b} live={live} />;
    case "feedback":
      return <Feedback f={block} />;
    case "recall":
      return (
        <div class="card">
          <h4>What you remembered</h4>
          {block.items.map((i) => (
            <p>
              <b>{i.concept}</b> <span class="quiet">{i.level}</span>
              {i.note && <small>{i.note}</small>}
            </p>
          ))}
        </div>
      );
    case "transfer":
      return (
        <div class="card">
          <h4>Somewhere new</h4>
          <Md text={block.situation} />
          {block.shared && !live && <p class="quiet">What they share: {block.shared}</p>}
        </div>
      );
    case "cards":
      return (
        <div class="card">
          <h4>{block.cards.length === 1 ? "1 memory card" : `${block.cards.length} memory cards`}</h4>
          <p class="quiet">They come back in Review, a little later each time you remember them.</p>
          <Button onClick={() => go("cards")}>See cards</Button>
        </div>
      );
    case "problem":
      return (
        <div class="card">
          <h4>Work this out</h4>
          <Md text={block.task} />
          {live && <Steps />}
        </div>
      );
    case "marking":
      return (
        <div class="card">
          <Verdict right={block.solved}>
            {block.solved ? "Every step holds" : block.wrong === null ? "Right so far" : `Look at step ${block.wrong + 1} again`}
          </Verdict>
          {block.why && <Md text={block.why} />}
          {block.next && <Md text={block.next} />}
          {live && !block.solved && <Steps />}
        </div>
      );
    case "plan":
      return (
        <div class="card">
          <h4>Lessons to take in turn</h4>
          {block.steps.map((s, i) => (
            <button type="button" class="line" onClick={() => ask(`Teach me: ${s}`)}>
              <span>{i + 1}. {s}</span>
              <Icon name="send" size={14} />
            </button>
          ))}
        </div>
      );
    case "plot":
      return <Show m={m} b={b} icon="picture" title={block.title || "Graph"} note={block.sliders.length ? "Graph you can change" : "Graph"} />;
    case "say":
      return <Say s={block} />;
    case "code":
      return <Playground start={block.code} />;
    case "recap":
      return (
        <div class="card">
          <h4>{block.title}</h4>
          {block.lines.map((l) => (
            <p class={l.guest ? "quiet" : ""}>{l.text}</p>
          ))}
        </div>
      );
    default:
      return null;
  }
}

function Show({ m, b, icon, title, note }: Where & { icon: "picture" | "models" | "palace"; title: string; note: string }) {
  return (
    <button type="button" class="show" onClick={() => { app.onStage = { m, b }; bump(); }}>
      <Icon name={icon} />
      <span>
        {title}
        <small>{note}</small>
      </span>
    </button>
  );
}

function Quiz({ q, m, b, live }: Where & { q: Of<"quiz">; live: boolean }) {
  const [chosen, setChosen] = useState<number | null>(null);
  const [sure, setSure] = useState<boolean | null>(null);
  const [ruled, setRuled] = useState<number[]>([]);
  const canRule = q.options.length - ruled.length > 2;
  return (
    <div class="check">
      <h4>{q.question}</h4>
      <Options options={q.options} right={q.right} picked={q.picked} chosen={chosen} ruled={ruled} done={q.past} onChoose={live ? setChosen : undefined} />
      {q.past && (q.dontKnow || q.picked !== null) && (
        <Verdict right={q.picked === q.right}>
          {q.dontKnow ? "You didn't know yet" : q.picked === q.right ? "Right" : "Not this time"}
        </Verdict>
      )}
      {live && !q.past && (
        <>
          {chosen !== null && <Sureness sure={sure} onChange={setSure} />}
          <div class="row">
            <Button kind="main" disabled={chosen === null} onClick={() => answer({ kind: "quiz", m, b, pick: chosen, sure, ruled: ruled.length })}>
              Check
            </Button>
            {canRule && (
              <Button kind="quiet" onClick={() => {
                const k = call<number | null>("ruleOut", { m, b, ruled });
                if (k === null) return;
                setRuled([...ruled, k]);
                if (chosen === k) setChosen(null);
              }}>
                Rule one out
              </Button>
            )}
            <Button kind="quiet" onClick={() => answer({ kind: "quiz", m, b, pick: null })}>I don't know yet</Button>
          </div>
        </>
      )}
    </div>
  );
}

function Blank({ q, live }: { q: Of<"blank">; live: boolean }) {
  const [typed, setTyped] = useState("");
  const [hinted, setHinted] = useState(false);
  const send = () => answer({ kind: "blank", typed, hinted });
  if (q.past || !live) {
    const right = q.grade === "right" || q.grade === "close";
    return (
      <div class="check">
        {q.task && <h4>{q.task}</h4>}
        <p>{q.gap[0]}<b class="filled">{q.past ? q.answer : "…"}</b>{q.gap[1]}</p>
        {q.grade && (
          <Verdict right={right}>
            {q.grade === "dontknow" ? "You didn't know yet" : q.grade === "wrong" ? `You wrote “${q.typed}”` : q.grade === "close" ? "Right, apart from the spelling" : "Right"}
          </Verdict>
        )}
        {q.past && q.why && <p class="quiet">{q.why}</p>}
      </div>
    );
  }
  return (
    <div class="check">
      <h4>{q.task || "Fill in the gap"}</h4>
      <Gap gap={q.gap} before={q.before} after={q.after} typed={typed} onType={setTyped} onEnter={send} />
      {hinted && <p class="quiet">{q.hint}</p>}
      <div class="row">
        <Button kind="main" disabled={!typed.trim()} onClick={send}>Check</Button>
        {!hinted && q.hint && <Button kind="quiet" onClick={() => setHinted(true)}>Give me a hint</Button>}
        <Button kind="quiet" onClick={() => answer({ kind: "blank", typed: null })}>I don't know yet</Button>
      </div>
    </div>
  );
}

function Order({ q, m, b, live }: Where & { q: Of<"order">; live: boolean }) {
  return (
    <div class="check">
      <h4>{q.prompt}</h4>
      {q.past || !live ? (
        q.past && <OrderGiven steps={q.steps} given={q.given} why={q.why} />
      ) : (
        <Ordering steps={q.steps} shown={q.shown} onDone={(order) => answer({ kind: "order", m, b, order })} />
      )}
    </div>
  );
}

function Diagnose({ d, m, b, live }: Where & { d: Of<"diagnose">; live: boolean }) {
  // undefined: not answered. null: "I don't know yet".
  const [picks, setPicks] = useState<(number | null | undefined)[]>(d.questions.map(() => undefined));
  if (!live) return <p class="quiet">Mnemo asked what you already knew.</p>;
  const set = (i: number, k: number | null) => setPicks(picks.map((p, j) => (j === i ? k : p)));
  return (
    <div class="check">
      <h4>Before we start</h4>
      <p class="quiet">So the lesson starts where you are. A guess is fine.</p>
      {d.questions.map((q, i) => (
        <fieldset>
          <legend>{q.question}</legend>
          <Options options={q.options} right={-1} picked={null} chosen={picks[i] ?? null} done={false} onChoose={(k) => set(i, k)} />
          <button type="button" class={`option ${picks[i] === null ? "chosen" : ""}`} onClick={() => set(i, null)}>I don't know yet</button>
        </fieldset>
      ))}
      <div class="row">
        <Button kind="main" disabled={picks.some((p) => p === undefined)} onClick={() => answer({ kind: "diagnose", m, b, picks })}>Start the lesson</Button>
        <Button kind="quiet" onClick={() => answer({ kind: "diagnose", m, b, picks: [] })}>Skip</Button>
      </div>
    </div>
  );
}

function Feedback({ f }: { f: Of<"feedback"> }) {
  const part = (title: string, items: string[]) =>
    items.length > 0 && (
      <>
        <h5>{title}</h5>
        <ul>{items.map((i) => <li>{i}</li>)}</ul>
      </>
    );
  return (
    <div class="card">
      <h4>Your explanation: {f.level}</h4>
      {part("You had", f.right)}
      {part("Missing", f.missing)}
      {part("Mixed up", f.mixedUp)}
    </div>
  );
}

function Steps() {
  const [text, setText] = useState("");
  const chat = call("chat");
  return (
    <>
      <textarea rows={4} aria-label="Your steps, one on each line" placeholder={"Your steps, one on each line"} value={text} onInput={(e) => setText(e.currentTarget.value)} />
      <Button kind="main" disabled={!text.trim()} onClick={() => answer({ kind: "steps", concept: chat.concept ?? "this problem", text })}>
        Check my steps
      </Button>
    </>
  );
}

// ---- Graph ----------------------------------------------------------------------------------

type Curves = {
  x: [number, number];
  y: [number, number];
  curves: { label: string; text: string; points: [number, number | null][] }[];
  marks: { x: number; y: number; label: string }[];
} | null;

const INKS = ["#6F9FD8", "#E0736F", "#8FBF8A", "#D9B36C", "#B79AD6", "#7FC3C0"];

function ticks([a, b]: [number, number]): number[] {
  const rough = (b - a) / 5;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((k) => k * power).find((s) => s >= rough) ?? rough;
  const out = [];
  for (let v = Math.ceil(a / step) * step; v <= b + step * 1e-6; v += step) out.push(+v.toPrecision(10));
  return out;
}

export function Plot({ p }: { p: Of<"plot"> }) {
  const [values, setValues] = useState(p.sliders.map((s) => s.value));
  const c = call<Curves>("plot", { source: p.source, values });
  if (!c) return null;
  const W = 320, H = 210, L = 30, B = 18;
  const X = (x: number) => L + ((x - c.x[0]) / (c.x[1] - c.x[0])) * (W - L - 6);
  const Y = (y: number) => H - B - ((y - c.y[0]) / (c.y[1] - c.y[0])) * (H - B - 6);
  const path = (points: [number, number | null][]) => {
    let d = "";
    let up = true;
    for (const [x, y] of points) {
      if (y === null || y < c.y[0] - (c.y[1] - c.y[0]) || y > c.y[1] + (c.y[1] - c.y[0])) { up = true; continue; }
      d += `${up ? "M" : "L"}${X(x).toFixed(1)} ${Y(y).toFixed(1)}`;
      up = false;
    }
    return d;
  };
  return (
    <div class="plot">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`Graph of ${c.curves.map((k) => k.label || k.text).join(", ")}`}>
        <clipPath id={`in-${p.source.length}`}><rect x={L} y={4} width={W - L - 4} height={H - B - 4} /></clipPath>
        {ticks(c.x).map((v) => <g><line x1={X(v)} x2={X(v)} y1={4} y2={H - B} class={v === 0 ? "axis" : "grid"} /><text x={X(v)} y={H - 5} text-anchor="middle">{v}</text></g>)}
        {ticks(c.y).map((v) => <g><line x1={L} x2={W - 4} y1={Y(v)} y2={Y(v)} class={v === 0 ? "axis" : "grid"} /><text x={L - 4} y={Y(v) + 3} text-anchor="end">{v}</text></g>)}
        <g clip-path={`url(#in-${p.source.length})`}>
          {c.curves.map((k, i) => <path d={path(k.points)} fill="none" stroke={INKS[i % INKS.length]} stroke-width="2" />)}
          {c.marks.map((k) => <g><circle cx={X(k.x)} cy={Y(k.y)} r="3.5" fill="#F1F2F3" /><text class="mark" x={X(k.x) + 6} y={Y(k.y) - 6}>{k.label}</text></g>)}
        </g>
      </svg>
      <p class="legend">{c.curves.map((k, i) => <span><i style={{ background: INKS[i % INKS.length] }} />{k.label || k.text}</span>)}</p>
      {p.sliders.map((s, i) => (
        <label class="slider">
          <span>{s.name} = {+values[i].toFixed(2)}</span>
          <input type="range" min={s.min} max={s.max} step="any" value={values[i]}
            onInput={(e) => setValues(values.map((v, j) => (j === i ? +e.currentTarget.value : v)))} />
        </label>
      ))}
    </div>
  );
}

// ---- Say it ---------------------------------------------------------------------------------

type Tried = { summary: string; perfect: boolean; words: { word: string; mark: string; heard: string | null }[]; help: string };

function Say({ s }: { s: Of<"say"> }) {
  const [tried, setTried] = useState<Tried | null>(null);
  const [listening, setListening] = useState(false);
  const hear = () => {
    const u = new SpeechSynthesisUtterance(s.phrase);
    u.rate = 0.85;
    speechSynthesis.cancel();
    speechSynthesis.speak(u);
  };
  return (
    <div class="card">
      <h4>{s.phrase}</h4>
      <p class="quiet">{[s.sounds, s.meaning].filter(Boolean).join(" · ")}</p>
      {tried && (
        <>
          <p>{tried.words.map((w) => <span class={`word ${w.mark}`} title={w.heard ? `Heard: ${w.heard}` : undefined}>{w.word} </span>)}</p>
          <p class="quiet">{tried.summary}</p>
        </>
      )}
      <div class="row">
        {canSpeak && <Button icon="sound" onClick={hear}>Hear it</Button>}
        {canListen && (
          <Button icon="mic" disabled={listening} onClick={() => {
            setListening(true);
            listenOnce(navigator.language, (heard, final) => final && setTried(call("saySaid", { phrase: s.phrase, heard })),
              (error) => { setListening(false); if (error) toast(error, true); });
          }}>
            {listening ? "Listening…" : "Say it"}
          </Button>
        )}
        {tried && !tried.perfect && <Button kind="quiet" onClick={() => ask(tried.help)}>Help me say it</Button>}
      </div>
    </div>
  );
}

// ---- Playground -----------------------------------------------------------------------------

type Ran = { lines: string[]; error: string | null };

/** Runs code in a frame that shares nothing with this page (public/sandbox.html). */
function Playground({ start }: { start: string }) {
  const [code, setCode] = useState(start);
  const [ran, setRan] = useState<Ran | null>(null);
  const [run, setRun] = useState(0);
  const frame = useRef<HTMLIFrameElement>(null);
  const latest = useRef(code);
  latest.current = code;
  useEffect(() => {
    if (!run) return;
    const hear = (e: MessageEvent) => {
      const w = frame.current?.contentWindow;
      if (!w || e.source !== w) return;
      if (e.data?.ready) return w.postMessage(latest.current, "*");
      const lines = Array.isArray(e.data?.lines) ? e.data.lines.map(String) : [];
      setRan({ lines, error: e.data?.error ? String(e.data.error) : null });
      setRun(0);
    };
    addEventListener("message", hear);
    return () => removeEventListener("message", hear);
  }, [run]);
  const out = ran && [...ran.lines, ...(ran.error ? [ran.error] : [])].join("\n");
  return (
    <div class="card code">
      <h4>Try the code</h4>
      <textarea spellcheck={false} rows={Math.min(16, code.split("\n").length + 1)} aria-label="JavaScript" value={code} onInput={(e) => setCode(e.currentTarget.value)} />
      <div class="row">
        <Button kind="main" disabled={run > 0} onClick={() => { setRan(null); setRun(run + 1); }}>{run ? "Running…" : "Run"}</Button>
        {ran && (
          <Button kind="quiet" onClick={() => ask(`I ran this in the playground:\n\n\`\`\`javascript\n${code}\n\`\`\`\n\nIt gave:\n\n\`\`\`\n${out || "(nothing)"}\n\`\`\`\n\nCan you explain what happened?`)}>
            Explain what happened
          </Button>
        )}
      </div>
      {ran && <pre class={ran.error ? "no" : ""}>{out || "It ran and printed nothing."}</pre>}
      {run > 0 && <iframe ref={frame} key={run} src="./sandbox.html" sandbox="allow-scripts" title="Running the code" hidden />}
    </div>
  );
}
