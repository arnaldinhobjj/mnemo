import { useRef, useState } from "preact/hooks";
import { answer, app, ask, bump, setSettings, settings, stopReply, toast, toggleTalk } from "../engine";
import { canListen, listenOnce, NO_LISTENING } from "../talk";
import { Button } from "../ui";

export const DEPTHS: [string, string][] = [
  ["Glance", "What it is, in a minute"],
  ["Overview", "The core idea and why it matters"],
  ["Working", "Enough to use it, with worked examples"],
  ["Deep", "The insides and the edge cases"],
  ["Mastery", "Enough to teach it to someone else"],
];

export function Composer({ placeholder, streaming, focus }: { placeholder: string; streaming?: boolean; focus?: boolean }) {
  const field = useRef<HTMLTextAreaElement>(null);
  const stopMic = useRef<(() => void) | null>(null);
  const [mic, setMic] = useState(false);
  const back = app.teachBack;
  const type = (t: string) => {
    app.draft = t;
    bump();
  };
  const send = () => {
    const text = app.draft.trim();
    if (!text) return;
    app.draft = "";
    stopMic.current?.();
    if (back) answer({ kind: "teachBack", concept: back, text });
    else ask(text);
  };
  const dictate = () => {
    if (mic) return stopMic.current?.();
    if (!canListen) return toast(NO_LISTENING, true);
    const before = app.draft ? `${app.draft.trimEnd()} ` : "";
    setMic(true);
    stopMic.current = listenOnce(navigator.language, (t) => type(before + t), (error) => {
      setMic(false);
      stopMic.current = null;
      if (error) toast(error, true);
    });
  };
  const depth = settings().depth;
  return (
    <div class={`composer ${app.talking ? "talking" : ""}`}>
      {back && (
        <p class="back">
          Explain “{back}” in your own words
          <button type="button" class="link" onClick={() => { app.teachBack = null; bump(); }}>Cancel</button>
        </p>
      )}
      {app.talking ? (
        <p class="hearing" aria-live="polite">{app.hearing || "Listening. Just talk, or break in at any point."}</p>
      ) : (
        <textarea
          ref={field}
          rows={back ? 4 : 1}
          autofocus={focus}
          aria-label={back ? `Explain ${back}` : "Your question"}
          placeholder={back ? "As if to a friend who has never heard of it" : placeholder}
          value={app.draft}
          onInput={(e) => type(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
              e.preventDefault();
              send();
            }
          }}
        />
      )}
      <div class="row">
        <select aria-label="How deep to go" title={DEPTHS.find((d) => d[0] === depth)?.[1]} value={depth} onChange={(e) => setSettings({ depth: e.currentTarget.value })}>
          {DEPTHS.map(([d, note]) => <option value={d} title={note}>{d}</option>)}
        </select>
        <span class="space" />
        {!app.talking && <Button kind="quiet" class={`square ${mic ? "live" : ""}`} icon="mic" aria-label={mic ? "Stop listening" : "Say it instead of typing"} title="Say it instead of typing" onClick={dictate} />}
        {streaming && <Button icon="stop" onClick={stopReply}>Stop</Button>}
        {app.draft.trim() && !app.talking ? (
          <Button kind="main" icon="send" onClick={send}>Send</Button>
        ) : (
          <Button kind="main" icon={app.talking ? "stop" : "wave"} onClick={toggleTalk}>{app.talking ? "Stop talking" : "Talk"}</Button>
        )}
      </div>
    </div>
  );
}

