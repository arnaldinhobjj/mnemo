import { useState } from "preact/hooks";
import { sample, samples } from "../engine/mnemo.js";
import { ask } from "../engine";
import { Button } from "../ui";
import { ThreeD } from "./three";

export function Models() {
  const [list] = useState<{ name: string; title: string; note: string }[]>(() => JSON.parse(samples()));
  const [name, setName] = useState(list[0].name);
  const [want, setWant] = useState("");
  const now = list.find((m) => m.name === name)!;
  const make = () => want.trim() && ask(`Make me a 3D model of ${want.trim()} and explain how it works.`);
  return (
    <div class="split">
      <aside class="list">
        <header><h2>3D models</h2></header>
        <form class="make" onSubmit={(e) => { e.preventDefault(); make(); }}>
          <input aria-label="A model to make" placeholder="Ask for one: a door lock" value={want} onInput={(e) => setWant(e.currentTarget.value)} />
          <Button type="submit" disabled={!want.trim()}>Make</Button>
        </form>
        <div class="lines">
          {list.map((m) => (
            <button type="button" class={`line ${m.name === name ? "on" : ""}`} aria-pressed={m.name === name} onClick={() => setName(m.name)}>
              <span>{m.title}</span>
            </button>
          ))}
        </div>
      </aside>
      <section class="stage only">
        <header><h2>{now.title}</h2></header>
        <div class="picture"><ThreeD key={name} make={() => sample(name)} /></div>
        <p class="caption small">{now.note}</p>
      </section>
    </div>
  );
}
