import { beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock, getCapturedHandler, setCapturedHandler } = vi.hoisted(() => {
  let handler: ((event: { key: number; pressed: boolean; time: number }) => void) | null = null;
  return {
    invokeMock: vi.fn(),
    getCapturedHandler: () => handler,
    setCapturedHandler: (cb: typeof handler) => {
      handler = cb;
    },
  };
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("../capture", () => ({
  startCapture: vi.fn(async (cb: Parameters<typeof setCapturedHandler>[0]) => {
    setCapturedHandler(cb);
  }),
  stopCapture: vi.fn(async () => {
    setCapturedHandler(null);
  }),
}));

import { translate } from "../i18n";
import { renderers, state } from "../state";
import { hotkeyField } from "./hotkey";

describe("hotkeyField", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    setCapturedHandler(null);
    renderers.length = 0;
    translate("en");
    document.body.innerHTML = `
      <div id="error" hidden></div>
      <button id="clip-hotkey"></button>
      <span id="clip-refused" hidden></span>
      <span id="clip-overridden" hidden></span>
    `;
    state.platform = { os: "windows", wayland: false, command: "little-box" };
    state.language = "en";
    state.refused = [];
    state.overridden = [];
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
        holdMs: 250,
        languages: [],
        excludedApps: [],
        disableInFullscreen: false,
        autoHide: false,
        autoHideSecs: 5,
        popupScale: 100,
        custom: [],
      },
      remap: { enabled: false, rules: [] },
      keyDisplay: {
        enabled: false,
        mode: "all",
        chosen: [],
        position: "bottomCenter",
        scale: 100,
        durationSecs: 2,
        excludedApps: [],
      },
      sound: { enabled: false, sound: "thock", volume: 80, release: false, excludedApps: [] },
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
  });

  it("records a valid non-Shift modifier shortcut and saves config", async () => {
    invokeMock.mockResolvedValue({
      config: state.config,
      language: "en",
      refused: [],
      overridden: [],
    });

    hotkeyField("clip", "clipboard");
    const button = document.getElementById("clip-hotkey") as HTMLButtonElement;
    button.click();
    await Promise.resolve();

    // Fake AltGr Ctrl (0x21d) must be ignored.
    getCapturedHandler()?.({ key: 0x21d, pressed: true, time: 1 });
    // Shift alone + Escape must cancel without committing Shift+Esc.
    getCapturedHandler()?.({ key: 0x2a, pressed: true, time: 2 });
    getCapturedHandler()?.({ key: 0x01, pressed: true, time: 3 });
    expect(state.config.clipboard.hotkey).toEqual([0x38, 0x2a, 0x2f]);

    button.click();
    await Promise.resolve();
    getCapturedHandler()?.({ key: 0x1d, pressed: true, time: 4 });
    getCapturedHandler()?.({ key: 0x38, pressed: true, time: 5 });
    getCapturedHandler()?.({ key: 0x2f, pressed: true, time: 6 });

    expect(state.config.clipboard.hotkey).toEqual([0x1d, 0x38, 0x2f]);
    expect(button.textContent).not.toContain("(left)");
    expect(button.textContent).not.toContain("(right)");
    expect(button.textContent).not.toContain("⇧");
    expect(invokeMock).toHaveBeenCalledWith("save_config", { config: state.config });
  });
});
