import { useEffect, useRef, useState } from "preact/hooks";
import { act, app, ask, bump, call, go, message, openLesson } from "../engine";
import type { Chat, Home as HomeData } from "../types";
import { Button, Icon } from "../ui";
import { BlockView } from "./blocks";
import { Composer } from "./composer";
import { Stage } from "./stage";

export function Learn() {
  const chat = call<Chat>("chat");
  if (!chat.count) return <Home />;
  return (
    <div class="lesson">
      <Stage chat={chat} />
      <Conversation chat={chat} />
    </div>
  );
}

function Home() {
  const h = call<HomeData>("home");
  const start = () => {
    if (act("reviewStart", {})) go("review");
  };
  return (
    <div class="page home">
      <div class="column">
        <h1>What do you want to understand?</h1>
        <p class="lead">Say it or type it. Mnemo draws while it explains, and you can interrupt at any point.</p>
        <Composer placeholder="Ask anything" focus />
        {!app.key && (
          <p class="connect">
            <span>Mnemo teaches with your own Claude key.</span>
            <Button onClick={() => { app.asking = {}; bump(); }}>Connect Claude</Button>
          </p>
        )}
        <div class="lines">
          {h.starters.map((s) => (
            <button type="button" class="line" onClick={() => ask(s.question)}>
              <span>{s.question}</span>
              <span class="quiet">{s.subject}</span>
            </button>
          ))}
        </div>
        <div class="tiles">
          {h.due > 0 && <Tile title={h.dueWords} note={h.due > 3 ? `About ${Math.ceil(h.due / 3)} minutes` : "About a minute"} action="Review" onClick={start} />}
          {h.latest && <Tile title={h.latest.title} note={`Left off ${h.latest.when}`} action="Continue" onClick={() => openLesson(h.latest!.id)} />}
          {h.palaceDue > 0 && <Tile title={h.palaceDue === 1 ? "1 object to revisit" : `${h.palaceDue} objects to revisit`} note="In your memory palace" action="Walk" onClick={() => go("palace")} />}
          {h.practice && <Tile title="Mixed practice" note={h.practice.count === 1 ? "1 idea" : `${h.practice.count} ideas together`} action="Practise" onClick={() => ask(h.practice!.message)} />}
          {h.situation && <Tile title="Use it somewhere new" note="An idea you know, in a new place" action="Try" onClick={() => ask(h.situation!.message)} />}
          {h.revisit.map((r) => <Tile title={r.name} note={r.state} action={r.action} onClick={() => ask(r.message)} />)}
        </div>
      </div>
    </div>
  );
}

const Tile = ({ title, note, action, onClick }: { title: string; note: string; action: string; onClick: () => void }) => (
  <div class="tile">
    <div>
      <b>{title}</b>
      <span class="quiet">{note}</span>
    </div>
    <Button onClick={onClick}>{action}</Button>
  </div>
);

function Conversation({ chat }: { chat: Chat }) {
  const list = useRef<HTMLDivElement>(null);
  /** Following the reply as it grows, until the learner scrolls. */
  const follow = useRef(true);
  const [editing, setEditing] = useState<number | null>(null);
  // Down to the newest message, but never past the question: a reply is read from its top.
  const down = () => {
    const l = list.current!;
    const mine = l.querySelectorAll<HTMLElement>(".mine");
    const top = mine[mine.length - 1]?.offsetTop ?? 0;
    l.scrollTop = Math.min(l.scrollHeight - l.clientHeight, top - 22);
  };
  useEffect(() => {
    if (follow.current && chat.streaming) down();
  });
  useEffect(() => {
    follow.current = true;
    down();
  }, [chat.count, chat.id]);
  const mine = () => (follow.current = false);
  return (
    <section class="talk" aria-label="Conversation">
      <div class="messages" ref={list} onWheel={mine} onTouchMove={mine}>
        {Array.from({ length: chat.count }, (_, i) => {
          const m = message(chat, i);
          const last = i === chat.count - 1;
          if (m.who === "learner") {
            return editing === i ? (
              <Edit key={i} text={m.text} onDone={(t) => { setEditing(null); if (t) ask(t, {}, i); }} />
            ) : (
              <button key={i} type="button" class="mine" title="Change and ask again" onClick={() => !chat.streaming && setEditing(i)}>{m.text}</button>
            );
          }
          return (
            <article key={i} class="reply">
              {m.blocks.map((b, k) => <BlockView key={k} block={b} m={i} b={k} live={last && !m.streaming && !m.stopped && !m.failed} />)}
              {m.streaming && !m.blocks.length && <span class="pulse" aria-label="Mnemo is thinking" />}
              {m.stopped && <p class="quiet">Stopped.</p>}
              {last && (m.stopped || m.failed) && <Button icon="again" onClick={() => again(chat, i)}>Ask again</Button>}
              {last && !m.streaming && !m.stopped && !m.failed && <Next chat={chat} />}
            </article>
          );
        })}
      </div>
      <Composer placeholder="Ask, or just talk" streaming={chat.streaming} />
    </section>
  );
}

function again(chat: Chat, i: number) {
  const q = message(chat, i - 1);
  if (q?.who === "learner") ask(q.text, {}, i - 1);
}

function Edit({ text, onDone }: { text: string; onDone: (t: string | null) => void }) {
  const [t, setT] = useState(text);
  return (
    <div class="editing">
      <textarea autofocus rows={3} aria-label="Your question" value={t} onInput={(e) => setT(e.currentTarget.value)} onKeyDown={(e) => e.key === "Escape" && onDone(null)} />
      <p class="quiet">What came after it is replaced.</p>
      <div class="row">
        <Button kind="main" disabled={!t.trim()} onClick={() => onDone(t)}>Ask again</Button>
        <Button kind="quiet" onClick={() => onDone(null)}>Cancel</Button>
      </div>
    </div>
  );
}

/** What to do after a reply. */
function Next({ chat }: { chat: Chat }) {
  const [ways, setWays] = useState(false);
  const HINTS: Record<string, string> = {
    "Give me a hint, not the answer.": "Give me a hint",
    "Another hint, please. Still not the answer.": "Another hint",
    "Show me the answer, step by step.": "Show me",
  };
  return (
    <div class="next">
      {chat.teachBack && (
        <div class="card">
          <h4>Could you explain it to someone?</h4>
          <p class="quiet">Putting “{chat.teachBack}” in your own words shows what has stuck.</p>
          <Button onClick={() => { app.teachBack = chat.teachBack; bump(); }}>Teach it back</Button>
        </div>
      )}
      <div class="row">
        {chat.hint && <Button onClick={() => ask(chat.hint!)}>{HINTS[chat.hint] ?? chat.hint}</Button>}
        {chat.concept && chat.gotIt && <Button kind="quiet" onClick={() => ask(chat.gotIt!)}>I get it</Button>}
        {chat.concept && !chat.teachBack && <Button kind="quiet" onClick={() => { app.teachBack = chat.concept; bump(); }}>Teach it back</Button>}
        {chat.ways.length > 0 && chat.concept && (
          <Button kind="quiet" aria-expanded={ways} onClick={() => setWays(!ways)}>
            Explain it another way <Icon name={ways ? "up" : "more"} size={14} />
          </Button>
        )}
        {chat.wrapUp && <Button kind="quiet" onClick={() => ask(chat.wrapUp!)}>Wrap up</Button>}
      </div>
      {ways && (
        <div class="ways">{chat.ways.map((w) => <button type="button" onClick={() => ask(w.message)}>{w.label}</button>)}</div>
      )}
    </div>
  );
}
