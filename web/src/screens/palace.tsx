import { useState } from "preact/hooks";
import { act, call, go, openLesson, palaceStage } from "../engine";
import type { House } from "../types";
import { Button, Icon } from "../ui";
import { palaceVr, useHeadset } from "../xr";
import { ThreeD } from "./three";

export function Palace() {
  const { houses, due } = call<{ houses: House[]; due: [number, number][] }>("palace");
  const [at, setAt] = useState<{ house: number | null; item: number | null }>({ house: null, item: null });
  const [told, setTold] = useState(false);
  const vr = useHeadset();
  const move = (house: number | null, item: number | null) => {
    setTold(false);
    setAt({ house, item });
  };
  if (!houses.length) {
    return (
      <div class="page">
        <div class="column">
          <h1>Your memory palace is empty</h1>
          <p class="lead">Each lesson can leave a few odd objects in a house here. Walking past them later brings the ideas back.</p>
          <Button onClick={() => go("learn")}>Start a lesson</Button>
        </div>
      </div>
    );
  }
  const house = at.house !== null ? houses[at.house] : undefined;
  const item = house && at.item !== null ? house.items[at.item] : undefined;
  const hidden = item?.due && !told;
  const nextDue = () => {
    const [h, i] = due[0];
    move(h, i);
  };
  return (
    <div class="split">
      <aside class="list">
        <header>
          {house ? (
            <button type="button" class="link" onClick={() => move(null, null)}><Icon name="back" size={14} /> The street</button>
          ) : (
            <h2>Memory palace</h2>
          )}
          {house && <h2>{house.topic}</h2>}
        </header>
        {item ? (
          <div class="object">
            <h3>{hidden ? "What does this stand for?" : item.title}</h3>
            <p>{item.image}</p>
            {hidden ? (
              <Button kind="main" onClick={() => setTold(true)}>Show me</Button>
            ) : (
              <>
                <p class="means">{item.content}</p>
                {item.due && (
                  <div class="grades">
                    <b>How well did you remember it?</b>
                    {(["missed", "half", "remembered"] as const).map((g, k) => (
                      <Button kind={k === 2 ? "main" : "plain"} onClick={() => {
                        act("palaceGrade", { house: at.house, item: at.item, grade: g });
                        const left = call<{ due: [number, number][] }>("palace").due;
                        if (left.length) move(...left[0]);
                        else move(at.house, null);
                      }}>{["I missed it", "Partly", "I remembered it"][k]}</Button>
                    ))}
                  </div>
                )}
              </>
            )}
            <div class="row">
              <Button kind="quiet" onClick={() => move(at.house, null)}>Whole house</Button>
              {item.chat && <Button kind="quiet" onClick={() => openLesson(item.chat!)}>Open the lesson</Button>}
              {!hidden && <Remove key={`${at.house}/${at.item}`} onRemove={() => {
                const last = house!.items.length === 1;
                act("palaceRemove", { house: at.house, item: at.item });
                move(last ? null : at.house, null);
              }} />}
            </div>
          </div>
        ) : (
          <>
            {due.length > 0 && (
              <Button kind="main" onClick={nextDue}>{due.length === 1 ? "Revisit 1 object" : `Revisit ${due.length} objects`}</Button>
            )}
            {vr && <Button onClick={() => void palaceVr(at.house)}>{house ? "Walk in it in VR" : "Walk there in VR"}</Button>}
            <div class="lines">
              {house
                ? house.items.map((i, k) => (
                    <button type="button" class="line" onClick={() => move(at.house, k)}>
                      <span>{i.due ? i.object : i.title}</span>
                      {i.due && <span class="quiet">To revisit</span>}
                    </button>
                  ))
                : houses.map((h, k) => (
                    <button type="button" class="line" onClick={() => move(k, null)}>
                      <span>{h.topic}</span>
                      <span class="quiet">{h.items.length === 1 ? "1 object" : `${h.items.length} objects`}</span>
                    </button>
                  ))}
            </div>
          </>
        )}
      </aside>
      <div class="stage only">
        <ThreeD
          key={`${at.house}/${at.item}/${houses.length}`}
          bare
          make={() => palaceStage(at.house ?? undefined, at.item ?? undefined)}
          focus={(v) => {
            const mine = (p: number) => v.info.parts[p].item === at.item && v.info.parts[p].house === at.house;
            if (at.item !== null) v.frameAll(false, mine, 1.35);
          }}
          onPick={(p, v) => {
            const part = p !== null ? v.info.parts[p] : undefined;
            if (!part || part.house === null) return;
            if (at.house === null) move(part.house, null);
            else if (part.item !== null) move(part.house, part.item);
          }}
        />
      </div>
    </div>
  );
}

function Remove({ onRemove }: { onRemove: () => void }) {
  const [sure, setSure] = useState(false);
  return <Button kind="quiet" onClick={() => (sure ? onRemove() : setSure(true))}>{sure ? "Take it away for good" : "Take it away"}</Button>;
}
