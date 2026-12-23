import type { ComponentChildren, JSX } from "preact";
import { html } from "./md";

const ICONS = {
  learn: "M3 5h18v11H3zM12 16v4M8 20h8",
  review: "M20 11a8 8 0 1 0-2.3 6.3M20 4v7h-7",
  cards: "M4 8h13v12H4zM7 8V4h13v12h-3",
  palace: "M4 11l8-7 8 7v9H4zM10 20v-6h4v6",
  models: "M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9",
  map: "M6 12l12-6M6 12l12 6M8.5 12a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM20.5 6a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM20.5 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z",
  lessons: "M4 5h16v11H11l-5 4v-4H4z",
  you: "M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0zM4 21c0-4 3.5-6 8-6s8 2 8 6",
  pause: "M9 6v12M15 6v12",
  play: "M8 5l11 7-11 7z",
  again: "M4 11a8 8 0 1 1 2.3 6.3M4 4v7h7",
  mic: "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3zM5 11a7 7 0 0 0 14 0M12 18v3",
  wave: "M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4",
  sound: "M4 10v4h4l5 4V6L8 10zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11",
  mute: "M4 10v4h4l5 4V6L8 10zM17 10l4 4M21 10l-4 4",
  close: "M6 6l12 12M18 6L6 18",
  plus: "M12 5v14M5 12h14",
  send: "M12 19V5M6 11l6-6 6 6",
  stop: "M7 7h10v10H7z",
  more: "M6 9l6 6 6-6",
  up: "M6 15l6-6 6 6",
  picture: "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9h.01",
  back: "M15 5l-7 7 7 7",
};
export type IconName = keyof typeof ICONS;

export const Icon = ({ name, size = 16 }: { name: IconName; size?: number }) => (
  <svg class="icon" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
    <path d={ICONS[name]} />
  </svg>
);

type ButtonProps = Omit<JSX.IntrinsicElements["button"], "icon"> & {
  kind?: "main" | "plain" | "quiet";
  icon?: IconName;
  children?: ComponentChildren;
};

export const Button = ({ kind = "plain", icon, children, ...rest }: ButtonProps) => (
  <button type="button" {...rest} class={`btn ${kind} ${rest.class ?? ""}`}>
    {icon && <Icon name={icon} />}
    {children}
  </button>
);

/** With a capital first letter. */
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export const Md = ({ text }: { text: string }) => (
  <div class="md" dangerouslySetInnerHTML={{ __html: html(text) }} />
);

export const Bars = ({ n, done }: { n: number; done: number }) => (
  <div class="bars" aria-hidden="true">
    {Array.from({ length: n }, (_, i) => (
      <i class={i < done ? "on" : ""} />
    ))}
  </div>
);

export const Page = ({ title, note, side, children }: {
  title: string;
  note?: ComponentChildren;
  side?: ComponentChildren;
  children: ComponentChildren;
}) => (
  <div class="page">
    <div class="column">
      <header class="page-head">
        <div>
          <h1>{title}</h1>
          {note && <p class="quiet">{note}</p>}
        </div>
        {side}
      </header>
      {children}
    </div>
  </div>
);
