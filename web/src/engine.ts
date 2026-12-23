/** The engine (crates/mnemo-web) with a network, a store and a page to redraw. */

import init, { Mnemo, type Picture, type Stage } from "./engine/mnemo.js";
import { useEffect, useReducer } from "preact/hooks";
import { canSpeak, Narrator } from "./narrator";
import { load, readKey, save, writeKey } from "./store";
import { canListen, NO_LISTENING, Talk } from "./talk";
import type { Chat, Message, Settings } from "./types";

export type View =
  | "learn"
  | "review"
  | "cards"
  | "palace"
  | "models"
  | "map"
  | "lessons"
  | "you";

const CLAUDE = import.meta.env.VITE_CLAUDE_URL ?? "https://api.anthropic.com";

type Manner = { spoken?: boolean; cut?: [string[], number, number] | null };
type Asked = { path: string; headers: Record<string, string>; body: string };
type After = { done?: boolean; lines?: string[]; retry?: number; line?: string; failed?: string };

let mnemo: Mnemo;
let version = 0;
const watchers = new Set<() => void>();
let drawing = false;

/** Something changed: redraw, at most once a frame. */
export function bump() {
  if (drawing) return;
  drawing = true;
  requestAnimationFrame(() => {
    drawing = false;
    version++;
    watchers.forEach((w) => w());
  });
}

/** Redraws the component whenever [bump] is called. Returns the version. */
export function useMnemo(): number {
  const [, draw] = useReducer((n: number) => n + 1, 0);
  useEffect(() => {
    const w = () => draw(0);
    watchers.add(w);
    return () => void watchers.delete(w);
  }, []);
  return version;
}

export function call<T = any>(name: string, args: unknown = null): T {
  return JSON.parse(mnemo.call(name, JSON.stringify(args)));
}

export const picture = (m: number, b: number): Picture | undefined => mnemo.picture(m, b);
export const model = (m: number, b: number): Stage | undefined => mnemo.model(m, b);
export const palaceStage = (house?: number, item?: number): Stage => mnemo.palace_stage(house, item);

export type Toast = { id: number; text: string; bad: boolean };

/** What the page itself remembers. */
export const app = {
  view: "learn" as View,
  key: "",
  /** Shown over the page: the key, for a question waiting on it. */
  asking: null as null | { then?: () => void },
  toasts: [] as Toast[],
  /** Why nothing has come yet ("Claude is busy…"). */
  waiting: "",
  /** What is on the stage: a message and a block, or the lesson's latest. */
  onStage: null as null | { m: number; b: number },
  /** The composer is for explaining this back. */
  teachBack: null as string | null,
  draft: "",
  hearing: "",
  talking: false,
};

let toastId = 0;
export function toast(text: string, bad = false) {
  const t = { id: ++toastId, text, bad };
  app.toasts = [...app.toasts.slice(-3), t];
  setTimeout(() => {
    app.toasts = app.toasts.filter((x) => x !== t);
    bump();
  }, bad ? 9000 : 5000);
  bump();
}

let saving: Promise<void> = Promise.resolve();
let warned = false;

/** Saves what the engine changed, one write at a time and in order. */
export function keep() {
  const changes = call<Record<string, string | null>>("changes");
  if (Object.keys(changes).length) {
    saving = saving
      .then(() => save(changes))
      .catch(() => {
        if (!warned) toast("This browser wouldn't save your lesson. Is its storage full, or is this a private window?", true);
        warned = true;
      });
  }
  for (const line of call<string[]>("news")) toast(line);
}

/** Calls the engine, saves what changed and redraws. */
export function act<T = any>(name: string, args: unknown = null): T | undefined {
  try {
    const out = call<T>(name, args);
    keep();
    bump();
    return out;
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), true);
    return undefined;
  }
}

export function go(view: View) {
  app.view = view;
  history.replaceState(null, "", `#${view}`);
  bump();
}

export function setKey(key: string) {
  app.key = key.trim();
  writeKey(app.key);
  bump();
}

// ---- Playing a reply ----------------------------------------------------------------------

export const narrator = new Narrator(bump, bump);
/** The learner turned reading aloud on. */
export function setAloud(on: boolean) {
  localStorage.setItem("mnemo-aloud", on ? "yes" : "");
  narrator.setAloud(on);
}

// ---- Asking -------------------------------------------------------------------------------

let sending: AbortController | null = null;

export function ask(text: string, manner: Manner = {}, again?: number) {
  text = text.trim();
  if (!text) return;
  if (!app.key) {
    app.asking = { then: () => ask(text, manner, again) };
    return bump();
  }
  sending?.abort();
  const how = { spoken: app.talking || narrator.aloud, ...manner };
  const req =
    again === undefined
      ? act<Asked>("ask", { text, manner: how })
      : act<Asked>("askAgain", { i: again, text, manner: how });
  if (!req) return;
  app.onStage = null;
  app.teachBack = null;
  app.waiting = "";
  go("learn");
  narrator.begin();
  void send(req);
}

/** Answers a check: the engine words the message. */
export function answer(reply: Record<string, unknown>) {
  const text = act<string>("answer", reply);
  if (text) ask(text);
}

export function stopReply() {
  sending?.abort();
  sending = null;
  act("stop");
  narrator.pause();
  app.waiting = "";
}

async function send(req: Asked) {
  const mine = new AbortController();
  sending = mine;
  const current = () => sending === mine;
  for (;;) {
    let r: After;
    try {
      const res = await fetch(CLAUDE + req.path, {
        method: "POST",
        headers: {
          ...req.headers,
          "x-api-key": app.key,
          // Anthropic's own switch for a page that uses the reader's own key.
          "anthropic-dangerous-direct-browser-access": "true",
        },
        body: req.body,
        signal: mine.signal,
        credentials: "omit",
        referrerPolicy: "no-referrer",
      });
      if (!res.ok) {
        const wait = Number(res.headers.get("retry-after"));
        const body = await res.text();
        if (!current()) return;
        r = call("refused", { status: res.status, body, retryAfter: wait > 0 ? Math.ceil(wait) : null });
        if (res.status === 401) app.asking = {};
      } else {
        await read(res.body!, current);
        if (!current()) return;
        r = call("end");
      }
    } catch {
      if (!current()) return;
      r = call("unreachable");
    }
    if (r.retry !== undefined) {
      app.waiting = r.line ?? "";
      bump();
      await new Promise((ok) => setTimeout(ok, r.retry));
      if (!current()) return;
      app.waiting = "";
      continue;
    }
    sending = null;
    app.waiting = "";
    narrator.add(r.lines ?? []);
    narrator.end();
    if (r.failed) toast(r.failed, true);
    keep();
    bump();
    return;
  }
}

async function read(body: ReadableStream<Uint8Array>, current: () => boolean) {
  const reader = body.getReader();
  for (;;) {
    let bytes: Uint8Array | undefined;
    try {
      const { done, value } = await reader.read();
      if (done) return;
      bytes = value;
    } catch {
      return; // The engine says whether what came is whole.
    }
    if (!current()) return;
    const r = JSON.parse(mnemo.feed(bytes)) as { over: boolean; lines: string[] };
    narrator.add(r.lines);
    bump();
    if (r.over) {
      void reader.cancel().catch(() => {});
      return;
    }
  }
}

// ---- Talking ------------------------------------------------------------------------------

/** Where Mnemo was when the learner broke in. */
let cut: Manner["cut"] = null;

export const talk = new Talk({
  saying: () =>
    narrator.aloud && narrator.playing
      ? narrator.lines.slice(Math.max(0, narrator.line - 1), narrator.line + 1)
      : [],
  midThought: (said) => call("intent", { said, speaking: false }).midThought,
  brokeIn: () => {
    cut = [[...narrator.lines], narrator.line, narrator.progress];
    narrator.pause();
  },
  hearing: (text) => {
    app.hearing = text;
    bump();
  },
  said: (said) => {
    const broke = cut;
    cut = null;
    const { intent } = call("intent", { said, speaking: !!broke || narrator.paused });
    switch (intent) {
      case "listening":
      case "resume":
        return narrator.resume();
      case "pause":
        return narrator.pause();
      case "repeat":
        return narrator.again();
      case "slower":
        narrator.setRate(0.8);
        return narrator.resume();
      case "faster":
        narrator.setRate(1.15);
        return narrator.resume();
      default:
        ask(said, { spoken: true, cut: broke });
    }
  },
  failed: (why) => {
    app.talking = false;
    app.hearing = "";
    toast(why, true);
  },
});

export function toggleTalk() {
  if (!canListen) return toast(NO_LISTENING, true);
  if (app.talking) {
    talk.stop();
    app.talking = false;
    app.hearing = "";
    narrator.setAloud(localStorage.getItem("mnemo-aloud") === "yes");
  } else {
    if (!app.key) {
      app.asking = {};
      return bump();
    }
    app.talking = true;
    narrator.setAloud(true);
    talk.start();
  }
  bump();
}

// ---- Lessons ------------------------------------------------------------------------------

let cache = new Map<string, Message>();
let cachedFor = "";

/** A message, read again only while it can still change. */
export function message(chat: Chat, i: number): Message {
  const key = `${chat.id}/${chat.count}/${chat.streaming}`;
  if (key !== cachedFor) {
    cache = new Map();
    cachedFor = key;
  }
  const live = chat.streaming && i === chat.count - 1;
  let m = live ? undefined : cache.get(String(i));
  if (!m) {
    m = call<Message>("message", { i });
    if (!live) cache.set(String(i), m);
  }
  return m;
}

export type OnStage = { m: number; b: number; type: "picture" | "model" | "plot" | "palace" };

/** The picture to show: the one asked for, or the lesson's latest. */
export function onStage(chat: Chat): OnStage | null {
  const fits = (m: number, b: number): OnStage | null => {
    const msg = message(chat, m);
    const block = msg?.who === "mnemo" ? msg.blocks[b] : undefined;
    return block && (block.type === "picture" || block.type === "model" || block.type === "plot" || block.type === "palace")
      ? { m, b, type: block.type }
      : null;
  };
  if (app.onStage) {
    const chosen = fits(app.onStage.m, app.onStage.b);
    if (chosen) return chosen;
  }
  let house: OnStage | null = null;
  for (let m = chat.count - 1; m >= 0; m--) {
    const msg = message(chat, m);
    if (msg?.who !== "mnemo") continue;
    for (let b = msg.blocks.length - 1; b >= 0; b--) {
      const f = fits(m, b);
      // A palace is a keepsake of the lesson: a picture that explains comes first.
      if (f && f.type !== "palace") return f;
      house ??= f;
    }
  }
  return house;
}

/** Gives the narrator a finished reply to say again. */
export function loadLast() {
  const chat = call<Chat>("chat");
  if (chat.streaming) return;
  const m = chat.count - 1;
  const s = onStage(chat);
  const { lines, known } =
    m > 0 ? call("lines", { i: m, b: s?.m === m ? s.b : null }) : { lines: [], known: 0 };
  narrator.load(lines, known);
}

export function newLesson() {
  sending?.abort();
  sending = null;
  narrator.stop();
  narrator.load([], 0);
  act("newChat");
  app.onStage = null;
  app.teachBack = null;
  app.waiting = "";
  go("learn");
}

export function openLesson(id: string) {
  sending?.abort();
  sending = null;
  narrator.stop();
  if (!act("openChat", { id })) return toast("That lesson isn't here any more.", true);
  app.onStage = null;
  app.teachBack = null;
  app.waiting = "";
  loadLast();
  go("learn");
}

export const settings = () => call<Settings>("settings");
export const setSettings = (s: Partial<Settings>) => act("setSettings", { ...settings(), ...s });

const VIEWS: View[] = ["learn", "review", "cards", "palace", "models", "map", "lessons", "you"];

export async function start() {
  const [saved] = await Promise.all([load().catch(() => null), init()]);
  mnemo = new Mnemo(JSON.stringify(saved ?? {}));
  if (!saved) toast("This browser isn't letting Mnemo save. Lessons will be lost when you close the page.", true);
  const bad = mnemo.unreadable();
  if (bad.length) toast(`Some saved things couldn't be read (${bad.join(", ")}). They are left as they are until something new is saved over them.`, true);
  app.key = readKey();
  narrator.setAloud(canSpeak && localStorage.getItem("mnemo-aloud") === "yes");
  const view = location.hash.slice(1) as View;
  if (VIEWS.includes(view)) app.view = view;
  void navigator.storage?.persist?.().catch(() => {});
}
