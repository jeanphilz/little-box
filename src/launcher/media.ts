// Bar of the home screen for the music or the video being played: its picture,
// its title, the buttons and the position. A click on the picture shows it in
// large, alone on the home screen.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon } from "../color-icons";
import { t } from "../i18n";
import { iconElement } from "../icons";

/** As `Playing` in src-tauri/crates/lb-core/src/media.rs. */
interface Playing {
  source: string;
  icon: string | null;
  app: string;
  title: string;
  artist: string;
  playing: boolean;
  previous: boolean;
  next: boolean;
  toggle: boolean;
  seek: boolean;
  position: number;
  duration: number;
}

const EVERY = 1000;
/** A browser tells the title before the picture, which is then the previous one
 * or none: it is read again a few times. */
const PICTURE_TRIES = 4;

/** 3:07, 1:02:07. */
export function clock(ms: number) {
  const all = Math.floor(ms / 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  const [hours, minutes, seconds] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  return hours ? `${hours}:${two(minutes)}:${two(seconds)}` : `${minutes}:${two(seconds)}`;
}

function control(name: "previous" | "play" | "skip", run: () => void) {
  const node = document.createElement("button");
  node.type = "button";
  node.className = "media-control";
  node.append(iconElement(name));
  node.addEventListener("click", run);
  return node;
}

function name(node: HTMLElement, text: string) {
  node.title = text;
  node.setAttribute("aria-label", text);
}

/** `changed`: the bar appears, or goes away (`null`). `sized`: it becomes large,
 * or small again. */
export function mediaBar(changed: (bar: HTMLElement | null) => void, sized: (large: boolean) => void) {
  let now: Playing | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** A slower answer after `stop` is ignored. */
  let turn = 0;
  let track = "";
  let tries = 0;
  /** Program whose icon is drawn, and this icon. */
  let drawn = "";
  let ownIcon: ArrayBuffer | null = null;
  /** The hand holds the position: the media does not move it. */
  let held = false;

  const bar = document.createElement("div");
  bar.className = "media";
  bar.setAttribute("role", "group");
  const picture = document.createElement("button");
  picture.type = "button";
  picture.className = "media-picture";
  const title = document.createElement("strong");
  const artist = document.createElement("small");
  const time = document.createElement("small");
  time.className = "media-time";
  time.dir = "ltr";
  const line = document.createElement("div");
  line.className = "media-line";
  // The program that plays, with its icon: opens it.
  const origin = document.createElement("button");
  origin.type = "button";
  origin.className = "media-origin";
  const originIcon = document.createElement("span");
  const originName = document.createElement("span");
  origin.append(originIcon, originName);
  line.append(origin, artist, time);
  const range = document.createElement("input");
  range.type = "range";
  range.min = "0";
  range.step = "1000";
  range.dir = "ltr";
  const text = document.createElement("div");
  text.className = "media-text";
  text.append(title, line, range);
  title.dir = artist.dir = "auto";
  const previous = control("previous", () => send("previous"));
  const toggle = control("play", () => send("toggle"));
  toggle.classList.add("is-main");
  const next = control("skip", () => send("next"));
  const controls = document.createElement("div");
  controls.className = "media-controls";
  controls.dir = "ltr";
  controls.append(previous, toggle, next);
  bar.append(picture, text, controls);

  function open() {
    if (!now) return;
    const { source, app, title: name, icon } = now;
    invoke("media_open", { source, app, title: name, icon }).catch((error) => console.error(error));
  }
  origin.addEventListener("click", open);

  const isLarge = () => bar.classList.contains("is-large");

  function namePicture() {
    name(picture, t(isLarge() ? "media.reduce" : "media.enlarge"));
    picture.setAttribute("aria-expanded", String(isLarge()));
  }

  function resize(large: boolean) {
    if (large === isLarge()) return;
    const shown = picture.firstElementChild;
    const before = shown?.getBoundingClientRect();
    bar.classList.toggle("is-large", large);
    namePicture();
    sized(large);
    const after = shown?.getBoundingClientRect();
    const still =
      document.documentElement.dataset.motion === "off" ||
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (still || !shown || !before?.width || !after?.width) return;
    // The cover grows from where it was.
    const [x, y] = [before.left - after.left, before.top - after.top];
    const from = `translate(${x}px, ${y}px) scale(${before.width / after.width}, ${before.height / after.height})`;
    shown.animate([{ transformOrigin: "0 0", transform: from }, { transformOrigin: "0 0", transform: "none" }], {
      duration: 420,
      easing: "cubic-bezier(0.2, 0.9, 0.25, 1.08)",
    });
  }
  picture.addEventListener("click", () => resize(!isLarge()));

  async function send(command: string) {
    if (!now) return;
    if (command === "toggle") {
      // Shown at once; the next reading tells the truth.
      now.playing = !now.playing;
      draw(now);
    }
    await invoke("media_command", { source: now.source, command });
    plan(200);
  }

  const showTime = () => {
    const at = Number(range.value);
    const length = Number(range.max);
    range.style.setProperty("--at", `${length ? (at / length) * 100 : 0}%`);
    time.textContent = length ? `${clock(at)} / ${clock(length)}` : "";
  };
  range.addEventListener("input", () => {
    held = true;
    showTime();
  });
  range.addEventListener("change", async () => {
    if (now) await invoke("media_seek", { source: now.source, position: Number(range.value) });
    held = false;
    plan(300);
  });

  /** Loaded picture. Its address is freed once it is drawn. */
  function image(bytes: ArrayBuffer, className: string) {
    // An SVG file starts with "<"; the page recognises the other formats.
    const type = new Uint8Array(bytes)[0] === 0x3c ? "image/svg+xml" : "";
    const url = URL.createObjectURL(new Blob([bytes], { type }));
    const node = document.createElement("img");
    node.className = className;
    node.alt = "";
    node.src = url;
    return node
      .decode()
      .then(() => node)
      .finally(() => URL.revokeObjectURL(url));
  }

  /** One after the other: the players answer one question at a time. */
  async function readPicture({ source, icon }: Playing) {
    const wanted = track;
    const read = (cover: boolean) => invoke<ArrayBuffer>("media_picture", { source, icon, cover });
    if (drawn !== source) {
      const bytes = await read(false);
      if (wanted !== track) return;
      drawn = source;
      ownIcon = bytes.byteLength ? bytes : null;
      originIcon.replaceChildren(...(ownIcon ? [await image(ownIcon, "app-icon")] : []));
    }
    const cover = await read(true);
    const bytes = cover.byteLength ? cover : ownIcon;
    const node = bytes && (await image(bytes, cover.byteLength ? "is-cover" : "is-icon"));
    if (node && node.naturalWidth === node.naturalHeight) node.classList.add("is-square");
    if (node && wanted === track) picture.replaceChildren(node);
  }

  function draw(media: Playing) {
    title.textContent = media.title || media.app;
    title.title = title.textContent;
    artist.textContent = media.artist;
    originName.textContent = media.app;
    name(origin, t("media.open", media.app));
    namePicture();
    toggle.replaceChildren(iconElement(media.playing ? "pause" : "play"));
    name(toggle, t(media.playing ? "media.pause" : "media.play"));
    name(previous, t("media.previous"));
    name(next, t("media.next"));
    name(range, t("media.position"));
    bar.setAttribute("aria-label", t("media.title"));
    toggle.disabled = !media.toggle;
    previous.hidden = !media.previous;
    next.hidden = !media.next;
    range.hidden = !media.duration;
    range.disabled = !media.seek;
    if (!held) {
      range.max = String(media.duration);
      range.value = String(media.position);
      showTime();
    }
  }

  async function read() {
    const current = turn;
    let media: Playing | null;
    try {
      media = await invoke<Playing | null>("media_now", { last: now?.source ?? null });
    } catch {
      // A player that is slow to answer: what is shown stays.
      media = now;
    }
    if (current !== turn) return;
    const appears = !now !== !media;
    now = media;
    if (media) {
      const key = [media.source, media.title, media.artist].join("\n");
      if (key !== track) {
        track = key;
        tries = 0;
        picture.replaceChildren(colorIcon("music"));
      }
      draw(media);
      if (tries++ < PICTURE_TRIES) readPicture(media).catch(() => {});
    }
    plan(EVERY);
    return appears;
  }

  function plan(after: number) {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (document.hidden) return plan(EVERY);
      if (await read()) {
        if (!now) bar.remove();
        changed(now && bar);
      }
    }, after);
  }

  function stop() {
    turn++;
    clearTimeout(timer);
    held = false;
    now = null;
    track = "";
    bar.classList.remove("is-large");
  }

  return {
    /** The bar, or `null` if nothing plays. Then follows the media. */
    async start() {
      stop();
      await read();
      return now && bar;
    },
    stop,
    /** Back to the bar; `false` if it was not large. */
    reduce() {
      if (!isLarge()) return false;
      resize(false);
      return true;
    },
  };
}
