// What the launcher offers before anything is typed, once the pointer moves:
// power, folders and applications; then all the applications, by group.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon, type ColorIconName } from "../color-icons";
import { t, type Key } from "../i18n";
import { iconElement, type IconName } from "../icons";
import { slide } from "../motion";
import { showAppIcon } from "./app-icons";
import { mediaBar } from "./media";
import { trashFolder, type Context } from "./plugins";
import { quickLine, quickRow, type Say } from "./quick";

interface AppEntry {
  name: string;
  path: string;
  group: string;
}

interface HomeData {
  folders: { id: string; path: string }[];
  apps: AppEntry[];
}

/** Lines up from what changes nothing to what closes everything. */
const POWER: { id: string; icon: IconName; confirm: boolean }[] = [
  { id: "lock", icon: "lock", confirm: false },
  { id: "sleep", icon: "moon", confirm: false },
  { id: "signout", icon: "logout", confirm: true },
  { id: "restart", icon: "restart", confirm: true },
  { id: "shutdown", icon: "power", confirm: true },
];

const FOLDER_ICONS: Record<string, ColorIconName> = {
  desktop: "window",
  documents: "text",
  downloads: "archive",
  pictures: "image",
  music: "music",
  videos: "video",
};

/** In the order of `GROUPS` (src-tauri/crates/lb-core/src/apps.rs). */
export const GROUPS = [
  "internet",
  "productivity",
  "development",
  "creation",
  "media",
  "games",
  "utilities",
  "system",
  "other",
] as const;

/** Applications of each group, without the empty ones. */
export function byGroup(apps: AppEntry[]) {
  return GROUPS.map((group) => ({ group, apps: apps.filter((app) => app.group === group) })).filter(
    ({ apps }) => apps.length > 0,
  );
}

/** The element to go to from `from` with an arrow: the nearest one that way. */
export function nearest(from: DOMRect, others: DOMRect[], key: string) {
  const across = key === "ArrowLeft" || key === "ArrowRight";
  const sign = key === "ArrowRight" || key === "ArrowDown" ? 1 : -1;
  const middle = (r: DOMRect) => [r.left + r.width / 2, r.top + r.height / 2];
  const [x, y] = middle(from);
  let best = -1;
  let least = Infinity;
  others.forEach((rect, index) => {
    const [otherX, otherY] = middle(rect);
    const ahead = sign * (across ? otherX - x : otherY - y);
    const aside = Math.abs(across ? otherY - y : otherX - x);
    // Left and right stay on their line.
    if (ahead < 4 || (across && aside > from.height / 2)) return;
    const distance = across ? ahead : ahead * 4 + aside;
    if (distance < least) [best, least] = [index, distance];
  });
  return best;
}

function button(className: string, ...children: (Node | string)[]) {
  const node = document.createElement("button");
  node.type = "button";
  node.className = className;
  node.append(...children);
  return node;
}

function label(text: string, className = "label") {
  const node = document.createElement("span");
  node.className = className;
  node.textContent = text;
  node.dir = "auto";
  return node;
}

function tile(icon: ColorIconName, name: string) {
  const picture = label("", "picture");
  picture.append(colorIcon(icon));
  const node = button("app-tile", picture, label(name));
  node.title = name;
  return node;
}

function group(title: string | Node, ...children: Node[]) {
  const section = document.createElement("div");
  const head = document.createElement("h2");
  head.append(title);
  const grid = document.createElement("div");
  grid.className = "app-tiles";
  grid.append(...children);
  section.append(head, grid);
  return section;
}

/** `changed`: the content, thus its height, is another one. `leaving`: what the
 * box holds is about to go. `notify`: the bar says what was changed. `fill`:
 * searches this. */
export function home(
  box: HTMLElement,
  hint: HTMLElement,
  changed: (view: "home" | "apps") => void,
  leaving: (view: "home" | "apps" | null) => void,
  notify: Say,
  fill: (text: string) => void,
) {
  let view: "home" | "apps" | null = null;
  /** Power button waiting for its second click. */
  let armed: HTMLElement | null = null;
  /** Brings back the line that the power buttons replace. */
  let closePower: (() => void) | null = null;
  /** Networks or devices, under the line of the controls. */
  let links: HTMLElement | null = null;
  /** A slower answer of a view that was left is ignored. */
  let turn = 0;

  const call = (command: string, options: Record<string, unknown>) =>
    invoke(command, options).catch((error) => console.error(error));

  // Hundreds of icons: only those on screen are read.
  const seen = new IntersectionObserver(
    (entries) => {
      for (const { isIntersecting, target } of entries) {
        if (!isIntersecting) continue;
        seen.unobserve(target);
        const path = (target as HTMLElement).dataset.path;
        if (path) showAppIcon(target as HTMLElement, path);
      }
    },
    { root: box, rootMargin: "120px" },
  );

  const lines = () => Array.from(box.children as HTMLCollectionOf<HTMLElement>, (node) => [node, node] as const);

  // It comes and goes with the music, even while the home screen is open.
  const media = mediaBar(
    (bar) => {
      if (view !== "home") return;
      const move = slide(lines());
      if (bar) box.prepend(bar);
      else {
        box.classList.remove("is-playing");
        box.querySelector(".media")?.remove();
      }
      changed("home");
      move(lines());
    },
    (large) => {
      box.classList.toggle("is-playing", large);
      box.scrollTop = 0;
      changed("home");
    },
  );

  function say(text: string, warning = false) {
    hint.textContent = text;
    hint.classList.toggle("is-warning", warning);
  }

  /** Shows this list under the line, instead of the one of another control. */
  function unfold(panel: HTMLElement | null, owner?: HTMLElement) {
    for (const radio of box.querySelectorAll(".quick-radio")) {
      if (!panel || radio !== owner) radio.dispatchEvent(new Event("quick-fold"));
    }
    if (links !== panel) links?.remove();
    links = panel;
    if (panel && !panel.isConnected) box.querySelector(".quick")?.after(panel);
    changed("home");
  }

  function disarm() {
    armed?.classList.remove("is-armed");
    armed = null;
    say(t("launcher.homeHint"));
  }

  function opens(node: HTMLElement, path: string) {
    node.addEventListener("click", (event) => call("launcher_open", { path, reveal: event.shiftKey }));
    return node;
  }

  function appTile({ name, path }: AppEntry) {
    const node = tile("app", name);
    const picture = node.querySelector<HTMLElement>(".picture");
    if (picture) {
      picture.dataset.path = path;
      seen.observe(picture);
    }
    return opens(node, path);
  }

  function power({ id, icon, confirm }: (typeof POWER)[number]) {
    const name = t(`session.${id}` as Key);
    const node = button("power", iconElement(icon), label(t(`power.${id}` as Key)));
    node.title = name;
    node.addEventListener("click", () => {
      if (confirm && armed !== node) {
        disarm();
        armed = node;
        node.classList.add("is-armed");
        say(t("launcher.confirmClick", name), true);
        return;
      }
      call("launcher_session", { id });
    });
    return node;
  }

  /** One button for all that stops the computer: its choices take the place of
   * the line, until the arrow brings it back. */
  function withPower(line: HTMLElement) {
    const open = button("quick-item quick-power", iconElement("power"));
    open.title = t("power.title");
    open.setAttribute("aria-label", open.title);
    open.setAttribute("aria-expanded", "false");
    if (!line.childElementCount) open.append(label(open.title));
    line.append(open);
    const choices = quickLine();
    const back = button("quick-item quick-back", iconElement("back"));
    back.title = t("launcher.back");
    back.setAttribute("aria-label", back.title);
    choices.append(back, ...POWER.map(power));
    open.addEventListener("click", () => {
      if (links) unfold(null);
      line.replaceWith(choices);
      choices.classList.add("is-new");
      back.focus();
      closePower = () => {
        closePower = null;
        disarm();
        choices.replaceWith(line);
        line.classList.add("is-new");
        open.focus();
      };
    });
    back.addEventListener("click", () => closePower?.());
    return line;
  }

  function show(next: "home" | "apps", ...children: Node[]) {
    closePower = null;
    links = null;
    leaving(view);
    view = next;
    box.classList.remove("is-playing");
    box.replaceChildren(...children);
    box.scrollTop = 0;
    disarm();
    changed(next);
  }

  async function open(context: Context) {
    const current = ++turn;
    const { media: playing, lyrics, disabledPlugins } = context.config.launcher;
    const [{ folders, apps }, bar, quick] = await Promise.all([
      invoke<HomeData>("launcher_home"),
      playing ? media.start(lyrics) : null,
      disabledPlugins.includes("controls") ? null : quickRow(notify, unfold),
    ]);
    if (current !== turn) return;
    const line = disabledPlugins.includes("commands") ? quick : withPower(quick ?? quickLine());
    const parts: Node[] = [bar, line].filter((node) => node !== null);
    const shortcuts = document.createElement("span");
    shortcuts.className = "home-shortcuts";
    if (context.config.clipboard.enabled && !disabledPlugins.includes("clipboard")) {
      const clips = button("chip", colorIcon("clipboard"), label(t("clipboard.title")));
      clips.title = t("plugin.clipboard");
      clips.addEventListener("click", () => fill(","));
      shortcuts.append(clips);
    }
    shortcuts.append(opens(button("chip", colorIcon("trash"), label(t("folder.trash"))), trashFolder(context.os)));
    if (folders.length && context.config.launcher.foldersShown) {
      const tiles = folders.map(({ id, path }) => {
        return opens(tile(FOLDER_ICONS[id] ?? "folder", t(`folder.${id}` as Key)), path);
      });
      parts.push(group(t("launcher.homeFolders"), ...tiles));
      parts.at(-1)!.firstChild!.appendChild(shortcuts);
    }
    const all = tile("launcher", t("launcher.allApps"));
    all.addEventListener("click", openApps);
    const title = button("more-apps", label(t("launcher.apps"), ""), iconElement("next"));
    title.addEventListener("click", openApps);
    parts.push(group(title, ...apps.map(appTile), all));
    if (!shortcuts.isConnected && !shortcuts.parentNode) parts.at(-1)!.firstChild!.appendChild(shortcuts);
    show("home", ...parts);
  }

  async function openApps() {
    const current = ++turn;
    const groups = byGroup(await invoke<AppEntry[]>("launcher_apps"));
    if (current !== turn) return;
    media.stop();
    const sections = groups.map(({ group: id, apps }) => {
      const section = group(t(`apps.${id}` as Key), ...apps.map(appTile));
      section.dataset.group = id;
      return section;
    });
    const chips = ["all", ...groups.map(({ group: id }) => id)].map((id) => {
      const chip = button("chip", t(`apps.${id}` as Key));
      chip.setAttribute("aria-pressed", String(id === "all"));
      chip.addEventListener("click", () => {
        for (const other of chips) other.setAttribute("aria-pressed", String(other === chip));
        for (const section of sections) section.hidden = id !== "all" && section.dataset.group !== id;
        box.scrollTop = 0;
      });
      return chip;
    });
    const bar = document.createElement("div");
    bar.className = "chips";
    bar.append(...chips);
    show("apps", bar, ...sections);
    chips[0].focus({ preventScroll: true });
  }

  function close() {
    turn++;
    media.stop();
    view = null;
    armed = null;
    closePower = null;
    links = null;
    seen.disconnect();
    box.classList.remove("is-playing");
    box.replaceChildren();
  }

  /** Arrows between the buttons; `false` if there is nothing that way. */
  function move(key: string) {
    const all = Array.from(box.querySelectorAll<HTMLElement>("button, input")).filter((node) => node.offsetParent);
    const now = all.indexOf(document.activeElement as HTMLElement);
    if (now < 0) {
      if (key !== "ArrowDown") return false;
      all[0]?.focus();
      return true;
    }
    const others = all.filter((_, index) => index !== now);
    const to = nearest(
      all[now].getBoundingClientRect(),
      others.map((node) => node.getBoundingClientRect()),
      key,
    );
    if (to < 0) return false;
    others[to].focus();
    others[to].scrollIntoView({ block: "nearest" });
    return true;
  }

  return {
    get view() {
      return view;
    },
    open,
    close,
    move,
    /** Height of the large cover, which takes the whole bar; 0 without it. */
    get immersed() {
      return view === "home" ? media.height : 0;
    },
    /** Play or pause, from the large cover. */
    toggleMedia: () => media.toggle(),
    /** Leaves the large cover, a list or the power buttons; `false` without them. */
    reduce() {
      if (links) {
        unfold(null);
        return true;
      }
      if (!closePower) return media.reduce();
      closePower();
      return true;
    },
  };
}
