// What each tile shows. `draw` builds it for a size, `refresh` reads again what
// changes with time.


import { colorIcon, type ColorIconName } from "../color-icons";
import { t } from "../i18n";
import { iconElement, type IconName } from "../icons";
import { paint } from "../launcher/art";
import { type Lyrics, lyricsPane } from "../launcher/lyrics";
import type { Playing } from "../launcher/media";
import type { Battery } from "../launcher/quick";
import { curve, moving } from "../motion";
import { room, seconds, type Kind, type Size } from "./layout";
import { drawSky, sky, skyName } from "./weather";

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

/** As `Weather` in src-tauri/crates/lb-core/src/widgets.rs. */
export interface Weather {
  hours: { at: string; temperature: number; symbol: string }[];
  high: number;
  low: number;
}

const MINUTE = 60_000;

/** Habits of the region set in the system (`week_start`, `fahrenheit`, `hour24`). */
export const habits = { weekStart: 1, fahrenheit: false, hour24: true };

function part(tag: string, className = "", text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  if (text) node.dir = "auto";
  return node;
}

/** Replaces what the tile shows; its corner stays. */
function put(tile: HTMLElement, ...content: Node[]) {
  const corner = tile.querySelector(".corner");
  tile.replaceChildren(...content, ...(corner ? [corner] : []));
}

function face(className: string, ...children: Node[]) {
  const node = part("div", `face ${className}`);
  node.append(...children);
  return node;
}

const empty = (icon: ColorIconName, text: string) => face("empty", colorIcon(icon), part("span", "", text));

const format = (options: Intl.DateTimeFormatOptions, at = new Date()) =>
  new Intl.DateTimeFormat(document.documentElement.lang, options).format(at);

/** The same values, property by property: enough for what the commands answer. */
function same<T extends object>(a: T | null | undefined, b: T | null | undefined) {
  if (!a || !b) return a === b;
  return (Object.keys(b) as (keyof T)[]).every((key) => a[key] === b[key]);
}
const sameList = <T extends object>(a: T[], b: T[]) => a.length === b.length && a.every((item, at) => same(item, b[at]));

/** Until the time shown changes. A little late rather than early. */
export const untilMinute = (now = new Date()) => MINUTE - (now.getSeconds() * 1000 + now.getMilliseconds()) + 20;

const untilMidnight = () => {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime() - now.getTime() + 500;
};

/* ---------- Clocks ---------- */

function clock(tile: HTMLElement): Face {
  let hands: SVGElement[] = [];
  let minute = -1;
  const refresh = () => {
    const now = new Date();
    const seconds = now.getSeconds();
    const minutes = now.getMinutes() + seconds / 60;
    const turns = [(now.getHours() % 12) * 30 + minutes / 2, minutes * 6, seconds * 6];
    for (const [at, hand] of hands.entries()) hand.setAttribute("transform", `rotate(${turns[at]} 100 100)`);
    if (minute !== now.getMinutes()) {
      minute = now.getMinutes();
      tile.querySelector("[role=img]")?.setAttribute("aria-label", format({ hour: "2-digit", minute: "2-digit" }));
    }
    // On the second, without drifting.
    return 1000 - now.getMilliseconds() + 5;
  };
  return {
    draw() {
      const marks = Array.from({ length: 60 }, (_, at) => {
        const hour = at % 5 === 0;
        return `<path d="M100 ${hour ? 15 : 16}v${hour ? 9 : 4}" stroke="var(--lb-ink-${hour ? "primary" : "secondary"})" stroke-width="${hour ? 3 : 1.2}" stroke-linecap="round" transform="rotate(${at * 6} 100 100)"/>`;
      }).join("");
      const numbers = [[12, 100, 48], [3, 160, 107], [6, 100, 167], [9, 40, 107]]
        .map(([hour, x, y]) => `<text x="${x}" y="${y}" text-anchor="middle" font-size="20" font-weight="600" fill="var(--lb-ink-primary)">${hour}</text>`)
        .join("");
      const holder = face("");
      // The hands have their own picture: the face is not painted again with them.
      holder.innerHTML = `<svg viewBox="0 0 200 200" role="img"><circle cx="100" cy="100" r="94" fill="var(--lb-bg-surface)"/>${marks}${numbers}</svg><svg class="hands" viewBox="0 0 200 200" aria-hidden="true"><path d="M100 109V60" stroke="var(--lb-ink-primary)" stroke-width="7.500" stroke-linecap="round"/><path d="M100 111V32" stroke="var(--lb-ink-primary)" stroke-width="5" stroke-linecap="round"/><path class="seconds" d="M100 117V26" stroke="var(--hot)" stroke-width="2" stroke-linecap="round"/><circle cx="100" cy="100" r="5" fill="var(--hot)"/></svg>`;
      hands = Array.from(holder.querySelectorAll<SVGElement>(".hands path"));
      minute = -1;
      put(tile, holder);
      refresh();
    },
    refresh,
  };
}

/** Hours and minutes as the region writes them, and "PM" apart. */
export function digits(at = new Date()) {
  const parts = new Intl.DateTimeFormat(document.documentElement.lang, {
    hour: habits.hour24 ? "2-digit" : "numeric",
    minute: "2-digit",
    hourCycle: habits.hour24 ? "h23" : "h12",
  }).formatToParts(at);
  const half = parts.find(({ type }) => type === "dayPeriod")?.value ?? "";
  const time = parts.map(({ type, value }) => (type === "dayPeriod" ? "" : value)).join("").trim();
  return { time, half };
}

/** From the side of the tile to the lines of its seconds. */
const RIM = 10;

function digital(tile: HTMLElement): Face {
  let size: Size = "small";
  let shown = "";
  let lines: Element[] = [];
  let lit = -1;

  /** The lines light up one after the other, and all start again on the minute. */
  function light(second: number) {
    if (second === lit) return;
    // One more, usually: the others stay as they are.
    const from = second === lit + 1 ? Math.max(0, lit) : 0;
    for (let at = from; at < lines.length; at++) {
      lines[at].classList.toggle("is-lit", at <= second);
      lines[at].classList.toggle("is-now", at === second);
    }
    lit = second;
  }

  function show(again: boolean) {
    const now = new Date();
    const { time, half } = digits(now);
    if (again || shown !== time + half) {
      shown = time + half;
      const [width, height] = room(size);
      const marks = seconds(width - 2 * RIM, height - 2 * RIM, 32).map(
        ({ x, y, angle }, at) =>
          `<path d="M0 0v${at % 5 ? 6 : 9}" transform="translate(${(x + RIM).toFixed(2)} ${(y + RIM).toFixed(2)}) rotate(${angle.toFixed(1)})"/>`,
      );
      const rim = part("div", "rim");
      rim.innerHTML = `<svg viewBox="0 0 ${width} ${height}" aria-hidden="true">${marks.join("")}</svg>`;
      lines = [...rim.querySelectorAll("path")];
      lit = -1;
      put(tile, rim, face("digits", part("strong", "", time), ...(half ? [part("small", "", half)] : [])));
    }
    light(now.getSeconds());
    return 1000 - now.getMilliseconds() + 5;
  }
  return {
    draw(next) {
      size = next;
      show(true);
    },
    refresh: () => show(false),
  };
}

/* ---------- Date and month ---------- */

function date(tile: HTMLElement): Face {
  const draw = () =>
    put(tile, face("date", part("b", "", format({ weekday: "long" })), part("strong", "", format({ day: "numeric" })), part("small", "", format({ month: "long", year: "numeric" }))));
  return daily(draw);
}

/** Drawn again when the day changes, and only then. */
function daily(paint: () => void): Face {
  let day = "";
  const draw = () => {
    day = new Date().toDateString();
    paint();
  };
  return {
    draw,
    refresh() {
      if (day !== new Date().toDateString()) draw();
      return untilMidnight();
    },
  };
}

function month(tile: HTMLElement): Face {
  const draw = () => {
    const now = new Date();
    const [year, index] = [now.getFullYear(), now.getMonth()];
    const start = habits.weekStart;
    const days = part("div");
    for (let day = 0; day < 7; day++) {
      // 1 January 2024 was a Monday.
      days.append(part("i", "", format({ weekday: "narrow" }, new Date(2024, 0, start + day))));
    }
    const before = (new Date(year, index, 1).getDay() - start + 7) % 7;
    for (let blank = 0; blank < before; blank++) days.append(part("span"));
    const last = new Date(year, index + 1, 0).getDate();
    const digits = new Intl.NumberFormat(document.documentElement.lang);
    for (let day = 1; day <= last; day++) {
      days.append(part("span", day === now.getDate() ? "is-today" : "", digits.format(day)));
    }
    put(tile, face("month", part("b", "", format({ month: "long" })), days));
  };
  return daily(draw);
}

/* ---------- Batteries ---------- */

const DEVICES: Record<Battery["kind"], string> = {
  computer: '<rect x="16" y="17" width="20" height="13" rx="2"/><path d="M13 34h26"/>',
  headphones: '<path d="M16 32v-5a10 10 0 0 1 20 0v5"/><rect x="14" y="29" width="5" height="8" rx="2"/><rect x="33" y="29" width="5" height="8" rx="2"/>',
  mouse: '<rect x="19" y="15" width="14" height="22" rx="7"/><path d="M26 20v4"/>',
  keyboard: '<rect x="13" y="18" width="26" height="16" rx="3"/><path d="M18 23h.1M23.300 23h.1M28.600 23h.1M34 23h.1M20 29h12"/>',
  gamepad: '<path d="M19 20h14a6 6 0 0 1 6 6l1 5a3 3 0 0 1-5 2l-3-3H20l-3 3a3 3 0 0 1-5-2l1-5a6 6 0 0 1 6-6zM20 23v4M18 25h4M32 25h.1"/>',
  phone: '<rect x="19" y="14" width="14" height="24" rx="3"/><path d="M24.500 34h3"/>',
  other: '<path d="M20 20l12 12-6 5V15l6 5-12 12"/>',
};
/** The ring is open at the bottom, where the number is. */
const OPEN = 76;

function battery(tile: HTMLElement, ask: Ask): Face {
  let known: Battery[] = [];
  const draw = () => {
    if (!known.length) return put(tile, empty("time", t("widgets.noBattery")));
    const holder = face("batteries");
    const shown = known.slice(0, 4);
    holder.dataset.count = String(shown.length);
    for (const { name, kind, level, charging } of shown) {
      const label = name || t("battery.computer");
      const node = part("div", "device");
      node.classList.toggle("is-low", level < 20 && !charging);
      node.title = `${label} · ${level} %${charging ? ` · ${t("battery.charging")}` : ""}`;
      const ring = (className: string, length: number) =>
        `<circle class="ring ${className}" cx="26" cy="26" r="23" pathLength="100" stroke-dasharray="${length} 100" transform="rotate(133 26 26)"/>`;
      node.innerHTML = `<svg viewBox="0 0 52 52" aria-hidden="true">${ring("", OPEN)}${level ? ring("is-level", (level * OPEN) / 100) : ""}<g fill="none" stroke="currentColor" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round">${DEVICES[kind]}</g>${charging ? '<path fill="var(--good)" stroke="var(--lb-bg-canvas)" stroke-width="1.500" d="M27.500-1 20.500 8h4.300l-1.500 6.500L31 5h-4.500z"/>' : ""}</svg>`;
      node.append(part("span", "level", `${level} %`), part("span", "device-name", label));
      holder.append(node);
    }
    put(tile, holder);
  };
  return {
    draw,
    async refresh() {
      const next = await ask<Battery[]>("computer_batteries");
      if (!sameList(next, known) || !tile.querySelector(".face")) {
        known = next;
        draw();
      }
      return MINUTE;
    },
  };
}

/* ---------- Weather ---------- */

function weather(tile: HTMLElement, ask: Ask, city: () => string): Face {
  let known: Weather | null = null;
  let asked = "";
  let size: Size = "medium";
  /** What the sky depends on besides the forecast. */
  let hour = -1;
  const degrees = (value: number) => `${Math.round(habits.fahrenheit ? value * 1.8 + 32 : value) || 0}°`;

  const draw = () => {
    hour = new Date().getHours();
    const now = known?.hours[0];
    tile.classList.toggle("has-sky", !!now);
    tile.classList.remove("is-grey", "is-night");
    if (!known || !now) return put(tile, empty("globe", t(city() ? "widgets.noWeather" : "widgets.noCity")));
    const { kind, night } = sky(now.symbol);
    tile.classList.toggle("is-night", night || hour < 6 || hour > 20);
    tile.classList.toggle("is-grey", !["clear", "fair", "partly"].includes(kind) && !night);
    const range = part("small", "", t("widgets.range", `${degrees(known.high)} / ${degrees(known.low)}`));
    const holder = face("sky");
    if (size === "small") {
      holder.innerHTML = drawSky(now.symbol);
      holder.prepend(part("b", "", city()), part("strong", "", degrees(now.temperature)));
      holder.append(part("small", "", t(skyName(kind))), range);
    } else {
      const left = part("div");
      left.append(part("b", "", city()), part("strong", "", degrees(now.temperature)));
      const right = part("div", "sky-now");
      right.innerHTML = drawSky(now.symbol);
      right.append(part("small", "", t(skyName(kind))));
      const top = part("div", "sky-top");
      top.append(left, right);
      const hours = part("div", "sky-hours");
      for (const { at, temperature, symbol } of known.hours.slice(1, 7)) {
        const hour = part("div");
        hour.innerHTML = drawSky(symbol);
        hour.prepend(format({ hour: "numeric" }, new Date(at)));
        hour.append(part("b", "", degrees(temperature)));
        hours.append(hour);
      }
      holder.append(top, hours);
    }
    put(tile, holder);
  };
  return {
    draw(next) {
      size = next;
      draw();
    },
    async refresh() {
      const place = city();
      const next = place ? await ask<Weather | null>("widgets_weather", { now: new Date().toISOString().slice(0, 13) }) : null;
      const still =
        asked === place &&
        hour === new Date().getHours() &&
        (known === next ||
          (!!known && !!next && known.high === next.high && known.low === next.low && sameList(known.hours, next.hours)));
      asked = place;
      known = next;
      if (!still || !tile.querySelector(".face")) draw();
      return known || !asked ? 10 * MINUTE : 5 * MINUTE;
    },
  };
}

/* ---------- Music ---------- */

/** While a player takes a moment to do what it was asked. */
const SETTLE = 1500;

function music(tile: HTMLElement, ask: Ask): Face {
  let now: Playing | null = null;
  let track = "";
  let size: Size = "medium";
  let cover: HTMLImageElement | null = null;
  let icon: HTMLImageElement | null = null;
  /** Program whose icon is known. */
  let owner = "";
  let tries = 0;
  let held = false;
  let quiet = 0;
  let play: HTMLButtonElement | null = null;
  let seek: HTMLInputElement | null = null;
  /** The icon that the main button has. */
  let playing: boolean | null = null;
  /** Lyrics, except on the small tile: wanted, and of which track. */
  let wanting = false;
  let sung = "";
  /** Neither a full screen nor the battery saver. */
  let allowed = true;
  /** What the pane shows: nothing yet, a sentence, or the lyrics. */
  let words: "" | "note" | "lines" = "";
  const pane = lyricsPane((position) => jump(position), true);

  /** `keep`: its address still serves for copies of the picture. */
  const image = async (bytes: ArrayBuffer, keep = false) => {
    if (!bytes.byteLength) return null;
    const type = new Uint8Array(bytes)[0] === 0x3c ? "image/svg+xml" : "";
    const url = URL.createObjectURL(new Blob([bytes], { type }));
    const node = new Image();
    node.src = url;
    node.alt = "";
    node.draggable = false;
    return node.decode().then(() => node, () => null).finally(() => keep || URL.revokeObjectURL(url));
  };

  function button(name: IconName, label: string, className: string, run: () => void) {
    const node = document.createElement("button");
    node.type = "button";
    node.className = className;
    node.title = label;
    node.setAttribute("aria-label", label);
    node.append(iconElement(name));
    node.addEventListener("click", run);
    return node;
  }

  const send = async (command: string) => {
    if (!now) return;
    if (command === "toggle") {
      now.playing = !now.playing;
      quiet = performance.now() + SETTLE;
      state();
    }
    await ask("media_command", { source: now.source, command });
  };

  async function jump(position: number) {
    if (!now) return;
    now.position = position;
    quiet = performance.now() + SETTLE;
    pane.follow(position, now.playing);
    await ask("media_seek", { source: now.source, position });
  }

  const singing = () => wanting && allowed && size !== "small" && !!now;
  /** The lyrics are alone on the cover, a sentence is above the controls. */
  function tell(kind: typeof words, show = pane.stop) {
    show();
    if (kind === words) return;
    words = kind;
    draw();
  }

  /** Asks once per track, and only when the lyrics are wanted. The application
   * refuses until the user has agreed: nothing is sent before. */
  async function readLyrics() {
    if (!now || !singing() || sung === track) return;
    const wanted = track;
    sung = track;
    const { title, artist, duration } = now;
    let missing = t("media.lyricsNone");
    let found: Lyrics | null = null;
    let agree: HTMLButtonElement | null = null;
    try {
      found = await ask<Lyrics | null>("media_lyrics", { title, artist, duration });
    } catch (error) {
      missing = t(error === "off" ? "media.lyricsAsk" : "media.lyricsFailed");
      if (error === "off") {
        agree = document.createElement("button");
        agree.type = "button";
        agree.className = "media-agree";
        agree.textContent = t("media.lyricsAllow");
        agree.addEventListener("click", async () => {
          await ask("media_lyrics_on", { on: true });
          sung = "";
          readLyrics();
        });
      }
    }
    if (sung !== wanted || !singing()) return;
    const lines = found;
    if (!lines) {
      tell("note", () => pane.say(missing, ...(agree ? [agree] : [])));
      // Time to read it; without an answer, the lyrics are no longer wanted.
      setTimeout(() => {
        if (sung !== wanted || words !== "note") return;
        if (agree) toggleLyrics();
        else tell("");
      }, agree ? 12_000 : 3000);
      return;
    }
    tell("lines", () => pane.show(lines));
    if (now) pane.follow(now.position, now.playing);
  }

  function forget() {
    sung = "";
    words = "";
    pane.stop();
  }

  function toggleLyrics() {
    wanting = !wanting;
    if (!wanting) forget();
    draw();
    readLyrics();
  }

  /** What changes while a title plays. */
  function state() {
    if (!now) return;
    if (singing()) pane.follow(now.position, now.playing);
    if (play && playing !== now.playing) {
      playing = now.playing;
      const label = t(now.playing ? "media.pause" : "media.play");
      play.replaceChildren(iconElement(now.playing ? "pause" : "play"));
      play.title = label;
      play.setAttribute("aria-label", label);
    }
    if (play) play.disabled = !now.toggle;
    if (seek && !held) {
      seek.max = String(now.duration);
      seek.value = String(now.position);
      seek.disabled = !now.seek;
      along();
    }
  }
  function along() {
    if (!seek) return;
    const length = Number(seek.max);
    seek.style.setProperty("--at", `${length ? (Number(seek.value) / length) * 100 : 0}%`);
  }

  function draw() {
    tile.classList.toggle("has-media", !!now);
    tile.classList.toggle("has-cover", !!now && !!cover);
    tile.classList.toggle("is-singing", singing() && words === "lines");
    tile.classList.toggle("is-telling", singing() && words === "note");
    play = seek = playing = null;
    if (!now) return put(tile, empty("music", t("notice.nothing")));
    const media = now;
    const layers: Node[] = [];
    if (cover) {
      cover.className = "cover";
      const melt = document.createElement("canvas");
      melt.className = "melt";
      const [width, height] = room(size);
      // As large as the cover is shown.
      paint(melt, cover, width, height, height);
      layers.push(...(size === "medium" ? [melt, cover] : [cover, melt]));
    } else if (icon) {
      const own = icon.cloneNode() as HTMLImageElement;
      own.className = "cover is-icon";
      layers.push(own);
    }
    const song = part("div", "song");
    // The title and the controls: with the lyrics, they come with the pointer.
    const about = part("div", "about");
    if (singing() && words) song.append(pane.node);
    about.append(part("b", "", media.title || media.app));
    if (size !== "small") {
      about.append(part("small", "", media.artist));
      if (media.duration) {
        seek = document.createElement("input");
        seek.type = "range";
        seek.min = "0";
        seek.dir = "ltr";
        seek.setAttribute("aria-label", t("media.position"));
        seek.addEventListener("input", () => {
          held = true;
          along();
        });
        seek.addEventListener("change", () => {
          held = false;
          jump(Number(seek?.value));
        });
        about.append(seek);
      }
    }
    const buttons = part("div", "song-buttons");
    play = button("play", "", "is-main", () => send("toggle"));
    const next = button("skip", t("media.next"), "", () => send("next"));
    next.disabled = !media.next;
    if (size !== "small") {
      const previous = button("previous", t("media.previous"), "", () => send("previous"));
      previous.disabled = !media.previous;
      buttons.append(previous);
    }
    buttons.append(play, next);
    if (size !== "small" && allowed) {
      const lyrics = button("lyrics", t("media.lyrics"), "words", toggleLyrics);
      lyrics.setAttribute("aria-pressed", String(wanting));
      buttons.append(lyrics);
    }
    about.append(buttons);
    song.append(about);
    layers.push(song);
    if (icon) {
      const open = document.createElement("button");
      open.type = "button";
      open.className = "source";
      open.title = t("media.open", media.app);
      open.setAttribute("aria-label", open.title);
      open.append(icon.cloneNode());
      open.addEventListener("click", start);
      layers.push(open);
    }
    put(tile, ...layers);
    // The blur is as high as what it carries.
    const own = getComputedStyle(song);
    const tall = song.offsetHeight + (parseFloat(own.bottom) || 0);
    const alone = singing() && words === "lines";
    tile.style.setProperty(alone ? "--about" : "--tall", `${tall}px`);
    if (alone) tile.style.removeProperty("--tall");
    state();
    // Out of the page for a moment, the lines are back at the top.
    if (singing()) pane.again();
  }

  function start() {
    if (!now) return;
    const { source, app, title, icon: entry } = now;
    ask("media_open", { source, app, title, icon: entry });
  }

  async function pictures(media: Playing) {
    const wanted = track;
    const read = (own: boolean) => ask<ArrayBuffer>("media_picture", { source: media.source, icon: media.icon, cover: own });
    if (owner !== media.source) {
      const found = await image(await read(false), true);
      if (wanted !== track) return found ? URL.revokeObjectURL(found.src) : undefined;
      if (icon) URL.revokeObjectURL(icon.src);
      owner = media.source;
      icon = found;
    }
    const found = await image(await read(true));
    if (wanted !== track) return;
    // A player tells the title before the cover: the previous one stays a while.
    if (!found && tries < 3) return;
    cover = found;
    draw();
    if (cover && moving()) cover.animate([{ opacity: 0 }, {}], { duration: 420, easing: curve() });
  }

  // On the cover: the program that plays.
  tile.addEventListener("widget-open", start);

  return {
    draw(next) {
      size = next;
      if (size === "small") forget();
      draw();
      readLyrics();
    },
    pause() {
      if (now) pane.follow(now.position, false);
    },
    lyrics(on) {
      if (on === allowed) return;
      allowed = on;
      // They stay in memory: nothing is asked again when they come back.
      if (!on && now) pane.follow(now.position, false);
      draw();
      readLyrics();
    },
    async refresh() {
      const media = await ask<Playing | null>("media_now", { last: now?.source ?? null }).catch(() => now);
      // Its answer to a button is on its way: what was asked stays shown.
      if (media && now && performance.now() < quiet) {
        media.playing = now.playing;
        media.position = now.position;
      }
      const changed = !now !== !media || !tile.querySelector(".song, .face");
      now = media;
      const key = media ? [media.source, media.title, media.artist].join("\n") : "";
      if (key !== track || changed) {
        if (key !== track) tries = 0;
        track = key;
        if (!media) cover = null;
        if (sung !== track) forget();
        draw();
      } else state();
      readLyrics();
      if (media && tries++ < 4) await pictures(media).catch(() => {});
      return media?.playing ? 1000 : 3000;
    },
  };
}

export function createFace(kind: Kind, tile: HTMLElement, city: () => string, ask: Ask): Face {
  switch (kind) {
    case "clock":
      return clock(tile);
    case "digital":
      return digital(tile);
    case "date":
      return date(tile);
    case "month":
      return month(tile);
    case "battery":
      return battery(tile, ask);
    case "weather":
      return weather(tile, ask, city);
    case "music":
      return music(tile, ask);
  }
}
