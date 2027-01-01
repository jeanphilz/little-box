// What every tile is made of: its contract with the desktop and the few helpers
// that draw it (tiles.ts, extras.ts).

import { colorIcon, type ColorIconName } from "../color-icons";
import type { Size } from "./layout";

export interface Face {
  draw(size: Size): void;
  /** Milliseconds until the next `refresh`. */
  refresh(): Promise<number> | number;
  /** Nothing is refreshed for a while: what moves by itself stops too. */
  pause?(): void;
  /** The lyrics leave while the computer has better to do, and come back. */
  lyrics?(allowed: boolean): void;
}

/** Answers to the commands: the application, or the samples of the settings. */
export type Ask = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/** As `Countdown` in src-tauri/crates/lb-core/src/widgets.rs. */
export interface Countdown {
  /** "2027-07-14"; empty until one is chosen. */
  date: string;
  name: string;
}

/** What the user has chosen for the widgets, besides their places. */
export interface Chosen {
  /** City of the weather; empty without one. */
  city: string;
  note: string;
  /** Time zones of the world clock. */
  zones: string[];
  countdown: Countdown;
}

export const MINUTE = 60_000;

/** Habits of the region set in the system (`week_start`, `fahrenheit`, `hour24`). */
export const habits = { weekStart: 1, fahrenheit: false, hour24: true };

export function part(tag: string, className = "", text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  if (text) node.dir = "auto";
  return node;
}

/** Replaces what the tile shows; its own buttons stay. */
export function put(tile: HTMLElement, ...content: Node[]) {
  tile.replaceChildren(...content, ...tile.querySelectorAll(":scope > :is(.corner, .close)"));
}

export function face(className: string, ...children: Node[]) {
  const node = part("div", `face ${className}`);
  node.append(...children);
  return node;
}

export const empty = (icon: ColorIconName, text: string) => face("empty", colorIcon(icon), part("span", "", text));

export const format = (options: Intl.DateTimeFormatOptions, at = new Date()) =>
  new Intl.DateTimeFormat(document.documentElement.lang, options).format(at);

/** Until the time shown changes. A little late rather than early. */
export const untilMinute = (now = new Date()) => MINUTE - (now.getSeconds() * 1000 + now.getMilliseconds()) + 20;

export const untilMidnight = () => {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime() - now.getTime() + 500;
};
