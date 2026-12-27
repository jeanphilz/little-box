// Bar of the home screen for the music or the video being played: its picture,
// its title, the buttons and the position. A click on the picture shows it in
// large, alone: the cover melts into its own blur, under the controls, with the
// volume and the lyrics.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon } from "../color-icons";
import { t, type Key } from "../i18n";
import { iconElement, type IconName } from "../icons";
import { curve, moving } from "../motion";
import { paint } from "./art";
import { lyricsPane, type Lyrics } from "./lyrics";

/** As `Playing` in src-tauri/crates/lb-core/src/media.rs. */
export interface Playing {
  source: string;
  icon: string | null;
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  previous: boolean;
  next: boolean;
  toggle: boolean;
  seek: boolean;
  shuffle: boolean | null;
  repeat: "off" | "all" | "one" | null;
  position: number;
  duration: number;
}

const EVERY = 1000;
/** A browser tells the title before the picture, which is then the previous one
 * or none: it is read again a few times. */
const PICTURE_TRIES = 4;
/** Time to read that a title has no lyrics. */
const NOTE = 2600;
/** One notch of the wheel on the position. */
const NOTCH = 5_000;
/** A player takes a moment to tell its new position: until then, the old one is
 * not shown again. */
const SETTLE = 2_500;
/** Height of the large view, without and with the lyrics, and side of its cover:
 * the same values as in launcher.css. */
const LARGE = { height: 380, cover: 392 };
const SUNG = { height: 480, cover: 300 };
const WIDTH = 640;

/** 3:07, 1:02:07. */
export function clock(ms: number) {
  const all = Math.floor(ms / 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  const [hours, minutes, seconds] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  return hours ? `${hours}:${two(minutes)}:${two(seconds)}` : `${minutes}:${two(seconds)}`;
}

function button(className: string, icon: IconName, run: () => void) {
  const node = document.createElement("button");
  node.type = "button";
  node.className = className;
  node.append(iconElement(icon));
  node.addEventListener("click", run);
  return node;
}

function part(tag: "div" | "span" | "small" | "strong", className: string, ...children: Node[]) {
  const node = document.createElement(tag);
  node.className = className;
  node.append(...children);
  return node;
}

function slider(className: string, max: number, step: number) {
  const node = document.createElement("input");
  node.type = "range";
  node.className = className;
  node.min = "0";
  node.max = String(max);
  node.step = String(step);
  node.dir = "ltr";
  return node;
}

function name(node: HTMLElement, key: Key, value = "") {
  const text = t(key, value);
  node.title = text;
  node.setAttribute("aria-label", text);
}

/** `changed`: the bar appears, or goes away (`null`). `sized`: it becomes large,
 * or small again. */
export function mediaBar(changed: (bar: HTMLElement | null) => void, sized: (large: boolean) => void) {
  let now: Playing | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let returning: ReturnType<typeof setTimeout> | undefined;
  /** A slower answer after `stop` is ignored. */
  let turn = 0;
  let track = "";
  let tries = 0;
  /** Program whose icon is drawn, and this icon. */
  let drawn = "";
  let ownIcon: ArrayBuffer | null = null;
  /** Picture on screen, to not draw the same one again. */
  let shown = "";
  /** The hand holds the position: the media does not move it. */
  let held = false;
  /** Where the user went, and when. */
  let aimed: { at: number; since: number } | null = null;
  /** The user agreed to send the titles to find the lyrics. */
  let allowed = false;
  /** The lyrics are on screen, and whether the user wants them: they are looked
   * for first, and a title without lyrics leaves the whole place to its cover. */
  let singing = false;
  let wanting = false;
  /** Track whose lyrics are asked for or shown. */
  let sung = "";

  const art = document.createElement("canvas");
  art.className = "media-art";
  art.setAttribute("aria-hidden", "true");
  const picture = document.createElement("button");
  picture.type = "button";
  picture.className = "media-picture";
  picture.addEventListener("click", () => resize(!isLarge()));
  const title = part("strong", "media-title");
  const artist = part("small", "media-artist");
  title.dir = artist.dir = "auto";
  const range = slider("media-range", 0, 1000);
  const elapsed = part("span", "");
  const total = part("span", "media-total");
  const time = part("small", "media-time", elapsed, total);
  const rest = part("small", "media-rest");
  time.dir = rest.dir = "ltr";
  // The program that plays, with its icon: opens it.
  const originIcon = part("span", "");
  const originName = part("span", "");
  const origin = document.createElement("button");
  origin.type = "button";
  origin.className = "media-origin";
  origin.append(originIcon, originName);
  origin.addEventListener("click", open);

  const control = (kind: string, icon: IconName, run: () => void) => button(`media-control is-${kind}`, icon, run);
  const shuffle = control("shuffle", "shuffle", () => send("shuffle"));
  const previous = control("previous", "previous", () => send("previous"));
  const toggle = control("main", "play", () => send("toggle"));
  const next = control("next", "skip", () => send("next"));
  const repeat = control("repeat", "repeat", () => send("repeat"));
  const words = control("words", "lyrics", () => {
    wanting = !wanting;
    readLyrics();
  });
  const controls = part("div", "media-controls", shuffle, previous, toggle, next, repeat, words);
  controls.dir = "ltr";

  const level = slider("media-level", 100, 1);
  const quiet = button("media-control is-quiet", "quiet", () => loudness(0));
  const loud = button("media-control is-loud", "loud", () => loudness(100));
  const volume = part("div", "media-volume", quiet, level, loud);
  volume.dir = "ltr";
  volume.hidden = true;

  const info = part("div", "media-info", title, artist, range, time, origin, rest, controls, volume);
  const pane = lyricsPane((ms) => goTo(ms));
  const note = part("span", "media-note");
  note.setAttribute("role", "status");
  let telling: ReturnType<typeof setTimeout> | undefined;
  const bar = part("div", "media", art, picture, info, pane.node, note);
  bar.setAttribute("role", "group");

  const isLarge = () => bar.classList.contains("is-large");

  function open() {
    if (!now) return;
    const { source, app, title: name, icon } = now;
    invoke("media_open", { source, app, title: name, icon }).catch((error) => console.error(error));
  }

  function namePicture() {
    name(picture, isLarge() ? "media.reduce" : "media.enlarge");
    picture.setAttribute("aria-expanded", String(isLarge()));
  }

  /** The background follows the place of the cover. */
  function paintArt() {
    const cover = picture.querySelector<HTMLImageElement>("img.is-cover:last-child");
    bar.classList.toggle("has-art", !!cover);
    if (!cover) return;
    const { height, cover: size } = singing ? SUNG : LARGE;
    if (isLarge()) paint(art, cover, WIDTH, height, size);
    else paint(art, cover, 604, 68, 220);
  }

  /** Changes the shape; the cover and its background go there from where they
   * were. */
  function reshape(change: () => void) {
    const cover = picture.lastElementChild;
    const parts = [cover, art].filter((node) => node !== null);
    // The large background has the corners of the launcher, which cuts it.
    const corner = (node: Element) =>
      parseFloat(getComputedStyle(node === art && isLarge() && bar.parentElement ? bar.parentElement : node).borderTopLeftRadius) || 0;
    const before = parts.map((node) => ({ rect: node.getBoundingClientRect(), radius: corner(node) }));
    change();
    bar.classList.toggle("is-returning", !isLarge() && moving());
    namePicture();
    paintArt();
    sized(isLarge());
    if (!moving()) return;
    const easing = curve();
    parts.forEach((node, index) => {
      const { rect: from, radius } = before[index];
      const to = node.getBoundingClientRect();
      if (!from.width || !to.width) return;
      const [across, down] = [from.width / to.width, from.height / to.height];
      const transform = `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${across}, ${down})`;
      // Not stretched with the rest.
      const borderRadius = `${radius / across}px / ${radius / down}px`;
      node.animate([{ transformOrigin: "0 0", transform, borderRadius }, { transformOrigin: "0 0", transform: "none", borderRadius: `${corner(node)}px` }], { duration: 520, easing });
    });
    // Once the home screen has unfolded (`FOLDING` in view.ts).
    clearTimeout(returning);
    returning = setTimeout(() => bar.classList.remove("is-returning"), 750);
  }

  function resize(large: boolean) {
    if (large === isLarge()) return;
    wanting = singing = false;
    reshape(() => {
      bar.classList.toggle("is-large", large);
      bar.classList.remove("is-singing");
    });
    if (large) readVolume();
    readLyrics();
  }

  /** Gives the lyrics their place, or gives it back to the cover. */
  function stage(on: boolean) {
    if (on === singing) return;
    singing = on;
    reshape(() => bar.classList.toggle("is-singing", on));
  }

  /** A few words over the cover, that go away by themselves. */
  function tell(text: string) {
    clearTimeout(telling);
    note.textContent = text;
    note.classList.add("is-shown");
    telling = setTimeout(() => note.classList.remove("is-shown"), NOTE);
  }

  /** The button turns while the lyrics are looked for: the cover only leaves its
   * place once there are some. */
  function searching(on: boolean) {
    words.toggleAttribute("aria-busy", on);
    if (on) words.setAttribute("aria-busy", "true");
    words.setAttribute("aria-pressed", String(wanting));
  }

  /** Asks once per track, and only when the lyrics are wanted. */
  async function readLyrics() {
    searching(false);
    if (!now || !wanting) {
      sung = "";
      stage(false);
      return pane.stop();
    }
    if (!allowed) {
      const agree = document.createElement("button");
      agree.type = "button";
      agree.className = "media-agree";
      agree.textContent = t("media.lyricsAllow");
      agree.addEventListener("click", async () => {
        await invoke("media_lyrics_on", { on: true });
        allowed = true;
        readLyrics();
      });
      stage(true);
      return pane.say(t("media.lyricsAsk"), agree);
    }
    if (sung === track) return;
    const wanted = track;
    sung = track;
    searching(true);
    const { title, artist, duration } = now;
    let found: Lyrics | null = null;
    let missing: Key = "media.lyricsNone";
    try {
      found = await invoke<Lyrics | null>("media_lyrics", { title, artist, duration });
    } catch {
      missing = "media.lyricsFailed";
    }
    if (sung !== wanted) return;
    if (!found) {
      wanting = false;
      readLyrics();
      return tell(t(missing));
    }
    searching(false);
    stage(true);
    pane.show(found);
    if (now) pane.follow(Number(range.value), now.playing);
  }

  function showLevel() {
    level.style.setProperty("--at", `${level.value}%`);
  }

  async function readVolume() {
    if (!now) return;
    const { source, app } = now;
    const heard = await invoke<number | null>("media_volume", { source, program: app, level: null }).catch(() => null);
    volume.hidden = heard === null;
    if (heard === null || held) return;
    level.value = String(Math.round(heard * 100));
    showLevel();
  }

  /** The last value asked for while the previous one was being set. */
  let asked: number | null = null;
  let setting = false;
  async function loudness(percent: number) {
    level.value = String(percent);
    showLevel();
    asked = percent;
    if (setting) return;
    setting = true;
    while (asked !== null && now) {
      const wanted: number = asked / 100;
      asked = null;
      await invoke("media_volume", { source: now.source, program: now.app, level: wanted }).catch(() => {});
    }
    setting = false;
  }
  level.addEventListener("input", () => loudness(Number(level.value)));

  async function send(command: string) {
    if (!now) return;
    // Shown at once; the next reading tells the truth.
    if (command === "toggle") now.playing = !now.playing;
    if (command === "shuffle") now.shuffle = !now.shuffle;
    if (command === "repeat") now.repeat = ({ off: "all", all: "one", one: "off" } as const)[now.repeat ?? "off"];
    now.position = Number(range.value);
    draw(now);
    await invoke("media_command", { source: now.source, command });
    plan(200);
  }

  async function goTo(ms: number) {
    if (!now?.seek) return;
    range.value = String(ms);
    showTime();
    pane.follow(ms, now.playing);
    held = false;
    aimed = { at: ms, since: performance.now() };
    await invoke("media_seek", { source: now.source, position: ms }).catch(() => (aimed = null));
    plan(300);
  }

  /** Position to show: the one the user went to, until the player is there. */
  function position(media: Playing) {
    if (!aimed) return media.position;
    const gone = performance.now() - aimed.since;
    const expected = Math.min(media.duration, aimed.at + (media.playing ? gone : 0));
    if (gone > SETTLE || Math.abs(media.position - expected) < 1500) {
      aimed = null;
      return media.position;
    }
    return expected;
  }

  const showTime = () => {
    const at = Number(range.value);
    const length = Number(range.max);
    range.style.setProperty("--at", `${length ? (at / length) * 100 : 0}%`);
    elapsed.textContent = length ? clock(at) : "";
    total.textContent = length ? ` / ${clock(length)}` : "";
    rest.textContent = length ? `−${clock(length - at)}` : "";
  };
  range.addEventListener("input", () => {
    held = true;
    showTime();
  });
  range.addEventListener("change", () => goTo(Number(range.value)));
  // Let go where it was taken: there is no change.
  range.addEventListener("pointerup", () => setTimeout(() => (held = false)));
  range.addEventListener("pointercancel", () => (held = false));
  let turning: ReturnType<typeof setTimeout> | undefined;
  range.addEventListener(
    "wheel",
    (event) => {
      if (!now?.seek || !event.deltaY) return;
      event.preventDefault();
      held = true;
      range.value = String(Number(range.value) - Math.sign(event.deltaY) * NOTCH);
      showTime();
      // One question for the whole turn of the wheel.
      clearTimeout(turning);
      turning = setTimeout(() => goTo(Number(range.value)), 180);
    },
    { passive: false },
  );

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

  function showPicture(node: Element) {
    picture.replaceChildren(node);
    paintArt();
    if (!moving()) return;
    node.animate([{ opacity: 0, transform: "scale(0.94)" }, {}], { duration: 420, easing: curve() });
    art.animate([{ opacity: 0.35 }, {}], { duration: 420, easing: "ease-out" });
  }

  /** One after the other: the players answer one question at a time. */
  async function readPicture({ source, icon }: Playing, last: boolean) {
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
    if (wanted !== track) return;
    // The cover of the previous title stays until the one of this title comes.
    if (!cover.byteLength && !last && shown) return;
    const bytes = cover.byteLength ? cover : ownIcon;
    const key = bytes ? `${cover.byteLength}:${source}:${new Uint8Array(bytes).reduce((sum, byte) => (sum * 31 + byte) | 0, 7)}` : "none";
    if (key === shown) return;
    const node = bytes ? await image(bytes, cover.byteLength ? "is-cover" : "is-icon") : colorIcon("music");
    if (wanted !== track) return;
    shown = key;
    showPicture(node);
  }

  function draw(media: Playing) {
    title.textContent = media.title || media.app;
    title.title = title.textContent;
    artist.textContent = media.artist;
    artist.title = [media.artist, media.album].filter(Boolean).join(" · ");
    originName.textContent = media.app;
    name(origin, "media.open", media.app);
    namePicture();
    toggle.replaceChildren(iconElement(media.playing ? "pause" : "play"));
    repeat.replaceChildren(iconElement(media.repeat === "one" ? "repeatOne" : "repeat"));
    name(toggle, media.playing ? "media.pause" : "media.play");
    name(previous, "media.previous");
    name(next, "media.next");
    name(shuffle, "media.shuffle");
    name(repeat, media.repeat === "one" ? "media.repeatOne" : "media.repeat");
    name(words, "media.lyrics");
    name(range, "media.position");
    name(level, "media.volume", media.app);
    name(quiet, "media.mute");
    name(loud, "media.loudest");
    bar.setAttribute("aria-label", t("media.title"));
    shuffle.setAttribute("aria-pressed", String(!!media.shuffle));
    repeat.setAttribute("aria-pressed", String(media.repeat === "all" || media.repeat === "one"));
    toggle.disabled = !media.toggle;
    previous.disabled = !media.previous;
    next.disabled = !media.next;
    shuffle.hidden = media.shuffle === null;
    repeat.hidden = media.repeat === null;
    bar.classList.toggle("is-endless", !media.duration);
    range.disabled = !media.seek;
    if (!held) {
      range.max = String(media.duration);
      const at = position(media);
      range.value = String(at);
      showTime();
      pane.follow(at, media.playing);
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
        aimed = null;
        tries = 0;
        if (!shown) showPicture(colorIcon("music"));
        if (isLarge()) {
          readLyrics();
          readVolume();
        }
      }
      draw(media);
      if (tries++ < PICTURE_TRIES) readPicture(media, tries >= PICTURE_TRIES).catch(() => {});
    }
    plan(EVERY);
    return appears;
  }

  function plan(after: number) {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (document.hidden) return plan(EVERY);
      if (await read()) {
        if (!now) {
          stop();
          plan(EVERY);
        }
        changed(now && bar);
      }
    }, after);
  }

  function stop() {
    turn++;
    clearTimeout(timer);
    held = false;
    aimed = null;
    now = null;
    track = sung = shown = "";
    singing = wanting = false;
    pane.stop();
    volume.hidden = true;
    note.classList.remove("is-shown");
    bar.classList.remove("is-large", "is-singing", "is-returning");
  }

  return {
    /** The bar, or `null` if nothing plays. Then follows the media. */
    async start(lyrics: boolean) {
      stop();
      allowed = lyrics;
      await read();
      return now && bar;
    },
    stop,
    /** Height of the large view; 0 if it is not shown. */
    get height() {
      if (!isLarge()) return 0;
      return singing ? SUNG.height : LARGE.height;
    },
    toggle: () => send("toggle"),
    /** Back to the bar; `false` if it was not large. */
    reduce() {
      if (!isLarge()) return false;
      resize(false);
      return true;
    },
  };
}
