// The small window that comes after a colour was taken from the screen: how it is
// written, and the ones before. It leaves by itself, unless the pointer is on it.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { t, translate } from "../i18n";
import { colorTexts, parseColor } from "../launcher/colors";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";

const FORMATS = ["hex", "rgb", "hsl"] as const;
/** Time to read it, and to come back to it once the pointer has left. */
const READ = 6000;
const LEFT = 1500;
const COPY = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2.6"/><path d="M5.6 15H5a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 5 3.5h8.5A1.5 1.5 0 0 1 15 5v.6"/></svg>';
const DONE = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';

const element = (id: string) => document.getElementById(id)!;
const card = element("card");
let config: Config;
let color = "";
let copied: (typeof FORMATS)[number] | null = null;
let leaving: ReturnType<typeof setTimeout> | undefined;

const close = () => invoke("color_window", { shown: false });
function stay(time: number) {
  clearTimeout(leaving);
  leaving = setTimeout(close, time);
}

function draw() {
  const parsed = parseColor(color);
  if (!parsed) return;
  const texts = colorTexts(parsed);
  const [red, green, blue] = parsed;
  card.style.setProperty("--color", color);
  card.style.setProperty("--on", red * 0.299 + green * 0.587 + blue * 0.114 > 140 ? "#000000" : "#ffffff");
  element("name").textContent = texts[config.colorPicker.format];
  element("texts").replaceChildren(
    ...FORMATS.map((format) => {
      const line = document.createElement("button");
      line.type = "button";
      line.className = "text";
      line.classList.toggle("is-copied", copied === format);
      line.setAttribute("aria-label", t("colorpicker.copy", texts[format]));
      const [name, value] = [document.createElement("i"), document.createElement("span")];
      name.textContent = format.toUpperCase();
      value.textContent = texts[format];
      value.dir = "ltr";
      line.append(name, value);
      line.insertAdjacentHTML("beforeend", copied === format ? DONE : COPY);
      line.addEventListener("click", () => copy(format));
      return line;
    }),
  );
  element("recent").replaceChildren(
    ...config.colorPicker.recent.map((other) => {
      const one = document.createElement("button");
      one.type = "button";
      one.style.setProperty("--color", other);
      one.setAttribute("aria-label", other);
      one.setAttribute("aria-pressed", String(other === color));
      one.addEventListener("click", () => {
        color = other;
        copy(config.colorPicker.format);
      });
      return one;
    }),
  );
}

async function copy(format: (typeof FORMATS)[number]) {
  const text = colorTexts(parseColor(color)!)[format];
  copied = (await invoke<boolean>("color_copy", { text }).catch(() => false)) ? format : null;
  element("said").textContent = copied ? t("colorpicker.copied", text) : "";
  draw();
}

async function read() {
  const state = await invoke<{ config: Config; language: string }>("color_state");
  config = state.config;
  translate(state.language);
  applyAppearance(config);
  color = config.colorPicker.recent[0] ?? "";
  // Taking it from the screen has copied it.
  copied = config.colorPicker.format;
  draw();
  stay(READ);
}

async function start() {
  blockReload();
  element("close").addEventListener("click", close);
  card.addEventListener("pointerenter", () => clearTimeout(leaving));
  card.addEventListener("pointerleave", () => stay(LEFT));
  await listen("color-picked", read);
  await read();
  await invoke("color_window", { shown: true });
}

start().catch((error) => {
  console.error(error);
  close();
});
