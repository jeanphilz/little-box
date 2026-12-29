// The capsule: it comes out of focus then sharp in its corner, says what happens
// and leaves the same way. What lasts makes it small; a click opens the list.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { setPlatform, t, translate } from "../i18n";
import { moving } from "../motion";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";
import { ring as chimes, type TimerState } from "../widgets/extras";
import { ICONS } from "./icons";
import { coming, safe, idle, playing, rung, timing, told, type Activity, type News, type Song } from "./told";

interface State {
  config: Config;
  language: string;
  os: "windows" | "linux";
  news: News[];
  timer: TimerState | null;
  downloads: { name: string; size: number }[];
  music: Song | null;
  hour24: boolean;
  full: boolean;
  still: boolean;
  saving: boolean;
}

/** Time to read what does not last. */
const READ = 4200;
const OPEN = 7000;
const MARGIN = 14;
const HEIGHT = 52;
const ROW = 54;

const root = document.getElementById("capsule")!;
const under = document.getElementById("under")!;
const cap = document.getElementById("cap")!;
/** The sound is not in the repository: without its file, the charger is silent. */
const [charge] = Object.values(import.meta.glob<string>("./charge.mp3", { eager: true, import: "default", query: "?url" }));
const chime = charge ? new Audio(charge) : null;

let state: State;
let now: Activity | null = null;
let form: "none" | "full" | "mini" | "open" = "none";
/** What happened and was not shown yet. */
const waiting: Activity[] = [];
let leaving: ReturnType<typeof setTimeout> | undefined;
/** The song whose picture is in `cover`. */
let pictured = "";
let cover = "";

const settings = () => state.config.widgets.capsule;
const calm = () => state.saving || state.os === "linux" || !moving();

/** Everything that lasts, the most pressing first. */
function lasting(): Activity[] {
  const { timer, downloads, music } = state;
  const all = downloads.map(({ name, size }, at) => coming(name, size, at));
  if (timer) all.unshift(timing(timer));
  if (music && (music.playing || now?.id === "music")) all.push(playing(music));
  return all;
}
/** What keeps the capsule on the screen: the music alone does it only if it always stays. */
function staying() {
  const all = lasting().filter(({ id }) => settings().stays || id !== "music");
  return all.length || !settings().stays ? all : [idle(state.hour24)];
}

/* ---------- Its shape ---------- */

const spring = (value: number) => ({ x: value, v: 0, to: value });
const shown = spring(0);
const wide = spring(90);
const high = spring(HEIGHT);
let frame = 0;
let last = 0;
let sent = "";

function step(one: ReturnType<typeof spring>, pull: number, brake: number, dt: number) {
  one.v += (pull * (one.to - one.x) - brake * one.v) * dt;
  one.x += one.v * dt;
}

function tick(at: number) {
  const dt = Math.min(0.032, (at - last) / 1000 || 0.016);
  last = at;
  if (calm()) {
    shown.x += Math.sign(shown.to - shown.x) * Math.min(Math.abs(shown.to - shown.x), dt * 6);
    for (const one of [wide, high]) one.x = one.to;
    shown.v = wide.v = high.v = 0;
  } else {
    for (let part = 0; part < 4; part++) {
      step(shown, shown.to ? 130 : 150, shown.to ? 21 : 25, dt / 4);
      step(wide, 240, 27, dt / 4);
      step(high, 240, 28, dt / 4);
    }
  }
  const still = [shown, wide, high].every((one) => {
    const unit = one === shown ? 1 : 100;
    return Math.abs(one.to - one.x) < 0.002 * unit && Math.abs(one.v) < 0.02 * unit;
  });
  if (still) for (const one of [shown, wide, high]) [one.x, one.v] = [one.to, 0];
  paint();
  frame = still ? 0 : requestAnimationFrame(tick);
  if (still && !shown.to) gone();
}

function wake() {
  if (frame) return;
  last = performance.now();
  frame = requestAnimationFrame(tick);
}

function paint() {
  const part = shown.x;
  const quiet = calm();
  const grow = quiet ? 1 : 0.86 + 0.14 * part;
  const [w, h] = [Math.max(20, wide.x * grow), Math.max(16, high.x * grow)];
  const [vertical, horizontal] = settings().corner.split("-");
  const place = (node: HTMLElement, box: { w: number; h: number; along: number; across: number; radius: number }) => {
    node.style.cssText = `width:${box.w}px;height:${box.h}px;${vertical}:${box.along}px;${horizontal}:${box.across}px;border-radius:${box.radius}px`;
  };
  const [along, across] = [MARGIN + (high.x - h) / 2, MARGIN + (wide.x - w) / 2];
  place(cap, { w, h, along, across, radius: Math.min(h / 2, 21) });
  // One card peeks out under the first.
  place(under, { w: Math.max(0, w - 30), h: 22, along: along + h - 15, across: across + 15, radius: 11 });
  under.hidden = form === "open" || others() === 0 || part < 0.9;
  root.style.opacity = String(quiet ? part : Math.min(1, part / 0.8));
  root.style.filter = quiet || part > 0.995 ? "" : `blur(${(18 * Math.max(0, 1 - part)).toFixed(1)}px)`;
  root.dataset.corner = settings().corner;
}

/** The part of the window that takes the clicks: where the capsule goes. */
function tell() {
  const [vertical, horizontal] = settings().corner.split("-");
  const rect = shown.to
    ? [
        horizontal === "left" ? MARGIN : innerWidth - MARGIN - wide.to,
        vertical === "top" ? MARGIN : innerHeight - MARGIN - high.to,
        wide.to,
        high.to,
      ]
    : null;
  const next = JSON.stringify(rect);
  if (next === sent) return Promise.resolve();
  sent = next;
  return invoke("capsule_shown", { rect });
}

/* ---------- What it says ---------- */

const others = () => lasting().filter(({ id }) => id !== now?.id).length;
const icon = (one: Activity) => `<span class="ic" style="color:${one.tint}">${one.icon}</span>`;
const words = (one: Activity) => `<span class="tx"><b dir="auto">${safe(one.title)}</b>${one.text ? `<small dir="auto">${safe(one.text)}</small>` : ""}</span>`;

function fill(html: string, list = false) {
  for (const old of cap.children) {
    old.className = `${old.className.replace(" in", "")} out`;
    setTimeout(() => old.remove(), 150);
  }
  const view = document.createElement("div");
  view.className = `view in${list ? " list" : ""}`;
  view.innerHTML = html;
  cap.append(view);
  decorate();
  return view;
}

/** Width that the content of a line asks for. */
function measure(view: HTMLElement) {
  view.classList.add("is-measured");
  // The widths of text are not whole.
  const width = view.scrollWidth + 2;
  view.classList.remove("is-measured");
  return Math.min(330, Math.max(84, Math.ceil(width)));
}

function row(one: Activity) {
  const label = one.going ? t("widgets.pause") : t("widgets.start");
  const hold = one.going === undefined ? "" : `<button class="rb" data-do="hold" title="${label}" aria-label="${label}">${one.going ? ICONS.pause : ICONS.play}</button>`;
  const stop = one.id === "timer" ? `<button class="rb" data-do="stop" title="${t("capsule.stop")}" aria-label="${t("capsule.stop")}">${ICONS.close}</button>` : "";
  return `<div class="row" data-id="${one.id}">${icon(one)}${words(one)}${one.id === "music" ? "" : one.end}${hold}${stop}</div>`;
}

function show(next: "full" | "mini" | "open") {
  if (!now) return;
  form = next;
  cap.classList.toggle("is-playing", !!state.music?.playing && !state.still);
  cap.style.setProperty("--tint", now.tint);
  if (next === "open") {
    const all = [now, ...lasting().filter(({ id }) => id !== now?.id)];
    fill(all.map(row).join(""), true);
    wide.to = 330;
    high.to = 16 + all.length * ROW + (all.length - 1) * 4;
  } else {
    const plus = others() ? `<span class="more">+${others()}</span>` : "";
    const view = fill(next === "mini" ? `${icon(now)}${now.id === "music" ? words(now) : ""}${now.end}${plus}` : `${icon(now)}${words(now)}${now.end}${plus}`);
    wide.to = measure(view);
    high.to = HEIGHT;
  }
  // From nothing, it comes in its size.
  if (shown.x < 0.05) for (const one of [wide, high]) one.x = one.to;
  shown.to = 1;
  // The window is there before the capsule comes.
  tell().then(wake);
  later();
}

/** What does not last leaves; what lasts becomes small. */
function later() {
  clearTimeout(leaving);
  if (form === "mini" || form === "none") return;
  leaving = setTimeout(
    () => {
      // Being read.
      if (cap.matches(":hover")) return later();
      next();
    },
    form === "open" ? OPEN : READ,
  );
}

function next() {
  const one = waiting.shift();
  if (one) {
    now = one;
    return show("full");
  }
  const [first] = staying();
  if (!first) return leave();
  const same = form === "mini" && now?.id === first.id;
  now = first;
  if (same) refresh();
  else show("mini");
}

function leave() {
  clearTimeout(leaving);
  if (!shown.to) return;
  shown.to = 0;
  wake();
}

function gone() {
  cap.replaceChildren();
  now = null;
  form = "none";
  tell();
}

function announce(one: Activity) {
  // The latest one says more than those that wait for the same thing.
  const known = waiting.findIndex(({ id }) => id === one.id);
  if (known >= 0) waiting.splice(known, 1);
  waiting.push(one);
}

/** Only what changes all the time, without a new view. */
function refresh() {
  const all = [...lasting(), ...(settings().stays ? [idle(state.hour24)] : [])];
  for (const one of all) {
    const views = cap.querySelectorAll<HTMLElement>(`.view:not(.out) .row[data-id="${one.id}"]`);
    const holders = one.id === now?.id && form !== "open" ? cap.querySelectorAll<HTMLElement>(".view:not(.out)") : views;
    for (const holder of holders) {
      const [number, arc] = [holder.querySelector(".num"), holder.querySelector("[data-ring]")];
      const drawn = document.createElement("template");
      drawn.innerHTML = one.icon + one.end;
      const [count, part] = [drawn.content.querySelector(".num"), drawn.content.querySelector("[data-ring]")];
      if (number && count) number.textContent = count.textContent;
      if (arc && part) arc.setAttribute("stroke-dasharray", part.getAttribute("stroke-dasharray")!);
    }
  }
}

function decorate() {
  for (const node of cap.querySelectorAll<HTMLElement>(".cover")) node.style.backgroundImage = cover && `url("${cover}")`;
}

async function picture() {
  const song = state.music;
  const name = song ? `${song.source} ${song.title}` : "";
  if (!song || name === pictured) return;
  pictured = name;
  const bytes = await invoke<ArrayBuffer>("media_picture", { source: song.source, icon: null, cover: true }).catch(() => null);
  if (pictured !== name) return;
  if (cover) URL.revokeObjectURL(cover);
  cover = bytes?.byteLength ? URL.createObjectURL(new Blob([bytes])) : "";
  decorate();
}

let reading = false;
async function load() {
  // The end of this answer asks again.
  if (reading) {
    again = true;
    return;
  }
  reading = true;
  const before = state as State | undefined;
  state = await invoke<State>("capsule_state");
  setPlatform(state.os);
  translate(state.language);
  applyAppearance(state.config);
  root.classList.toggle("is-calm", calm() || state.still);
  if (state.full) {
    waiting.length = 0;
    leave();
  } else {
    if (state.music) picture();
    for (const news of state.news) {
      const one = news.kind === "music" ? state.music && playing(state.music) : told(news);
      if (one) announce(one);
      if (chime && settings().sound && (news.kind === "charging" || news.kind === "unplugged")) {
        chime.currentTime = 0;
        chime.play().catch(console.error);
      }
    }
    if (state.timer && !before?.timer) announce(timing(state.timer));
    const moved = before && before.config.widgets.capsule.corner !== settings().corner;
    if (waiting.length) next();
    else if (moved && shown.to) {
      sent = "";
      show(form === "none" ? "full" : form);
    } else if (form === "open") {
      const kept = now && (!now.live || [...lasting(), idle(state.hour24)].some(({ id }) => id === now?.id));
      if (!kept) now = staying()[0] ?? null;
      if (now) show("open");
      else leave();
    } else if (form === "mini" || form === "none" || !shown.to) next();
    else refresh();
  }
  // Nothing to say after all: the window is let go.
  if (!shown.to && form === "none") tell();
  beat();
  reading = false;
  if (again) {
    again = false;
    load();
  }
}
let again = false;

/** The seconds of the timer, else the minutes of the hour. */
let beating: ReturnType<typeof setTimeout> | undefined;
function beat() {
  clearTimeout(beating);
  if (form === "none" && !shown.to) return;
  const seconds = state.timer?.since != null;
  const wait = seconds ? 1000 - (Date.now() % 1000) : 60_000 - (Date.now() % 60_000);
  beating = setTimeout(() => {
    refresh();
    beat();
  }, wait + 15);
}

cap.addEventListener("click", async (event) => {
  if (!now || !shown.to) return;
  const button = (event.target as Element).closest<HTMLElement>("[data-do]");
  if (!button) {
    if (form !== "open") return show("open");
    clearTimeout(leaving);
    return next();
  }
  const { id } = button.closest<HTMLElement>(".row")!.dataset;
  if (id === "music") {
    await invoke("media_command", { source: state.music?.source ?? null, command: "toggle" });
    return;
  }
  const going = state.timer?.since != null;
  await invoke("timer_do", { action: { do: button.dataset.do === "stop" ? "reset" : going ? "pause" : "start" } });
});
document.addEventListener("contextmenu", (event) => event.preventDefault());

async function start() {
  blockReload();
  await listen("capsule-changed", load);
  await listen("timer-changed", load);
  await listen("timer-done", () => {
    // The widget of the timer rings itself.
    const tile = state.config.widgets.tiles.some(({ kind }) => kind === "timer");
    if (!tile) chimes();
    if (settings().without.includes("timer")) return;
    announce(rung());
    next();
  });
  await load();
}

start().catch(console.error);
