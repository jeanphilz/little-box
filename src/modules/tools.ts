// "Clipboard" and "Launcher" modules.

import { invoke } from "@tauri-apps/api/core";

import { t } from "../i18n";
import { CUSTOM, ENGINES, validTemplate } from "../search-engines";
import { element, renderers, save, state } from "../state";
import { hotkeyField } from "./hotkey";

export function initClipboard() {
  const enabled = element<HTMLInputElement>("clipboard-enabled");
  const max = element<HTMLInputElement>("clipboard-max");
  const maxValue = element<HTMLOutputElement>("clipboard-max-value");
  const images = element<HTMLInputElement>("clipboard-images");

  renderers.push(() => {
    enabled.checked = state.config.clipboard.enabled;
    max.value = String(state.config.clipboard.maxItems);
    maxValue.textContent = max.value;
    images.checked = state.config.clipboard.images;
  });
  images.addEventListener("change", () => {
    state.config.clipboard.images = images.checked;
    save();
  });
  enabled.addEventListener("change", () => {
    state.config.clipboard.enabled = enabled.checked;
    save();
  });
  max.addEventListener("input", () => {
    maxValue.textContent = max.value;
  });
  max.addEventListener("change", () => {
    state.config.clipboard.maxItems = Number(max.value);
    save();
  });
  element("clipboard-forget").addEventListener("click", () => invoke("clear_history"));
  return hotkeyField("clipboard", "clipboard");
}

interface SearchPlaces {
  drives: { path: string; label: string; internal: boolean; on: boolean }[];
  full: boolean;
}

/** Drives searched by the launcher, one switch each. */
function drivesField() {
  const box = element("launcher-drives-box");
  const list = element("launcher-drives");
  let asked = 0;

  async function show() {
    const current = ++asked;
    const { drives, full } = await invoke<SearchPlaces>("launcher_drives");
    if (current !== asked) return;
    element("launcher-full").hidden = !full;
    box.hidden = !drives.length;
    const focused = document.activeElement instanceof HTMLInputElement ? document.activeElement.dataset.drive : undefined;
    list.replaceChildren(
      ...drives.map(({ path, label, internal, on }) => {
        const line = document.createElement("label");
        line.className = "line";
        const name = document.createElement("span");
        const letter = path.replace(/\\$/, "");
        name.textContent = `${label || t(internal ? "disk.drive" : "launcher.driveOther")} (${letter})`;
        name.dir = "auto";
        const input = document.createElement("input");
        input.type = "checkbox";
        input.className = "switch";
        input.setAttribute("role", "switch");
        input.dataset.drive = path;
        input.checked = on;
        input.addEventListener("change", () => {
          state.config.launcher.drives = { ...state.config.launcher.drives, [path]: input.checked };
          save();
        });
        line.append(name, input);
        return line;
      }),
    );
    if (focused) list.querySelector<HTMLInputElement>(`[data-drive="${CSS.escape(focused)}"]`)?.focus();
  }

  return () => void show().catch((error) => console.error(error));
}

/** The Windows key alone, in place of the Start menu: only once it was read. */
const LONE_WIN = 0x15b;
const usual = [0x38, 0x39];

function winKeyField() {
  const line = element("launcher-win-line");
  const input = element<HTMLInputElement>("launcher-win");
  const dialog = element<HTMLDialogElement>("win-warning");
  /** The shortcut to come back to. */
  let before = usual;
  const alone = () => state.config.launcher.hotkey.length === 1 && state.config.launcher.hotkey[0] === LONE_WIN;

  renderers.push(() => {
    line.hidden = state.platform.os !== "windows";
    input.checked = alone();
    if (!alone()) before = state.config.launcher.hotkey;
  });

  function ask() {
    input.checked = alone();
    if (state.platform.os !== "windows" || alone() || dialog.open) return;
    dialog.returnValue = "";
    dialog.showModal();
  }
  dialog.addEventListener("close", () => {
    if (dialog.returnValue !== "on") return;
    state.config.launcher.hotkey = [LONE_WIN];
    save();
  });
  input.addEventListener("change", () => {
    if (input.checked) return ask();
    state.config.launcher.hotkey = before;
    save();
  });
  return ask;
}

export function initLauncher() {
  const askWinKey = winKeyField();
  const showDrives = drivesField();
  const enabled = element<HTMLInputElement>("launcher-enabled");
  const folders = element<HTMLTextAreaElement>("launcher-folders");
  const minimized = element<HTMLInputElement>("launcher-minimized");
  const shapes = document.querySelectorAll<HTMLButtonElement>("[data-unfolded]");
  const engine = element<HTMLSelectElement>("launcher-engine");
  const custom = element("launcher-custom");
  const address = element<HTMLInputElement>("launcher-search-url");
  const invalid = element("launcher-search-invalid");

  /** The custom address is only offered, and checked, when it is the choice. */
  function showAddress() {
    const chosen = engine.value === CUSTOM;
    custom.hidden = !chosen;
    invalid.hidden = !chosen || validTemplate(address.value);
  }

  renderers.push(() => {
    // The engines keep their own names; only the custom choice is translated.
    engine.replaceChildren(
      ...ENGINES.map(({ id, name }) => new Option(name, id)),
      new Option(t("launcher.engineCustom"), CUSTOM),
    );
    engine.value = state.config.launcher.searchEngine;
    address.value = state.config.launcher.searchUrl;
    showAddress();
    folders.placeholder = state.platform.os === "linux" ? "/home/…/Projects" : "D:\\Projects";
    enabled.checked = state.config.launcher.enabled;
    folders.value = state.config.launcher.folders.join("\n");
    minimized.checked = state.config.launcher.minimized;
    for (const shape of shapes) shape.setAttribute("aria-pressed", String(shape.dataset.unfolded === String(state.config.launcher.unfolded)));
    showDrives();
  });
  for (const shape of shapes) {
    shape.addEventListener("click", () => {
      state.config.launcher.unfolded = shape.dataset.unfolded === "true";
      save();
    });
  }
  minimized.addEventListener("change", () => {
    state.config.launcher.minimized = minimized.checked;
    save();
  });
  engine.addEventListener("change", () => {
    state.config.launcher.searchEngine = engine.value;
    showAddress();
    save();
  });
  address.addEventListener("input", showAddress);
  address.addEventListener("change", () => {
    state.config.launcher.searchUrl = address.value.trim();
    showAddress();
    save();
  });
  enabled.addEventListener("change", () => {
    state.config.launcher.enabled = enabled.checked;
    save();
  });
  folders.addEventListener("change", () => {
    state.config.launcher.folders = folders.value.split("\n");
    save();
  });
  return hotkeyField("launcher", "launcher", askWinKey);
}
