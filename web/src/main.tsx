import "@fontsource-variable/hanken-grotesk/index.css";
import "./style.css";
import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { app, bump, call, go, narrator, setKey, start, toast, useMnemo, type View } from "./engine";
import { Cards } from "./screens/cards";
import { Learn } from "./screens/learn";
import { Lessons } from "./screens/lessons";
import { MindMap } from "./screens/map";
import { Models } from "./screens/models";
import { Palace } from "./screens/palace";
import { Review } from "./screens/review";
import { You } from "./screens/you";
import { Button, Icon, type IconName } from "./ui";

const TOP: [View, string, IconName][] = [
  ["learn", "Learn", "learn"],
  ["review", "Review", "review"],
  ["cards", "Cards", "cards"],
  ["palace", "Memory palace", "palace"],
  ["models", "3D models", "models"],
  ["map", "Mind map", "map"],
];
const FOOT: [View, string, IconName][] = [
  ["lessons", "Lessons", "lessons"],
  ["you", "You", "you"],
];
const SCREENS: Record<View, () => preact.VNode> = {
  learn: Learn, review: Review, cards: Cards, palace: Palace, models: Models, map: MindMap, lessons: Lessons, you: You,
};

function App() {
  useMnemo();
  const Screen = SCREENS[app.view];
  const due = call("home").due as number;
  const item = ([view, label, icon]: (typeof TOP)[number]) => (
    <button type="button" class={app.view === view ? "on" : ""} aria-current={app.view === view ? "page" : undefined} title={label}
      onClick={() => { if (view !== "learn") narrator.pause(); go(view); }}>
      <Icon name={icon} />
      <span>{label}</span>
      {view === "review" && due > 0 && <b>{due}</b>}
    </button>
  );
  return (
    <div class="shell">
      <nav aria-label="Mnemo">
        {TOP.map(item)}
        <span class="space" />
        {FOOT.map(item)}
      </nav>
      <main><Screen key={app.view} /></main>
      {app.asking && <Connect />}
      <div class="toasts" role="status">{app.toasts.map((t) => <p key={t.id} class={t.bad ? "bad" : ""}>{t.text}</p>)}</div>
    </div>
  );
}

function Connect() {
  const [key, set] = useState("");
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => box.current?.showModal(), []);
  const close = () => { app.asking = null; bump(); };
  const odd = key.trim() !== "" && !key.trim().startsWith("sk-ant-");
  return (
    <dialog ref={box} onCancel={close} aria-labelledby="connect">
      <form onSubmit={(e) => {
        e.preventDefault();
        if (!key.trim() || odd) return;
        const then = app.asking?.then;
        setKey(key);
        app.asking = null;
        toast("Claude is connected");
        then?.();
      }}>
        <h2 id="connect">{app.key ? "Change your Claude key" : "Connect Claude"}</h2>
        <p>Mnemo teaches with Claude, using a key of your own. Lessons are charged to your Anthropic account.</p>
        <label>Your key<input type="password" autocomplete="off" spellcheck={false} autofocus placeholder="sk-ant-…" value={key} onInput={(e) => set(e.currentTarget.value)} /></label>
        {odd && <p class="no">Claude keys start with sk-ant-.</p>}
        <p class="quiet">It is kept in this browser and sent only to Anthropic. Don't connect it on a shared computer. <a href="https://platform.claude.com/settings/keys" target="_blank" rel="noopener noreferrer">Get a key</a></p>
        <div class="row">
          <Button kind="main" type="submit" disabled={!key.trim() || odd}>Connect</Button>
          <Button kind="quiet" onClick={close}>Not now</Button>
        </div>
      </form>
    </dialog>
  );
}

function Problem({ title, text }: { title: string; text: string }) {
  return <div class="page home"><div class="column"><h1>{title}</h1><p class="lead">{text}</p><Button kind="main" onClick={() => location.reload()}>Try again</Button></div></div>;
}

const root = document.getElementById("app")!;

function begin() {
  start().then(
    () => render(<App />, root),
    (e) => (console.error(e), render(<Problem title="Mnemo couldn't start" text="This browser may be too old, or the page didn't load fully." />, root)),
  );
}

// Two tabs would save over each other, so only one is open at a time.
if (navigator.locks) {
  void navigator.locks.request("mnemo", { ifAvailable: true }, (lock) => {
    if (!lock) {
      render(<Problem title="Mnemo is open in another tab" text="Use that one, or close it and try again here." />, root);
      return;
    }
    begin();
    return new Promise(() => {});
  });
} else begin();
