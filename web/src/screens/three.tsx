/** A 3D model with its controls. Three.js is fetched the first time one is shown. */

import { useEffect, useRef, useState } from "preact/hooks";
import type { Stage } from "../engine/mnemo.js";
import { ask, toast } from "../engine";
import type { Stage3D } from "../stage3d";
import { Button } from "../ui";

export function ThreeD({ make, bare, onPick, focus }: {
  make: () => Stage | undefined;
  /** Only the picture: no controls. */
  bare?: boolean;
  onPick?: (part: number | null, view: Stage3D) => void;
  /** Look at these parts from close by. */
  focus?: (view: Stage3D) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<Stage3D | null>(null);
  const [, draw] = useState(0);
  const redraw = () => draw((n) => n + 1);
  const [part, setPart] = useState<number | null>(null);
  const [apart, setApart] = useState(0);
  const [values, setValues] = useState<Record<string, number>>({});
  const pickRef = useRef(onPick);
  pickRef.current = onPick;

  useEffect(() => {
    let gone = false;
    let v: Stage3D | undefined;
    void import("../stage3d")
      .then(({ Stage3D }) => {
        if (gone) return;
        const stage = make();
        if (!stage) return;
        v = new Stage3D(box.current!, stage);
        const mine = v;
        v.onPick = (p) => {
          setPart(p);
          pickRef.current?.(p, mine);
        };
        v.onTick = redraw;
        setValues(Object.fromEntries(v.info.sliders.map((s) => [s.name, s.value])));
        focus?.(v);
        setView(v);
      })
      .catch(() => !gone && toast("This browser couldn't start 3D. Is WebGL turned off?", true));
    return () => {
      gone = true;
      v?.close();
    };
  }, []);

  const info = view?.info;
  const p = part !== null ? info?.parts[part] : undefined;
  const speed = part !== null && view?.running ? view.speed(part) : undefined;
  return (
    <div class="three">
      <div class="gl" ref={box} role="img" aria-label={info?.title ?? "3D model"} />
      {!bare && view && info && (
        <>
          {p && (
            <div class="part">
              <b>{p.name}</b>
              {p.note && <p>{p.note}</p>}
              {speed !== undefined && <p class="quiet">{speed.toFixed(1)} m/s</p>}
              <div class="row">
                <Button onClick={() => ask(`What does the ${p.name} do in the ${info.title}?`)}>Ask about it</Button>
                {p.moves && <Button kind="quiet" onClick={() => { view.nudge(part!); redraw(); }}>Push it</Button>}
              </div>
            </div>
          )}
          <div class="dials">
            {info.canRun && (
              <>
                <Button icon={view.running ? "pause" : "play"} onClick={() => { view.running = !view.running; redraw(); }}>{view.running ? "Pause" : "Run"}</Button>
                <Button kind="quiet" onClick={() => { view.reset(); redraw(); }}>Reset</Button>
                <Button kind="quiet" aria-pressed={view.slow} onClick={() => { view.slow = !view.slow; redraw(); }}>{view.slow ? "Normal speed" : "Slow motion"}</Button>
              </>
            )}
            {info.canCut && <Button kind="quiet" aria-pressed={view.cut} onClick={() => { view.setCut(!view.cut); redraw(); }}>{view.cut ? "Close it up" : "Cut it open"}</Button>}
            {info.parts.length > 1 && (
              <label class="slider">
                <span>Pull apart</span>
                <input type="range" min={0} max={1} step={0.01} value={apart} onInput={(e) => { const t = +e.currentTarget.value; setApart(t); view.explode(t); }} />
              </label>
            )}
            {info.sliders.map((s) => (
              <label class="slider">
                <span>{s.label} {+(values[s.name] ?? s.value).toPrecision(3)}{s.unit && ` ${s.unit}`}</span>
                <input type="range" min={s.min} max={s.max} step={(s.max - s.min) / 100} value={values[s.name] ?? s.value}
                  onInput={(e) => { const v = +e.currentTarget.value; setValues({ ...values, [s.name]: v }); view.setSlider(s.name, v); }} />
              </label>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
