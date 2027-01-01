// Widgets of the desktop: the group, the hand that moves its tiles and changes
// their sizes, and the time that passes.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { setPlatform, t, translate, type Key } from "../i18n";
import { iconElement, installIcons } from "../icons";
import { moving } from "../motion";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";
import { type Desk, nearestSize, settle, SIZES, type Kind, type Place, type Size, type Tile } from "./layout";
import { ring, type TimerState } from "./extras";
import { type Chosen, habits, type Face, untilMinute } from "./face";
import { createFace } from "./tiles";

interface State {
  config: Config;
  language: string;
  os: "windows" | "linux";
  width: number;
  height: number;
  /** Icons of the desktop, in pixels of the page. */
  icons: [number, number, number, number][];
  /** The icons are not on a grid: neither are the tiles. */
  free: boolean;
  weekStart: number;
  fahrenheit: boolean;
  hour24: boolean;
  /** An application is in full screen. */
  paused: boolean;
  /** An application is in front, whatever its size. */
  behind: boolean;
  /** The battery saver is on. */
  saving: boolean;
}

/** What a click on a tile opens. */
const OPENS: Partial<Record<Kind, Key>> = {
  clock: "widgets.openClock",
  digital: "widgets.openClock",
  date: "widgets.openCalendar",
  month: "widgets.openCalendar",
  weather: "widgets.openWeather",
  battery: "widgets.openDevices",
  world: "widgets.openClock",
  notes: "widgets.openNote",
  photos: "widgets.nextPhoto",
  system: "widgets.openMemory",
  network: "widgets.openNetwork",
  countdown: "widgets.openCountdown",
};
/** They answer to a click themselves. */
const OWN: Kind[] = ["music", "timer", "photos"];
/** Windows has no calendar to open. */
const opens = (kind: Kind) => (state.os === "windows" && (kind === "date" || kind === "month") ? undefined : OPENS[kind]);
/** They go on behind a full screen, one minute after the other. */
const DISCRETE: Kind[] = ["clock", "digital", "date", "month", "world", "notes", "countdown"];
/** Drawn every second: calm, they go from minute to minute. */
const TICKING: Kind[] = ["clock", "digital"];
/** The music is asked for less often behind an application and on the battery saver. */
const SLOW = 3000;
/** Without an answer, the close button leaves by itself. */
const CLOSING = 6000;
/** Before this distance, the hand is only clicking. */
const STILL = 6;

interface Shown {
  node: HTMLElement;
  face: Face;
  size: Size;
  timer?: ReturnType<typeof setTimeout>;
  /** It was read at least once: a tile is never seen empty. */
  read?: boolean;
}

const group = document.getElementById("group") as HTMLElement;
/** Shows the cells where the tile that is held would go. */
const landing = document.createElement("div");
landing.className = "landing";
group.append(landing);
const shown = new Map<Kind, Shown>();
let state: State;
let tiles: Tile[] = [];
/** The place of each tile; `null` when the screen has no room for it. */
let spots: (Place | null)[] = [];
let held: { kind: Kind; x: number; y: number; far: boolean; at: { x: number; y: number } } | null = null;
let sizing: { kind: Kind; x: number; y: number; moved: boolean } | null = null;

let paused = false;
let behind = false;
let saving = false;
let plain = false;
/** The tile that shows its close button, after a right click. */
let closing: { kind: Kind; timer: ReturnType<typeof setTimeout> } | null = null;
/** Rectangles sent last. */
let sent: number[][] = [];
/** Tiles that the screen had no room for, sent last. */
let without = "";

const chosen = (): Chosen => {
  const { place, note, zones, countdown } = state.config.widgets;
  return { city: place?.name ?? "", note, zones, countdown };
};
/** The folder of the pictures is chosen on the page of the settings. */
const own = (kind: Kind) => OWN.includes(kind) && !(kind === "photos" && !state.config.widgets.photos);

/** Each tile reads again what it shows at its own pace. */
async function follow(kind: Kind) {
  const tile = shown.get(kind);
  if (!tile) return;
  clearTimeout(tile.timer);
  if (paused && tile.read && !DISCRETE.includes(kind)) return tile.face.pause?.();
  let next = 5000;
  try {
    next = await tile.face.refresh();
    tile.read = true;
  } catch (error) {
    console.error(error);
  }
  if (shown.get(kind) !== tile) return;
  clearTimeout(tile.timer);
  // The full screen came during the answer: the end of it starts again.
  if (paused && !DISCRETE.includes(kind)) return tile.face.pause?.();
  if (paused || ((behind || saving || plain) && TICKING.includes(kind))) next = Math.max(next, untilMinute());
  // Whoever started the timer looks at its seconds.
  else if ((behind || saving) && kind !== "timer") next = Math.max(next, SLOW);
  tile.timer = setTimeout(() => follow(kind), next);
}

function redraw(kind: Kind) {
  const tile = shown.get(kind);
  tile?.face.draw(tile.size);
}

/** Something that this tile shows has changed. */
const tell = (kind: Kind, detail?: unknown) => shown.get(kind)?.node.dispatchEvent(new CustomEvent("widget-news", { detail }));

/** The timer is over: heard, and seen for a while. */
function over() {
  const node = shown.get("timer")?.node;
  if (!node) return;
  ring();
  node.classList.add("is-over");
  setTimeout(() => node.classList.remove("is-over"), 6000);
}

/** Every tile reads once what it shows, then goes on at its own pace. */
const followAll = () => {
  for (const kind of shown.keys()) follow(kind);
};

function pause(on: boolean) {
  if (paused === on) return;
  paused = on;
  calm();
}

function goBehind(on: boolean) {
  if (behind === on) return;
  behind = on;
  calm();
}

function saveBattery(on: boolean) {
  if (saving === on) return;
  saving = on;
  calm();
}

const still = () => paused || behind || saving || plain;

/** Behind an application, whatever its size, and on the battery saver, nothing
 * moves by itself. */
function calm() {
  group.classList.toggle("is-calm", still());
  sing();
  followAll();
}

/** The lyrics are the only thing that moves all the time: they are the first to go. */
function sing() {
  for (const { face } of shown.values()) face.lyrics?.(!still());
}

function create(kind: Kind) {
  const node = document.createElement("section");
  node.className = "tile is-new";
  node.dataset.kind = kind;
  if (SIZES[kind].length > 1) {
    const corner = document.createElement("button");
    corner.type = "button";
    corner.className = "corner";
    corner.addEventListener("click", () => {
      if (sizing?.moved) return;
      const sizes = SIZES[kind];
      const now = tiles.find((tile) => tile.kind === kind)?.size;
      if (!now) return;
      resize(kind, sizes[(sizes.indexOf(now) + 1) % sizes.length]);
      save();
    });
    node.append(corner);
  }
  const close = document.createElement("button");
  close.type = "button";
  close.className = "close";
  close.append(iconElement("close"));
  close.addEventListener("click", () => remove(kind));
  node.append(close);
  node.addEventListener("animationend", () => node.classList.remove("is-new"));
  return { node, face: createFace(kind, node, chosen, invoke), size: "small" as Size };
}

/** Names in the language of the moment. */
function name(kind: Kind, node: HTMLElement) {
  node.setAttribute("aria-label", t(`widgets.${kind}`));
  const open = opens(kind);
  if (open) node.title = t(open);
  else node.removeAttribute("title");
  const close = node.querySelector<HTMLElement>(".close")!;
  close.title = t("widgets.remove", t(`widgets.${kind}`));
  close.setAttribute("aria-label", close.title);
  const corner = node.querySelector<HTMLElement>(".corner");
  if (!corner) return;
  corner.title = t("widgets.resize");
  corner.setAttribute("aria-label", corner.title);
}

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

const desk = (): Desk => ({
  width: state.width,
  height: state.height,
  icons: state.icons,
  free: state.free,
});

/** Where the tiles go, not where they are on their way there. */
function hits() {
  const rects = spots.flatMap((spot) => (spot ? [[spot.x, spot.y, spot.w, spot.h]] : []));
  if (rects.length === sent.length && rects.every((rect, at) => rect.every((side, index) => side === sent[at][index]))) return;
  sent = rects;
  return invoke("widgets_hits", { rects });
}

function position(kind: Kind, place: { x: number; y: number }) {
  const entry = shown.get(kind);
  if (!entry) return;
  entry.node.style.translate = `${place.x}px ${place.y}px`;
}

/** Puts every tile on its cells. `last`: the one that the hand has just moved. */
function lay(last?: Kind) {
  spots = settle(tiles, desk(), last);
  tiles.forEach(({ kind }, index) => {
    const place = spots[index];
    if (!place) return;
    let tile = shown.get(kind);
    if (!tile) {
      tile = create(kind);
      shown.set(kind, tile);
      group.append(tile.node);
      name(kind, tile.node);
      tile.size = place.size;
      tile.node.dataset.size = place.size;
      tile.face.draw(place.size);
      tile.face.lyrics?.(!still());
      follow(kind);
    } else if (tile.size !== place.size) {
      tile.size = place.size;
      tile.node.dataset.size = place.size;
      tile.face.draw(place.size);
      if (moving()) {
        for (const child of tile.node.children) {
          if (!child.matches(".corner, .close")) child.animate([{ opacity: 0.2 }, {}], { duration: 320, easing: "ease-out" });
        }
      }
    }
    tile.node.style.width = `${place.w}px`;
    tile.node.style.height = `${place.h}px`;
    if (held?.kind !== kind || !held.far) position(kind, place);
  });
  for (const [kind, { node, face, timer }] of shown) {
    if (tiles.some((tile, index) => tile.kind === kind && spots[index])) continue;
    clearTimeout(timer);
    face.pause?.();
    shown.delete(kind);
    node.classList.add("is-gone");
    setTimeout(() => node.remove(), moving() ? 160 : 0);
  }
  hits();
  tellMissing();
}

/** The settings say which tiles are waiting for some room. */
function tellMissing() {
  const missing = tiles.filter((_, index) => !spots[index]).map(({ kind }) => kind);
  if (missing.join() === without) return;
  without = missing.join();
  invoke("widgets_missing", { missing });
}

/** Nothing happens when the screen has no room for this size. */
function resize(kind: Kind, size: Size) {
  const index = tiles.findIndex((other) => other.kind === kind);
  const spot = spots[index];
  if (!spot || spot.size === size) return;
  const next = tiles.map((other, at) => (at === index ? { kind, size, x: spot.x, y: spot.y } : other));
  if (settle(next, desk(), kind)[index]?.size !== size) return;
  tiles = next;
  lay(kind);
}

/** A tile that was moved keeps the place it was given, even while something else
 * is there; the others stay where they are now. */
const save = () =>
  invoke("widgets_save", {
    tiles: tiles.map((tile, index) => ({ ...tile, x: tile.x ?? spots[index]?.x, y: tile.y ?? spots[index]?.y })),
  });

/** The same as taking it off in the settings. */
function remove(kind: Kind) {
  leave();
  tiles = tiles.filter((tile) => tile.kind !== kind);
  lay();
  save();
}

/** Offers to close this tile, and only this one. The window keeps the pointer
 * meanwhile: a click anywhere else on the desktop takes the button away. */
function offer(kind: Kind) {
  leave();
  shown.get(kind)?.node.classList.add("is-closing");
  closing = { kind, timer: setTimeout(leave, CLOSING) };
  invoke("widgets_hold", { holding: true });
}

function leave() {
  if (!closing) return;
  clearTimeout(closing.timer);
  shown.get(closing.kind)?.node.classList.remove("is-closing");
  closing = null;
  invoke("widgets_hold", { holding: false });
}

const kindOf = (event: Event) => (event.target as Element).closest<HTMLElement>(".tile")?.dataset.kind as Kind | undefined;

group.addEventListener("pointerdown", (event) => {
  if (closing && event.button === 0 && !(event.target as Element).closest(".close")) return leave();
  const kind = kindOf(event);
  if (!kind || event.button !== 0) return;
  const target = event.target as Element;
  const grip = { kind, x: event.clientX, y: event.clientY };
  if (target.closest(".corner")) sizing = { ...grip, moved: false };
  else if (!target.closest("button, input, .media-lyrics:not(.is-timed, .is-message)")) held = { ...grip, far: false, at: { x: 0, y: 0 } };
  else return;
  const entry = shown.get(kind);
  if (!entry) return;
  entry.node.setPointerCapture(event.pointerId);
  invoke("widgets_hold", { holding: true });
});

group.addEventListener("pointermove", (event) => {
  const grip = held ?? sizing;
  if (!grip) return;
  const [across, down] = [event.clientX - grip.x, event.clientY - grip.y];
  const index = tiles.findIndex(({ kind }) => kind === grip.kind);
  const spot = spots[index];
  if (!spot) return;
  if (sizing) {
    sizing.moved ||= Math.hypot(across, down) >= STILL;
    if (!sizing.moved) return;
    return resize(sizing.kind, nearestSize(sizing.kind, event.clientX - spot.x, event.clientY - spot.y));
  }
  if (!held) return;
  if (!held.far) {
    if (Math.hypot(across, down) < STILL) return;
    held.far = true;
    shown.get(held.kind)?.node.classList.add("is-held");
  }
  held.at = {
    x: clamp(spot.x + across, 0, state.width - spot.w),
    y: clamp(spot.y + down, 0, state.height - spot.h),
  };
  position(held.kind, held.at);
  land(index);
});

/** Shows where the tile that is held would go. */
function land(index: number) {
  // It stays under the hand.
  if (state.free) return;
  const place = held && settle(drop(index), desk(), held.kind)[index];
  landing.classList.toggle("is-shown", !!place);
  if (!place) return;
  landing.style.width = `${place.w}px`;
  landing.style.height = `${place.h}px`;
  landing.style.translate = `${place.x}px ${place.y}px`;
}

/** The tiles once the one that is held is dropped where it is: the others stay
 * where they are, even next to the hole it leaves. The size it was chosen in
 * comes back as soon as there is room. */
const drop = (index: number) =>
  tiles.map((tile, at) =>
    at === index && held ? { ...tile, ...held.at } : { ...tile, x: tile.x ?? spots[at]?.x, y: tile.y ?? spots[at]?.y },
  );

function release(event: PointerEvent) {
  invoke("widgets_hold", { holding: false });
  if (sizing) {
    if (sizing.moved) save();
    // After the click that follows.
    setTimeout(() => (sizing = null));
    return;
  }
  if (!held) return;
  const { kind, far } = held;
  const entry = shown.get(kind);
  if (!entry) return;
  const { node } = entry;
  const index = tiles.findIndex((tile) => tile.kind === kind);
  if (far) tiles = drop(index);
  held = null;
  node.classList.remove("is-held");
  landing.classList.remove("is-shown");
  if (far) {
    lay(kind);
    // On its cells: the next tile finds them taken.
    const place = spots[index];
    if (place) tiles = tiles.map((tile, at) => (at === index ? { ...tile, x: place.x, y: place.y } : tile));
    save();
  } else if (event.type === "pointerup") {
    if (own(kind)) node.dispatchEvent(new Event("widget-open"));
    else if (opens(kind)) invoke("widgets_open", { kind });
  }
}
group.addEventListener("pointerup", release);
group.addEventListener("pointercancel", release);
group.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  const kind = kindOf(event);
  if (kind && !held && !sizing) offer(kind);
  else leave();
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") leave();
});

async function load() {
  // The hand is on them: read again once it lets go.
  if (held || sizing) return void setTimeout(load, 500);
  const before = state as State | undefined;
  const now = await invoke<State | null>("widgets_state");
  // No screen yet, as when the computer wakes up: the tiles stay where they are.
  if (!now) return void setTimeout(load, 1000);
  state = now;
  habits.weekStart = state.weekStart;
  habits.fahrenheit = state.fahrenheit;
  habits.hour24 = state.hour24;
  setPlatform(state.os);
  translate(state.language);
  applyAppearance(state.config);
  // On Linux the widgets are plain: nothing moves, no colours of the sky, no lyrics.
  plain = state.os === "linux";
  document.body.classList.toggle("is-plain", plain);
  if (plain) document.documentElement.dataset.motion = "off";
  const placed =
    !before ||
    before.config.widgets.screen !== state.config.widgets.screen ||
    before.width !== state.width ||
    before.height !== state.height;
  group.classList.toggle("is-still", placed);
  calm();
  tiles = state.config.widgets.tiles;
  goBehind(state.behind);
  saveBattery(state.saving);
  pause(state.paused);
  lay();
  // The window follows the screen, and is shown the first time.
  await invoke("widgets_place");
  if (before) {
    const [from, to] = [before.config.widgets.place, state.config.widgets.place];
    const moved = from?.name !== to?.name || from?.latitude !== to?.latitude || from?.longitude !== to?.longitude;
    if (moved && shown.has("weather")) follow("weather");
    const [was, is] = [before.config.widgets, state.config.widgets];
    if (was.note !== is.note) redraw("notes");
    if (was.zones.join() !== is.zones.join()) follow("world");
    if (was.photos !== is.photos) tell("photos");
    if (was.countdown.date !== is.countdown.date || was.countdown.name !== is.countdown.name) redraw("countdown");
    const habit = before.weekStart !== state.weekStart || before.fahrenheit !== state.fahrenheit || before.hour24 !== state.hour24;
    if (before.language !== state.language || habit) {
      for (const [kind, { node, face, size }] of shown) {
        name(kind, node);
        face.draw(size);
      }
    }
  }
  if (placed) {
    void group.offsetWidth;
    group.classList.remove("is-still");
  }
}

async function start() {
  blockReload();
  installIcons();
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) followAll();
  });
  await listen("widgets-changed", load);
  await listen<boolean>("widgets-paused", ({ payload }) => pause(payload));
  await listen<boolean>("widgets-behind", ({ payload }) => goBehind(payload));
  await listen<boolean>("widgets-saving", ({ payload }) => saveBattery(payload));
  await listen<TimerState>("timer-changed", ({ payload }) => {
    tell("timer", payload);
    follow("timer");
  });
  await listen("timer-done", over);
  // After sleep, or a change of the time: the timers are late.
  await listen("widgets-woke", followAll);
  await load();
}

start().catch(console.error);
