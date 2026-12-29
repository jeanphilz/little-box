// Line of the home screen with what is changed most often: Wi-Fi, Bluetooth, the
// volume, and the battery of this computer. Icons only: the arrow of a radio, or
// holding it, opens what it can connect to.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon } from "../color-icons";
import { t } from "../i18n";
import { iconElement } from "../icons";
import type { Notice } from "./notice";
import type { Radio } from "./plugins";

type Radios = Record<Radio, boolean | null>;
type Sound = { level: number; muted: boolean };
/** As `Battery` in src-tauri/crates/lb-core/src/widgets.rs. */
export interface Battery {
  name: string;
  kind: "computer" | "headphones" | "mouse" | "keyboard" | "gamepad" | "phone" | "other";
  level: number;
  charging: boolean;
}

function label(text: string) {
  const node = document.createElement("span");
  node.className = "label";
  node.textContent = text;
  return node;
}

/** As `Link` in src-tauri/crates/lb-core/src/controls.rs. */
interface Link {
  id: string;
  name: string;
  connected: boolean;
  /** little-box can connect it; otherwise the system does, with the password. */
  ready: boolean;
  signal: number | null;
  secure: boolean;
}

/** The bar folds to say it. `wait`: until the next call. */
export type Say = (notice: Notice, wait?: boolean) => void;
/** Shows the list of a control under the line, or takes it away. */
export type Unfold = (panel: HTMLElement | null, owner: HTMLElement) => void;

/** Held this long, a control opens its list. */
const HOLD = 450;

function plain(className: string, ...children: (Node | string)[]) {
  const node = document.createElement("button");
  node.type = "button";
  node.className = className;
  node.append(...children);
  return node;
}

function named(node: HTMLElement, text: string) {
  node.title = text;
  node.setAttribute("aria-label", text);
}

/** Off, on, or connected: three looks. */
export const lookOf = (on: boolean, name: string | null) => (!on ? "off" : name ? "connected" : "on");

/** An icon that switches the radio, and an arrow for what it can connect to. */
function radio(id: Radio, start: boolean, say: Say, unfold: Unfold) {
  let on = start;
  let connected: string | null = null;
  /** The list that is open; an answer for another one is ignored. */
  let panel: HTMLElement | null = null;
  const title = t(`radio.${id}`);
  const box = document.createElement("div");
  box.className = "quick-item quick-radio";
  const main = plain("quick-main", colorIcon(id));
  const arrow = plain("quick-arrow", iconElement("next"));
  named(arrow, t(id === "wifi" ? "links.networks" : "links.devices"));
  arrow.setAttribute("aria-expanded", "false");
  box.append(main, arrow);

  const draw = () => {
    box.dataset.look = lookOf(on, connected);
    main.setAttribute("aria-pressed", String(on));
    const state = !on ? t("notice.off") : (connected ?? t("notice.on"));
    named(main, `${title} · ${state}`);
  };
  async function readConnected() {
    const now = await invoke<Record<Radio, string | null>>("launcher_connected").catch(() => null);
    if (!now) return;
    connected = now[id];
    draw();
  }

  async function toggle() {
    if (box.getAttribute("aria-busy") === "true") return;
    box.setAttribute("aria-busy", "true");
    say({ icon: id, name: title, state: t("notice.wait"), tone: "wait" }, true);
    const done = await invoke<boolean>("launcher_radio", { radio: id, on: !on }).catch(() => false);
    box.removeAttribute("aria-busy");
    if (done) on = !on;
    if (!on) connected = null;
    draw();
    say({ icon: id, name: title, state: t(done ? (on ? "notice.on" : "notice.off") : "notice.failed"), tone: done ? (on ? "on" : "off") : "failed" });
    if (done && on) readConnected();
    if (panel) list();
  }

  function row(link: Link) {
    const node = plain("quick-link", iconElement(link.connected ? "check" : link.secure ? "lock" : "next"), label(link.name));
    node.classList.toggle("is-connected", link.connected);
    const detail = document.createElement("small");
    detail.textContent = link.connected ? t("links.connected") : link.ready ? "" : t(id === "wifi" ? "links.password" : "links.settings");
    node.append(detail);
    node.addEventListener("click", async () => {
      // Its password, or its pairing: only the system asks for them.
      if (!link.ready) return void invoke("launcher_link_settings", { radio: id });
      if (node.getAttribute("aria-busy") === "true") return;
      node.setAttribute("aria-busy", "true");
      say({ icon: id, name: link.name, state: t("notice.wait"), tone: "wait" }, true);
      const done = await invoke<boolean>("launcher_radio_link", { radio: id, id: link.id, on: !link.connected }).catch(() => false);
      const now = link.connected ? "off" : "on";
      say({ icon: id, name: link.name, state: t(!done ? "notice.failed" : link.connected ? "links.left" : "links.connected"), tone: done ? now : "failed" });
      await readConnected();
      if (panel) list();
    });
    return node;
  }

  function line(text: string) {
    const node = document.createElement("p");
    node.textContent = text;
    return node;
  }

  /** `asked`: the system may now ask for the permission to look around. */
  async function list(asked = false) {
    const mine = document.createElement("div");
    mine.className = "quick-links";
    mine.setAttribute("role", "group");
    mine.setAttribute("aria-label", arrow.title);
    const settings = plain("quick-link", iconElement("next"), label(t("links.settings")));
    settings.addEventListener("click", () => invoke("launcher_link_settings", { radio: id }));
    const wait = line(t("notice.wait"));
    mine.append(on ? wait : line(`${title} · ${t("notice.off")}`), settings);
    panel = mine;
    unfold(mine, box);
    if (!on) return;
    const access = await invoke<"ready" | "ask" | "denied" | null>("launcher_links_access", { radio: id }).catch(() => null);
    if (panel !== mine) return;
    // Never a question of the system that nothing announces.
    if (access === "denied" || (access === "ask" && !asked)) {
      const look = plain("quick-link", iconElement("search"), label(t("links.look")));
      look.addEventListener("click", () => list(true));
      wait.replaceWith(line(t(access === "ask" ? "links.why" : "links.denied")), ...(access === "ask" ? [look] : []));
      return unfold(mine, box);
    }
    const links = await invoke<Link[]>("launcher_links", { radio: id }).catch(() => [] as Link[]);
    if (panel !== mine || !mine.isConnected) return;
    if (links.length) wait.replaceWith(...links.slice(0, 12).map(row));
    else wait.textContent = t(id === "wifi" ? "links.noNetwork" : "links.noDevice");
    unfold(mine, box);
  }

  function fold() {
    panel = null;
    arrow.setAttribute("aria-expanded", "false");
  }
  function openList() {
    if (panel?.isConnected) {
      fold();
      return unfold(null, box);
    }
    arrow.setAttribute("aria-expanded", "true");
    list();
  }
  // Another list, or Escape, took it away.
  box.addEventListener("quick-fold", fold);

  let holding: ReturnType<typeof setTimeout> | undefined;
  let held = false;
  main.addEventListener("pointerdown", (event) => {
    held = false;
    clearTimeout(holding);
    if (event.button !== 0) return;
    holding = setTimeout(() => {
      held = true;
      openList();
    }, HOLD);
  });
  for (const event of ["pointerup", "pointerleave", "pointercancel"]) main.addEventListener(event, () => clearTimeout(holding));
  main.addEventListener("click", () => {
    // The end of a long press is not a click.
    if (held) held = false;
    else toggle();
  });
  arrow.addEventListener("click", openList);
  draw();
  if (on) readConnected();
  return box;
}

function volume(start: Sound) {
  const box = document.createElement("div");
  box.className = "quick-item quick-volume";
  const mute = document.createElement("button");
  mute.type = "button";
  mute.append(colorIcon("volume"));
  const level = document.createElement("input");
  level.type = "range";
  level.min = "0";
  level.max = "100";
  level.dir = "ltr";
  level.setAttribute("aria-label", t("notice.volume"));
  const draw = ({ level: value, muted }: Sound) => {
    level.value = String(Math.round(value * 100));
    level.style.setProperty("--at", `${muted ? 0 : level.value}%`);
    level.title = muted ? t("notice.muted") : `${level.value} %`;
    mute.title = t("sound.mute");
    mute.setAttribute("aria-label", mute.title);
    mute.setAttribute("aria-pressed", String(!muted));
  };
  const ask = async (command: string, value: number | null = null) =>
    invoke<Sound | null>("launcher_sound", { command, level: value }).catch(() => null);
  // Without a pointer to hover with, the first tap shows the bar.
  let touched = false;
  mute.addEventListener("pointerdown", ({ pointerType }) => {
    touched = pointerType === "touch" && !box.classList.contains("is-open");
  });
  box.addEventListener("focusout", ({ relatedTarget }) => {
    if (!box.contains(relatedTarget as Node | null)) box.classList.remove("is-open");
  });
  mute.addEventListener("click", async () => {
    if (touched) {
      touched = false;
      box.classList.add("is-open");
      return;
    }
    const sound = await ask("mute");
    if (sound) draw(sound);
  });
  /** The last value asked for while the previous one was being set. */
  let wanted: number | null = null;
  let setting = false;
  level.addEventListener("input", async () => {
    wanted = Number(level.value) / 100;
    draw({ level: wanted, muted: wanted === 0 });
    if (setting) return;
    setting = true;
    while (wanted !== null) {
      const value: number = wanted;
      wanted = null;
      await ask("set", value);
    }
    setting = false;
  });
  draw(start);
  box.append(mute, level);
  return box;
}

function battery({ level, charging }: Battery) {
  const node = document.createElement("span");
  node.className = "quick-item quick-battery";
  node.style.setProperty("--level", `${level}%`);
  node.classList.toggle("is-low", level < 20 && !charging);
  node.title = t(charging ? "battery.charging" : "battery.computer");
  const shape = document.createElement("i");
  if (charging) shape.append(iconElement("bolt"));
  node.append(shape, label(`${level} %`));
  return node;
}

export function quickLine() {
  const line = document.createElement("div");
  line.className = "quick";
  return line;
}

/** `null`: this computer lets none of them be changed. */
export async function quickRow(say: Say, unfold: Unfold) {
  const [radios, sound, batteries] = await Promise.all([
    invoke<Radios>("launcher_radios").catch(() => null),
    invoke<Sound | null>("launcher_sound", { command: "read", level: null }).catch(() => null),
    invoke<Battery[]>("computer_batteries").catch(() => []),
  ]);
  const row = quickLine();
  for (const id of ["wifi", "bluetooth"] as const) {
    const on = radios?.[id];
    if (typeof on === "boolean") row.append(radio(id, on, say, unfold));
  }
  if (sound) row.append(volume(sound));
  const own = batteries.find(({ kind }) => kind === "computer");
  if (own) row.append(battery(own));
  return row.childElementCount ? row : null;
}
