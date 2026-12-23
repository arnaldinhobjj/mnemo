import { useState } from "preact/hooks";
import { act, ask, call, go, openLesson } from "../engine";
import type { Review as Data, Home } from "../types";
import { Bars, Button } from "../ui";
import { Gap, Options, OrderGiven, Ordering, Sureness, Verdict } from "./checks";

export function Review() {
  const r = call<Data>("review");
  if (!r) return <Start />;
  const leave = () => act("reviewEnd");
  if (r.finished) {
    return (
      <div class="page review">
        <div class="column">
          <h1>{r.right} of {r.of} remembered</h1>
          <p class="lead">{r.note}</p>
          {r.grown && <p>{r.grown}</p>}
          <p class="quiet">{r.next}</p>
          {r.hard.length > 0 && (
            <div class="lines">
              <h4>These keep slipping. A different way in may help.</h4>
              {r.hard.map((h) => (
                <button type="button" class="line" onClick={() => { const q = act<string>("rescue", { i: h.i }); if (q) ask(q); }}>
                  <span>{h.concept}</span>
                  <span class="quiet">Explain it another way</span>
                </button>
              ))}
            </div>
          )}
          <Button kind="main" onClick={() => { leave(); go("learn"); }}>Done</Button>
        </div>
      </div>
    );
  }
  return (
    <div class="page review">
      <div class="column" key={`${r.card}/${r.done}/${r.retry}`}>
        <div class="top">
          <span class="quiet">{r.retry ? "Once more" : `${r.n} of ${r.of}`}</span>
          <button type="button" class="link" onClick={leave}>Finish later</button>
        </div>
        <Bars n={r.of} done={r.retry ? r.of : r.n} />
        <Question r={r} />
      </div>
    </div>
  );
}

function Start() {
  const h = call<Home>("home");
  return (
    <div class="page review">
      <div class="column">
        {h.due > 0 ? (
          <>
            <h1>{h.dueWords}</h1>
            <p class="lead">Try to answer from memory before you look. That is what makes it last.</p>
            <Button kind="main" onClick={() => act("reviewStart", {})}>Start</Button>
          </>
        ) : (
          <>
            <h1>Nothing to review right now</h1>
            <p class="lead">Questions and cards from your lessons come back here, each a little later than the last time.</p>
            <Button onClick={() => go("learn")}>Learn something</Button>
          </>
        )}
      </div>
    </div>
  );
}

type Open = Extract<NonNullable<Data>, { finished: false }>;

function Question({ r }: { r: Open }) {
  const [chosen, setChosen] = useState<number | null>(null);
  const [sure, setSure] = useState<boolean | null>(null);
  const [typed, setTyped] = useState("");
  const next = <Button kind="main" onClick={() => act("reviewNext")}>Next</Button>;
  const dontKnow = <Button kind="quiet" onClick={() => act("reviewDontKnow")}>I don't know</Button>;
  const hint = !r.hinted && <Button kind="quiet" onClick={() => act("reviewHint")}>Give me a hint</Button>;
  const after = r.answered && (
    <>
      {r.kind !== "flash" && (
        <Verdict right={r.right}>{r.right ? "Right" : r.comesBack ? "Not this time. It comes back before you finish." : "Not this time"}</Verdict>
      )}
      <div class="row">
        {next}
        {r.ask && <Button kind="quiet" onClick={() => ask(r.ask!)}>Explain it</Button>}
        {r.lesson && <Button kind="quiet" onClick={() => openLesson(r.lesson!)}>Open the lesson</Button>}
        <Button kind="quiet" onClick={() => act("report", { i: r.card })}>This question is wrong</Button>
      </div>
    </>
  );
  return (
    <div class="question">
      <p class="quiet">{r.concept}</p>
      <h1>{r.question}</h1>
      {r.kind === "choice" && (
        <>
          <Options options={r.options} right={r.answer} picked={r.picked} chosen={chosen} done={r.answered} onChoose={setChosen} />
          {!r.answered && (
            <>
              {chosen !== null && <Sureness sure={sure} onChange={setSure} />}
              <div class="row">
                <Button kind="main" disabled={chosen === null} onClick={() => act("reviewPick", { k: chosen, sure })}>Check</Button>
                {dontKnow}
              </div>
            </>
          )}
        </>
      )}
      {r.kind === "blank" && (
        <>
          {r.answered ? (
            <p class="answer">
              {r.gap[0]}<b>{r.answer}</b>{r.gap[1]}
              {r.typed && !r.right && <small>You wrote “{r.typed}”.</small>}
              {r.why && <small>{r.why}</small>}
            </p>
          ) : (
            <>
              <Gap gap={r.gap} before={r.before} after={r.after} typed={typed} onType={setTyped} onEnter={() => act("reviewType", { typed })} />
              {r.hinted && <p class="quiet">{r.hint}</p>}
              <div class="row">
                <Button kind="main" disabled={!typed.trim()} onClick={() => act("reviewType", { typed })}>Check</Button>
                {r.hint && hint}
                {dontKnow}
              </div>
            </>
          )}
        </>
      )}
      {r.kind === "order" &&
        (r.answered ? (
          <OrderGiven steps={r.steps} given={r.given} why={r.why} />
        ) : (
          <Ordering steps={r.steps} shown={r.shown} onDone={(order) => act("reviewOrder", { order })}>{dontKnow}</Ordering>
        ))}
      {r.kind === "flash" && (
        <>
          {r.hinted && !r.turned && <p class="quiet">{r.hint}</p>}
          {r.turned ? (
            <p class="answer">{r.answer}</p>
          ) : (
            <div class="row">
              <Button kind="main" onClick={() => act("reviewTurn")}>Show the answer</Button>
              {r.hint && hint}
            </div>
          )}
          {r.turned && !r.answered && (
            <div class="grades">
              <b>How well did you remember it?</b>
              <div>
                {(["missed", "half", "remembered"] as const).map((g, k) => (
                  <span>
                    <Button kind={k === 2 ? "main" : "plain"} onClick={() => { act("reviewGrade", { grade: g }); act("reviewNext"); }}>
                      {["I missed it", "Partly", "I remembered it"][k]}
                    </Button>
                    <small class="quiet">{r.waits[k]}</small>
                  </span>
                ))}
              </div>
            </div>
          )}
        </>
      )}
      {after}
    </div>
  );
}
