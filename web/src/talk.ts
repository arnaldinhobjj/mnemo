/**
 * Talking with Mnemo through the browser's own speech recognition: it listens all the time,
 * the learner can break in, and a pause means it is Mnemo's turn. What a few words mean
 * ("wait", "say that again") is `mnemo_core::intent`.
 */

type Heard = { text: string; final: boolean };
type Recognition = {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  start(): void;
  abort(): void;
  onresult: ((e: any) => void) | null;
  onend: (() => void) | null;
  onerror: ((e: any) => void) | null;
};

const Recogniser: (new () => Recognition) | undefined =
  (globalThis as any).SpeechRecognition ?? (globalThis as any).webkitSpeechRecognition;

export const canListen = !!Recogniser;
export const NO_LISTENING =
  "This browser can't listen. Chrome, Edge and Safari can. You can still type, and have replies read aloud.";

/** Quiet after speech before it counts as said, in milliseconds. */
const PAUSE = 900;
const LONGER_PAUSE = 2200;

const words = (s: string) =>
  s.toLowerCase().replace(/[^\p{L}\p{N}\s]/gu, "").split(/\s+/).filter(Boolean);

/** Whether what was heard is Mnemo's own voice coming back through the microphone. */
export function isEcho(heard: string, saying: string[]): boolean {
  const said = new Set(saying.flatMap(words));
  const got = words(heard);
  if (!got.length) return true;
  return got.filter((w) => said.has(w)).length / got.length > 0.6;
}

export type Ears = {
  /** Lines Mnemo is saying or has just said; empty when quiet. */
  saying(): string[];
  midThought(text: string): boolean;
  /** Words came in while Mnemo was talking. */
  brokeIn(): void;
  hearing(text: string): void;
  said(text: string): void;
  failed(message: string): void;
};

export class Talk {
  on = false;
  private ear: Recognition | null = null;
  private words = "";
  private timer = 0;
  private broken = false;

  constructor(private to: Ears) {}

  start() {
    if (this.on || !Recogniser) return;
    this.on = true;
    this.listen();
  }

  stop() {
    this.on = false;
    clearTimeout(this.timer);
    this.words = "";
    this.broken = false;
    const ear = this.ear;
    this.ear = null;
    ear?.abort();
  }

  private listen() {
    const ear = new Recogniser!();
    ear.continuous = true;
    ear.interimResults = true;
    ear.lang = navigator.language || "en-US";
    ear.onresult = (e) => {
      if (this.ear === ear) this.heard(readResults(e));
    };
    ear.onerror = (e) => {
      if (this.ear !== ear) return;
      if (e.error === "no-speech" || e.error === "aborted") return;
      this.stop();
      this.to.failed(
        e.error === "not-allowed" || e.error === "service-not-allowed"
          ? "Mnemo can't use the microphone. Allow it for this page in your browser, then press Talk again."
          : e.error === "network"
            ? "The browser's listening service can't be reached."
            : "The microphone stopped working. Press Talk to try again.",
      );
    };
    // Browsers end a session after a while; go on listening.
    ear.onend = () => {
      if (this.on && this.ear === ear) setTimeout(() => this.on && this.ear === ear && this.listen(), 250);
    };
    this.ear = ear;
    try {
      ear.start();
    } catch {
      this.stop();
      this.to.failed("The microphone couldn't be started.");
    }
  }

  private heard({ text, final }: Heard) {
    const saying = this.to.saying();
    if (saying.length && !this.broken) {
      if (isEcho(text, saying)) return;
      this.broken = true;
      this.to.brokeIn();
    }
    this.to.hearing(`${this.words} ${text}`.trim());
    if (final) this.words = `${this.words} ${text}`.trim();
    clearTimeout(this.timer);
    const whole = final ? this.words : `${this.words} ${text}`.trim();
    if (!whole) return;
    this.timer = window.setTimeout(
      () => {
        this.words = "";
        this.broken = false;
        this.to.hearing("");
        // What was only half recognised must not come back as the next turn.
        if (!final) this.restart();
        this.to.said(whole);
      },
      this.to.midThought(whole) ? LONGER_PAUSE : PAUSE,
    );
  }

  private restart() {
    const ear = this.ear;
    this.ear = null;
    ear?.abort();
    setTimeout(() => this.on && !this.ear && this.listen(), 250);
  }
}

function readResults(e: any): Heard {
  let text = "";
  let final = true;
  for (let i = e.resultIndex; i < e.results.length; i++) {
    text += e.results[i][0].transcript;
    final &&= e.results[i].isFinal;
  }
  return { text: text.trim(), final };
}

/** Listens once and gives the words, for dictating or saying a phrase. */
export function listenOnce(lang: string, onWords: (text: string, final: boolean) => void, onEnd: (error?: string) => void) {
  const ear = new Recogniser!();
  ear.continuous = false;
  ear.interimResults = true;
  ear.lang = lang;
  let failed: string | undefined;
  ear.onresult = (e) => {
    let text = "";
    let final = true;
    for (const r of e.results) {
      text += r[0].transcript;
      final &&= r.isFinal;
    }
    onWords(text.trim(), final);
  };
  ear.onerror = (e) => {
    if (e.error === "not-allowed") failed = "Allow the microphone for this page in your browser first.";
    else if (e.error === "no-speech") failed = "Nothing was heard.";
    else if (e.error !== "aborted") failed = "Listening didn't work this time.";
  };
  ear.onend = () => onEnd(failed);
  ear.start();
  return () => ear.abort();
}
