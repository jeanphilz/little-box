// Small looping scenes at the top of the module pages: they show what the module
// does, in place of a long text. Drawn here rather than recorded as GIFs: they
// follow the language and the theme, and weigh nothing.

import { colorIcon, type ColorIconName } from "../color-icons";
import { t } from "../i18n";
import { iconElement } from "../icons";

/** `wait` ends the scene when it is stopped. `hold` is the same, for the moment
 * that tells the whole story: without animations, the scene stays there. */
interface Clock {
  wait(ms: number): Promise<void>;
  hold(ms: number): Promise<void>;
}
/** Plays once in an empty box; played again and again. */
type Scene = (box: HTMLElement, clock: Clock, round: number) => Promise<void>;

const STOPPED = Symbol("stopped");

function node(className: string, ...children: (Node | string)[]) {
  const box = document.createElement("span");
  box.className = className;
  box.append(...children);
  return box;
}

/** Text that keeps its own writing direction. */
function words(className: string, text = "") {
  const box = node(className, text);
  box.dir = "auto";
  return box;
}

const key = (name: string) => node("keycap", name);
const caret = () => document.createElement("i");

async function type(box: HTMLElement, text: string, { wait }: Clock, pace = 110) {
  for (const letter of text) {
    box.textContent += letter;
    await wait(pace);
  }
}

async function press(cap: HTMLElement, { wait }: Clock, ms = 220) {
  cap.classList.add("is-pressed");
  await wait(ms);
  cap.classList.remove("is-pressed");
}

/** A held letter, its variants, and the one that is chosen. */
const accents: Scene = async (box, clock) => {
  const held = key("e");
  const text = words("demo-text");
  const variants = [..."éèêë"].map((letter) => node("", letter));
  const popup = node("demo-popup", ...variants);
  const field = node("demo-field", text, caret(), popup);
  field.dir = "ltr";
  box.append(held, field);
  await type(text, "caf", clock);
  text.textContent += "e";
  held.classList.add("is-pressed");
  await clock.wait(650);
  popup.classList.add("is-shown");
  await clock.wait(700);
  variants[0].classList.add("is-chosen");
  await clock.hold(700);
  held.classList.remove("is-pressed");
  popup.classList.remove("is-shown");
  text.textContent = "café";
  await clock.wait(1500);
};

/** Keys pressed one after the other, which keep their mark. */
const keytest: Scene = async (box, clock) => {
  const caps = ["Q", "W", "E", "R", "T", "Y"].map(key);
  const row = node("demo-row", ...caps);
  row.dir = "ltr";
  box.append(row);
  await clock.wait(500);
  for (const [index, cap] of caps.entries()) {
    await press(cap, clock);
    cap.classList.add("is-tested");
    // Still: some are tested, one is not.
    if (index === 3) await clock.hold(120);
    else await clock.wait(120);
  }
  await clock.wait(1500);
};

/** One key is pressed, another one answers. */
const remap: Scene = async (box, clock, round) => {
  const [from, to] = [
    ["Caps Lock", "Esc"],
    ["F1", "Ctrl + C"],
  ][round % 2];
  const [pressed, answer] = [key(from), key(to)];
  const row = node("demo-row", pressed, iconElement("next"), answer);
  row.dir = "ltr";
  box.append(row);
  for (let times = 0; times < 2; times++) {
    await clock.wait(700);
    pressed.classList.add("is-pressed");
    await clock.wait(140);
    answer.classList.add("is-pressed");
    await clock.hold(420);
    pressed.classList.remove("is-pressed");
    answer.classList.remove("is-pressed");
  }
  await clock.wait(700);
};

/** A small screen, with the keys at its bottom. */
const keydisplay: Scene = async (box, clock, round) => {
  const shown = node("demo-keys");
  shown.dir = "ltr";
  box.append(node("demo-screen", node("demo-lines"), shown));
  await clock.wait(500);
  const shortcuts = [
    ["Ctrl", "C"],
    ["Ctrl", "V"],
    ["Alt", "Tab"],
  ];
  for (const name of shortcuts[round % shortcuts.length]) {
    shown.append(node("demo-key", name));
    await clock.wait(260);
  }
  await clock.hold(1700);
  shown.classList.add("is-gone");
  await clock.wait(400);
};

const snippets: Scene = async (box, clock, round) => {
  const date = new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: "long" }).format(new Date());
  // The same as the examples that can be added.
  const list = [
    [";mail", t("snippets.ex.mailText")],
    [";sig", t("snippets.ex.signatureText")],
    [";date", date],
  ];
  const [abbreviation, text] = list[round % list.length];
  const line = words("demo-typed");
  box.append(line, caret());
  await type(line, abbreviation, clock, 150);
  await clock.wait(420);
  line.className = "demo-became";
  line.textContent = text;
  await clock.hold(2100);
};

/** The history opens, and an older copy is pasted. */
const clipboard: Scene = async (box, clock) => {
  const row = (icon: ColorIconName, text: string) => node("demo-item", colorIcon(icon), words("", text));
  const mail = "hi@box.app";
  const rows = [row("link", "little-box.app"), row("text", mail), row("color", "#1463F3")];
  const list = node("demo-list", ...rows);
  const text = words("demo-text");
  box.append(list, node("demo-field", text, caret()));
  for (const [index, item] of rows.entries()) {
    await clock.wait(index ? 170 : 400);
    item.classList.add("is-shown");
  }
  await clock.wait(500);
  rows[0].classList.add("is-chosen");
  await clock.wait(500);
  rows[0].classList.remove("is-chosen");
  rows[1].classList.add("is-chosen");
  await clock.wait(550);
  text.textContent = mail;
  text.classList.add("demo-became");
  await clock.hold(1900);
};

/** What is typed, and the first answer. */
const launcher: Scene = async (box, clock, round) => {
  const found: [string, ColorIconName, string][] = [
    ["12 × 8", "calculator", "96"],
    [t("folder.pictures").slice(0, 3).toLowerCase(), "folder", t("folder.pictures")],
    ["fire", "app", "Firefox"],
    ["10 km", "units", "6.21 mi"],
  ];
  const [query, icon, answer] = found[round % found.length];
  const typed = words("demo-text");
  const result = node("demo-item", colorIcon(icon), words("", answer));
  box.append(node("demo-bar", node("demo-query", iconElement("search"), typed, caret()), result));
  await clock.wait(400);
  await type(typed, query, clock, 120);
  await clock.wait(120);
  result.classList.add("is-shown", "is-chosen");
  await clock.hold(1700);
};

/** The disk fills up on the screen, then the largest part goes away. */
const disk: Scene = async (box, clock) => {
  const parts: [string, number][] = [
    [t("disk.media"), 46],
    [t("disk.programs"), 24],
    [t("disk.documents"), 14],
  ];
  const bars = parts.map(() => node(""));
  const label = words("demo-label", t("disk.scanning"));
  box.append(node("demo-disk", node("demo-gauge", ...bars), label));
  await clock.wait(500);
  for (const [index, [, size]] of parts.entries()) {
    bars[index].style.width = `${size}%`;
    await clock.wait(380);
  }
  bars[0].classList.add("is-chosen");
  label.textContent = parts[0][0];
  await clock.hold(1300);
  bars[0].style.width = "8%";
  label.textContent = t("disk.trash");
  await clock.wait(1700);
};

/** An application is paused: part of its memory comes back. */
const memory: Scene = async (box, clock) => {
  const row = (icon: ColorIconName, size: number) => {
    const bar = node("");
    bar.style.width = `${size}%`;
    const state = node("demo-state", iconElement("pause"));
    return { bar, state, line: node("demo-app", colorIcon(icon), node("demo-gauge", bar), state) };
  };
  const [heavy, light] = [row("video", 78), row("music", 34)];
  box.append(node("demo-apps", heavy.line, light.line));
  await clock.wait(1000);
  heavy.state.classList.add("is-chosen");
  await clock.wait(250);
  heavy.line.classList.add("is-paused");
  heavy.bar.style.width = "36%";
  await clock.hold(1900);
  heavy.state.classList.remove("is-chosen");
  heavy.line.classList.remove("is-paused");
  heavy.bar.style.width = "78%";
  await clock.wait(900);
};

/** The screen falls asleep; with the cup, it stays on. */
const hotcoffee: Scene = async (box, clock) => {
  const screen = node("demo-screen", node("demo-lines"), node("demo-moon", iconElement("moon")));
  const cup = node("demo-cup", colorIcon("hotcoffee"));
  box.append(screen, cup);
  await clock.wait(900);
  screen.classList.add("is-asleep");
  await clock.wait(1300);
  cup.classList.add("is-on");
  await clock.wait(250);
  screen.classList.remove("is-asleep");
  await clock.hold(2600);
};

/** The pointer goes over a few colours; the plate next to it takes them. */
const colorpicker: Scene = async (box, clock) => {
  const colors = ["#ff8800", "#1463f3", "#22a06b", "#c026d3"];
  const swatches = colors.map((color) => {
    const swatch = node("demo-swatch");
    swatch.style.background = color;
    return swatch;
  });
  const name = words("");
  const plate = node("demo-plate", name);
  box.append(node("demo-swatches", ...swatches), plate);
  await clock.wait(500);
  for (const index of [0, 2, 3, 1]) {
    for (const swatch of swatches) swatch.classList.toggle("is-pointed", swatch === swatches[index]);
    plate.style.background = colors[index];
    name.textContent = colors[index];
    plate.classList.add("is-shown");
    await clock.wait(650);
  }
  name.textContent = `✓ ${colors[1]}`;
  await clock.hold(1800);
};

const widgets: Scene = async (box, { wait, hold }) => {
  const time = new Intl.DateTimeFormat(document.documentElement.lang, { hour: "2-digit", minute: "2-digit", hour12: false });
  const tiles = [node("", time.format(new Date())), node("", "19°"), node("", colorIcon("music"))];
  box.append(node("demo-tiles", ...tiles));
  await wait(200);
  for (const tile of tiles) {
    tile.classList.add("is-in");
    await wait(260);
  }
  await hold(2600);
  for (const tile of tiles) tile.classList.remove("is-in");
  await wait(400);
};

const capsule: Scene = async (box, { wait, hold }, round) => {
  const [icon, text]: [ColorIconName, string] = [
    ["bluetooth", t("capsule.deviceOn")] as [ColorIconName, string],
    ["time", `${t("widgets.timer")} 4:59`] as [ColorIconName, string],
    ["wifi", t("capsule.online")] as [ColorIconName, string],
  ][round % 3];
  const pill = node("demo-pill", colorIcon(icon), words("", text));
  box.append(pill);
  await wait(250);
  pill.classList.add("is-in");
  await hold(1900);
  pill.classList.remove("is-in");
  await wait(500);
};

const player: Scene = async (box, { wait, hold }) => {
  const passed = node("demo-passed");
  box.append(node("demo-player", colorIcon("music"), words("", "Evening Light"), iconElement("pause"), passed));
  await wait(200);
  for (let part = 1; part <= 4; part++) {
    passed.style.width = `${part * 25}%`;
    await hold(900);
  }
};

const SCENES: Record<string, Scene> = {
  widgets,
  capsule,
  player,
  accents,
  keytest,
  remap,
  keydisplay,
  snippets,
  clipboard,
  launcher,
  disk,
  memory,
  hotcoffee,
  colorpicker,
};

/** Plays `scene` in `box` while it is on screen. `update` looks again at whether it
 * should run; `end` stops it for good. */
function run(box: HTMLElement, scene: Scene): { update: () => void; end: () => void } {
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  /** Changes at each start and stop: an older loop ends by itself. */
  let turn = 0;
  let running = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let cancelWait: (() => void) | undefined;

  function stop() {
    if (!running && timer === undefined) {
      box.classList.add("is-paused");
      return;
    }
    running = false;
    turn++;
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
    const cancel = cancelWait;
    cancelWait = undefined;
    cancel?.();
    box.classList.add("is-paused");
  }

  async function play() {
    stop();
    running = true;
    box.classList.remove("is-paused");
    const current = ++turn;
    const pause = (ms: number) =>
      new Promise<void>((resolve, reject) => {
        if (current !== turn) {
          reject(STOPPED);
          return;
        }
        cancelWait = () => reject(STOPPED);
        timer = setTimeout(() => {
          timer = undefined;
          cancelWait = undefined;
          if (current !== turn) reject(STOPPED);
          else resolve();
        }, ms);
      });
    const holdStill = () =>
      new Promise<void>((_resolve, reject) => {
        if (current !== turn) {
          reject(STOPPED);
          return;
        }
        cancelWait = () => reject(STOPPED);
      });
    const clock: Clock = still.matches
      ? { wait: async () => {}, hold: holdStill }
      : { wait: pause, hold: pause };
    try {
      for (let round = 0; ; round++) {
        box.replaceChildren();
        await scene(box, clock, round);
      }
    } catch (error) {
      if (error !== STOPPED) throw error;
    }
  }

  // Nothing runs on another page, offscreen, or while the window is hidden.
  let intersecting = false;
  const shouldPlay = () => intersecting && !document.hidden && box.closest("[hidden]") === null;
  const update = () => {
    if (shouldPlay()) {
      if (!running) void play();
    } else {
      stop();
    }
  };
  box.classList.add("is-paused");
  const observer = new IntersectionObserver(([entry]) => {
    if (!entry || intersecting === entry.isIntersecting) return;
    intersecting = entry.isIntersecting;
    update();
  });
  observer.observe(box);
  document.addEventListener("visibilitychange", update);
  window.addEventListener("pagehide", stop);
  window.addEventListener("pageshow", update);
  const restart = () => {
    if (shouldPlay()) void play();
    else stop();
  };
  still.addEventListener("change", restart);
  const end = () => {
    observer.disconnect();
    document.removeEventListener("visibilitychange", update);
    window.removeEventListener("pagehide", stop);
    window.removeEventListener("pageshow", update);
    still.removeEventListener("change", restart);
    stop();
  };
  return { update, end };
}

/** Plays the scene named by `data-demo`; returns what stops it for good. */
export function playDemo(box: HTMLElement) {
  const scene = box.dataset.demo ? SCENES[box.dataset.demo] : undefined;
  return scene ? run(box, scene).end : () => {};
}

const syncers: (() => void)[] = [];

/** Re-evaluates which demo box should run after page visibility changes. */
export function syncDemos() {
  for (const sync of syncers) sync();
}

export function initDemos() {
  syncers.length = 0;
  for (const box of document.querySelectorAll<HTMLElement>("[data-demo]")) {
    const name = box.dataset.demo;
    const scene = name ? SCENES[name] : undefined;
    if (scene) syncers.push(run(box, scene).update);
  }
}
