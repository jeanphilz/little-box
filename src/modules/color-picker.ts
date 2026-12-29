// "Colour picker" module: a colour of the screen, copied in the chosen notation.

import { invoke } from "@tauri-apps/api/core";

import { t } from "../i18n";
import { colorTexts, parseColor } from "../launcher/colors";
import { element, renderers, save, state, type Config } from "../state";
import { hotkeyField } from "./hotkey";

type Format = Config["colorPicker"]["format"];

const written = (color: string, format: Format) => {
  const parsed = parseColor(color);
  return parsed ? colorTexts(parsed)[format] : color;
};

export function initColorPicker() {
  const enabled = element<HTMLInputElement>("colorpicker-enabled");
  const pick = element<HTMLButtonElement>("colorpicker-pick");
  const failed = element("colorpicker-failed");
  const list = element("colorpicker-recent");
  const said = element("colorpicker-said");
  const forget = element("colorpicker-forget");
  const formats = element("colorpicker-formats").querySelectorAll<HTMLButtonElement>("button");
  const picker = () => state.config.colorPicker;

  async function copy(color: string) {
    const text = written(color, picker().format);
    const done = await invoke<boolean>("color_copy", { text }).catch(() => false);
    said.textContent = done ? t("colorpicker.copied", text) : "";
  }

  renderers.push(() => {
    const { recent, format } = picker();
    enabled.checked = picker().enabled;
    for (const button of formats) {
      const active = button.dataset.format === format;
      button.classList.toggle("lb-btn-solid", active);
      button.setAttribute("aria-pressed", String(active));
    }
    element("colorpicker-example").textContent = written(recent[0] ?? "#ff8800", format);
    element("colorpicker-none").hidden = recent.length > 0;
    forget.hidden = !recent.length;
    list.replaceChildren(
      ...recent.map((color) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "picked-color";
        button.dir = "ltr";
        const swatch = document.createElement("span");
        swatch.style.background = color;
        button.append(swatch, written(color, format));
        button.addEventListener("click", () => copy(color));
        return button;
      }),
    );
  });

  pick.addEventListener("click", async () => {
    failed.hidden = true;
    said.textContent = "";
    pick.disabled = true;
    try {
      await invoke("color_pick");
    } catch (error) {
      console.error(error);
      failed.hidden = false;
    }
    pick.disabled = false;
  });
  enabled.addEventListener("change", () => {
    picker().enabled = enabled.checked;
    save();
  });
  for (const button of formats) {
    button.addEventListener("click", () => {
      picker().format = button.dataset.format as Format;
      save();
    });
  }
  forget.addEventListener("click", () => {
    said.textContent = "";
    invoke("color_forget").catch((error) => console.error(error));
  });
  return hotkeyField("colorpicker", "colorPicker");
}
