// The launcher bar: field, results, animations. What it can find is in
// plugins.ts and, for what needs the system, in src-tauri/src/tools.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { cursorPosition } from "@tauri-apps/api/window";

import { colorIcon, type ColorIconName } from "../color-icons";
import { copyTime } from "../copy-time";
import { t, type Key } from "../i18n";
import { engineLogo, fileIcon, iconElement } from "../icons";
import { fade, moving, spring } from "../motion";
import { engineInfo } from "../search-engines";
import { applyAppearance, element } from "../state";
import { showAppIcon } from "./app-icons";
import { home as homeScreen } from "./home";
import { drawNotice, type Notice } from "./notice";
import { moduleOf, NATIVE, parse, suggest, together, type Action, type Context, type Scope, type Suggestion } from "./plugins";

interface Entry {
  kind: "app" | "folder" | "file";
  name: string;
  path: string;
  score: number;
}

interface Found {
  id: number;
  title: string;
  detail: string;
  score: number;
}

interface Clip {
  id: number;
  title: string;
  copied_at: number;
  file: string;
  image: [number, number] | null;
  score: number;
}

interface Results {
  calculation: string | null;
  entries: Entry[];
  windows: { id: number; title: string; path: string; app: string | null; score: number }[];
  clips: Clip[];
  snippets: Found[];
  indexing: boolean;
}

const NOTHING: Results = { calculation: null, entries: [], windows: [], clips: [], snippets: [], indexing: false };

/** Same values as in popup.css and tools.rs. */
const BAR = 64;
const ROW = 50;
const FOOT = 38;
const MAX_ROWS = 7;
const MARGIN = 40;
const TALLEST = 500;
/** Longest entrance of launcher.css, in milliseconds. */
const FOLDING = 700;
/** Move of the pointer that opens the home screen, in pixels of the screen: a
 * hand that only leaves the mouse does less. */
const MOVE = 24;
/** Rest after the last letter before the whole computer is searched. */
const PAUSE = 120;
/** Time that the bar takes to say what has changed. */
const SAID = 1500;

/** Row shown when nothing is found. */
const NOWHERE = "nowhere";

function span(className: string, content = "") {
  const node = document.createElement("span");
  node.className = className;
  node.textContent = content;
  // Names of files and of windows keep their own writing direction.
  node.dir = "auto";
  return node;
}

/** Copied images already read: they never change. */
const pictures = new Map<number, Promise<string>>();

function picture(id: number) {
  let url = pictures.get(id);
  if (!url) {
    url = invoke<ArrayBuffer>("clip_image", { id }).then((png) => URL.createObjectURL(new Blob([png], { type: "image/png" })));
    pictures.set(id, url);
  }
  return url;
}

function badge(suggestion: Suggestion, engine: string) {
  const box = span("badge");
  if (suggestion.swatch) {
    const swatch = span("color-swatch");
    swatch.style.background = suggestion.swatch;
    box.append(swatch);
  } else if (suggestion.sign) {
    box.append(span("sign", suggestion.sign));
  } else if (suggestion.plugin === "web" && !suggestion.key.startsWith("help:")) {
    box.append(engineLogo(engine));
  } else {
    box.append(colorIcon(suggestion.icon));
  }
  if (suggestion.app) {
    showAppIcon(box, suggestion.app);
  }
  if (suggestion.clip !== undefined) {
    picture(suggestion.clip).then(
      (url) => {
        const image = document.createElement("img");
        image.className = "clip-shot";
        image.alt = "";
        image.src = url;
        box.replaceChildren(image);
      },
      (error) => console.error(error),
    );
  }
  return box;
}

const KIND: Partial<Record<Suggestion["icon"], Key>> = { app: "kind.app", folder: "kind.folder", trash: "kind.folder", window: "kind.window" };

/** What Enter, and Shift+Enter, do to the selected row. */
export const HINTS: Record<Action["do"], Key> = {
  copy: "launcher.keys.copy",
  paste: "launcher.keys.paste",
  clip: "launcher.keys.insert",
  snippet: "launcher.keys.insert",
  open: "launcher.keys.open",
  fill: "launcher.keys.fill",
  window: "launcher.keys.window",
  address: "launcher.keys.run",
  link: "launcher.keys.search",
  session: "launcher.keys.run",
  pick: "launcher.keys.run",
  page: "launcher.keys.run",
  module: "launcher.keys.run",
  music: "launcher.keys.run",
  sound: "launcher.keys.run",
  radio: "launcher.keys.run",
  web: "launcher.keys.search",
  none: "launcher.hint",
};

/** File or program that a result can show in its folder; empty without one. */
export function place({ action, app }: Suggestion) {
  const path = action.do === "open" ? action.path : action.do === "window" ? (app ?? "") : "";
  // Applications of the Microsoft Store have no folder to show.
  return /^([a-z]:\\|\\\\|\/)/i.test(path) ? path : "";
}

function hintOf(row: Suggestion): Key {
  return row.action.do === "window" && place(row) ? "launcher.keys.windowFolder" : HINTS[row.action.do];
}

function fromSystem(results: Results, scope: Scope, query: string): Suggestion[] {
  const rows: Suggestion[] = results.entries.map(({ kind, name, path, score }) => ({
    key: path,
    plugin: "files",
    icon: kind === "file" ? (fileIcon(name) as ColorIconName) : kind,
    app: kind === "app" ? path : undefined,
    group: kind === "app" ? path : undefined,
    title: name,
    // The address of a Microsoft Store application says nothing.
    detail: path.startsWith("shell:") ? "" : path,
    score,
    action: { do: "open", path },
  }));
  for (const { id, title, path, app: owner, score } of results.windows) {
    // Already open: just before the application itself.
    const app = path || undefined;
    const detail = path.split("\\").pop() ?? "";
    rows.push({ key: `window:${id}`, plugin: "windows", icon: "window", app, group: owner ?? app, title, detail, score: score + 510, action: { do: "window", id } });
  }
  for (const { id, title, detail, score } of results.snippets) {
    rows.push({ key: `snippet:${id}`, plugin: "snippets", icon: "snippets", title, detail, score: score + 40, action: { do: "snippet", id } });
  }
  results.clips.forEach(({ id, title, copied_at: at, file, image, score }, index) => {
    // In its own scope, the history stays in its order.
    const rank = scope ? -index : score - 300;
    rows.push({
      key: `clip:${id}`,
      plugin: "clipboard",
      icon: image ? "image" : file ? (fileIcon(file) as ColorIconName) : "clipboard",
      clip: image ? id : undefined,
      title: image ? t("clipboard.image", image.join(" × ")) : title,
      detail: at ? copyTime(at) : t("clipboard.title"),
      score: rank,
      action: { do: "clip", id },
    });
  });
  if (results.calculation !== null) {
    const text = results.calculation;
    rows.push({ key: "calculation", plugin: "calculator", icon: "calculator", title: text, detail: query, score: 6000, action: { do: "copy", text } });
  }
  return rows;
}

/** `enter`: plays the opening of the window. */
export async function launcher(start: Context, load: () => Promise<Context>, enter: (section: HTMLElement) => void) {
  let context = start;
  const section = element("launcher");
  const query = element<HTMLInputElement>("query");
  const list = element("found");
  const pill = element("pill");
  const scopeTag = element("scope");
  const hint = element("launcher-hint");
  const notice = element("notice");
  const wipe = element<HTMLButtonElement>("wipe");
  const back = element<HTMLButtonElement>("return");
  const options = new URLSearchParams(location.search);
  /** Transparent margin around the bar: Windows only. */
  const glass = options.has("glass");

  let rows: Suggestion[] = [];
  /** Lines on screen, by key: kept from one search to the next. */
  let lines = new Map<string, HTMLElement>();
  let selected = 0;
  let sequence = 0;
  /** Action waiting for a second Enter. */
  let armed = "";
  /** End of the animation of the bar that unfolds or folds. */
  let folding: ReturnType<typeof setTimeout> | undefined;
  /** The arrows or the pointer chose a row: it stays the selected one. */
  let chosen = false;
  let waiting: ReturnType<typeof setTimeout> | undefined;
  let watching: ReturnType<typeof setInterval> | undefined;
  let saying: ReturnType<typeof setTimeout> | undefined;

  // Results that change while typing pull the bar along, without a stop: the
  // springs keep their speed.
  const tall = spring(
    (height) => section.style.setProperty("--height", `${height}px`),
    () => section.classList.remove("is-moving"),
  );
  const chosenRow = spring((y) => {
    pill.style.transform = `translateY(${y}px)`;
  });

  const box = element("home");
  const home = homeScreen(box, hint, () => fold("home"), (view) => view && depart(box), say, fill);

  /** As if it had been typed. */
  function fill(text: string) {
    query.value = text;
    query.focus();
    buttons();
    search();
  }

  /** What is on screen fades where it is, while the next thing comes. */
  function depart(from: HTMLElement) {
    // Without a margin the window itself changes its size: nothing to show.
    // The large cover changes its shape when it stops: it does not stay either.
    if (!glass || !moving() || !from.offsetHeight || section.classList.contains("is-immersed")) return;
    const at = from.scrollTop;
    const ghost = document.createElement("div");
    ghost.className = `was-${from.id}`;
    ghost.append(...Array.from(from.childNodes).filter((node) => node !== pill));
    section.append(ghost);
    ghost.scrollTop = at;
    fade(ghost);
  }

  function fold(next: "compact" | "home" | "results") {
    const had = section.classList;
    if (next !== "home" && had.contains("is-home")) depart(box);
    if (next !== "results" && !had.contains("is-compact") && !had.contains("is-home")) depart(list);
    section.classList.toggle("is-compact", next === "compact");
    section.classList.toggle("is-home", next === "home");
    if (next !== "home") home.close();
    else pill.hidden = true;
    section.classList.toggle("is-immersed", home.immersed > 0);
    resize();
    section.classList.add("is-folding");
    clearTimeout(folding);
    folding = setTimeout(() => section.classList.remove("is-folding"), FOLDING);
  }

  /** The buttons of the bar, only when they have something to do. */
  function buttons() {
    wipe.hidden = !query.value;
    back.hidden = home.view !== "apps" && !home.immersed;
  }

  /** The bar folds to say what it has just done, then shows again what it showed.
   * `wait`: until the next call. */
  function say(content: Notice, wait = false) {
    drawNotice(notice, content);
    section.classList.add("is-saying");
    resize();
    clearTimeout(saying);
    if (!wait) saying = setTimeout(unsay, SAID);
  }

  function silence() {
    clearTimeout(saying);
    const was = section.classList.contains("is-saying");
    section.classList.remove("is-saying");
    return was;
  }

  async function unsay() {
    if (!silence()) return;
    resize();
    if (!query.value.trim()) return;
    // The same row stays chosen, to do it again.
    const key = rows[selected]?.key;
    await search();
    const again = rows.findIndex((row) => row.key === key);
    if (again < 1) return;
    selected = again;
    mark(true, true);
  }

  async function readRadios() {
    const radios = await invoke<Context["radios"]>("launcher_radios").catch(() => undefined);
    if (JSON.stringify(radios) === JSON.stringify(context.radios)) return;
    context.radios = radios;
    if (query.value.trim() && !section.classList.contains("is-saying")) search();
  }

  /** Changes something on the computer, and says it. */
  async function change({ action, icon }: Suggestion) {
    if (action.do === "radio") {
      const { radio, on } = action;
      const name = t(`radio.${radio}`);
      say({ icon, name, state: t("notice.wait"), tone: "wait" }, true);
      const done = await invoke<boolean>("launcher_radio", { radio, on }).catch(() => false);
      if (done && context.radios) context.radios = { ...context.radios, [radio]: on };
      return say(done ? { icon, name, state: t(on ? "notice.on" : "notice.off"), tone: on ? "on" : "off" } : { icon, name, state: t("notice.failed"), tone: "failed" });
    }
    if (action.do === "sound") {
      const { command, level } = action;
      const sound = await invoke<{ level: number; muted: boolean } | null>("launcher_sound", { command, level: level === undefined ? null : level / 100 }).catch(() => null);
      if (!sound) return say({ icon, name: t("notice.volume"), state: t("notice.failed"), tone: "failed" });
      const percent = Math.round(sound.level * 100);
      if (sound.muted) return say({ icon, name: t("notice.volume"), state: t("notice.muted"), tone: "off" });
      return say({ icon, name: t("notice.volume"), level: percent, state: `${percent} %`, tone: "off" });
    }
    if (action.do === "music") {
      const done = await invoke<boolean>("media_command", { source: null, command: action.command }).catch(() => false);
      return say({ icon, name: t(done ? (`music.${action.command}` as Key) : "notice.nothing") });
    }
    if (action.do !== "module") return;
    const page = moduleOf(action.module);
    const done = await invoke("launcher_module", { module: action.module }).then(
      () => true,
      () => false,
    );
    context = { ...(await load()), radios: context.radios };
    const on = !!page?.toggle?.(context.config);
    say({ icon, name: page ? t(page.title) : "little-box", state: t(!done ? "notice.failed" : on ? "notice.on" : "notice.off"), tone: !done ? "failed" : on ? "on" : "off" });
  }

  function resize() {
    buttons();
    const shown = Math.min(rows.length, MAX_ROWS);
    let height = rows.length ? BAR + shown * ROW + 8 + FOOT : BAR;
    if (section.classList.contains("is-saying")) height = BAR;
    else if (home.immersed) height = home.immersed;
    else if (home.view === "apps") height = TALLEST;
    else if (home.view) {
      // Its own height, whatever the one it has now.
      const last = Array.from(box.children as HTMLCollectionOf<HTMLElement>)
        .reverse()
        .find((part) => part.offsetHeight);
      if (last) height = Math.min(TALLEST, BAR + last.offsetTop + last.offsetHeight + 12 + FOOT);
    }
    // With a margin the window keeps its full size, and only the bar moves.
    if (glass && height !== tall.target) {
      section.classList.add("is-moving");
      tall.to(height);
    } else if (!glass) {
      tall.set(height);
      invoke("launcher_resize", { height });
    }
  }

  /** `still`: the selection is on another list, it does not come from anywhere. */
  function mark(scroll = true, still = false) {
    const row = rows[selected];
    for (const line of lines.values()) line.setAttribute("aria-selected", "false");
    const line = row && lines.get(row.key);
    still ||= pill.hidden === true;
    pill.hidden = !line;
    query.setAttribute("aria-expanded", String(rows.length > 0));
    if (!line) {
      query.removeAttribute("aria-activedescendant");
      hint.textContent = "";
      hint.classList.remove("is-warning");
      return;
    }
    line.setAttribute("aria-selected", "true");
    query.setAttribute("aria-activedescendant", line.id);
    if (still) chosenRow.set(selected * ROW);
    else chosenRow.to(selected * ROW);
    if (scroll) {
      // Counted, not measured: the list can still be growing.
      const seen = Math.min(rows.length, MAX_ROWS) * ROW + 8;
      const top = selected * ROW;
      if (top < list.scrollTop) list.scrollTop = top;
      else if (top + ROW + 8 > list.scrollTop + seen) list.scrollTop = top + ROW + 8 - seen;
    }
    hint.textContent = armed === row.key ? t("launcher.confirm", row.title) : t(hintOf(row));
    hint.classList.toggle("is-warning", armed === row.key);
  }

  function select(index: number, scroll = true) {
    if (!rows.length) return;
    chosen = true;
    selected = (index + rows.length) % rows.length;
    if (armed !== rows[selected].key) armed = "";
    mark(scroll);
  }

  function draw(row: Suggestion, index: number) {
    let line = lines.get(row.key);
    if (!line) {
      line = document.createElement("li");
      line.className = "found-row";
      line.setAttribute("role", "option");
      line.append(badge(row, engineInfo(context.config.launcher).id));
      const words = span("text");
      words.append(span("name"), span("detail"));
      line.append(words, span("kind"));
      if (place(row)) {
        // For the mouse; the keyboard has Shift+Enter, said with the row.
        const show = document.createElement("button");
        show.type = "button";
        show.className = "show-place";
        show.tabIndex = -1;
        show.append(iconElement("folder"));
        const label = t("disk.reveal");
        show.title = label;
        show.setAttribute("aria-label", label);
        line.setAttribute("aria-description", label);
        line.setAttribute("aria-keyshortcuts", "Shift+Enter");
        line.append(show);
      }
    }
    line.id = `found-${index}`;
    line.dataset.index = String(index);
    const nameEl = line.querySelector(".name");
    if (nameEl) nameEl.textContent = row.title;
    const detailEl = line.querySelector(".detail");
    if (detailEl) detailEl.textContent = row.detail;
    const kind = KIND[row.icon] ?? (row.plugin === "files" ? "kind.file" : (`plugin.${row.plugin}` as Key));
    // The list of plugins already says it in its titles.
    const end = line.querySelector(".kind")!;
    end.textContent = row.key.startsWith("help:") ? (row.prefix ?? "") : t(kind);
    end.classList.toggle("is-key", !!row.prefix);
    return line;
  }

  function show(next: Suggestion[]) {
    clearTimeout(waiting);
    chosen = false;
    // The same result can come from two places.
    const known = new Set<string>();
    rows = next.filter(({ key }) => !known.has(key) && known.add(key));
    selected = 0;
    armed = "";
    const compact = rows.length === 0;
    const changes = section.classList.contains("is-home") || compact !== section.classList.contains("is-compact");
    if (changes) fold(compact ? "compact" : "results");
    replace();
    resize();
    mark(true, true);
  }

  /** Draws the rows at their place, without any movement: they change with each
   * key. Only the bar follows, when it unfolds or folds. */
  function replace(top = true) {
    lines = new Map(rows.map((row, index) => [row.key, draw(row, index)]));
    list.replaceChildren(pill, ...lines.values());
    if (top) list.scrollTop = 0;
  }

  /** Files of the rest of the computer: under the results already there, which do
   * not move. */
  function add(entries: Entry[]) {
    const known = new Set(rows.map(({ key }) => key));
    const more = fromSystem({ ...NOTHING, entries }, null, "").filter(({ key }) => !known.has(key));
    if (!more.length) return;
    const key = chosen ? rows[selected]?.key : "";
    rows = rows.filter((row) => row.key !== NOWHERE);
    const web = rows.findIndex((row) => row.plugin === "web");
    const at = web < 0 ? rows.length : web;
    rows = [...rows.slice(0, at), ...more, ...rows.slice(at)];
    if (!section.classList.contains("is-compact")) resize();
    else fold("results");
    replace(false);
    selected = Math.max(0, rows.findIndex((row) => row.key === key));
    mark(false);
  }

  async function searchEverything(query: string, scoped: boolean) {
    const current = sequence;
    const entries = await invoke<Entry[]>("launcher_everything", { query, scoped });
    if (current === sequence) add(entries);
  }

  async function search() {
    clearTimeout(waiting);
    const current = ++sequence;
    const { scope, text } = parse(query.value, context);
    scopeTag.hidden = !scope;
    scopeTag.textContent = scope ? t(scope === "help" ? "launcher.help" : `plugin.${scope}`) : "";
    if (!text && !scope) {
      show([]);
      watch();
      return;
    }
    clearInterval(watching);
    const asked = (text || scope) && NATIVE.includes(scope);
    const results = asked ? await invoke<Results>("launcher_search", { query: text, scope }) : NOTHING;
    // A more recent keystroke takes priority.
    if (current !== sequence) return;
    const own = suggest(scope, text, context);
    const found = [...fromSystem(results, scope, text), ...own];
    // A stable sort: at equal scores, the order of Rust is kept.
    found.sort((x, y) => y.score - x.score);
    // The list of the windows shows each of them.
    const best = (scope === "windows" ? found : together(found)).slice(0, scope ? 60 : 12);
    if (text && !scope && !context.config.launcher.disabledPlugins.includes("web")) {
      const engine = engineInfo(context.config.launcher);
      const detail = `${engine.name} · ${engine.host}`;
      best.push({ key: "web", plugin: "web", icon: "globe", title: t("launcher.web", text), detail, score: 0, action: { do: "web", query: text } });
    }
    // A file that is somewhere else: where to add its place. Not while it may
    // still come.
    if (asked && text && (!scope || scope === "files") && !found.length && !results.indexing) {
      best.push({ key: NOWHERE, plugin: "modules", icon: "general", title: t("launcher.nothing"), detail: t("launcher.nothingHint"), score: 0, action: { do: "page", page: "launcher" } });
    }
    if (scope === "windows" && !found.length) {
      best.push({ key: "windows:none", plugin: "windows", icon: "window", title: t(text ? "launcher.noWindow" : "launcher.noWindows"), detail: "", score: 0, action: { do: "none" } });
    }
    if (scope === "clipboard" && !found.length) {
      const { enabled } = context.config.clipboard;
      best.push(
        enabled
          ? { key: "clips:none", plugin: "clipboard", icon: "clipboard", title: t(text ? "clipboard.noMatches" : "clipboard.empty"), detail: "", score: 0, action: { do: "none" } }
          : { key: "clips:off", plugin: "clipboard", icon: "clipboard", title: t("launcher.clipsOff"), detail: t("modules.open"), score: 0, action: { do: "page", page: "clipboard" } },
      );
    }
    element("indexing").hidden = !results.indexing;
    show(best);
    if (context.os === "windows" && context.config.launcher.everything && text && (!scope || scope === "files")) {
      waiting = setTimeout(() => searchEverything(text, scope === "files"), PAUSE);
    }
  }

  /** Opens the home screen at the first real move of the pointer, wherever it is
   * on the screen. The bar shown at startup stays there: only over it. */
  function watch() {
    clearInterval(watching);
    if (options.has("bar") || home.view) return;
    if (context.config.launcher.unfolded) return void openHome();
    let start: { x: number; y: number } | undefined;
    watching = setInterval(async () => {
      const at = await cursorPosition().catch(() => undefined);
      if (!at) return clearInterval(watching);
      start ??= at;
      if (Math.hypot(at.x - start.x, at.y - start.y) < MOVE) return;
      clearInterval(watching);
      openHome();
    }, 80);
  }

  async function openHome() {
    clearInterval(watching);
    if (home.view === "home" || query.value.trim() || document.hidden) return;
    await home.open(context);
    // Typed meanwhile: the search wins.
    if (query.value.trim()) search();
  }

  function run(other: boolean) {
    const row = rows[selected];
    if (!row) return;
    const { action } = row;
    if (action.do === "none") return;
    // Its row still says the opposite: only what can be repeated is.
    if (section.classList.contains("is-saying") && action.do !== "sound" && action.do !== "music") return;
    if (action.do === "session" && action.confirm && armed !== row.key) {
      armed = row.key;
      mark();
      return;
    }
    if (action.do === "fill") return fill(action.text);
    const call = (command: string, options: Record<string, unknown>) =>
      invoke(command, options).catch((error) => console.error(error));
    switch (action.do) {
      case "copy":
        return call(other ? "launcher_paste" : "launcher_copy", { text: action.text });
      case "paste":
        return call(other ? "launcher_copy" : "launcher_paste", { text: action.text });
      case "open":
        return call("launcher_open", { path: action.path, reveal: other });
      case "address":
        return call("launcher_address", { address: action.address });
      case "link":
        return call("launcher_link", { keyword: action.keyword, query: action.query });
      case "session":
        return call("launcher_session", { id: action.id });
      case "pick":
        return call("color_pick", {});
      case "page":
        return call("launcher_page", { page: action.page });
      case "module":
      case "music":
      case "sound":
      case "radio":
        return change(row);
      case "web":
        return call("launcher_web", { query: action.query });
      case "window":
        if (other && place(row)) return call("launcher_open", { path: place(row), reveal: true });
        return call("launcher_window", { id: action.id });
      case "clip":
        return call("clip_paste", { id: action.id });
      case "snippet":
        return call("launcher_snippet", { id: action.id });
    }
  }

  function reset() {
    query.value = "";
    silence();
    clearInterval(watching);
    sequence++;
    scopeTag.hidden = true;
    element("indexing").hidden = true;
    show([]);
    // Nobody sees it: the bar is ready for the next time.
    tall.set(BAR);
  }

  query.addEventListener("input", () => {
    // Whoever types at once does not wait for the end of the animation.
    section.classList.remove("is-entering");
    silence();
    buttons();
    search();
  });
  wipe.addEventListener("click", () => {
    query.value = "";
    silence();
    query.focus();
    search();
  });
  back.addEventListener("click", () => {
    if (home.view === "apps") openHomeAgain();
    else home.reduce();
    query.focus();
  });
  function openHomeAgain() {
    home.close();
    home.open(context).then(() => query.focus());
  }
  // Before the listener that closes the window.
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape") return;
      if (home.view === "apps") openHomeAgain();
      else if (!home.reduce()) return;
      event.stopImmediatePropagation();
      event.preventDefault();
    },
    true,
  );
  window.addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    if (home.view) {
      const field = event.target === query;
      if (event.key === " " && home.immersed && (field ? !query.value : event.target === document.body)) {
        event.preventDefault();
        home.toggleMedia();
        return;
      }
      // The position of the media has its own arrows.
      const slider = event.target instanceof HTMLInputElement && event.target.type === "range";
      if (slider && (event.key === "ArrowLeft" || event.key === "ArrowRight")) return;
      if (event.key.startsWith("Arrow")) {
        if (home.move(event.key)) event.preventDefault();
        else if (event.key === "ArrowUp") query.focus();
      } else if (!field && !event.ctrlKey && !event.altKey && event.key.length === 1 && event.key !== " ") {
        // Typing searches, wherever the focus is.
        query.focus();
      }
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (!rows.length && !query.value.trim()) openHome();
      else select(selected + (event.key === "ArrowDown" ? 1 : -1));
    } else if (event.key === "Tab") {
      select(selected + (event.shiftKey ? -1 : 1));
    } else if (event.key === "Enter") {
      run(event.shiftKey);
    } else if (event.ctrlKey && !event.altKey && /^[1-9]$/.test(event.key) && rows[Number(event.key) - 1]) {
      select(Number(event.key) - 1);
      run(false);
    } else return;
    event.preventDefault();
  });
  const at = (event: Event) => {
    const line = (event.target as Element).closest<HTMLElement>(".found-row");
    return line ? Number(line.dataset.index) : -1;
  };
  list.addEventListener("click", (event) => {
    if (at(event) < 0) return;
    select(at(event));
    run(event.shiftKey || !!(event.target as Element).closest(".show-place"));
  });
  list.addEventListener("mousemove", (event) => {
    if (at(event) >= 0 && at(event) !== selected) select(at(event), false);
  });
  if (options.has("bar")) {
    section.addEventListener("mousemove", openHome);
    document.documentElement.addEventListener("mouseleave", () => {
      if (home.view) show([]);
    });
  }
  await listen("index-ready", () => {
    if (query.value.trim()) search();
    else if (home.view === "home" && !box.classList.contains("is-playing")) home.open(context);
  });

  /** The launcher kept ready is shown again. */
  async function open() {
    context = { ...(await load()), radios: context.radios };
    applyAppearance(context.config);
    names();
    reset();
    if (glass) await invoke("launcher_resize", { height: TALLEST + 2 * MARGIN });
    enter(section);
    await invoke("popup_ready");
    query.focus();
    watch();
    readRadios();
  }
  /** Icon, then its name when the pointer is on it. */
  function names() {
    for (const [button, icon, key] of [[wipe, "close", "launcher.wipe"], [back, "back", "launcher.back"]] as const) {
      button.replaceChildren(iconElement(icon), span("bar-label", t(key)));
    }
  }
  names();
  await listen("popup-open", open);
  await listen("launcher-closed", reset);

  // The bar shown at startup does not close by itself.
  const close = element("close");
  close.hidden = !options.has("bar");
  close.replaceChildren(iconElement("close"));
  element("search-icon").replaceChildren(iconElement("search"));
  close.addEventListener("click", () => invoke("popup_close"));

  show([]);
  // Loaded in advance: stays hidden until it is asked for.
  if (options.has("warm")) return;
  if (glass) await invoke("launcher_resize", { height: TALLEST + 2 * MARGIN });
  enter(section);
  await invoke("popup_ready");
  query.focus();
  watch();
  readRadios();
}
