// Line of the home screen with what is changed most often: Wi-Fi, Bluetooth, the
// volume, and the battery of this computer.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon } from "../color-icons";
import { t } from "../i18n";
import { iconElement } from "../icons";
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

function radio(id: Radio, start: boolean, say: (text: string, warning?: boolean) => void) {
  let on = start;
  const node = document.createElement("button");
  node.type = "button";
  node.className = "quick-item";
  node.append(colorIcon(id), label(t(`radio.${id}`)));
  const draw = () => {
    node.setAttribute("aria-pressed", String(on));
    node.title = t(on ? "modules.off" : "modules.on", t(`radio.${id}`));
  };
  node.addEventListener("click", async () => {
    if (node.getAttribute("aria-busy") === "true") return;
    node.setAttribute("aria-busy", "true");
    const done = await invoke<boolean>("launcher_radio", { radio: id, on: !on }).catch(() => false);
    node.removeAttribute("aria-busy");
    if (done) on = !on;
    draw();
    say(`${t(`radio.${id}`)} · ${t(done ? (on ? "notice.on" : "notice.off") : "notice.failed")}`, !done);
  });
  draw();
  return node;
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
  mute.addEventListener("click", async () => {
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
export async function quickRow(say: (text: string, warning?: boolean) => void) {
  const [radios, sound, batteries] = await Promise.all([
    invoke<Radios>("launcher_radios").catch(() => null),
    invoke<Sound | null>("launcher_sound", { command: "read", level: null }).catch(() => null),
    invoke<Battery[]>("computer_batteries").catch(() => []),
  ]);
  const row = quickLine();
  for (const id of ["wifi", "bluetooth"] as const) {
    const on = radios?.[id];
    if (typeof on === "boolean") row.append(radio(id, on, say));
  }
  if (sound) row.append(volume(sound));
  const own = batteries.find(({ kind }) => kind === "computer");
  if (own) row.append(battery(own));
  return row.childElementCount ? row : null;
}
