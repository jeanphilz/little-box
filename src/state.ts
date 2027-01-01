// State shared between modules, and exchanges with the application.

import { invoke } from "@tauri-apps/api/core";

import { joinColon, setPlatform, t, translate, type Key } from "./i18n";
import type { Tile } from "./widgets/layout";

export type Theme = "auto" | "light" | "dark";

export interface Config {
  version: number;
  general: {
    language: string;
    theme: Theme;
    /** Colour theme: `default`, `absolutely`, `ayu`, `catppuccin` or `everforest`. */
    palette: string;
    accent: string;
    /** Style of the coloured icons: `duo`, `vivid` or `soft`. */
    icons: string;
    uiScale: number;
    /** Springs, in every window. */
    animations: boolean;
    openWindowOnStart: boolean;
    quitOnClose: boolean;
    /** The getting started tour is still to be shown. */
    showTour: boolean;
  };
  accents: {
    enabled: boolean;
    holdMs: number;
    languages: string[];
    excludedApps: string[];
    disableInFullscreen: boolean;
    autoHide: boolean;
    autoHideSecs: number;
    popupScale: number;
    custom: { key: number; chars: string; layout: string }[];
  };
  remap: {
    enabled: boolean;
    rules: { from: number; to: number[] }[];
  };
  keyDisplay: {
    enabled: boolean;
    mode: "all" | "chosen";
    /** Combinations shown in "chosen" mode, modifiers first. */
    chosen: number[][];
    position: string;
    scale: number;
    durationSecs: number;
    excludedApps: string[];
  };
  sound: {
    enabled: boolean;
    sound: string;
    volume: number;
    release: boolean;
    excludedApps: string[];
  };
  clipboard: {
    enabled: boolean;
    hotkey: number[];
    maxItems: number;
    images: boolean;
  };
  launcher: {
    enabled: boolean;
    hotkey: number[];
    folders: string[];
    /** Drives switched on or off by hand, on Windows; the others follow the default. */
    drives: Record<string, boolean>;
    minimized: boolean;
    /** Open with the home screen, not with the bar alone. */
    unfolded: boolean;
    /** Id of a preset engine, or `custom`. */
    searchEngine: string;
    /** Address of the `custom` engine, with `{query}` in it. */
    searchUrl: string;
    /** Ids of `PLUGINS` (src/launcher/plugins.ts). */
    disabledPlugins: string[];
    links: { keyword: string; name: string; url: string }[];
    keepReady: boolean;
    learn: boolean;
    /** Search the whole computer with Everything (Windows). */
    everything: boolean;
    /** Show what is being played on the home screen. */
    media: boolean;
    /** Look for the lyrics of what is played on lrclib.net. */
    lyrics: boolean;
    /** Show the usual folders on the home screen. */
    foldersShown: boolean;
  };
  snippets: {
    enabled: boolean;
    trigger: "suggest" | "instant" | "delimiter";
    followCase: boolean;
    plainEnter: boolean;
    items: { abbreviation: string; label: string; text: string }[];
    excludedApps: string[];
  };
  memory: {
    apps: string[];
    services: string[];
  };
  hotCoffee: {
    enabled: boolean;
    keepDisplay: boolean;
  };
  colorPicker: {
    /** Its shortcut only: the button of the page always works. */
    enabled: boolean;
    hotkey: number[];
    format: "hex" | "rgb" | "hsl";
    /** "#rrggbb", the latest first. */
    recent: string[];
  };
  widgets: {
    enabled: boolean;
    /** In their order in the grid. */
    tiles: Tile[];
    /** Name of the chosen screen; empty for the main one. */
    screen: string;
    /** City of the weather. */
    place: { name: string; region: string; latitude: number; longitude: number } | null;
    note: string;
    /** Folder of the pictures; empty until one is chosen. */
    photos: string;
    /** Time zones of the world clock; a few big cities without any. */
    zones: string[];
    /** Day that is waited for, "2027-07-14"; empty until one is chosen. */
    countdown: { date: string; name: string };
    capsule: Capsule;
  };
}

/** As `CapsuleConfig` in src-tauri/crates/lb-core/src/capsule.rs. */
export interface Capsule {
  enabled: boolean;
  corner: "top-left" | "top-center" | "top-right" | "bottom-left" | "bottom-right";
  front: boolean;
  stays: boolean;
  sound: boolean;
  /** It can grow into the screen saver. */
  saver: boolean;
  /** Activities that are not told. */
  without: string[];
}

/** What differs from one system to another. */
export interface Platform {
  os: "windows" | "linux";
  wayland: boolean;
  keyboardEngine?: boolean;
  portalShortcuts?: boolean;
  windowControl?: boolean;
  /** Command to give to a shortcut created in the system settings. */
  command: string;
}

export interface SettingsState {
  platform: Platform;
  config: Config;
  language: string;
  accentLanguages: string[];
  autostart: boolean;
  sounds: string[];
  customSound: boolean;
  refused: string[];
  /** Shortcuts that little-box takes over from Windows. */
  overridden: string[];
  quickAccent: boolean;
  version: string;
  error: string | null;
  hotCoffeeError: string | null;
}

export const state = {} as SettingsState;

/** Each module redraws its controls after a change. */
export const renderers: (() => void)[] = [];

export function element<T extends HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}

let persistentError = false;

export function showError(key?: Key, detail?: unknown, options?: { persistent?: boolean }) {
  const box = element("error");
  box.textContent = key ? joinColon(t(key), String(detail)) : "";
  box.hidden = !key;
  persistentError = Boolean(key && options?.persistent);
}

/** Clears page-scoped errors when leaving a view, keeping any global engine error. */
export function clearPageError() {
  if (persistentError) return;
  if (state.error) {
    showError("error.engine", state.error, { persistent: true });
  } else {
    showError();
  }
}

const darkSystem = window.matchMedia("(prefers-color-scheme: dark)");

export function applyAppearance(config: Config) {
  const { theme, palette, accent, icons, uiScale, animations } = config.general;
  const root = document.documentElement;
  root.dataset.style = "flat";
  root.dataset.palette = palette;
  root.dataset.accent = accent;
  root.dataset.icons = icons;
  root.dataset.motion = animations ? "on" : "off";
  const content = document.querySelector<HTMLElement>("[data-scaled]");
  if (content) content.style.zoom = String(uiScale / 100);
  const dark = theme === "dark" || (theme === "auto" && darkSystem.matches);
  document.documentElement.classList.toggle("dark", dark);
}

darkSystem.addEventListener("change", () => state.config && applyAppearance(state.config));

/** Shows what applies to this system and this session:
    `data-platform="windows|linux"`, `data-session="wayland|direct"`,
    `data-shortcuts="direct|manual"` (portal shortcuts on Wayland),
    `data-window-control="unsupported"` (Wayland compositors without window control),
    `data-keyboard-notice` (shown on Linux only when the keyboard engine is unavailable). */
function showPlatform({ os, wayland, keyboardEngine, portalShortcuts, windowControl, command }: Platform) {
  for (const node of document.querySelectorAll<HTMLElement>("[data-platform]")) {
    node.hidden = node.dataset.platform !== os;
  }
  for (const node of document.querySelectorAll<HTMLElement>("[data-session]")) {
    node.hidden = (node.dataset.session === "wayland") !== wayland;
  }
  for (const node of document.querySelectorAll<HTMLElement>("[data-keyboard-notice]")) {
    node.hidden = os !== "linux" || Boolean(keyboardEngine);
  }
  const directShortcuts = !wayland || Boolean(portalShortcuts);
  for (const node of document.querySelectorAll<HTMLElement>("[data-shortcuts]")) {
    node.hidden = (node.dataset.shortcuts === "direct") !== directShortcuts;
  }
  const hasWindowControl = windowControl ?? !wayland;
  for (const node of document.querySelectorAll<HTMLElement>("[data-window-control]")) {
    node.hidden = (node.dataset.windowControl === "unsupported") === hasWindowControl;
  }
  for (const node of document.querySelectorAll<HTMLElement>("[data-command]")) {
    node.textContent = `${command} ${node.dataset.command}`;
  }
}

export function render() {
  setPlatform(state.platform.os);
  showPlatform(state.platform);
  translate(state.language);
  applyAppearance(state.config);
  for (const renderer of renderers) renderer();
}

export async function load() {
  Object.assign(state, await invoke<SettingsState>("get_state"));
  render();
  if (state.error) showError("error.engine", state.error, { persistent: true });
}

export async function save() {
  try {
    const saved = await invoke<
      Pick<SettingsState, "config" | "language" | "refused" | "overridden" | "hotCoffeeError">
    >("save_config", { config: state.config });
    Object.assign(state, saved);
    showError();
  } catch (error) {
    showError("error.save", error);
  }
  render();
}
