import { beforeEach, describe, expect, it, vi } from "vitest";

function makeConfig() {
  return {
    version: 1,
    general: {
      language: "en",
      theme: "auto" as const,
      palette: "catppuccin",
      accent: "ink",
      icons: "vivid",
      uiScale: 110,
      animations: true,
      openWindowOnStart: false,
      quitOnClose: false,
      showTour: false,
    },
    accents: {
      enabled: true,
      holdMs: 250,
      languages: ["fr", "ext"],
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
      mode: "all" as const,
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
      trigger: "instant" as const,
      followCase: true,
      plainEnter: false,
      items: [],
      excludedApps: [],
    },
    memory: { apps: [], services: [] },
    hotCoffee: { enabled: false, keepDisplay: true },
    colorPicker: { enabled: false, hotkey: [0x38, 0x2a, 0x2e], format: "hex" as const, recent: [] },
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
        corner: "top-right" as const,
        front: true,
        stays: false,
        sound: true,
        saver: true,
        without: [],
      },
    },
  };
}

describe("state", () => {
  beforeEach(() => {
    vi.resetModules();
    document.documentElement.className = "";
    delete document.documentElement.dataset.palette;
    delete document.documentElement.dataset.accent;
    document.body.innerHTML = `
      <div id="error" hidden></div>
      <main data-scaled></main>
      <section data-platform="windows">win</section>
      <section data-platform="linux">lin</section>
      <section data-session="wayland">wayland</section>
      <section data-session="direct">direct</section>
      <section data-shortcuts="direct">direct-shortcuts</section>
      <section data-shortcuts="manual">manual-shortcuts</section>
      <section data-window-control="unsupported">wayland-memory-banner</section>
      <code data-command="--clipboard"></code>
    `;
  });

  it("applies appearance settings and follows dark system preference when theme is auto", async () => {
    vi.stubGlobal(
      "matchMedia",
      vi.fn(() => ({
        matches: true,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      })),
    );
    vi.doMock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

    const { applyAppearance } = await import("./state");
    const config = makeConfig();
    applyAppearance(config);

    expect(document.documentElement.dataset.palette).toBe("catppuccin");
    expect(document.documentElement.dataset.style).toBe("flat");
    expect(document.documentElement.dataset.accent).toBe("ink");
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(document.querySelector<HTMLElement>("[data-scaled]")?.style.zoom).toBe("1.1");

    applyAppearance({ ...config, general: { ...config.general, theme: "light" } });
    expect(document.documentElement.classList.contains("dark")).toBe(false);
  });

  it("renders platform/session visibility and surfaces save errors", async () => {
    const invokeMock = vi
      .fn()
      .mockResolvedValueOnce({
        platform: { os: "linux", wayland: true, command: "little-box" },
        config: makeConfig(),
        language: "en",
        accentLanguages: ["fr", "ext"],
        autostart: false,
        sounds: ["thock"],
        customSound: false,
        refused: [],
        overridden: [],
        quickAccent: false,
        version: "0.2.7",
        error: null,
        hotCoffeeError: null,
      })
      .mockRejectedValueOnce("disk full");

    vi.doMock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
    const { load, save, showError } = await import("./state");

    await load();
    expect(document.querySelector<HTMLElement>('[data-platform="windows"]')?.hidden).toBe(true);
    expect(document.querySelector<HTMLElement>('[data-platform="linux"]')?.hidden).toBe(false);
    expect(document.querySelector<HTMLElement>('[data-session="wayland"]')?.hidden).toBe(false);
    expect(document.querySelector<HTMLElement>('[data-session="direct"]')?.hidden).toBe(true);
    expect(document.querySelector<HTMLElement>('[data-shortcuts="direct"]')?.hidden).toBe(true);
    expect(document.querySelector<HTMLElement>('[data-shortcuts="manual"]')?.hidden).toBe(false);
    expect(document.querySelector<HTMLElement>("[data-command]")?.textContent).toBe(
      "little-box --clipboard",
    );

    await save();
    const err = document.getElementById("error");
    expect(err?.hidden).toBe(false);
    expect(err?.textContent).toBe("Settings not saved: disk full");

    showError();
    expect(err?.hidden).toBe(true);
  });

  it("clears page-scoped errors while preserving persistent engine errors", async () => {
    const invokeMock = vi.fn().mockResolvedValueOnce({
      platform: { os: "linux", wayland: true, command: "little-box" },
      config: makeConfig(),
      language: "en",
      accentLanguages: ["fr", "ext"],
      autostart: false,
      sounds: ["thock"],
      customSound: false,
      refused: [],
      overridden: [],
      quickAccent: false,
      version: "1.0.0",
      error: null,
      hotCoffeeError: null,
    });

    vi.doMock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
    const { clearPageError, load, showError, state } = await import("./state");

    await load();
    const err = document.getElementById("error");

    showError("error.layouts", "failed to query layouts");
    expect(err?.hidden).toBe(false);
    expect(err?.textContent).toContain("Could not load keyboard layouts");

    clearPageError();
    expect(err?.hidden).toBe(true);
    expect(err?.textContent).toBe("");

    // A persistent startup error stays visible across page navigation.
    state.error = "evdev denied";
    showError("error.engine", state.error, { persistent: true });
    clearPageError();
    expect(err?.hidden).toBe(false);
    expect(err?.textContent).toContain("evdev denied");

    // Replacing it temporarily with a page error restores the global error on navigation.
    showError("error.layouts", "temporary layout failure");
    expect(err?.textContent).toContain("temporary layout failure");
    clearPageError();
    expect(err?.hidden).toBe(false);
    expect(err?.textContent).toContain("evdev denied");
  });

  it("hides the Wayland memory warning when windowControl is supported (Hyprland/Sway)", async () => {
    const invokeMock = vi
      .fn()
      .mockResolvedValueOnce({
        platform: {
          os: "linux",
          wayland: true,
          windowControl: true,
          command: "little-box",
        },
        config: makeConfig(),
        language: "en",
        accentLanguages: ["fr"],
        autostart: false,
        sounds: [],
        customSound: false,
        refused: [],
        overridden: [],
        quickAccent: false,
        version: "1.0.0",
        error: null,
        hotCoffeeError: null,
      })
      .mockResolvedValueOnce({
        platform: {
          os: "linux",
          wayland: true,
          windowControl: false,
          command: "little-box",
        },
        config: makeConfig(),
        language: "en",
        accentLanguages: ["fr"],
        autostart: false,
        sounds: [],
        customSound: false,
        refused: [],
        overridden: [],
        quickAccent: false,
        version: "1.0.0",
        error: null,
        hotCoffeeError: null,
      });

    vi.doMock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
    const { load } = await import("./state");

    await load();
    expect(document.querySelector<HTMLElement>('[data-window-control="unsupported"]')?.hidden).toBe(
      true,
    );

    await load();
    expect(document.querySelector<HTMLElement>('[data-window-control="unsupported"]')?.hidden).toBe(
      false,
    );
  });
});
