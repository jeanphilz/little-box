// "General" module: language, theme, automatic start, about.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon, type ColorIconName } from "../color-icons";
import { t } from "../i18n";
import { element, renderers, save, showError, state, type Theme } from "../state";

interface UpdateCheck {
  state: "upToDate" | "available" | "dev" | "store" | "error";
  version: string;
}

interface WindowsSetting {
  id: string;
  off: boolean;
  held: boolean;
}

export function initGeneral(): { show(): void; hide(): void } {
  const language = element<HTMLSelectElement>("ui-language");
  const themes = document.querySelectorAll<HTMLButtonElement>("[data-theme-choice]");
  const startup = document.querySelectorAll<HTMLButtonElement>("[data-open-window]");
  const autostart = element<HTMLInputElement>("autostart");
  const versions = document.querySelectorAll(".app-version");
  const closing = document.querySelectorAll<HTMLButtonElement>("[data-quit-on-close]");
  const palette = element<HTMLSelectElement>("palette");
  const swatches = document.querySelectorAll<HTMLButtonElement>("[data-accent-choice]");
  const scale = element<HTMLInputElement>("ui-scale");
  const animations = element<HTMLInputElement>("animations");
  const scaleValue = element<HTMLOutputElement>("ui-scale-value");

  // The three styles of icons, each shown in its own style.
  const looks = document.querySelectorAll<HTMLButtonElement>("[data-icon-look]");
  const shown: ColorIconName[] = ["launcher", "snippets", "clipboard", "accents", "memory"];
  for (const button of looks) {
    const look = button.dataset.iconLook;
    if (!look) continue;
    const row = document.createElement("span");
    row.className = "icon-look-row";
    for (const name of shown) {
      const icon = colorIcon(name);
      icon.setAttribute("data-look", look);
      row.append(icon);
    }
    button.prepend(row);
    button.addEventListener("click", () => {
      state.config.general.icons = look;
      save();
    });
  }

  // Windows settings: their state comes from Windows, not from our file.
  const windows = document.querySelectorAll<HTMLInputElement>("[data-windows]");
  let settings: WindowsSetting[] = [];

  function drawWindows() {
    for (const checkbox of windows) {
      const setting = settings.find((known) => known.id === checkbox.dataset.windows);
      checkbox.checked = setting?.held ?? false;
      // Turned off by someone else: nothing to do or to restore.
      const already = Boolean(setting?.off && !setting.held);
      checkbox.disabled = setting === undefined || already;
      const note = document.querySelector<HTMLElement>(`[data-windows-off="${checkbox.dataset.windows}"]`);
      if (note) note.hidden = !already;
    }
    element("windows-panel").hidden = settings.length === 0;
  }

  async function readWindows(command: string, args?: Record<string, unknown>) {
    try {
      settings = await invoke<WindowsSetting[]>(command, args);
      showError();
    } catch (error) {
      showError("error.engine", error);
    }
    drawWindows();
  }

  for (const checkbox of windows) {
    checkbox.addEventListener("change", () =>
      readWindows("set_windows_setting", { id: checkbox.dataset.windows, off: checkbox.checked }),
    );
  }

  /** Highlights the selected button of a choice group. */
  function mark(button: HTMLButtonElement, active: boolean) {
    button.classList.toggle("lb-btn-solid", active);
    button.setAttribute("aria-pressed", String(active));
  }

  renderers.push(() => {
    language.value = state.config.general.language;
    for (const button of themes) {
      mark(button, button.dataset.themeChoice === state.config.general.theme);
    }
    for (const button of startup) {
      mark(button, button.dataset.openWindow === String(state.config.general.openWindowOnStart));
    }
    palette.value = state.config.general.palette;
    for (const swatch of swatches) {
      const active = swatch.dataset.accentChoice === state.config.general.accent;
      swatch.setAttribute("aria-pressed", String(active));
    }
    for (const button of looks) {
      button.setAttribute("aria-pressed", String(button.dataset.iconLook === state.config.general.icons));
    }
    animations.checked = state.config.general.animations;
    scale.value = String(state.config.general.uiScale);
    scaleValue.textContent = `${scale.value} %`;
    autostart.checked = state.autostart;
    drawWindows();
    for (const version of versions) version.textContent = state.version;
    for (const button of closing) {
      mark(button, button.dataset.quitOnClose === String(state.config.general.quitOnClose));
    }
  });

  language.addEventListener("change", () => {
    state.config.general.language = language.value;
    save();
  });

  for (const button of themes) {
    button.addEventListener("click", () => {
      state.config.general.theme = button.dataset.themeChoice as Theme;
      save();
    });
  }

  for (const button of startup) {
    button.addEventListener("click", () => {
      state.config.general.openWindowOnStart = button.dataset.openWindow === "true";
      save();
    });
  }

  for (const button of closing) {
    button.addEventListener("click", () => {
      state.config.general.quitOnClose = button.dataset.quitOnClose === "true";
      save();
    });
  }

  palette.addEventListener("change", () => {
    state.config.general.palette = palette.value;
    save();
  });

  for (const swatch of swatches) {
    swatch.addEventListener("click", () => {
      if (!swatch.dataset.accentChoice) return;
      state.config.general.accent = swatch.dataset.accentChoice;
      save();
    });
  }
  animations.addEventListener("change", () => {
    state.config.general.animations = animations.checked;
    save();
  });
  scale.addEventListener("input", () => {
    scaleValue.textContent = `${scale.value} %`;
  });
  scale.addEventListener("change", () => {
    state.config.general.uiScale = Number(scale.value);
    save();
  });

  // "Check for updates": asks the updater, then offers to install what it found.
  const check = element<HTMLButtonElement>("update-check");
  const install = element<HTMLButtonElement>("update-install");
  const updateStatus = element("update-status");
  const say = (text: string) => {
    updateStatus.textContent = text;
    updateStatus.hidden = text.length === 0;
  };

  check.addEventListener("click", async () => {
    check.disabled = true;
    install.hidden = true;
    say(t("update.checking"));
    try {
      const result = await invoke<UpdateCheck>("check_update");
      install.hidden = result.state !== "available";
      say(
        {
          upToDate: t("update.upToDate"),
          available: t("update.available", result.version),
          dev: t("update.dev"),
          store: t("update.store"),
          error: t("update.error"),
        }[result.state],
      );
    } catch {
      say(t("update.error"));
    }
    check.disabled = false;
  });

  install.addEventListener("click", async () => {
    check.disabled = true;
    install.disabled = true;
    const label = install.textContent;
    install.textContent = t("status.installing");
    try {
      await invoke("install_update");
    } catch {
      say(t("status.failed"));
      install.textContent = label;
      install.disabled = false;
      check.disabled = false;
    }
  });

  autostart.addEventListener("change", async () => {
    try {
      await invoke("set_autostart", { enabled: autostart.checked });
      state.autostart = autostart.checked;
      showError();
    } catch (error) {
      autostart.checked = state.autostart;
      showError("error.autostart", error);
    }
  });

  return {
    show: () => void readWindows("windows_settings"),
    hide() {},
  };
}
