/** The JSON the engine answers with (crates/mnemo-web/src/view.rs). */

export type Choice = { text: string; why: string };

export type Block =
  | { type: "none" }
  | { type: "text"; text: string }
  | { type: "picture"; title: string; beats: string[]; predict: boolean }
  | { type: "model"; title: string; note: string }
  | { type: "palace"; topic: string; items: { title: string; image: string }[] }
  | {
      type: "quiz";
      question: string;
      options: Choice[];
      right: number;
      picked: number | null;
      dontKnow: boolean;
      past: boolean;
    }
  | {
      type: "blank";
      task: string;
      before: string[];
      gap: [string, string];
      after: string[];
      hint: string;
      answer: string;
      why: string;
      typed: string | null;
      grade: "right" | "close" | "wrong" | "dontknow" | null;
      past: boolean;
    }
  | {
      type: "order";
      prompt: string;
      steps: string[];
      shown: number[];
      why: string;
      given: number[] | null;
      past: boolean;
    }
  | { type: "diagnose"; questions: { question: string; options: Choice[] }[]; past: boolean }
  | {
      type: "feedback";
      concept: string;
      level: string;
      right: string[];
      missing: string[];
      mixedUp: string[];
    }
  | { type: "recall"; items: { concept: string; level: string; note: string }[] }
  | { type: "transfer"; concept: string; situation: string; shared: string }
  | { type: "cards"; cards: { front: string; back: string }[] }
  | { type: "problem"; task: string; past: boolean }
  | { type: "marking"; solved: boolean; wrong: number | null; why: string; next: string }
  | { type: "plan"; steps: string[] }
  | {
      type: "plot";
      title: string;
      source: string;
      sliders: { name: string; min: number; max: number; value: number }[];
    }
  | { type: "say"; phrase: string; meaning: string; sounds: string }
  | { type: "code"; code: string }
  | { type: "recap"; title: string; lines: { guest: boolean; text: string }[] };

export type Message =
  | { who: "learner"; text: string }
  | { who: "mnemo"; streaming: boolean; stopped: boolean; failed: boolean; blocks: Block[] };

export type Chat = {
  id: string | null;
  title: string;
  count: number;
  streaming: boolean;
  thinking: boolean;
  concept: string | null;
  teachBack: string | null;
  ways: { label: string; message: string }[];
  gotIt: string | null;
  hint: string | null;
  wrapUp: string | null;
};

export type Home = {
  due: number;
  dueWords: string;
  palaceDue: number;
  latest: { id: string; title: string; when: string } | null;
  starters: { question: string; subject: string }[];
  revisit: { name: string; state: string; action: string; message: string }[];
  practice: { count: number; message: string } | null;
  situation: { count: number; message: string } | null;
};

export type Settings = { depth: string; model: string; guide: boolean };

export type Review =
  | null
  | {
      finished: true;
      right: number;
      of: number;
      note: string;
      grown: string;
      next: string;
      hard: { i: number; concept: string }[];
    }
  | ({
      finished: false;
      card: number;
      n: number;
      of: number;
      done: number;
      retry: boolean;
      concept: string;
      question: string;
      answered: boolean;
      right: boolean;
      hinted: boolean;
      comesBack: boolean;
      ask: string | null;
      lesson: string | null;
    } & (
      | { kind: "choice"; options: Choice[]; answer: number; picked: number | null; dontKnow: boolean }
      | {
          kind: "blank";
          gap: [string, string];
          task: string;
          before: string[];
          after: string[];
          hint: string;
          answer: string;
          why: string;
          typed: string | null;
        }
      | { kind: "order"; steps: string[]; shown: number[]; why: string; given: number[] | null }
      | { kind: "flash"; answer: string; turned: boolean; waits: string[]; hint: string | null }
    ));

export type Card = {
  i: number;
  front: string;
  back: string;
  hint: string;
  pack: string;
  concept: string;
  mine: boolean;
  hard: boolean;
  due: string;
  isDue: boolean;
};

export type House = {
  topic: string;
  items: {
    title: string;
    image: string;
    object: string;
    content: string;
    due: boolean;
    chat: string | null;
  }[];
};

export type You = {
  counts: { status: string; meaning: string; count: number }[];
  subjects: {
    subject: string;
    known: number;
    concepts: {
      name: string;
      status: string;
      words: string;
      summary: string;
      next: string;
      chat: string | null;
      history: { when: string; what: string; sign: string }[];
    }[];
  }[];
  week: boolean[];
  weekWords: string;
  remembered: number | null;
  forecast: number[];
  deckNote: string;
  calibration: string | null;
  ways: { label: string; tried: number; landed: number }[];
  spent: number;
  cap: number | null;
  pricesChecked: string;
};

export type IdeaMap = {
  nodes: { name: string; status: string | null; layer: number; row: number; message: string }[];
  edges: [number, number][];
  layers: number;
  tallest: number;
  subjects: string[];
};

export type StageInfo = {
  title: string;
  note: string | null;
  canRun: boolean;
  canCut: boolean;
  startCut: boolean;
  sliders: { name: string; label: string; min: number; max: number; value: number; unit: string }[];
  parts: {
    name: string;
    note: string;
    metal: number;
    rough: number;
    cut: boolean;
    moves: boolean;
    house: number | null;
    item: number | null;
    /** Where to stand to look at it (palace objects). */
    stand: [number, number, number] | null;
  }[];
  min: [number, number, number];
  max: [number, number, number];
  view: [number, number] | null;
  /** The palace: from one floor to the next, and the ground floor above the lawn. */
  floors: [number, number] | null;
  /** The middle of each house's sign. */
  signs: [number, number, number][];
};
