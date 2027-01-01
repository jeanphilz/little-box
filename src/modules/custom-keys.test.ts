import { beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

import { t, translate } from "../i18n";
import { renderers, state } from "../state";
import { initCustomKeys } from "./custom-keys";

function setupDom() {
  document.body.innerHTML = `
    <div id="error" hidden></div>
    <div id="custom-keyboard"></div>
    <span id="custom-key"></span>
    <input id="custom-chars" />
    <select id="custom-layout"></select>
    <button id="custom-save" type="button"></button>
    <ul id="custom-list"></ul>
    <p id="custom-empty"></p>
  `;
}

function setupState() {
  state.platform = { os: "linux", wayland: true, command: "little-box" };
  state.language = "en";
  state.error = null;
  state.hotCoffeeError = null;
  state.accentLanguages = ["fr", "ext"];
  state.autostart = false;
  state.sounds = [];
  state.customSound = false;
  state.refused = [];
  state.overridden = [];
  state.quickAccent = false;
  state.version = "1.0.0";
  state.config = {
    version: 1,
    general: {
      language: "en",
      theme: "auto",
      palette: "default",
      accent: "ink",
      icons: "vivid",
      uiScale: 100,
      animations: true,
      openWindowOnStart: false,
      quitOnClose: false,
      showTour: false,
    },
    accents: {
      enabled: true,
      holdMs: 400,
      languages: ["fr", "ext"],
      excludedApps: [],
      disableInFullscreen: true,
      autoHide: false,
      autoHideSecs: 5,
      popupScale: 100,
      custom: [],
    },
    remap: { enabled: true, rules: [] },
    keyDisplay: {
      enabled: false,
      mode: "all",
      chosen: [],
      position: "bottom-center",
      scale: 100,
      durationSecs: 2,
      excludedApps: [],
    },
    sound: { enabled: false, sound: "thock", volume: 50, release: false, excludedApps: [] },
    clipboard: { enabled: true, hotkey: [0x38, 0x2a, 0x2f], maxItems: 50, images: true },
    launcher: {
      enabled: true,
      hotkey: [0x1d, 0x38, 0x39],
      folders: [],
      drives: {},
      minimized: true,
      unfolded: false,
      searchEngine: "google",
      searchUrl: "",
      disabledPlugins: [],
      links: [],
      keepReady: true,
      learn: true,
      everything: true,
      media: true,
      lyrics: false,
      foldersShown: true,
    },
    snippets: {
      enabled: false,
      trigger: "instant",
      followCase: true,
      plainEnter: false,
      items: [],
      excludedApps: [],
    },
    memory: { apps: [], services: [] },
    hotCoffee: { enabled: false, keepDisplay: true },
    colorPicker: { enabled: false, hotkey: [0x38, 0x2a, 0x2e], format: "hex", recent: [] },
    widgets: {
      enabled: false,
      tiles: [],
      screen: "",
      place: null,
      note: "",
      photos: "",
      zones: [],
      countdown: { date: "", name: "" },
      capsule: {
        enabled: false,
        corner: "top-right",
        front: true,
        stays: false,
        sound: true,
        saver: true,
        without: [],
      },
    },
  };
}

describe("initCustomKeys", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    renderers.length = 0;
    localStorage.clear();
    translate("en");
    setupDom();
    setupState();
  });

  it("renders valid BCP-47 layouts and the clickable keyboard without errors", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "key_chars") return [[0x1e, "a"]];
      if (command === "keyboard_layouts") {
        return [
          { id: "us", locale: "en-US", sample: "qwerty" },
          { id: "fr", locale: "fr", sample: "azerty" },
          { id: "de", locale: "de", sample: "qwertz" },
        ];
      }
      return null;
    });

    const page = initCustomKeys();
    await page.show();

    const error = document.getElementById("error") as HTMLElement;
    const select = document.getElementById("custom-layout") as HTMLSelectElement;
    const keycaps = document.querySelectorAll("#custom-keyboard .keycap");

    expect(error.hidden).toBe(true);
    expect(keycaps.length).toBeGreaterThan(40);
    expect(Array.from(select.options).map((o) => o.value)).toEqual(["", "us", "fr", "de"]);
    expect(select.options[1].textContent).toContain("(qwerty)");
    expect(select.options[2].textContent).toContain("(azerty)");
  });

  it("falls back safely on invalid or unexpected locale values and still renders the keyboard", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "key_chars") return [[0x1e, "a"]];
      if (command === "keyboard_layouts") {
        return [
          { id: "us", locale: "English (US)", sample: "qwerty" },
          { id: "custom_1", locale: "bad_locale", sample: "qwerty" },
          { id: "dvorak", locale: "und", sample: "qwerty" },
          { id: "raw", locale: "", sample: "" },
        ];
      }
      return null;
    });

    const page = initCustomKeys();
    await page.show();

    const error = document.getElementById("error") as HTMLElement;
    const select = document.getElementById("custom-layout") as HTMLSelectElement;
    const keycaps = document.querySelectorAll("#custom-keyboard .keycap");

    expect(error.hidden).toBe(true);
    expect(keycaps.length).toBeGreaterThan(40);
    expect(select.options[1].textContent).toBe("English (US) (qwerty)");
    expect(select.options[2].textContent).toBe("bad_locale (qwerty)");
    expect(select.options[3].textContent).toBe("dvorak (qwerty)");
    expect(select.options[4].textContent).toBe("raw");
  });

  it("shows a layout-specific error instead of error.engine, still draws the keyboard, and clears on hide", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "key_chars") return [[0x1e, "a"]];
      if (command === "keyboard_layouts") throw new Error("xkb unavailable");
      return null;
    });

    const page = initCustomKeys();
    await page.show();

    const error = document.getElementById("error") as HTMLElement;
    const keycaps = document.querySelectorAll("#custom-keyboard .keycap");

    expect(error.hidden).toBe(false);
    expect(error.textContent).toContain(t("error.layouts"));
    expect(error.textContent).not.toContain(t("error.engine"));
    expect(keycaps.length).toBeGreaterThan(40);

    page.hide();
    expect(error.hidden).toBe(true);
    expect(error.textContent).toBe("");
  });

  it("does not leak an error banner if hidden before an in-flight show() rejects", async () => {
    let rejectLayouts!: (reason: unknown) => void;
    let layoutsStarted!: () => void;
    const waitLayoutsStarted = new Promise<void>((resolve) => {
      layoutsStarted = resolve;
    });
    invokeMock.mockImplementation((command: string) => {
      if (command === "key_chars") return Promise.resolve([[0x1e, "a"]]);
      if (command === "keyboard_layouts") {
        layoutsStarted();
        return new Promise((_resolve, reject) => {
          rejectLayouts = reject;
        });
      }
      return Promise.resolve(null);
    });

    const page = initCustomKeys();
    const pending = page.show();
    await waitLayoutsStarted;

    page.hide();
    rejectLayouts(new Error("late failure"));
    await pending;

    const error = document.getElementById("error") as HTMLElement;
    expect(error.hidden).toBe(true);
    expect(error.textContent).toBe("");
  });

  it("saves custom characters scoped to a Linux XKB layout", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "key_chars") return [[0x03, "2"]];
      if (command === "keyboard_layouts") {
        return [{ id: "fr", locale: "fr", sample: "azerty" }];
      }
      if (command === "save_config") {
        return {
          config: state.config,
          language: "en",
          refused: [],
          overridden: [],
          hotCoffeeError: null,
        };
      }
      return null;
    });

    const page = initCustomKeys();
    await page.show();

    const keycap = Array.from(
      document.querySelectorAll<HTMLButtonElement>("#custom-keyboard .keycap"),
    ).find((cap) => cap.textContent === "2");
    expect(keycap).toBeDefined();
    keycap?.click();

    const select = document.getElementById("custom-layout") as HTMLSelectElement;
    const input = document.getElementById("custom-chars") as HTMLInputElement;
    const saveButton = document.getElementById("custom-save") as HTMLButtonElement;

    select.value = "fr";
    select.dispatchEvent(new Event("change"));
    input.value = "€ @";
    saveButton.click();

    expect(state.config.accents.custom).toEqual([{ key: 0x03, chars: "€@", layout: "fr" }]);
    expect(invokeMock).toHaveBeenCalledWith("save_config", { config: state.config });
  });
});
