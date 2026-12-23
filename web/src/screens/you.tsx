import { useState } from "preact/hooks";
import { act, app, bump, call, openLesson, setKey, setSettings, settings } from "../engine";
import type { You as Data } from "../types";
import { Button, cap, Page } from "../ui";
import { DEPTHS } from "./composer";

export function You() {
  const y = call<Data>("you");
  const [open, setOpen] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const peak = Math.max(1, ...y.forecast);
  const days = all ? y.forecast : y.forecast.slice(0, 14);
  return (
    <Page title="You" note={y.weekWords}>
      <div class="week" aria-hidden="true">{y.week.map((d) => <i class={d ? "on" : ""} />)}</div>
      <div class="counts">
        {y.counts.map((c) => <div title={c.meaning}><b>{c.count}</b><span class="quiet">{c.status}</span></div>)}
        {y.remembered !== null && <div title={y.deckNote}><b>{y.remembered}%</b><span class="quiet">Remembered</span></div>}
      </div>

      <h2>What you know</h2>
      {!y.subjects.length && <p class="quiet">Nothing yet. Each lesson adds the idea it taught.</p>}
      {y.subjects.map((s) => (
        <section>
          <h4>{s.subject} <span class="quiet">{s.known} of {s.concepts.length} known</span></h4>
          <div class="lines">
            {s.concepts.map((c) => (
              <div>
                <button type="button" class="line" aria-expanded={open === c.name} onClick={() => setOpen(open === c.name ? null : c.name)}>
                  <span>{c.name}</span><span class="quiet">{c.words}</span>
                </button>
                {open === c.name && (
                  <div class="detail">
                    <p>{c.next}</p>
                    {c.history.map((h) => <p class="quiet">{h.when}: {h.what}</p>)}
                    {c.chat && <Button onClick={() => openLesson(c.chat!)}>Open the lesson</Button>}
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      ))}

      {y.forecast.some(Boolean) && (
        <>
          <h2>Coming up for review</h2>
          <div class="forecast" role="img" aria-label={`Cards due over the next ${days.length} days: ${days.join(", ")}`}>
            {days.map((n, d) => <div title={`${n} ${d === 0 ? "today" : d === 1 ? "tomorrow" : `in ${d} days`}`}><i style={{ height: `${(n / peak) * 100}%` }} class={n ? "" : "none"} /><small>{d === 0 ? "Today" : d % 7 === 0 ? `${d} days` : ""}</small></div>)}
          </div>
          <button type="button" class="link" onClick={() => setAll(!all)}>{all ? "Two weeks" : "A month"}</button>
        </>
      )}
      {y.calibration && <><h2>How well you judge</h2><p>{y.calibration}</p></>}
      {y.ways.length > 0 && (
        <>
          <h2>What works for you</h2>
          <div class="lines">{y.ways.map((w) => <div class="line"><span>{cap(w.label)}</span><span class="quiet">Worked {w.landed} of {w.tried} {w.tried === 1 ? "time" : "times"}</span></div>)}</div>
        </>
      )}
      <Setup spent={y.spent} cap={y.cap} />
    </Page>
  );
}

function Setup({ spent, cap }: { spent: number; cap: number | null }) {
  const s = settings();
  const [limit, setLimit] = useState(cap === null ? "" : String(cap));
  const [sure, setSure] = useState(false);
  return (
    <section class="setup">
      <h2>Settings</h2>
      <div class="set">
        <div><b>Claude key</b><span class="quiet">{app.key ? `Connected, ending in ${app.key.slice(-4)}. Kept in this browser and sent only to Anthropic.` : "Not connected yet."}</span></div>
        <div class="row">
          <Button onClick={() => { app.asking = {}; bump(); }}>{app.key ? "Change" : "Connect"}</Button>
          {app.key && <Button kind="quiet" onClick={() => (sure ? (setKey(""), setSure(false)) : setSure(true))}>{sure ? "Remove it" : "Remove"}</Button>}
        </div>
      </div>
      <label class="set">
        <div><b>Claude model</b><span class="quiet">Opus explains best. Sonnet and Haiku cost less.</span></div>
        <select value={s.model} onChange={(e) => setSettings({ model: e.currentTarget.value })}>
          <option value="opus">Opus</option><option value="sonnet">Sonnet</option><option value="haiku">Haiku</option>
        </select>
      </label>
      <label class="set">
        <div><b>Depth</b><span class="quiet">{DEPTHS.find((d) => d[0] === s.depth)?.[1]}</span></div>
        <select value={s.depth} onChange={(e) => setSettings({ depth: e.currentTarget.value })}>{DEPTHS.map(([d]) => <option>{d}</option>)}</select>
      </label>
      <label class="set">
        <div><b>Guide me</b><span class="quiet">Questions and hints until you have had a go.</span></div>
        <input type="checkbox" checked={s.guide} onChange={(e) => setSettings({ guide: e.currentTarget.checked })} />
      </label>
      <form class="set" onSubmit={(e) => { e.preventDefault(); const n = parseFloat(limit); act("setCap", { dollars: n > 0 ? n : null }); setLimit(n > 0 ? String(n) : ""); }}>
        <div><b>Monthly limit</b><span class="quiet">About ${spent.toFixed(2)} spent this month in this browser. Empty means no limit.</span></div>
        <div class="row"><span>$</span><input class="short" inputmode="decimal" aria-label="Monthly limit in dollars" value={limit} onInput={(e) => setLimit(e.currentTarget.value)} /><Button type="submit">Set</Button></div>
      </form>
    </section>
  );
}
