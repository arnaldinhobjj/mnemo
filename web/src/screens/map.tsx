import { useState } from "preact/hooks";
import { ask, call } from "../engine";
import type { IdeaMap } from "../types";
import { Button, Page } from "../ui";

const COL = 220, ROW = 64, W = 180, H = 44;

export function MindMap() {
  const [subject, setSubject] = useState<string | null>(null);
  const [at, setAt] = useState<number | null>(null);
  const m = call<IdeaMap>("map", { subject });
  const place = (n: IdeaMap["nodes"][number]) => ({ x: n.layer * COL + 4, y: n.row * ROW + 4 });
  const picked = at !== null ? m.nodes[at] : undefined;
  return (
    <Page title="Mind map" note="What you have learned, with foundations on the left and what builds on them to the right."
      side={m.subjects.length > 1 && (
        <select aria-label="Subject" value={subject ?? ""} onChange={(e) => { setSubject(e.currentTarget.value || null); setAt(null); }}>
          <option value="">Every subject</option>
          {m.subjects.map((s) => <option>{s}</option>)}
        </select>
      )}>
      {!m.nodes.length ? (
        <p class="lead">Ideas appear here as you learn them.</p>
      ) : (
        <>
          <div class="map">
            <svg width={m.layers * COL} height={m.tallest * ROW + 8} role="group" aria-label="Your ideas">
              {m.edges.map(([a, b]) => {
                const [p, q] = [place(m.nodes[a]), place(m.nodes[b])];
                const [x1, y1, x2, y2] = [p.x + W, p.y + H / 2, q.x, q.y + H / 2];
                return <path d={`M${x1} ${y1}C${x1 + 30} ${y1} ${x2 - 30} ${y2} ${x2} ${y2}`} class={at === a || at === b ? "on" : ""} />;
              })}
              {m.nodes.map((n, i) => {
                const { x, y } = place(n);
                return (
                  <g class={`node ${at === i ? "on" : ""}`} transform={`translate(${x} ${y})`} role="button" tabindex={0}
                    onClick={() => setAt(i)} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && setAt(i)}>
                    <title>{n.name}</title>
                    <rect width={W} height={H} rx={7} />
                    <text x={12} y={19}>{n.name.length > 24 ? `${n.name.slice(0, 23)}…` : n.name}</text>
                    <text x={12} y={34} class="quiet">{n.status ?? "Not taught yet"}</text>
                  </g>
                );
              })}
            </svg>
          </div>
          {picked && (
            <div class="tile">
              <div><b>{picked.name}</b><span class="quiet">{picked.status ?? "Not taught yet"}</span></div>
              <Button onClick={() => ask(picked.message)}>{picked.status ? "Go over it" : "Learn it"}</Button>
            </div>
          )}
        </>
      )}
    </Page>
  );
}
