// Module « Général » : langue, thème, démarrage automatique, à propos.

import { invoke } from "@tauri-apps/api/core";

import { element, renderers, save, showError, state, type Theme } from "../state";

export function initGeneral() {
  const language = element<HTMLSelectElement>("ui-language");
  const themes = document.querySelectorAll<HTMLButtonElement>("[data-theme-choice]");
  const startup = document.querySelectorAll<HTMLButtonElement>("[data-open-window]");
  const autostart = element<HTMLInputElement>("autostart");
  const version = element("version");
  const styles = document.querySelectorAll<HTMLButtonElement>("[data-style-choice]");
  const swatches = document.querySelectorAll<HTMLButtonElement>("[data-accent-choice]");
  const scale = element<HTMLInputElement>("ui-scale");
  const scaleValue = element<HTMLOutputElement>("ui-scale-value");

  /** Met en évidence le bouton retenu d'un groupe de choix. */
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
    for (const button of styles) {
      mark(button, button.dataset.styleChoice === state.config.general.style);
    }
    for (const swatch of swatches) {
      const active = swatch.dataset.accentChoice === state.config.general.accent;
      swatch.setAttribute("aria-pressed", String(active));
    }
    scale.value = String(state.config.general.uiScale);
    scaleValue.textContent = `${scale.value} %`;
    autostart.checked = state.autostart;
    version.textContent = state.version;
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

  for (const button of styles) {
    button.addEventListener("click", () => {
      state.config.general.style = button.dataset.styleChoice!;
      save();
    });
  }
  for (const swatch of swatches) {
    swatch.addEventListener("click", () => {
      state.config.general.accent = swatch.dataset.accentChoice!;
      save();
    });
  }
  scale.addEventListener("input", () => {
    scaleValue.textContent = `${scale.value} %`;
  });
  scale.addEventListener("change", () => {
    state.config.general.uiScale = Number(scale.value);
    save();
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
}
