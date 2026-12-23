/** Questions answered in place: the same parts for a check in a lesson and in a review. */

import { useState } from "preact/hooks";
import type { Choice } from "../types";
import { Button } from "../ui";

export function Options({ options, right, picked, chosen, ruled = [], done, onChoose }: {
  options: Choice[];
  right: number;
  /** The answer given, once it is. */
  picked: number | null;
  /** The one marked, before answering. */
  chosen?: number | null;
  ruled?: number[];
  done: boolean;
  onChoose?: (k: number) => void;
}) {
  return (
    <div class="options" role="radiogroup">
      {options.map((o, k) => {
        const mark = done ? (k === right ? "right" : k === picked ? "wrong" : "") : k === chosen ? "chosen" : "";
        return (
          <button
            type="button"
            role="radio"
            aria-checked={done ? k === picked : k === chosen}
            class={`option ${mark} ${ruled.includes(k) ? "ruled" : ""}`}
            disabled={done || ruled.includes(k)}
            onClick={() => onChoose?.(k)}
          >
            <span>{o.text}</span>
            {done && k === right && <em>Right answer</em>}
            {done && k === picked && k !== right && <em>Your pick</em>}
            {done && (k === right || k === picked) && o.why && <small>{o.why}</small>}
          </button>
        );
      })}
    </div>
  );
}

export function Sureness({ sure, onChange }: { sure: boolean | null; onChange: (s: boolean | null) => void }) {
  return (
    <div class="sure" role="group" aria-label="How sure are you?">
      {([[true, "Sure"], [false, "Guessing"]] as const).map(([v, label]) => (
        <button type="button" class={sure === v ? "on" : ""} aria-pressed={sure === v} onClick={() => onChange(sure === v ? null : v)}>
          {label}
        </button>
      ))}
    </div>
  );
}

/** A text with a gap to type in. */
export function Gap({ gap, before, after, typed, onType, onEnter }: {
  gap: [string, string];
  before: string[];
  after: string[];
  typed: string;
  onType: (t: string) => void;
  onEnter: () => void;
}) {
  return (
    <div class="gap">
      {before.map((l) => <p class="quiet">{l}</p>)}
      <p>
        {gap[0]}
        <input
          aria-label="The missing words"
          value={typed}
          autocomplete="off"
          onInput={(e) => onType(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Enter" && typed.trim() && onEnter()}
        />
        {gap[1]}
      </p>
      {after.map((l) => <p class="quiet">{l}</p>)}
    </div>
  );
}

/** Steps to put in order: tap them in turn; tap one again to take it back out. */
export function Ordering({ steps, shown, onDone, children }: {
  steps: string[];
  shown: number[];
  onDone: (order: number[]) => void;
  children?: preact.ComponentChildren;
}) {
  const [order, setOrder] = useState<number[]>([]);
  return (
    <>
      <div class="options">
        {shown.map((k) => {
          const at = order.indexOf(k);
          return (
            <button
              type="button"
              class={`option step ${at >= 0 ? "chosen" : ""}`}
              aria-pressed={at >= 0}
              onClick={() => setOrder(at >= 0 ? order.filter((x) => x !== k) : [...order, k])}
            >
              <b>{at >= 0 ? at + 1 : ""}</b>
              <span>{steps[k]}</span>
            </button>
          );
        })}
      </div>
      <div class="row">
        <Button kind="main" disabled={order.length !== steps.length} onClick={() => onDone(order)}>
          Check
        </Button>
        {children}
      </div>
    </>
  );
}

export function OrderGiven({ steps, given, why }: { steps: string[]; given: number[] | null; why: string }) {
  return (
    <div class="given">
      {(given ?? steps.map((_, k) => k)).map((k, i) => {
        const ok = k === i;
        return (
          <p class={given ? (ok ? "ok" : "no") : ""}>
            <b>{i + 1}</b> {steps[k]}
            {given && !ok && <em>belongs at {k + 1}</em>}
          </p>
        );
      })}
      {why && <p class="quiet">{why}</p>}
    </div>
  );
}

/** Whether an answer was right, in words as well as colour. */
export const Verdict = ({ right, children }: { right: boolean; children: preact.ComponentChildren }) => (
  <p class={`verdict ${right ? "ok" : "no"}`}>
    <i aria-hidden="true">{right ? "✓" : "✕"}</i>
    <span>{children}</span>
  </p>
);
