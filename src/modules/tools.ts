// Modules « Presse-papiers » et « Lanceur ».

import { invoke } from "@tauri-apps/api/core";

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

  renderers.push(() => {
    folders.placeholder = state.platform.os === "linux" ? "/home/…/Projets" : "D:\\Projets";
    enabled.checked = state.config.launcher.enabled;
    folders.value = state.config.launcher.folders.join("\n");
    minimized.checked = state.config.launcher.minimized;
  });
  minimized.addEventListener("change", () => {
    state.config.launcher.minimized = minimized.checked;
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
