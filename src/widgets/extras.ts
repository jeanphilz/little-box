// The timer, the note, the pictures, the load of the computer, the world clock,
// the Wi-Fi and the days left.

import { t } from "../i18n";
import { iconElement, type IconName } from "../icons";
import { moving } from "../motion";
import { type Ask, type Countdown, empty, type Face, face, format, habits, MINUTE, part, put, untilMidnight, untilMinute } from "./face";
import { room, type Size } from "./layout";

const SECOND = 1000;

function button(name: IconName, label: string, run: () => void) {
  const node = document.createElement("button");
  node.type = "button";
  node.title = label;
  node.setAttribute("aria-label", label);
  node.append(iconElement(name));
  node.addEventListener("click", run);
  return node;
}

/* ---------- Timer and stopwatch ---------- */

/** As `Timer` in src-tauri/crates/lb-core/src/timer.rs, in milliseconds. */
export interface TimerState {
  /** 0 for a stopwatch. */
  total: number;
  kept: number;
  since: number | null;
}
type TimerAction = { do: "set"; total: number } | { do: "start" | "pause" | "reset" };

/** Minutes offered one after the other; 0 is the stopwatch. */
export const STEPS = [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 90, 120];
/** On the medium tile, at once. */
const OFFERED = [1, 5, 10, 15, 25];

export const spent = ({ kept, since }: TimerState, now = Date.now()) => kept + (since === null ? 0 : Math.max(0, now - since));

/** "4:05", "1:02:03". A timer says the second that is not over yet. */
export function duration(milliseconds: number, up = false) {
  const all = (up ? Math.ceil : Math.floor)(milliseconds / SECOND);
  const digits = (value: number, least: number) =>
    new Intl.NumberFormat(document.documentElement.lang || "en", { minimumIntegerDigits: least, useGrouping: false }).format(value);
  const [hours, minutes, seconds] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  return hours ? `${digits(hours, 1)}:${digits(minutes, 2)}:${digits(seconds, 2)}` : `${digits(minutes, 1)}:${digits(seconds, 2)}`;
}

/** The step after this one, or before. */
export function nextStep(total: number, by: 1 | -1) {
  const minutes = total / MINUTE;
  const found = by > 0 ? STEPS.find((step) => step > minutes) : STEPS.filter((step) => step < minutes).pop();
  return (found ?? minutes) * MINUTE;
}

export function timer(tile: HTMLElement, ask: Ask): Face {
  let known: TimerState | null = null;
  let size: Size = "small";
  let count: HTMLElement | null = null;
  let arc: SVGCircleElement | null = null;

  async function act(action: TimerAction) {
    known = (await ask<TimerState | null>("timer_do", { action })) ?? known;
    draw();
  }
  const running = () => known !== null && known.since !== null;
  const toggle = () => act({ do: running() ? "pause" : "start" });

  /** What changes every second. */
  function state() {
    if (!known || !count || !arc) return;
    const done = spent(known);
    const { total } = known;
    // A stopwatch that waits says what it is, not a row of zeros.
    if (!total && !done && !running()) count.textContent = t("widgets.stopwatchShort");
    else count.textContent = total ? duration(Math.max(0, total - done), true) : duration(done);
    count.classList.toggle("is-name", !total && !done && !running());
    const part = total ? Math.max(0, 1 - done / total) : (done % MINUTE) / MINUTE;
    arc.style.strokeDasharray = `${part * 100} 100`;
    // Nothing at all: the round end of the line would still be a dot.
    arc.style.opacity = part ? "" : "0";
  }

  function draw() {
    if (!known) return;
    const { total } = known;
    const dial = part("div", "dial");
    dial.innerHTML = `<svg viewBox="0 0 138 138" aria-hidden="true"><circle class="ring" cx="69" cy="69" r="64"/><circle class="ring is-level" cx="69" cy="69" r="64" pathLength="100" transform="rotate(-90 69 69)"/></svg>`;
    arc = dial.querySelector<SVGCircleElement>(".is-level");
    count = part("strong");
    const buttons = part("div", "dial-buttons");
    const play = button(running() ? "pause" : "play", t(running() ? "widgets.pause" : "widgets.start"), toggle);
    play.className = "is-main";
    const fresh = !spent(known) && !running();
    if (fresh) {
      const less = button("minus", t("widgets.shorter"), () => act({ do: "set", total: nextStep(total, -1) }));
      less.disabled = total === 0;
      const more = button("plus", t("widgets.longer"), () => act({ do: "set", total: nextStep(total, 1) }));
      more.disabled = nextStep(total, 1) === total;
      buttons.append(less, play, more);
    } else if (running()) buttons.append(play);
    else buttons.append(play, button("restart", t("widgets.reset"), () => act({ do: "reset" })));
    dial.append(...(total || fresh ? [] : [part("small", "", t("widgets.stopwatch"))]), count, buttons);
    const holder = face("timer", dial);
    if (size === "medium") {
      const offers = part("div", "offers");
      const offer = (minutes: number, label: string) => {
        const node = document.createElement("button");
        node.type = "button";
        node.textContent = label;
        node.setAttribute("aria-pressed", String(total === minutes * MINUTE));
        node.addEventListener("click", async () => {
          await act({ do: "set", total: minutes * MINUTE });
          act({ do: "start" });
        });
        offers.append(node);
      };
      const language = document.documentElement.lang || "en";
      const short = new Intl.NumberFormat(language, { style: "unit", unit: "minute", unitDisplay: "short" });
      for (const minutes of OFFERED) offer(minutes, short.format(minutes));
      offer(0, t("widgets.stopwatchShort"));
      holder.append(offers);
    }
    put(tile, holder);
    state();
  }

  tile.addEventListener("widget-open", toggle);
  // Changed on another tile, or over.
  tile.addEventListener("widget-news", (event) => {
    known = (event as CustomEvent<TimerState>).detail;
    draw();
  });
  return {
    draw(next) {
      size = next;
      draw();
    },
    async refresh() {
      if (!known) {
        known = await ask<TimerState>("timer_state");
        draw();
      } else state();
      if (!running()) return 60 * MINUTE;
      return SECOND - (spent(known) % SECOND) + 10;
    },
  };
}

let sound: AudioContext | null = null;

/** Three soft notes, twice: the time is up. */
export function ring() {
  sound ??= new AudioContext();
  const start = sound.currentTime + 0.05;
  for (let at = 0; at < 6; at++) {
    const from = start + at * 0.17 + (at > 2 ? 0.45 : 0);
    const [note, level] = [sound.createOscillator(), sound.createGain()];
    note.frequency.value = [784, 988, 1319][at % 3];
    level.gain.setValueAtTime(0, from);
    level.gain.linearRampToValueAtTime(0.16, from + 0.015);
    level.gain.exponentialRampToValueAtTime(0.0008, from + 0.7);
    note.connect(level).connect(sound.destination);
    note.start(from);
    note.stop(from + 0.75);
  }
  const used = sound;
  setTimeout(() => {
    if (sound === used) sound = null;
    used.close();
  }, 3500);
}

/* ---------- Note ---------- */

export function notes(tile: HTMLElement, note: () => string): Face {
  const draw = () => {
    const text = note().trim();
    const holder = face("note", part("p", "", text || t("widgets.noteEmpty")));
    holder.dataset.long = text.length > 110 ? "very" : String(text.length > 36);
    holder.classList.toggle("is-empty", !text);
    put(tile, holder);
  };
  return { draw, refresh: () => 60 * MINUTE };
}

/* ---------- Pictures ---------- */

export function photos(tile: HTMLElement, ask: Ask): Face {
  /** One of the folder, at random to begin with. */
  let at = Math.floor(Math.random() * 1000);
  let size: Size = "small";
  let picture: HTMLCanvasElement | null = null;
  let asked = false;

  /** Only as large as the largest tile: the original leaves the memory. */
  async function read(bytes: ArrayBuffer) {
    if (!bytes.byteLength) return null;
    const type = new Uint8Array(bytes)[0] === 0x3c ? "image/svg+xml" : "";
    const url = URL.createObjectURL(new Blob([bytes], { type }));
    const image = new Image();
    image.src = url;
    try {
      await image.decode();
      const side = room("large")[0] * Math.min(2, devicePixelRatio || 1);
      const scale = Math.min(1, side / Math.min(image.naturalWidth, image.naturalHeight));
      const kept = document.createElement("canvas");
      kept.width = Math.round(image.naturalWidth * scale);
      kept.height = Math.round(image.naturalHeight * scale);
      kept.getContext("2d")!.drawImage(image, 0, 0, kept.width, kept.height);
      return kept;
    } catch {
      return null;
    } finally {
      URL.revokeObjectURL(url);
    }
  }

  function draw(again = false) {
    tile.classList.toggle("has-photo", !!picture);
    if (!picture) return asked ? put(tile, empty("image", t("widgets.photosEmpty"))) : put(tile, face(""));
    const before = again ? null : tile.querySelector<HTMLElement>(":scope > .photo");
    picture.className = "photo";
    picture.dataset.size = size;
    put(tile, ...(before && before !== picture ? [before, picture] : [picture]));
    if (before && before !== picture && moving()) {
      picture.animate([{ opacity: 0 }, {}], { duration: 700, easing: "ease-in-out" }).finished.then(
        () => before.remove(),
        () => {},
      );
    } else if (before !== picture) before?.remove();
  }

  async function next() {
    const found = await read(await ask<ArrayBuffer>("widgets_photo", { at: at++ }));
    asked = true;
    // A file that cannot be read: the one shown stays.
    if (found || !picture) picture = found;
    draw();
  }
  tile.addEventListener("widget-open", next);
  // Another folder was chosen.
  tile.addEventListener("widget-news", () => {
    picture = null;
    at = 0;
    next();
  });
  return {
    draw(wanted) {
      size = wanted;
      draw(true);
    },
    async refresh() {
      await next();
      return 10 * MINUTE;
    },
  };
}

/* ---------- System ---------- */

/** As `Load` in src-tauri/src/tiles.rs, from 0 to 100. */
interface Load {
  processor: number;
  memory: number;
  disk: number;
}

export function system(tile: HTMLElement, ask: Ask): Face {
  const lines = ["processor", "memory", "disk"] as const;
  const names = { processor: "widgets.processor", memory: "widgets.memoryUsed", disk: "widgets.diskUsed" } as const;
  let known: Load = { processor: 0, memory: 0, disk: 0 };
  let first = true;

  /** Only the numbers and the lengths change: the lines move by themselves. */
  function state() {
    const percent = new Intl.NumberFormat(document.documentElement.lang || "en", { style: "percent" });
    for (const name of lines) {
      const line = tile.querySelector<HTMLElement>(`[data-load="${name}"]`);
      if (!line) continue;
      line.style.setProperty("--load", String(known[name]));
      line.classList.toggle("is-full", known[name] >= 90);
      line.querySelector("strong")!.textContent = percent.format(known[name] / 100);
    }
  }
  function draw() {
    put(
      tile,
      face(
        "loads",
        ...lines.map((name) => {
          const line = part("div", "load");
          line.dataset.load = name;
          line.innerHTML = '<svg viewBox="0 0 52 52" aria-hidden="true"><circle class="ring" cx="26" cy="26" r="22"/><circle class="ring is-level" cx="26" cy="26" r="22" pathLength="100" transform="rotate(-90 26 26)"/></svg>';
          line.append(part("span", "", t(names[name])), part("strong"), part("i"));
          return line;
        }),
      ),
    );
    state();
  }
  return {
    draw,
    async refresh() {
      known = await ask<Load>("computer_load");
      state();
      // The processor is measured between two questions.
      const soon = first;
      first = false;
      return soon ? SECOND : 3 * SECOND;
    },
  };
}

/* ---------- Screen time ---------- */

/** As `Usage` in src-tauri/src/usage.rs. */
export interface Usage {
  total: number;
  apps: { path: string; name: string; seconds: number }[];
}

/** "2 h 05", "45 min". */
export function lasting(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  const language = document.documentElement.lang || "en";
  const unit = (value: number, name: "hour" | "minute") => new Intl.NumberFormat(language, { style: "unit", unit: name, unitDisplay: "narrow" }).format(value);
  if (minutes < 60) return unit(minutes, "minute");
  return minutes % 60 ? `${unit(Math.floor(minutes / 60), "hour")} ${new Intl.NumberFormat(language, { minimumIntegerDigits: 2 }).format(minutes % 60)}` : unit(minutes / 60, "hour");
}

/** The liveliest colour of an icon, for its column; nothing for a grey one. */
function toneOf(icon: HTMLImageElement) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 16;
  const context = canvas.getContext("2d", { willReadFrequently: true })!;
  context.drawImage(icon, 0, 0, 16, 16);
  const { data } = context.getImageData(0, 0, 16, 16);
  const sum = [0, 0, 0, 0];
  for (let at = 0; at < data.length; at += 4) {
    const [red, green, blue, alpha] = data.slice(at, at + 4);
    const weight = ((Math.max(red, green, blue) - Math.min(red, green, blue)) / 255) ** 2 * (alpha / 255);
    for (const [index, value] of [red, green, blue, 1].entries()) sum[index] += value * weight;
  }
  if (sum[3] < 3) return "";
  return `rgb(${sum.slice(0, 3).map((value) => Math.round(value / sum[3])).join(" ")})`;
}

/** Without an icon, or a colour in it. */
const TONES = ["#5b8cff", "#ff7a59", "#22b38a", "#b06bff", "#f2b134"];

export function usage(tile: HTMLElement, ask: Ask): Face {
  let size: Size = "medium";
  let known: Usage = { total: 0, apps: [] };
  let shown = "";
  /** Icon and colour, by program. */
  const icons = new Map<string, { icon: HTMLImageElement; tone: string }>();
  /** How many times each icon was asked for: some programs have none. */
  const asked = new Map<string, number>();

  async function read(path: string) {
    asked.set(path, (asked.get(path) ?? 0) + 1);
    const bytes = await ask<ArrayBuffer | null>("launcher_icon", { path }).catch(() => null);
    if (!bytes?.byteLength) return;
    const icon = new Image();
    const url = URL.createObjectURL(new Blob([bytes]));
    icon.src = url;
    icon.alt = "";
    icon.draggable = false;
    try {
      await icon.decode();
      icons.set(path, { icon, tone: toneOf(icon) });
    } catch {
      URL.revokeObjectURL(url);
    }
  }

  function draw() {
    const apps = known.apps.filter(({ seconds }) => seconds >= 60).slice(0, size === "small" ? 3 : 5);
    if (!apps.length) return put(tile, empty("time", t("widgets.usageEmpty")));
    const most = apps[0].seconds;
    const columns = part("div", "columns-of-time");
    apps.forEach(({ path, name, seconds }, at) => {
      const node = part("div", "time-app");
      node.title = `${name} · ${lasting(seconds)}`;
      const column = part("div", "time-column");
      const level = part("div", "time-level");
      const drawn = icons.get(path);
      level.style.setProperty("--level", String(seconds / most));
      level.style.setProperty("--tone", drawn?.tone || TONES[at % TONES.length]);
      level.append(drawn ? drawn.icon.cloneNode() : part("b", "", name.slice(0, 1).toUpperCase()));
      column.append(level);
      node.append(column, part("small", "", lasting(seconds)));
      columns.append(node);
    });
    const holder = face("usage");
    if (size !== "small") {
      const about = part("div", "time-total");
      about.append(part("small", "", t("widgets.usageToday")), part("strong", "", lasting(known.total)), part("span", "", apps[0].name));
      holder.append(about);
    }
    holder.append(columns);
    put(tile, holder);
  }

  return {
    draw(next) {
      size = next;
      draw();
    },
    async refresh() {
      known = await ask<Usage>("usage_today");
      const missing = known.apps.filter(({ path }) => !icons.has(path) && (asked.get(path) ?? 0) < 3);
      await Promise.all(missing.map(({ path }) => read(path)));
      // Only what is written: the columns do not move for a second more.
      const written = known.apps.map(({ path, seconds }) => `${path} ${Math.floor(seconds / 60)} ${icons.has(path)}`).join("\n");
      if (written !== shown || !tile.querySelector(".face")) {
        shown = written;
        draw();
      }
      return 30 * SECOND;
    },
  };
}

/* ---------- World clock ---------- */

/** Until the user chooses. */
export const ZONES = ["America/New_York", "Europe/London", "Asia/Dubai", "Asia/Tokyo"];

/** "America/New_York" is New York. */
export const cityOf = (zone: string) => (zone.split("/").pop() ?? zone).replaceAll("_", " ");

/** Hour, minute and day of a zone; nothing for a name that is not one. */
export function timeIn(zone: string, at = new Date()) {
  try {
    const parts = new Intl.DateTimeFormat("en-CA", { timeZone: zone, year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).formatToParts(at);
    const read = (type: string) => Number(parts.find((one) => one.type === type)?.value);
    return { hour: read("hour"), minute: read("minute"), day: Date.UTC(read("year"), read("month") - 1, read("day")) / 86_400_000 };
  } catch {
    return null;
  }
}

export function world(tile: HTMLElement, zones: () => string[]): Face {
  let size: Size = "medium";
  const draw = () => {
    const now = new Date();
    const today = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86_400_000;
    const days = new Intl.RelativeTimeFormat(document.documentElement.lang || "en", { numeric: "auto" });
    const chosen = zones();
    const cities = (chosen.length ? chosen : ZONES).flatMap((zone) => {
      const time = timeIn(zone, now);
      if (!time) return [];
      const { hour, minute, day } = time;
      const node = part("div", "city");
      node.classList.toggle("is-night", hour < 6 || hour >= 19);
      if (size === "medium") {
        const hand = (angle: number, length: number, width: number) =>
          `<path d="M30 30V${30 - length}" stroke="currentColor" stroke-width="${width}" stroke-linecap="round" transform="rotate(${angle} 30 30)"/>`;
        const marks = Array.from({ length: 12 }, (_, mark) => `<path d="M30 4.500v${mark % 3 ? 2 : 4}" stroke="currentColor" stroke-width="1.500" stroke-linecap="round" opacity="${mark % 3 ? 0.35 : 0.8}" transform="rotate(${mark * 30} 30 30)"/>`);
        node.innerHTML = `<svg viewBox="0 0 60 60" aria-hidden="true"><circle class="city-face" cx="30" cy="30" r="29"/>${marks.join("")}${hand(hour * 30 + minute / 2, 13, 3.2)}${hand(minute * 6, 20, 2.2)}<circle cx="30" cy="30" r="2.200" fill="var(--hot)"/></svg>`;
      }
      const hours = format({ timeZone: zone, hour: habits.hour24 ? "2-digit" : "numeric", minute: "2-digit", hourCycle: habits.hour24 ? "h23" : "h12" }, now);
      const about = part("span");
      about.append(part("b", "", cityOf(zone)));
      if (day !== today) about.append(part("small", "", days.format(day - today, "day")));
      node.append(about, part("strong", "", hours));
      return [node];
    });
    const holder = face("cities", ...cities);
    holder.dataset.count = String(cities.length);
    put(tile, holder);
  };
  return {
    draw(next) {
      size = next;
      draw();
    },
    refresh() {
      draw();
      return untilMinute();
    },
  };
}

/* ---------- Network ---------- */

/** As `Wifi` in src-tauri/crates/lb-core/src/controls.rs. */
export interface Wifi {
  on: boolean;
  name: string | null;
}

const SIGNAL = '<svg viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round"><path d="M2.800 9.300a13.200 13.200 0 0 1 18.400 0M6.100 13.200a8.500 8.500 0 0 1 11.800 0"/></g><circle cx="12" cy="17.800" r="2.300" fill="currentColor"/></svg>';
const WAVES = '<svg class="waves" viewBox="0 0 200 200" aria-hidden="true"><circle cx="100" cy="100" r="24"/><circle cx="100" cy="100" r="52"/><circle cx="100" cy="100" r="80"/></svg>';

export function network(tile: HTMLElement, ask: Ask): Face {
  /** `undefined` until it is read, `null` on a computer without Wi-Fi. */
  let known: Wifi | null | undefined;
  const draw = () => {
    tile.classList.toggle("is-online", !!known?.name);
    if (known === undefined) return put(tile, face(""));
    if (!known) return put(tile, empty("wifi", t("widgets.noWifi")));
    const state = known.on ? (known.name ?? t("widgets.notConnected")) : t("notice.off");
    const holder = face("network");
    holder.innerHTML = `${known.name ? WAVES : ""}<div class="signal">${SIGNAL}</div>`;
    const about = part("div");
    about.append(part("small", "", t("capsule.act.wifi")), part("strong", "", state));
    holder.append(about);
    holder.classList.toggle("is-off", !known.name);
    put(tile, holder);
  };
  return {
    draw,
    async refresh() {
      const next = await ask<Wifi | null>("computer_wifi");
      if (known === undefined || next?.on !== known?.on || next?.name !== known?.name) {
        known = next;
        draw();
      }
      return 15 * SECOND;
    },
  };
}

/* ---------- Days left ---------- */

/** Midnight that day, in days; nothing for what is not a day. */
function dayOf(date: string) {
  const [, year, month, day] = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date) ?? [];
  if (!year) return null;
  const at = new Date(Date.UTC(Number(year), Number(month) - 1, Number(day)));
  return at.toISOString().startsWith(date) ? at.getTime() / 86_400_000 : null;
}

/** Days from today to this one, below zero once it is over. */
export function daysLeft(date: string, now = new Date()) {
  const day = dayOf(date);
  return day === null ? null : day - Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86_400_000;
}

/** "in", "12", "days", in the order of the language; only `count` for "tomorrow". */
export function inDays(days: number, language: string) {
  const parts = new Intl.RelativeTimeFormat(language, { numeric: "auto" }).formatToParts(days, "day");
  const from = parts.findIndex(({ type }) => type !== "literal");
  const text = (some: typeof parts) => some.map(({ value }) => value).join("").trim();
  if (from < 0) return { before: "", count: text(parts), after: "", isWord: true };
  // A thousand days are written in several parts.
  const rest = parts.slice(from).findIndex(({ type }) => type === "literal");
  const to = rest < 0 ? parts.length : from + rest;
  return { before: text(parts.slice(0, from)), count: text(parts.slice(from, to)), after: text(parts.slice(to)), isWord: false };
}

export function countdown(tile: HTMLElement, chosen: () => Countdown): Face {
  let size: Size = "small";
  const draw = () => {
    const { date, name } = chosen();
    const days = daysLeft(date);
    tile.classList.toggle("has-day", days !== null);
    tile.classList.toggle("is-past", days !== null && days < 0);
    if (days === null) return put(tile, empty("time", t("widgets.countdownEmpty")));
    const { before, count, after, isWord } = inDays(days, document.documentElement.lang || "en");
    const day = (options: Intl.DateTimeFormatOptions) => format({ ...options, timeZone: "UTC" }, new Date(`${date}T00:00:00Z`));
    const number = part("strong", isWord ? "is-word" : count.length > 3 ? "is-long" : "", count);
    // "12 days" is enough for what is to come; "12 days ago" needs all its words.
    const words = [days < 0 && before ? part("span", "", before) : null, number, after ? part("span", "", after) : null];
    const left = part("div", "left");
    left.append(...words.filter((word) => word !== null));
    const about = part("div", "until");
    about.append(part("b", "", name.trim() || t("widgets.countdown")));
    const holder = face("countdown", about);
    if (size === "small") about.append(part("small", "", day({ day: "numeric", month: "short", year: "numeric" })));
    else {
      const leaf = part("div", "leaf");
      leaf.append(part("span", "", day({ month: "short", year: "numeric" })), part("strong", "", day({ day: "numeric" }).replace(/\D+$/, "")), part("small", "", day({ weekday: "long" })));
      holder.append(leaf);
    }
    about.append(left);
    put(tile, holder);
  };
  return {
    draw(next) {
      size = next;
      draw();
    },
    refresh() {
      draw();
      return untilMidnight();
    },
  };
}
