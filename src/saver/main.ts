// The screen saver. It grows from the capsule until it fills the screen: the
// hour, and what plays with its lyrics, or else a picture. Escape, a click or a
// real movement of the mouse closes it.

import { invoke } from "@tauri-apps/api/core";

import { clock } from "../capsule/told";
import { setPlatform, t, translate } from "../i18n";
import { paint as melt } from "../launcher/art";
import { type Lyrics, lyricsPane } from "../launcher/lyrics";
import { curve, moving } from "../motion";
import type { Playing } from "../playing";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";

interface State {
  config: Config;
  language: string;
  os: "windows" | "linux";
  hour24: boolean;
  saving: boolean;
  from: [number, number, number, number] | null;
  lyrics: boolean;
}

/** A picture stays for this long. */
const PICTURE = 45_000;
/** The whole scene moves a little, so that no point of the screen stays lit. */
const DRIFT = 60_000;
/** The mouse is let go of, then has to move by this much. */
const GRACE = 900;
const MOVE = 40;
/** A program between two songs still plays. */
const BETWEEN = 4000;
/** Between two looks at what plays. */
const LOOK = 1500;

const element = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const root = element("saver");
const back = element("back");
const decor = element<HTMLCanvasElement>("decor");
const pane = lyricsPane(() => {});
const art = document.querySelectorAll<HTMLImageElement>("#art img");

let state: State;
let calm = false;
let song: Playing | null = null;
let track = "";
let since = 0;
let singing = false;
let leaving = false;

/* ---------- The hour ---------- */

function hour() {
  const now = new Date();
  const language = document.documentElement.lang || "en";
  element("hour").textContent = new Intl.DateTimeFormat(language, { hour: "numeric", minute: "2-digit", hour12: !state.hour24 }).format(now);
  element("date").textContent = new Intl.DateTimeFormat(language, { weekday: "long", day: "numeric", month: "long" }).format(now);
  setTimeout(hour, 60_000 - (Date.now() % 60_000) + 20);
}

/* ---------- Behind it ---------- */

async function image(bytes: ArrayBuffer | null | undefined) {
  if (!bytes?.byteLength) return null;
  const type = new Uint8Array(bytes)[0] === 0x3c ? "image/svg+xml" : "";
  const found = new Image();
  found.src = URL.createObjectURL(new Blob([bytes], { type }));
  return found.decode().then(
    () => found,
    () => {
      URL.revokeObjectURL(found.src);
      return null;
    },
  );
}

/** `node` over what is there, that leaves once it is hidden. */
function cover(node: HTMLElement) {
  const before = [...back.children].filter((other) => other !== node && other !== decor) as HTMLImageElement[];
  back.append(node);
  const gone = () => {
    for (const other of before) {
      other.remove();
      URL.revokeObjectURL(other.src);
    }
  };
  if (!moving() || calm) return gone();
  node.animate([{ opacity: 0 }, {}], { duration: 1400, easing: "ease-in-out" }).finished.then(gone, gone);
}

let at = Math.floor(Math.random() * 1000);
let changing: ReturnType<typeof setTimeout> | undefined;
async function picture() {
  clearTimeout(changing);
  if (song || leaving) return;
  const found = await image(await invoke<ArrayBuffer>("saver_picture", { at: at++ }).catch(() => null));
  if (found && !song) cover(found);
  // Without a folder, the wallpaper is always the same.
  if (state.config.widgets.photos) changing = setTimeout(picture, PICTURE);
}

/** The mean colour of the cover, light enough to be seen. */
function vivid(canvas: HTMLCanvasElement) {
  const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
  const sum = [0, 0, 0];
  for (let index = 0; index < data.length; index += 4) for (let part = 0; part < 3; part++) sum[part] += data[index + part];
  const [red, green, blue] = sum.map((part) => Math.round(part / (data.length / 4)));
  return `oklch(from rgb(${red} ${green} ${blue}) 0.82 max(c, 0.07) h)`;
}

/* ---------- What plays ---------- */

/** Side of the cover: the title is under it, the lyrics beside it. */
const side = () => Math.round(innerWidth > innerHeight ? Math.min(innerHeight * 0.76, innerWidth * 0.56) : Math.min(innerWidth, innerHeight * 0.56));

/** Where the song is. The line goes on by itself until the next look. */
function along() {
  if (!song) return;
  const { position, duration, playing } = song;
  element("along").hidden = element("times").hidden = !duration;
  if (!duration) return;
  const line = element("along").firstElementChild as HTMLElement;
  const next = Math.min(1, (position + (playing && !calm ? LOOK : 0)) / duration);
  // Another place of the song: it goes there at once.
  const far = Math.abs(next - Number(line.dataset.at ?? 0)) * duration > 3 * LOOK;
  line.style.transition = far || calm ? "none" : "";
  line.dataset.at = String(next);
  line.style.scale = `${next} 1`;
  element("passed").textContent = clock(position);
  element("rest").textContent = `−${clock(Math.max(0, duration - position))}`;
}

async function dress(media: Playing) {
  const wanted = track;
  const read = (cover: boolean) => invoke<ArrayBuffer>("media_picture", { source: media.source, icon: media.icon, cover }).catch(() => null);
  const [front, icon] = await Promise.all([read(true).then(image), read(false).then(image)]);
  if (wanted !== track) return;
  if (art[0].src) URL.revokeObjectURL(art[0].src);
  for (const one of art) {
    if (front) one.src = front.src;
    else one.removeAttribute("src");
  }
  root.classList.toggle("has-art", !!front);
  // It comes into its own colours.
  if (front && moving() && !calm) element("art").animate([{ opacity: 0 }, {}], { duration: 900, easing: "ease-out" });
  element("player-icon").style.backgroundImage = icon ? `url("${icon.src}")` : "";
  element("player-icon").hidden = !icon;
  if (front) {
    melt(decor, front, innerWidth, innerHeight, side());
    root.style.setProperty("--tint", vivid(decor));
  } else {
    decor.getContext("2d")!.clearRect(0, 0, decor.width, decor.height);
    root.style.removeProperty("--tint");
  }
  // The colours of the cover take the place of the picture.
  for (const other of back.querySelectorAll("img")) other.remove();
}

function sing(on: boolean) {
  root.classList.toggle("sings", on);
  element("sung").hidden = !on;
  if (on && song) {
    pane.follow(song.position, song.playing);
    pane.again();
  }
}

async function lyrics() {
  pane.stop();
  sing(false);
  if (!singing || !song || !state.config.launcher.lyrics) return;
  const wanted = track;
  const { title, artist, duration } = song;
  const found = await invoke<Lyrics | null>("media_lyrics", { title, artist, duration }).catch(() => null);
  if (!found || wanted !== track || !singing) return;
  pane.show(found);
  sing(true);
}

async function listenTo() {
  const media = await invoke<Playing | null>("media_now").catch(() => song);
  const heard = !!media && media.playing;
  if (heard) since = performance.now();
  // Paused, it leaves the hour alone.
  const next = heard || (media && song && performance.now() - since < BETWEEN) ? media : null;
  const key = next ? [next.source, next.title, next.artist].join("\n") : "";
  const other = key !== track;
  song = next;
  root.classList.toggle("has-song", !!song);
  element("song").hidden = !song;
  if (other) {
    track = key;
    if (song) {
      element("title").textContent = song.title || song.app;
      element("artist").textContent = song.artist;
      element("player").textContent = song.app;
      await dress(song);
      lyrics();
    } else {
      pane.stop();
      sing(false);
      root.style.removeProperty("--tint");
      picture();
    }
  } else if (song) pane.follow(song.position, song.playing);
  along();
}

/* ---------- It comes, and leaves ---------- */

function grow() {
  if (!moving() || calm) return;
  const [x, y, width, height] = state.from ?? [innerWidth * 0.3, innerHeight * 0.3, innerWidth * 0.4, innerHeight * 0.4];
  const start = `inset(${y}px ${innerWidth - x - width}px ${innerHeight - y - height}px ${x}px round 30px)`;
  root.animate([{ clipPath: start }, { clipPath: "inset(0 0 0 0 round 0px)" }], { duration: 780, easing: "cubic-bezier(0.3, 0.9, 0.25, 1)" });
  element("scene").animate([{ opacity: 0, filter: "blur(14px)", scale: 0.92 }, {}], { duration: 900, delay: 160, easing: curve(), fill: "backwards" });
}

async function leave() {
  if (leaving) return;
  leaving = true;
  if (moving() && !calm) await root.animate([{}, { opacity: 0, filter: "blur(10px)" }], { duration: 260, easing: "ease-in", fill: "forwards" }).finished;
  invoke("saver_close");
}

function watchHand() {
  const start = performance.now();
  let from: [number, number] | null = null;
  addEventListener("pointermove", ({ screenX, screenY }) => {
    if (performance.now() - start < GRACE) return;
    from ??= [screenX, screenY];
    if (Math.hypot(screenX - from[0], screenY - from[1]) > MOVE) leave();
  });
  addEventListener("pointerdown", () => performance.now() - start > GRACE / 2 && leave());
  addEventListener("keydown", (event) => {
    if (["Escape", "Enter", " "].includes(event.key)) {
      event.preventDefault();
      return leave();
    }
    if (event.key.toLowerCase() !== "l" || event.repeat || !song || !state.config.launcher.lyrics) return;
    singing = !singing;
    lyrics();
  });
}

function drift() {
  const part = () => `${Math.round((Math.random() - 0.5) * 28)}px`;
  element("scene").style.translate = `${part()} ${part()}`;
}

async function start() {
  blockReload();
  state = await invoke<State>("saver_state");
  setPlatform(state.os);
  translate(state.language);
  applyAppearance(state.config);
  calm = state.saving;
  root.style.setProperty("--side", `${side()}px`);
  singing = state.lyrics;
  element("sung").append(pane.node);
  hour();
  await listenTo();
  element("leave").textContent = [t("saver.leave"), ...(song && state.config.launcher.lyrics ? [t("saver.lyrics")] : [])].join(" · ");
  if (!song) await picture();
  await invoke("saver_ready");
  grow();
  watchHand();
  setInterval(listenTo, LOOK);
  setInterval(drift, DRIFT);
}

start().catch((error) => {
  console.error(error);
  invoke("saver_close");
});
