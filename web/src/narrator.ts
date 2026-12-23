/**
 * One reply played back as sentences, aloud or at reading speed: which is being said, how
 * far through it, and which step of the picture goes with it. The same rules as the Mac
 * app's `narration.rs`.
 */

const WORDS_A_SECOND = 2.7;
const SHORTEST = 1.6;

/** How long a line takes to read, in seconds. */
export function readingTime(line: string): number {
  const words = line.split(/\s+/).filter(Boolean).length;
  const stops = (line.match(/[.!?](\s|$)/g) ?? []).length * 0.45;
  const commas = (line.match(/[,;:](\s|$)/g) ?? []).length * 0.15;
  return Math.max(SHORTEST, words / WORDS_A_SECOND + stops + commas);
}

export const canSpeak = typeof speechSynthesis !== "undefined";

export class Narrator {
  lines: string[] = [];
  line = 0;
  paused = false;
  /** Every line has been said. */
  finished = false;
  /** All of the reply is here. */
  complete = true;
  aloud = false;
  rate = 1;
  /** Lines said before the picture came up. */
  known = 0;
  private spent = 0;
  private last = 0;
  private timer = 0;
  private forced: number | null = null;
  private saying: SpeechSynthesisUtterance | null = null;
  private saidLine = -1;
  private heard = 0;

  constructor(
    private changed: () => void,
    /** Called when the last line has been said. */
    private over: () => void,
  ) {}

  /** A new reply is on its way. */
  begin() {
    this.hush();
    this.lines = [];
    this.line = 0;
    this.known = 0;
    this.forced = null;
    this.spent = 0;
    this.finished = false;
    this.complete = false;
    this.paused = false;
    this.run();
  }

  add(lines: string[]) {
    if (!lines.length) return;
    this.lines.push(...lines);
    this.changed();
  }

  /** The reply is all here. */
  end() {
    this.complete = true;
    this.changed();
  }

  /** Shows a reply that was already played. */
  load(lines: string[], known: number) {
    this.stop();
    this.lines = lines;
    this.known = known;
    this.line = Math.max(0, lines.length - 1);
    this.complete = true;
    this.finished = true;
    this.forced = null;
    this.changed();
  }

  get current(): string {
    return this.lines[Math.min(this.line, this.lines.length - 1)] ?? "";
  }

  get playing(): boolean {
    return !this.paused && !this.finished;
  }

  /** How far through the line, from 0 to 1. */
  get progress(): number {
    if (this.finished) return 1;
    if (this.saying) return this.heard;
    return Math.min(1, this.spent / (readingTime(this.current) / this.rate));
  }

  /** The step of a picture with `beats` steps that goes with what is being said. */
  beat(beats: number): number {
    if (beats < 2) return 0;
    if (this.forced !== null) return Math.min(this.forced, beats - 1);
    return this.beatAt(this.line, this.progress, beats);
  }

  private beatAt(line: number, progress: number, beats: number): number {
    const last = beats - 1;
    if (this.finished) return last;
    if (!this.complete || line < this.known) return Math.min(line, last);
    const first = Math.min(this.known, last);
    const lines = Math.max(1, this.lines.length - this.known);
    const steps = beats - first;
    const within = steps > lines ? progress : 0;
    const at = ((line - this.known + within) * steps) / lines;
    return Math.min(first + Math.floor(at + 1e-4), last);
  }

  /** Goes to a step of the picture, and carries on from the line that goes with it. */
  goTo(beat: number, beats: number) {
    this.finished = false;
    for (let l = 0; l < this.lines.length; l++) {
      if (this.beatAt(l, 0, beats) >= beat) {
        this.jump(l);
        break;
      }
    }
    this.forced = beat;
    this.changed();
  }

  private jump(line: number) {
    this.hush();
    this.line = line;
    this.spent = 0;
    this.finished = false;
    this.run();
  }

  again() {
    this.forced = null;
    this.paused = false;
    // Said to the end: from the top. Otherwise this line once more.
    this.jump(this.finished ? 0 : this.line);
    this.changed();
  }

  pause() {
    if (this.finished || this.paused) return;
    this.paused = true;
    this.hush();
    this.changed();
  }

  resume() {
    if (!this.paused) return;
    this.paused = false;
    this.spent = 0;
    this.run();
    this.changed();
  }

  setRate(rate: number) {
    this.rate = rate;
    if (this.saying) this.jump(this.line);
    this.changed();
  }

  setAloud(on: boolean) {
    this.aloud = on && canSpeak;
    this.hush();
    this.spent = 0;
    this.changed();
  }

  /** Stops for good (another chat, or the learner spoke). */
  stop() {
    this.hush();
    clearInterval(this.timer);
    this.timer = 0;
  }

  private hush() {
    if (this.saying) {
      this.saying.onend = this.saying.onerror = this.saying.onboundary = null;
      this.saying = null;
    }
    this.saidLine = -1;
    if (canSpeak) speechSynthesis.cancel();
  }

  private run() {
    if (this.timer) return;
    this.last = performance.now();
    this.timer = window.setInterval(() => this.tick(), 60);
  }

  private tick() {
    const now = performance.now();
    const dt = Math.min(0.5, (now - this.last) / 1000);
    this.last = now;
    if (this.paused || this.finished) return;
    if (this.line >= this.lines.length) {
      if (this.complete) this.finish();
      return;
    }
    this.spent += dt;
    if (this.aloud) {
      if (this.saidLine !== this.line) this.speak(this.lines[this.line]);
      // A voice that never says it is done must not hold the lesson up.
      else if (this.spent > (readingTime(this.current) * 3) / this.rate + 5) this.next();
    } else if (this.spent >= readingTime(this.current) / this.rate) this.next();
  }

  private speak(text: string) {
    const u = new SpeechSynthesisUtterance(text);
    u.rate = this.rate;
    u.lang = navigator.language || "en";
    this.saidLine = this.line;
    this.saying = u;
    this.heard = 0;
    u.onboundary = (e) => {
      this.heard = Math.min(1, e.charIndex / Math.max(1, text.length));
    };
    u.onend = () => this.saying === u && this.next();
    u.onerror = () => {
      if (this.saying !== u) return;
      // No voice here after all: go on at reading speed.
      this.aloud = false;
      this.hush();
      this.spent = 0;
      this.changed();
    };
    speechSynthesis.speak(u);
  }

  private next() {
    this.hush();
    this.forced = null;
    this.spent = 0;
    if (this.line + 1 < this.lines.length || !this.complete) this.line++;
    else this.finish();
    this.changed();
  }

  private finish() {
    this.finished = true;
    this.line = Math.max(0, this.lines.length - 1);
    clearInterval(this.timer);
    this.timer = 0;
    this.changed();
    this.over();
  }
}
