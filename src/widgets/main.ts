// Widgets of the desktop: the group, the hand that moves its tiles and changes
// their sizes, and the time that passes.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { setPlatform, t, translate, type Key } from "../i18n";
import { installIcons } from "../icons";
import { moving } from "../motion";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";
import { arrange, EDGE, nearestSize, SIZES, type Kind, type Size, type Tile } from "./layout";
import { createFace, habits, type Face } from "./tiles";

interface State {
  config: Config;
  language: string;
  width: number;
  height: number;
  weekStart: number;
  fahrenheit: boolean;
}

/** What a click on a tile opens. */
const OPENS: Partial<Record<Kind, Key>> = {
  clock: "widgets.openClock",
  date: "widgets.openCalendar",
  month: "widgets.openCalendar",
  weather: "widgets.openWeather",
  battery: "widgets.openDevices",
};
/** A little more than the springs of widgets.css. */
const SPRING = 560;
/** Before this distance, the hand is only clicking. */
const STILL = 6;

interface Shown {
  node: HTMLElement;
  face: Face;
  size: Size;
  timer?: ReturnType<typeof setTimeout>;
}

const group = document.getElementById("group")!;
const shown = new Map<Kind, Shown>();
let state: State;
let tiles: Tile[] = [];
let places: ReturnType<typeof arrange>;
let held: { kind: Kind; x: number; y: number; far: boolean } | null = null;
let sizing: { kind: Kind; x: number; y: number; moved: boolean } | null = null;
let shrinking: ReturnType<typeof setTimeout> | undefined;
let frame = { width: 0, height: 0 };

const city = () => state.config.widgets.place?.name ?? "";

/** Each tile reads again what it shows at its own pace. */
async function follow(kind: Kind) {
  const tile = shown.get(kind);
  if (!tile) return;
  clearTimeout(tile.timer);
  let next = 5000;
  try {
    next = await tile.face.refresh();
  } catch (error) {
    console.error(error);
  }
  if (shown.get(kind) !== tile) return;
  clearTimeout(tile.timer);
  tile.timer = setTimeout(() => follow(kind), next);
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
      const now = tiles.find((tile) => tile.kind === kind)!.size;
      resize(kind, sizes[(sizes.indexOf(now) + 1) % sizes.length]);
      save();
    });
    node.append(corner);
  }
  node.addEventListener("animationend", () => node.classList.remove("is-new"));
  return { node, face: createFace(kind, node, city, invoke), size: "small" as Size };
}

/** Names in the language of the moment. */
function name(kind: Kind, node: HTMLElement) {
  node.setAttribute("aria-label", t(`widgets.${kind}`));
  const opens = OPENS[kind];
  if (opens) node.title = t(opens);
  const corner = node.querySelector<HTMLElement>(".corner");
  if (!corner) return;
  corner.title = t("widgets.resize");
  corner.setAttribute("aria-label", corner.title);
}

/** The window is never smaller than what moves inside it. */
function fit() {
  const width = places.width + 2 * EDGE;
  const height = places.height + 2 * EDGE;
  const place = () => {
    frame = { width, height };
    return invoke("widgets_place", frame);
  };
  clearTimeout(shrinking);
  if (width >= frame.width && height >= frame.height) return place();
  if (!moving()) return place();
  invoke("widgets_place", { width: Math.max(width, frame.width), height: Math.max(height, frame.height) });
  shrinking = setTimeout(place, SPRING);
}

function position(kind: Kind, place: { x: number; y: number }) {
  const { node } = shown.get(kind)!;
  node.style.translate = `${place.x}px ${place.y}px`;
}

/** Counted from the side where the group stands: that one does not move when the
 * group becomes wider. */
function fromSide({ x, y, w }: { x: number; y: number; w: number }) {
  return { x: state.config.widgets.side === "left" ? x : x + w - places.width, y };
}

function lay() {
  places = arrange(tiles, state.width, state.height);
  tiles.forEach(({ kind, size }, index) => {
    let tile = shown.get(kind);
    if (!tile) {
      tile = create(kind);
      shown.set(kind, tile);
      group.append(tile.node);
      name(kind, tile.node);
      tile.size = size;
      tile.node.dataset.size = size;
      tile.face.draw(size);
      follow(kind);
    } else if (tile.size !== size) {
      tile.size = size;
      tile.node.dataset.size = size;
      tile.face.draw(size);
      if (moving()) {
        for (const child of tile.node.children) {
          if (!child.matches(".corner")) child.animate([{ opacity: 0.2 }, {}], { duration: 320, easing: "ease-out" });
        }
      }
    }
    const place = places.places[index];
    tile.node.style.width = `${place.w}px`;
    tile.node.style.height = `${place.h}px`;
    if (held?.kind !== kind || !held.far) position(kind, fromSide(place));
  });
  for (const [kind, { node, timer }] of shown) {
    if (tiles.some((tile) => tile.kind === kind)) continue;
    clearTimeout(timer);
    shown.delete(kind);
    node.classList.add("is-gone");
    setTimeout(() => node.remove(), moving() ? 160 : 0);
  }
  fit();
}

function resize(kind: Kind, size: Size) {
  const tile = tiles.find((other) => other.kind === kind);
  if (!tile || tile.size === size) return;
  tiles = tiles.map((other) => (other.kind === kind ? { kind, size } : other));
  lay();
}

const save = () => invoke("widgets_save", { tiles });

/** Where the place of a tile is on the page, whatever is moving. */
function area(index: number) {
  const place = places.places[index];
  const left = state.config.widgets.side === "left" ? EDGE : document.documentElement.clientWidth - EDGE - places.width;
  return { left: left + place.x, top: EDGE + place.y, w: place.w, h: place.h };
}

const kindOf = (event: Event) => (event.target as Element).closest<HTMLElement>(".tile")?.dataset.kind as Kind | undefined;

group.addEventListener("pointerdown", (event) => {
  const kind = kindOf(event);
  if (!kind || event.button !== 0) return;
  const target = event.target as Element;
  const grip = { kind, x: event.clientX, y: event.clientY };
  if (target.closest(".corner")) sizing = { ...grip, moved: false };
  else if (!target.closest("button, input")) held = { ...grip, far: false };
  else return;
  shown.get(kind)!.node.setPointerCapture(event.pointerId);
});

group.addEventListener("pointermove", (event) => {
  const grip = held ?? sizing;
  if (!grip) return;
  const [across, down] = [event.clientX - grip.x, event.clientY - grip.y];
  const index = tiles.findIndex(({ kind }) => kind === grip.kind);
  if (sizing) {
    sizing.moved ||= Math.hypot(across, down) >= STILL;
    if (!sizing.moved) return;
    const { left, top } = area(index);
    return resize(sizing.kind, nearestSize(sizing.kind, event.clientX - left, event.clientY - top));
  }
  if (!held) return;
  if (!held.far) {
    if (Math.hypot(across, down) < STILL) return;
    held.far = true;
    shown.get(held.kind)!.node.classList.add("is-held");
  }
  const over = tiles.findIndex((_, other) => {
    const { left, top, w, h } = area(other);
    return other !== index && event.clientX > left && event.clientX < left + w && event.clientY > top && event.clientY < top + h;
  });
  const before = fromSide(places.places[index]);
  if (over >= 0) {
    const next = [...tiles];
    next.splice(over, 0, ...next.splice(index, 1));
    tiles = next;
    lay();
    // The tile stays under the hand, whose starting point is now elsewhere.
    const after = fromSide(places.places[tiles.findIndex(({ kind }) => kind === grip.kind)]);
    held.x += after.x - before.x;
    held.y += after.y - before.y;
    return position(held.kind, { x: after.x + event.clientX - held.x, y: after.y + event.clientY - held.y });
  }
  position(held.kind, { x: before.x + across, y: before.y + down });
});

function release(event: PointerEvent) {
  if (sizing) {
    if (sizing.moved) save();
    // After the click that follows.
    setTimeout(() => (sizing = null));
    return;
  }
  if (!held) return;
  const { kind, far } = held;
  const { node } = shown.get(kind)!;
  held = null;
  node.classList.remove("is-held");
  if (far) {
    lay();
    save();
  } else if (event.type === "pointerup") {
    if (kind === "music") node.dispatchEvent(new Event("widget-open"));
    else invoke("widgets_open", { kind });
  }
}
group.addEventListener("pointerup", release);
group.addEventListener("pointercancel", release);
group.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  invoke("launcher_page", { page: "widgets" });
});

async function load() {
  // The hand is on them: read again once it lets go.
  if (held || sizing) return void setTimeout(load, 500);
  const before = state as State | undefined;
  state = await invoke<State>("widgets_state");
  habits.weekStart = state.weekStart;
  habits.fahrenheit = state.fahrenheit;
  translate(state.language);
  applyAppearance(state.config);
  const still = !before || before.config.widgets.side !== state.config.widgets.side;
  group.classList.toggle("is-still", still);
  group.dataset.side = state.config.widgets.side;
  tiles = state.config.widgets.tiles;
  lay();
  if (before) {
    const moved = JSON.stringify(before.config.widgets.place) !== JSON.stringify(state.config.widgets.place);
    if (moved && shown.has("weather")) follow("weather");
    if (before.language !== state.language) {
      for (const [kind, { node, face, size }] of shown) {
        name(kind, node);
        face.draw(size);
      }
    }
  }
  if (still) {
    void group.offsetWidth;
    group.classList.remove("is-still");
  }
}

async function start() {
  blockReload();
  installIcons();
  setPlatform("windows");
  // After sleep, or behind a full screen: the timers can be late.
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) for (const kind of shown.keys()) follow(kind);
  });
  await listen("widgets-changed", load);
  await load();
}

start().catch(console.error);
