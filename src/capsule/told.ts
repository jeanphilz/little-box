// What the capsule says of each thing that happens, and of what lasts.

import { t, type Key } from "../i18n";
import { spent, type TimerState } from "../widgets/extras";
import { battery, ICONS, ring } from "./icons";

/** As `News` in src-tauri/crates/lb-core/src/capsule.rs. */
export type News =
  | { kind: "charging" | "unplugged" | "low"; level: number }
  | { kind: "full" | "offline" | "music" }
  | { kind: "device"; name: string; level: number | null }
  | ({ kind: "notice" } & Notice)
  | { kind: "gone" | "wifi" | "shot" | "downloaded"; name: string };

/** As `Notice` in src-tauri/crates/lb-core/src/notice.rs. */
export interface Notice {
  id: number;
  app: string;
  title: string;
  text: string;
  actions: { label: string; role: "plain" | "answer" | "video" | "decline"; at: number }[];
  /** Somebody calls: it stays until there is an answer. */
  call: boolean;
}

export interface Song {
  source: string;
  app: string;
  /** What its picture is read from. */
  icon?: string | null;
  title: string;
  artist: string;
  playing: boolean;
}

/** As `Sound` in src-tauri/crates/lb-core/src/controls.rs. */
export interface Sound {
  /** From 0 to 1. */
  level: number;
  muted: boolean;
}

export interface Activity {
  /** What lasts keeps its name: it is redrawn, not shown again. */
  id: string;
  tint: string;
  icon: string;
  title: string;
  text: string;
  /** A notification of another application, with its buttons. */
  notice?: Notice;
  /** Windows took it away: it can still be read, but not answered. */
  late?: boolean;
  /** At the end of the line. */
  end: string;
  /** It stays while it lasts. */
  live?: boolean;
}

/** What the open capsule can show. */
export type Card = "home" | "music" | "coming" | "timer";

/** What the capsule was saying opens on its own card; the rest, on the first one. */
export const cardOf = (id = ""): Card => (id === "music" || id === "timer" ? id : id.startsWith("download-") ? "coming" : "home");

/** Whether it is worth taking the place of the card that is open: not what this
 * card already shows. */
export function interrupts({ kind }: News, card: Card) {
  if (kind === "music") return false;
  return card !== "home" || !["wifi", "offline", "device", "gone"].includes(kind);
}

export const safe = (text: string) => text.replace(/[&<>"]/g, (letter) => `&#${letter.charCodeAt(0)};`);
const percent = (level: number) => new Intl.NumberFormat(document.documentElement.lang || "en", { style: "percent" }).format(level / 100);
const number = (text: string) => `<span class="num">${text}</span>`;

/** 4:05, 1:02:07. */
export function clock(ms: number) {
  const all = Math.floor(ms / 1000);
  const two = (value: number) => String(value).padStart(2, "0");
  const [hours, minutes, seconds] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  return hours ? `${hours}:${two(minutes)}:${two(seconds)}` : `${minutes}:${two(seconds)}`;
}

/** 12.4 MB */
export function weight(bytes: number) {
  const units = ["kilobyte", "megabyte", "gigabyte"] as const;
  let value = bytes / 1000;
  let at = 0;
  while (value >= 1000 && at < 2) {
    value /= 1000;
    at++;
  }
  return new Intl.NumberFormat(document.documentElement.lang || "en", { style: "unit", unit: units[at], maximumFractionDigits: value < 100 && at ? 1 : 0 }).format(value);
}

const GREEN = "#4ade80";
const RED = "#fb5a4b";
const AMBER = "#ffb067";
const BLUE = "#6cb2ff";

const say = (id: string, tint: string, icon: string, title: Key, text = "", end = ""): Activity => ({ id, tint, icon, title: t(title), text, end });

export function told(news: News): Activity | null {
  switch (news.kind) {
    case "charging":
      return say("charge", GREEN, battery(news.level, "fill"), "capsule.charging", t("capsule.plugged"), number(percent(news.level)));
    case "unplugged":
      return say("charge", BLUE, battery(news.level), "capsule.unplugged", t("capsule.onBattery"), number(percent(news.level)));
    case "full":
      return say("charge", GREEN, battery(100), "capsule.full", t("capsule.canUnplug"), number(percent(100)));
    case "low":
      return say("low", RED, battery(news.level, "low"), "capsule.low", t("capsule.plugIn"), number(percent(news.level)));
    case "device": {
      const level = news.level === null ? "" : `<span class="ic" style="color:${news.level <= 20 ? RED : GREEN}">${ring(news.level / 100)}</span>`;
      return say("device", BLUE, ICONS.device, "capsule.deviceOn", news.name, level);
    }
    case "gone":
      return say("device", "#a9b1c2", ICONS.device, "capsule.deviceOff", news.name);
    case "wifi":
      return say("wifi", "#4cc9f0", ICONS.wifi, "capsule.online", news.name);
    case "offline":
      return say("wifi", AMBER, ICONS.offline, "capsule.offline", t("capsule.noNetwork"));
    case "shot":
      return say("shot", "#d8a5ff", ICONS.shot, "capsule.shot", news.name);
    case "downloaded":
      return say("downloaded", "#5ee6c5", ICONS.done, "capsule.downloaded", news.name);
    case "notice":
      return noticed(news);
    case "music":
      return null;
  }
}

/** What an application has to say, in its own words. */
export function noticed(notice: Notice): Activity {
  const { id, app, title, text, call, actions } = notice;
  const buttons = actions
    .map(({ label, role, at }) => (call ? `<button type="button" class="dial is-${role}" data-press="${at}" aria-label="${safe(label)}">${ICONS[role === "plain" ? "answer" : role]}</button>` : `<button type="button" class="act" data-press="${at}" dir="auto">${safe(label)}</button>`))
    .join("");
  return {
    id: `notice-${id}`,
    tint: call ? GREEN : "#cfd6e4",
    icon: `<span class="app" data-app="${safe(app)}">${ICONS.bell}</span>`,
    // Some only have a text.
    title: title || app,
    text: title ? text : text || app,
    end: buttons && `<span class="${call ? "dials" : "acts"}">${buttons}</span>`,
    notice,
  };
}

/** Without its buttons, once Windows took it away. */
export const tooLate = (notice: Notice): Activity => ({ ...noticed({ ...notice, actions: [] }), late: true });

/** Seen at a glance, while it changes. `level`: in hundredths. */
export interface Gauge extends Activity {
  level: number;
}

const gauge = (level: number, one: (bar: string) => Activity): Gauge => ({
  ...one(`<span class="level" style="--level:${level}%"></span><span class="num is-level">${percent(level)}</span>`),
  level,
});

export const isGauge = (one: Activity | null): one is Gauge => !!one && "level" in one;

/** The volume of the computer. */
export function sounding({ level, muted }: Sound): Gauge {
  const heard = muted ? 0 : Math.round(level * 100);
  return gauge(heard, (bar) => say("volume", "#cfd6e4", heard ? ICONS.volume : ICONS.muted, "notice.volume", "", bar));
}

/** The brightness of the screen. */
export const lighting = (level: number): Gauge => gauge(level, (bar) => say("light", "#ffe9b0", ICONS.light, "capsule.act.light", "", bar));

/** The timer, or the stopwatch. */
export function timing(timer: TimerState, now = Date.now()): Activity {
  const done = spent(timer, now);
  const left = Math.max(0, timer.total - done);
  const going = timer.since !== null;
  const text = t(going ? "capsule.running" : "capsule.paused");
  const count = `<span class="num" data-count>${clock(timer.total ? Math.ceil(left / 1000) * 1000 : done)}</span>`;
  if (!timer.total) return { ...say("timer", "#ffe066", ICONS.watch, "widgets.stopwatch", text, count), live: true };
  return { ...say("timer", AMBER, ring(left / timer.total), "widgets.timer", text, count), live: true };
}

export const rung = () => say("timer", AMBER, ICONS.done, "capsule.timeUp", t("widgets.timer"));

export function coming(name: string, size: number, at: number): Activity {
  return { ...say(`download-${at}`, "#5ee6c5", `<span class="drops">${ICONS.down}</span>`, "capsule.downloading", name, number(weight(size))), title: name || t("capsule.downloading"), text: t("capsule.downloading"), live: true };
}

export function playing(song: Song): Activity {
  return {
    id: "music",
    tint: "#ff8fab",
    icon: '<span class="cover"></span>',
    title: song.title,
    text: song.artist,
    end: '<span class="logo"></span>',
    live: true,
  };
}

export const idle = (hour24: boolean, now = new Date()): Activity => ({
  id: "idle",
  tint: "#cfd6e4",
  icon: ICONS.time,
  title: new Intl.DateTimeFormat(document.documentElement.lang || "en", { weekday: "long", day: "numeric", month: "long" }).format(now),
  text: "",
  end: number(new Intl.DateTimeFormat(document.documentElement.lang || "en", { hour: "numeric", minute: "2-digit", hour12: !hour24 }).format(now)),
  live: true,
});
