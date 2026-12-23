import { useState } from "preact/hooks";
import { act, call, go } from "../engine";
import type { Card } from "../types";
import { Button, cap, Page } from "../ui";

type Data = { cards: Card[]; packs: { name: string; count: number; due: number }[] };
const NEW = { i: null as number | null, front: "", back: "", hint: "", pack: "" };

export function Cards() {
  const d = call<Data>("cards");
  const [pack, setPack] = useState<string | null>(null);
  const [find, setFind] = useState("");
  const [edit, setEdit] = useState<typeof NEW | null>(null);
  const words = find.toLowerCase().split(/\s+/).filter(Boolean);
  const list = d.cards.filter(
    (c) => (pack === null || c.pack === pack) && words.every((w) => `${c.front} ${c.back} ${c.concept}`.toLowerCase().includes(w)),
  );
  const due = d.cards.filter((c) => c.isDue).length;
  return (
    <Page title="Cards" note={d.cards.length ? `${d.cards.length} ${d.cards.length === 1 ? "card" : "cards"}, ${due} to review now` : "Lessons make these, and you can write your own."}
      side={<Button kind="main" icon="plus" onClick={() => setEdit({ ...NEW, pack: pack ?? "" })}>New card</Button>}>
      {edit && <Editor start={edit} packs={d.packs.map((p) => p.name)} onDone={() => setEdit(null)} key={edit.i ?? "new"} />}
      {d.cards.length > 0 && (
        <div class="filter">
          <input type="search" placeholder="Find a card" aria-label="Find a card" value={find} onInput={(e) => setFind(e.currentTarget.value)} />
          {d.packs.length > 0 && (
            <select aria-label="Pack" value={pack ?? ""} onChange={(e) => setPack(e.currentTarget.value || null)}>
              <option value="">Every pack</option>
              {d.packs.map((p) => <option value={p.name}>{p.name} ({p.count})</option>)}
            </select>
          )}
          {due > 0 && <Button onClick={() => { if (act("reviewStart", { pack })) go("review"); }}>Review</Button>}
        </div>
      )}
      <div class="lines">
        {list.map((c) => (
          <button type="button" class="line card-line" key={c.i} onClick={() => setEdit({ i: c.i, front: c.front, back: c.back, hint: c.hint, pack: c.pack })}>
            <span>
              {c.front}
              <small>{c.back}</small>
            </span>
            <span class="quiet">{c.hard ? `Keeps slipping · ${c.due}` : cap(c.due)}</span>
          </button>
        ))}
      </div>
      {d.cards.length > 0 && !list.length && <p class="quiet">No cards match.</p>}
    </Page>
  );
}

function Editor({ start, packs, onDone }: { start: typeof NEW; packs: string[]; onDone: () => void }) {
  const [c, setC] = useState(start);
  const [sure, setSure] = useState(false);
  const set = (k: "front" | "back" | "hint" | "pack") => (e: { currentTarget: { value: string } }) => setC({ ...c, [k]: e.currentTarget.value });
  return (
    <form class="card editor" onSubmit={(e) => { e.preventDefault(); if (act("cardSave", c) !== undefined) onDone(); }}>
      <label>Front<textarea rows={2} autofocus value={c.front} onInput={set("front")} placeholder="One question" /></label>
      <label>Back<textarea rows={2} value={c.back} onInput={set("back")} placeholder="One short answer" /></label>
      <label>Hint (optional)<input value={c.hint} onInput={set("hint")} /></label>
      <label>Pack (optional)<input value={c.pack} list="packs" onInput={set("pack")} /></label>
      <datalist id="packs">{packs.map((p) => <option value={p} />)}</datalist>
      <div class="row">
        <Button kind="main" type="submit" disabled={!c.front.trim() || !c.back.trim()}>Save</Button>
        <Button kind="quiet" onClick={onDone}>Cancel</Button>
        <span class="space" />
        {c.i !== null && (
          <Button kind="quiet" onClick={() => { if (!sure) return setSure(true); act("cardDelete", { i: c.i }); onDone(); }}>
            {sure ? "Delete it for good" : "Delete"}
          </Button>
        )}
      </div>
    </form>
  );
}
