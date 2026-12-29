// The capsule: it comes out of focus then sharp in its place, says what happens
// and leaves the same way. What lasts makes it small, with a button on its
// corner for the hour, Wi-Fi and Bluetooth. A click opens it, or the pointer
// held against the edge of the screen, which draws it out.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { setPlatform, t, translate } from "../i18n";
import { paint as melt } from "../launcher/art";
import { moving } from "../motion";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";
import { ring as chimes, type TimerState } from "../widgets/extras";
import { center } from "./center";
import { ICONS } from "./icons";
import { cardOf, coming, idle, interrupts, playing, rung, safe, sounding, timing, told, type Activity, type Card, type News, type Song, type Sound } from "./told";

interface State {
  config: Config;
  language: string;
  os: "windows" | "linux";
  news: News[];
  pull: Pull | null;
  sound: Sound | null;
  timer: TimerState | null;
  clock: TimerState;
  downloads: { name: string; size: number }[];
  music: Song | null;
  hour24: boolean;
  full: boolean;
  still: boolean;
  saving: boolean;
}

type Pull = "start" | "back" | "open";

/** Time to read what does not last. */
const READ = 4200;
/** The volume is seen at a glance. */
const GLANCE = 1500;
const OPEN = 7000;
/** Open, once the pointer has left it. */
const LEFT = 900;
const MARGIN = 14;
const HEIGHT = 52;
const WIDTH = 348;
/** Open but folded, it is not larger than what it says by itself. */
const SMALL = 252;
/** What is seen of each capsule stacked behind the first. */
const PEEK = 7;
/** Side of the round button in the corner, as in capsule.css. */
const DOT = 20;
const PADDING = 20;
/** How far the edge of the screen stretches before it lets the capsule go. */
const STRETCH = 34;
/** From the first move to the opening: `Edge` in src-tauri/crates/lb-core/src/capsule.rs. */
const PULL = 400;

const root = document.getElementById("capsule")!;
/** The edge of the screen, while it is drawn out. */
const edge = document.querySelector<SVGPathElement>("#edge path")!;
/** The next ones, stacked behind it. */
const under = [...document.querySelectorAll<HTMLElement>(".under")].reverse();
const cap = document.getElementById("cap")!;
const options = document.getElementById("options")!;
const decor = document.getElementById("decor") as HTMLCanvasElement;
/** The sound is not in the repository: without its file, the charger is silent. */
const [charge] = Object.values(import.meta.glob<string>("./charge.mp3", { eager: true, import: "default", query: "?url" }));
const chime = charge ? new Audio(charge) : null;

let state: State;
let now: Activity | null = null;
let form: "none" | "pull" | "full" | "mini" | "open" = "none";
/** Opened from the edge of the screen: it does not come out of focus. */
let drawnOut = false;
/** The pointer is on it, as the application says: a window that lets the clicks
 * through is not told that it left. */
let inside = false;
/** The pointer has been on the open capsule. */
let entered = false;
/** What happened and was not shown yet. */
const waiting: Activity[] = [];
let leaving: ReturnType<typeof setTimeout> | undefined;
/** The song whose picture is in `cover`. */
let pictured = "";
let cover = "";
/** A light colour of the cover. */
let tint = "";

const settings = () => state.config.widgets.capsule;
const calm = () => state.saving || state.os === "linux" || !moving();

/** Everything that lasts, the most pressing first. */
function lasting(): Activity[] {
  const { timer, downloads, music } = state;
  const all = downloads.map(({ name, size }, at) => coming(name, size, at));
  if (timer) all.unshift(timing(timer));
  if (music?.playing) all.push(playing(music));
  return all;
}
/** The one that was brought to the front of the small ones. */
let chosen = "";
/** What keeps the capsule on the screen: the music alone does it only if it always stays. */
function staying() {
  const all = lasting().filter(({ id }) => settings().stays || id !== "music");
  if (!all.length) return settings().stays ? [idle(state.hour24)] : [];
  const front = lasting().find(({ id }) => id === chosen);
  return front ? [front] : all;
}

/* ---------- Its shape ---------- */

const spring = (value: number) => ({ x: value, v: 0, to: value });
const shown = spring(0);
const wide = spring(90);
const high = spring(HEIGHT);
/** 0: stuck to the edge of the screen; 1: in its place. */
const free = spring(1);
const peeks = under.map(() => spring(0));
/** What the edge of the screen has given, in pixels. */
const bulge = spring(0);
/** When the edge began to draw it, or to take it back. */
let pulled = 0;
let back = false;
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
  if (form === "pull") return stretch(at);
  if (calm()) {
    shown.x += Math.sign(shown.to - shown.x) * Math.min(Math.abs(shown.to - shown.x), dt * 6);
    shown.v = 0;
    for (const one of [wide, high, free, bulge, ...peeks]) [one.x, one.v] = [one.to, 0];
  } else {
    for (let part = 0; part < 4; part++) {
      step(shown, shown.to ? 130 : 150, shown.to ? 21 : 25, dt / 4);
      step(wide, 240, 27, dt / 4);
      step(high, 240, 28, dt / 4);
      step(free, 200, 24, dt / 4);
      // It comes back like something soft.
      step(bulge, 420, 17, dt / 4);
      for (const one of peeks) step(one, 220, 26, dt / 4);
    }
  }
  const all = [shown, wide, high, free, bulge, ...peeks];
  const still = all.every((one) => {
    const unit = one === wide || one === high || one === bulge ? 100 : 1;
    return Math.abs(one.to - one.x) < 0.002 * unit && Math.abs(one.v) < 0.02 * unit;
  });
  if (still) for (const one of all) [one.x, one.v] = [one.to, 0];
  paint();
  frame = still ? 0 : requestAnimationFrame(tick);
  if (still && !shown.to) gone();
}

/** The edge of the screen stretches under the pointer, more and more. */
function stretch(at: number) {
  const part = Math.min(1, Math.max(0, (at - pulled) / (back ? PULL / 2 : PULL)));
  const out = back ? 1 - part : part;
  if (back && part >= 1) {
    frame = 0;
    shown.x = shown.to = bulge.x = 0;
    paint();
    return gone();
  }
  bulge.x = STRETCH * out * out * (3 - 2 * out);
  paint();
  // Drawn out, it waits to be opened.
  frame = part < 1 ? requestAnimationFrame(tick) : 0;
}

/** A soft wave along the edge of the screen, around the place of the capsule. */
function wave(middle: boolean, right: boolean, bottom: boolean) {
  const out = bulge.x;
  if (Math.abs(out) < 0.3) return edge.setAttribute("d", "");
  // Thinner as it gives: what it is made of does not grow.
  const half = (middle ? 120 : 62) - Math.max(0, out) * 0.35;
  const at = middle ? innerWidth / 2 : bottom ? innerHeight - 62 : 62;
  const point = (along: number, away: number) => (middle ? `${along} ${away}` : `${right ? innerWidth - away : away} ${along}`);
  const [from, to] = [at - half, at + half];
  edge.setAttribute(
    "d",
    `M${point(from, -2)} L${point(from, 0)} C${point(at - half * 0.45, 0)} ${point(at - half * 0.5, out)} ${point(at, out)} C${point(at + half * 0.5, out)} ${point(at + half * 0.45, 0)} ${point(to, 0)} L${point(to, -2)} Z`,
  );
}

function pull(kind: Pull) {
  if (kind === "open") {
    waiting.length = 0;
    clearTimeout(leaving);
    if (form === "open") return;
    if (form === "none" || form === "pull") {
      drawnOut = true;
      // It comes off the edge, which goes back to its place.
      [wide.x, high.x, free.x] = settings().corner === "top-center" ? [84, 38, 0] : [38, 58, 0];
      if (!calm()) bulge.x = STRETCH;
      shown.x = 1;
    }
    // What goes on, else the hour with its switches.
    now ??= lasting()[0] ?? idle(state.hour24);
    return show("open");
  }
  if (kind === "back") {
    if (form !== "pull" || back) return;
    // From where it is.
    const done = Math.min(1, (performance.now() - pulled) / PULL);
    pulled = performance.now() - (1 - done) * (PULL / 2);
    back = true;
    return wake();
  }
  // Already there: it only opens. Without animations, nothing announces it.
  if (calm() || (form !== "none" && !(form === "pull" && back))) return;
  const part = form === "pull" ? 1 - Math.min(1, (performance.now() - pulled) / (PULL / 2)) : 0;
  form = "pull";
  back = false;
  drawnOut = true;
  pulled = performance.now() - part * PULL;
  shown.x = shown.to = 1;
  free.x = free.to = 0;
  wide.to = high.to = 60;
  root.style.setProperty("--tint", tint || "#cfd6e4");
  stack();
  tell().then(wake);
}

function wake() {
  if (frame) return;
  last = performance.now();
  frame = requestAnimationFrame(tick);
}

function paint() {
  const part = shown.x;
  const quiet = calm();
  const sharp = quiet || drawnOut;
  const grow = sharp ? 1 : 0.86 + 0.14 * part;
  const [w, h] = [Math.max(4, wide.x * grow), Math.max(4, high.x * grow)];
  const [vertical, horizontal] = settings().corner.split("-");
  const middle = horizontal === "center";
  const place = (node: HTMLElement, box: { w: number; h: number; along: number; across: number; radius: number }) => {
    node.style.cssText = `width:${box.w}px;height:${box.h}px;${vertical}:${box.along}px;${middle ? `left:calc(50% - ${box.w / 2}px)` : `${horizontal}:${box.across}px`};border-radius:${box.radius}px`;
  };
  wave(middle, horizontal === "right", vertical === "bottom");
  cap.classList.toggle("is-pulled", form === "pull");
  // Stuck to the edge, its round end is outside of the screen.
  const stuck = (place: number, edge: number) => edge + (place - edge) * free.x;
  const along = stuck(MARGIN + (high.x - h) / 2, middle ? -4 : MARGIN + Math.max(0, HEIGHT - h) / 2);
  const across = stuck(MARGIN + (wide.x - w) / 2, -4);
  const radius = Math.min(h / 2, w / 2, 30);
  place(cap, { w, h, along, across, radius });
  // Inside, at the same distance from the wall all along the curve of the corner.
  const curved = radius - 0.707 * (radius - DOT / 2 - 5) - DOT / 2;
  const right = middle ? (innerWidth - w) / 2 : horizontal === "right" ? across : innerWidth - across - w;
  options.style.right = `${right + curved}px`;
  options.style.bottom = `${(vertical === "bottom" ? along : innerHeight - along - h) + curved}px`;
  under.forEach((node, at) => {
    const { x } = peeks[at];
    const less = 13 * (at + 1);
    const tall = Math.min(40, h);
    place(node, { w: Math.max(0, w - 2 * less), h: tall, along: along + h - tall + PEEK * (at + 1) * x, across: across + less, radius: Math.min(tall / 2, 20) });
    node.style.opacity = String(Math.min(1, Math.max(0, x)));
  });
  root.style.opacity = String(quiet ? part : Math.min(1, part / 0.8));
  root.style.filter = sharp || part > 0.995 ? "" : `blur(${(18 * Math.max(0, 1 - part)).toFixed(1)}px)`;
  root.dataset.corner = settings().corner;
}

/** The part of the window that takes the clicks: where the capsule goes. */
function tell() {
  const [vertical, horizontal] = settings().corner.split("-");
  // The pile is part of it.
  const tall = high.to + PEEK * peeks.filter(({ to }) => to).length;
  const rect = shown.to
    ? [
        horizontal === "center" ? (innerWidth - wide.to) / 2 : horizontal === "left" ? MARGIN : innerWidth - MARGIN - wide.to,
        vertical === "top" ? MARGIN : innerHeight - MARGIN - tall,
        wide.to,
        tall,
      ]
    : null;
  // Opened by hand, it is above the windows whatever its place.
  const lifted = !!rect && (form === "open" || form === "pull" || !!reopened);
  const next = JSON.stringify([rect, lifted]);
  if (next === sent) return Promise.resolve();
  sent = next;
  return invoke("capsule_shown", { rect, lifted });
}

/* ---------- What it says ---------- */

const others = () => lasting().filter(({ id }) => id !== now?.id).length;
const icon = (one: Activity) => `<span class="ic" style="color:${one.tint}">${one.icon}</span>`;
const words = (one: Activity) => `<span class="tx"><b dir="auto">${safe(one.title)}</b>${one.text ? `<small dir="auto">${safe(one.text)}</small>` : ""}${one.note ? `<small class="note" dir="auto">${safe(one.note)}</small>` : ""}</span>`;

function fill(html: string | HTMLElement) {
  for (const old of cap.querySelectorAll(".view:not(.out)")) {
    old.className = `${old.className.replace(" in", "")} out`;
    setTimeout(() => old.remove(), 150);
  }
  const view = document.createElement("div");
  view.className = `view in${typeof html === "string" ? "" : " list"}`;
  if (typeof html === "string") view.innerHTML = html;
  else view.append(html);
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
  return `<div class="row" data-id="${one.id}">${icon(one)}${words(one)}${one.end}</div>`;
}

/** The capsule in its open form, in the language of the settings. */
let panel: ReturnType<typeof center>;
let spoken = "";
function resize() {
  if (form !== "open") return;
  dress();
  wide.to = widest();
  high.to = tallest();
  stack();
  tell().then(wake);
}
const widest = () => (panel.folded ? SMALL : WIDTH);
const tallest = () => Math.min(panel.height + PADDING, innerHeight - 2 * MARGIN);

/** What the open capsule lists: what goes on, and what it was saying. */
const listed = () => [...(now && now.id !== "idle" && !now.live ? [now] : []), ...lasting()];

const TINTS: Record<Card, string> = { home: "#8fa3c8", music: "#cfd6e4", timer: "#ffb067", coming: "#5ee6c5" };

/** How many capsules are seen behind the first. */
function stack() {
  const behind = form === "open" ? panel.behind : form === "full" || form === "mini" ? others() : 0;
  peeks.forEach((one, at) => {
    one.to = behind > at ? 1 : 0;
  });
}

/** The colours of the cover are around the song. */
function dress() {
  const card = form === "open" ? panel.card : null;
  const song = !!state.music && (card ? card === "music" : now?.id === "music");
  cap.classList.toggle("is-playing", !!state.music?.playing && !state.still);
  cap.classList.toggle("has-decor", song && !!tint);
  cap.classList.toggle("is-open", form === "open");
  const offered = form === "open" ? card !== "home" : form !== "pull" && !!now?.live && now.id !== "idle";
  options.classList.toggle("is-there", offered);
  cap.classList.toggle("has-options", offered);
  root.style.setProperty("--tint", (song && tint) || (card ? TINTS[card] : (now?.tint ?? TINTS.music)));
}

/** Like a pile of cards: the front one is lifted away from the edge, goes behind the
 * others, and the next one comes forward. Backwards, the last one comes over. */
function flip(change: () => void, way: number) {
  if (calm()) return change();
  const old = cap.cloneNode(true) as HTMLElement;
  const picture = old.querySelector("canvas")!;
  if (decor.width) picture.getContext("2d")!.drawImage(decor, 0, 0);
  old.style.setProperty("--tint", root.style.getPropertyValue("--tint"));
  old.inert = true;
  old.classList.add("is-turning");
  for (const other of root.querySelectorAll(".turned")) other.remove();
  old.classList.add("turned");
  root.append(old);
  cap.classList.add("is-turning");
  change();
  const out = settings().corner.startsWith("top") ? 1 : -1;
  const behind = { transform: `translateY(${out * PEEK}px) scale(0.93)`, filter: "brightness(0.55)" };
  const lifted = { transform: `translateY(${out * (high.x + 10)}px) scale(0.97)`, filter: "brightness(1)" };
  const front = { transform: "none", filter: "brightness(1)" };
  const timing = { duration: 560, easing: "linear" };
  const [gentle, soft] = ["cubic-bezier(0.3, 0, 0.3, 1)", "cubic-bezier(0.3, 0, 0.2, 1)"];
  // Over the others on the way up, under them on the way down.
  const travel = (from: typeof front, to: typeof front, first: number, last: number) => [
    { ...from, zIndex: first, easing: gentle },
    { ...lifted, zIndex: first, offset: 0.48 },
    { ...lifted, zIndex: last, offset: 0.481, easing: soft },
    { ...to, zIndex: last },
  ];
  const [moves, comes] =
    way > 0
      ? [travel(front, behind, 4, 0), [{ ...behind, zIndex: 2 }, { ...behind, zIndex: 2, offset: 0.2, easing: soft }, { ...front, zIndex: 2 }]]
      : [[{ ...front, zIndex: 2, easing: soft }, { ...behind, zIndex: 2 }], travel(behind, front, 0, 4)];
  cap.animate(comes, timing);
  old.animate(moves, { ...timing, fill: "forwards" }).finished.finally(() => {
    old.remove();
    if (!root.querySelector(".turned")) cap.classList.remove("is-turning");
  });
}

/** The next one of the pile, open or small. */
let turned = 0;
function turn(way: 1 | -1) {
  if (performance.now() - turned < 380) return;
  const all = lasting();
  if (form === "open") {
    if (!panel.folded || !panel.behind) return;
    turned = performance.now();
    return panel.turn(way);
  }
  if (form !== "mini" || all.length < 2) return;
  turned = performance.now();
  const next = all[(all.findIndex(({ id }) => id === now?.id) + way + all.length) % all.length];
  chosen = next.id;
  flip(() => {
    now = next;
    show("mini");
  }, way);
}

/** What is read, or used, waits for the pointer to leave. */
function pointer(on: boolean) {
  inside = on;
  if (form !== "open") return;
  entered ||= on;
  later();
}

function show(next: "full" | "mini" | "open") {
  if (!now) return;
  if (form === "open" && next !== "open") panel.close();
  if (next === "open" && form !== "open") entered = inside;
  form = next;
  free.to = 1;
  dress();
  if (next === "open") {
    panel.update(listed(), state.clock);
    if (!panel.node.isConnected || panel.node.closest(".out")) fill(panel.node);
    panel.open(reopened ?? cardOf(now.id), whole);
    reopened = null;
    whole = false;
    dress();
    wide.to = widest();
    high.to = tallest();
  } else {
    // How many things go on, or how many besides the news.
    const plus = others() ? `<span class="more">${now.live ? others() + 1 : `+${others()}`}</span>` : "";
    const view = fill(next === "mini" ? `${icon(now)}${now.id === "music" ? words(now) : ""}${now.end}${plus}` : `${icon(now)}${words(now)}${now.end}${plus}`);
    wide.to = measure(view);
    // The song has three lines: its title, who sings it, what plays it.
    high.to = !now.note ? HEIGHT : next === "full" ? 68 : 62;
  }
  stack();
  // From nothing, it comes in its size.
  if (shown.x < 0.05) {
    drawnOut = false;
    for (const one of [wide, high, free]) one.x = one.to;
  }
  shown.to = 1;
  // The window is there before the capsule comes.
  tell().then(wake);
  later();
}

/** What does not last leaves; what lasts becomes small. */
function later() {
  clearTimeout(leaving);
  if (form !== "full" && form !== "open") return;
  leaving = setTimeout(
    () => {
      // Being read.
      if (inside) {
        entered = true;
        return later();
      }
      next();
    },
    form === "open" ? (entered ? LEFT : OPEN) : now?.id === "volume" ? GLANCE : READ,
  );
}

function next() {
  const one = waiting.shift();
  if (one) {
    now = one;
    return show("full");
  }
  // What was open comes back, if it is still wanted.
  if (reopened && inside) {
    now = lasting()[0] ?? idle(state.hour24);
    return show("open");
  }
  reopened = null;
  const [first] = staying();
  if (!first) return leave();
  const same = form === "mini" && now?.id === first.id;
  now = first;
  if (same) refresh();
  else show("mini");
}

function leave() {
  clearTimeout(leaving);
  reopened = null;
  if (!shown.to) return;
  if (form === "open") panel.close();
  if (form === "pull") form = "none";
  // It always leaves out of focus.
  drawnOut = false;
  shown.to = 0;
  chosen = "";
  options.classList.remove("is-there");
  wake();
}

function gone() {
  for (const view of cap.querySelectorAll(".view")) view.remove();
  now = null;
  form = "none";
  drawnOut = back = false;
  free.x = free.to = 1;
  bulge.x = bulge.to = bulge.v = 0;
  tell();
}

/** The card to come back to, after the volume. */
let reopened: Card | null = null;
/** It opens on the whole card, and not on its pill. */
let whole = false;

/** What is open gives its place for a moment. */
function interrupt() {
  if (form !== "open") return;
  reopened = panel.card;
  whole = !panel.folded;
}

/** The volume follows the keys: the same line is brought up to date. */
function volume(sound: Sound) {
  if (state.full) return;
  const one = sounding(sound);
  const view = cap.querySelector<HTMLElement>(".view:not(.out)");
  if (now?.id === "volume" && form === "full" && shown.to && view) {
    now = one;
    view.querySelector(".ic")!.innerHTML = one.icon;
    view.querySelector<HTMLElement>(".level")!.style.setProperty("--level", `${sound.muted ? 0 : sound.level * 100}%`);
    view.querySelector(".num")!.textContent = new DOMParser().parseFromString(one.end, "text/html").querySelector(".num")!.textContent;
    return later();
  }
  if (form === "pull") return;
  // What it interrupts comes back afterwards.
  if (form === "open") interrupt();
  else if (now && !now.live && form === "full") waiting.unshift(now);
  now = one;
  show("full");
}

function announce(one: Activity) {
  // The latest one says more than those that wait for the same thing.
  const known = waiting.findIndex(({ id }) => id === one.id);
  if (known >= 0) waiting.splice(known, 1);
  waiting.push(one);
}

/** Only what changes all the time, without a new view. */
function refresh() {
  if (form === "open") return panel.tick();
  const all = [...lasting(), ...(settings().stays ? [idle(state.hour24)] : [])];
  for (const one of all) {
    if (one.id !== now?.id) continue;
    for (const holder of cap.querySelectorAll<HTMLElement>(".view:not(.out)")) {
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
  tint = "";
  if (cover) {
    const image = new Image();
    image.src = cover;
    if (await image.decode().then(() => true, () => false)) {
      if (pictured !== name) return;
      // As tall as the cover would be beside the open capsule: its shapes stay large.
      melt(decor, image, WIDTH, WIDTH, WIDTH);
      tint = vivid(decor);
    }
  }
  decorate();
  if (now) dress();
  // The players tell the title before the cover.
  if (!cover && looked++ < 3) setTimeout(() => {
    if (pictured !== name) return;
    pictured = "";
    if (state.music) picture();
  }, 1200);
  else looked = 0;
}
let looked = 0;

/** The mean colour of the cover, light enough to be seen on the dark capsule. */
function vivid(canvas: HTMLCanvasElement) {
  const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
  const sum = [0, 0, 0];
  for (let at = 0; at < data.length; at += 4) for (let part = 0; part < 3; part++) sum[part] += data[at + part];
  const [red, green, blue] = sum.map((part) => Math.round(part / (data.length / 4)));
  return `oklch(from rgb(${red} ${green} ${blue}) 0.8 max(c, 0.07) h)`;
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
  if (spoken !== state.language && form !== "open") {
    spoken = state.language;
    panel = center(resize, row, () => state.hour24, (lyrics) => {
      const { x, y, width, height } = cap.getBoundingClientRect();
      invoke("saver_open", { rect: [x, y, width, height], lyrics }).catch(console.error);
    }, flip);
    options.innerHTML = ICONS.options;
    options.setAttribute("aria-label", t("capsule.home"));
  }
  applyAppearance(state.config);
  root.classList.toggle("is-calm", calm() || state.still);
  if (state.full) {
    waiting.length = 0;
    leave();
  } else {
    if (state.music) picture();
    const card = form === "open" ? panel.card : null;
    for (const news of state.news) {
      if (card && !interrupts(news, card)) continue;
      const one = news.kind === "music" ? state.music && playing(state.music) : told(news);
      if (one) announce(one);
      if (chime && settings().sound && news.kind === "charging") {
        chime.currentTime = 0;
        chime.play().catch(console.error);
      }
    }
    // Started from the open capsule, it is already seen.
    if (state.timer && !before?.timer && !card) announce(timing(state.timer));
    if (state.sound) volume(state.sound);
    if (state.pull) {
      pull(state.pull);
    }
    const moved = before && before.config.widgets.capsule.corner !== settings().corner;
    if (form === "pull") {
      // It opens first.
    } else if (waiting.length && now?.id !== "volume") {
      interrupt();
      next();
    } else if (moved && shown.to && form !== "none") {
      sent = "";
      show(form);
    } else if (form === "open") {
      dress();
      panel.update(listed(), state.clock);
      resize();
    } else if (form !== "full" || !shown.to) next();
    else refresh();
  }
  // Nothing to say after all: the window is let go.
  if (!shown.to && form === "none") tell();
  root.dataset.corner = settings().corner;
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

/* The pile turns with the wheel, or like on a phone: upwards for the next one. */
root.addEventListener("wheel", (event) => {
  // A touchpad goes on for a moment: one gesture is one turn.
  const way = event.deltaY || event.deltaX;
  if (way) turn(way > 0 ? 1 : -1);
}, { passive: true });
let from: number | null = null;
let dragged = false;
root.addEventListener("pointerdown", (event) => {
  dragged = false;
  from = form === "mini" || (form === "open" && panel.folded) ? event.clientY : null;
});
root.addEventListener("pointermove", (event) => {
  if (from === null || Math.abs(event.clientY - from) < 22) return;
  dragged = true;
  turn(event.clientY < from ? 1 : -1);
  from = null;
});
addEventListener("pointerup", () => {
  from = null;
});
if (!navigator.userAgent.includes("Windows")) {
  // There, only the capsule takes the pointer.
  root.addEventListener("pointerenter", () => pointer(true));
  root.addEventListener("pointerleave", () => pointer(false));
}
root.addEventListener("click", (event) => {
  if (!now || !shown.to || dragged) return;
  const target = event.target as Element;
  if (form !== "open") {
    // What it was saying is what is wanted, unless the logo is.
    if (target.closest("#options")) reopened = "home";
    else if (target.closest(".under") && form === "mini") return turn(1);
    else whole = true;
    return pull("open");
  }
  if (target.closest("#options")) return panel.home();
  if (target.closest(".under")) return turn(1);
  // Its empty parts fold it.
  if (target.closest("button, input, .media-lyrics, .timer-set, .chips")) return;
  panel.unfold(panel.folded);
});
document.addEventListener("contextmenu", (event) => event.preventDefault());

async function start() {
  blockReload();
  await listen("capsule-changed", load);
  await listen("timer-changed", load);
  await listen<Pull>("capsule-pull", ({ payload }) => state && !state.full && pull(payload));
  await listen<boolean>("capsule-pointer", ({ payload }) => state && pointer(payload));
  await listen<Sound>("capsule-volume", ({ payload }) => state && volume(payload));
  await listen("timer-done", () => {
    // The widget of the timer rings itself.
    const tile = state.config.widgets.tiles.some(({ kind }) => kind === "timer");
    if (!tile) chimes();
    if (settings().without.includes("timer")) return;
    announce(rung());
    interrupt();
    next();
  });
  await load();
}

start().catch(console.error);
