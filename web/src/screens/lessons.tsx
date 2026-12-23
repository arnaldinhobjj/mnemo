import { useState } from "preact/hooks";
import { act, call, newLesson, openLesson } from "../engine";
import { Button, cap, Page } from "../ui";

type Lesson = { id: string; title: string; when: string; messages: number };

export function Lessons() {
  const [find, setFind] = useState("");
  const [more, setMore] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [sure, setSure] = useState(false);
  const all = call<Lesson[]>("chats", { query: find });
  return (
    <Page title="Lessons" side={<Button kind="main" icon="plus" onClick={newLesson}>New lesson</Button>}>
      <div class="filter">
        <input type="search" placeholder="Find in your lessons" aria-label="Find in your lessons" value={find} onInput={(e) => setFind(e.currentTarget.value)} />
      </div>
      {!all.length && <p class="quiet">{find ? "No lessons match." : "Your lessons are kept here, in this browser."}</p>}
      <div class="lines">
        {all.map((l) => (
          <div key={l.id}>
            <div class="line">
              <button type="button" class="open" onClick={() => openLesson(l.id)}><span>{l.title}</span><span class="quiet">{cap(l.when)}</span></button>
              <button type="button" class="link" aria-expanded={more === l.id} onClick={() => { setMore(more === l.id ? null : l.id); setName(l.title); setSure(false); }}>Edit</button>
            </div>
            {more === l.id && (
              <form class="row" onSubmit={(e) => { e.preventDefault(); act("renameChat", { id: l.id, title: name }); setMore(null); }}>
                <input aria-label="Lesson name" value={name} onInput={(e) => setName(e.currentTarget.value)} />
                <Button type="submit">Rename</Button>
                <Button kind="quiet" onClick={() => { if (!sure) return setSure(true); act("deleteChat", { id: l.id }); setMore(null); }}>{sure ? "Delete it for good" : "Delete"}</Button>
              </form>
            )}
          </div>
        ))}
      </div>
    </Page>
  );
}
