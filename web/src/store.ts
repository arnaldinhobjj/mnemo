/** What is kept in this browser: the engine's saved things by name, and the Claude key. */

const DB = "mnemo";
const THINGS = "things";

function open(): Promise<IDBDatabase> {
  return new Promise((yes, no) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => r.result.createObjectStore(THINGS);
    r.onsuccess = () => yes(r.result);
    r.onerror = () => no(r.error);
  });
}

export async function load(): Promise<Record<string, string>> {
  const db = await open();
  return new Promise((yes, no) => {
    const out: Record<string, string> = {};
    const r = db.transaction(THINGS).objectStore(THINGS).openCursor();
    r.onsuccess = () => {
      const c = r.result;
      if (!c) return yes(out);
      out[String(c.key)] = c.value;
      c.continue();
    };
    r.onerror = () => no(r.error);
  });
}

/** Writes them all or none. `null` deletes. */
export async function save(changes: Record<string, string | null>): Promise<void> {
  const db = await open();
  return new Promise((yes, no) => {
    const t = db.transaction(THINGS, "readwrite");
    const s = t.objectStore(THINGS);
    for (const [name, text] of Object.entries(changes)) {
      if (text === null) s.delete(name);
      else s.put(text, name);
    }
    t.oncomplete = () => {
      db.close();
      yes();
    };
    t.onerror = t.onabort = () => no(t.error);
  });
}

const KEY = "mnemo-claude-key";
export const readKey = () => localStorage.getItem(KEY) ?? "";
export const writeKey = (key: string) =>
  key ? localStorage.setItem(KEY, key) : localStorage.removeItem(KEY);
