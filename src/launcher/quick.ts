// The line of the home screen: the battery, before the power button.

import { invoke } from "@tauri-apps/api/core";

import { t } from "../i18n";
import { iconElement } from "../icons";

/** As `Battery` in src-tauri/crates/lb-core/src/widgets.rs. */
export interface Battery {
  name: string;
  kind: "computer" | "headphones" | "mouse" | "keyboard" | "gamepad" | "phone" | "other";
  level: number;
  charging: boolean;
}

function battery({ level, charging }: Battery) {
  const node = document.createElement("span");
  node.className = "quick-item quick-battery";
  node.style.setProperty("--level", `${level}%`);
  node.classList.toggle("is-low", level < 20 && !charging);
  node.title = t(charging ? "battery.charging" : "battery.computer");
  const shape = document.createElement("i");
  if (charging) shape.append(iconElement("bolt"));
  const text = document.createElement("span");
  text.className = "label";
  text.textContent = `${level} %`;
  node.append(shape, text);
  return node;
}

export function quickLine() {
  const line = document.createElement("div");
  line.className = "quick";
  return line;
}

/** `null`: this computer has no battery. */
export async function quickRow() {
  const batteries = await invoke<Battery[]>("computer_batteries").catch(() => []);
  const own = batteries.find(({ kind }) => kind === "computer");
  if (!own) return null;
  const row = quickLine();
  row.append(battery(own));
  return row;
}
