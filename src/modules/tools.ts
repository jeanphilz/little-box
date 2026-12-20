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

export function initLauncher() {
  const enabled = element<HTMLInputElement>("launcher-enabled");
  const folders = element<HTMLTextAreaElement>("launcher-folders");
  const minimized = element<HTMLInputElement>("launcher-minimized");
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
  });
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
  return hotkeyField("launcher", "launcher");
}
