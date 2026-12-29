// Home: under each tile, the module's switch and what there is to know about it
// (shortcut, duration, chosen sound…).

import { joinColon, soundName, t, type Key } from "../i18n";
import { formatShortcut, loadChars } from "../keyboard-layout";
import { renderers, save, showError, state } from "../state";
import { widgetsAllowed } from "./widgets";

interface Card {
  title: Key;
  /** Setting that can be switched on; absent for a module without a switch. */
  toggle?: () => { enabled: boolean };
  detail: () => string;
}

/** Short form, without the side: "Alt + Shift + V". */
function shortcut(keys: number[]) {
  // On Wayland without the GlobalShortcuts portal, shortcuts are configured in system settings.
  if (state.platform.wayland && !state.platform.portalShortcuts) return t("dashboard.wayland");
  return formatShortcut(keys);
}

/** One entry per `data-for` tile of the page. */
const cards: Record<string, Card> = {
  accents: {
    title: "accents.title",
    toggle: () => state.config.accents,
    detail: () => t("dashboard.hold", String(state.config.accents.holdMs)),
  },
  keytest: {
    title: "keytest.title",
    detail: () => t("dashboard.onDemand"),
  },
  sounds: {
    title: "sound.title",
    toggle: () => state.config.sound,
    detail: () => soundName(state.config.sound.sound),
  },
  remap: {
    title: "remap.title",
    toggle: () => state.config.remap,
    detail: () => t("dashboard.rules", String(state.config.remap.rules.length)),
  },
  keydisplay: {
    title: "keydisplay.title",
    toggle: () => state.config.keyDisplay,
    detail: () => {
      const { mode, chosen } = state.config.keyDisplay;
      return mode === "all"
        ? t("dashboard.modeAll")
        : t("dashboard.modeChosen", String(chosen.length));
    },
  },
  snippets: {
    title: "snippets.title",
    toggle: () => state.config.snippets,
    detail: () => t("dashboard.snippets", String(state.config.snippets.items.length)),
  },
  clipboard: {
    title: "clipboard.title",
    toggle: () => state.config.clipboard,
    detail: () => shortcut(state.config.clipboard.hotkey),
  },
  launcher: {
    title: "launcher.title",
    toggle: () => state.config.launcher,
    detail: () => shortcut(state.config.launcher.hotkey),
  },
  widgets: {
    title: "widgets.title",
    toggle: () => state.config.widgets,
    detail: () => t("dashboard.widgets", String(state.config.widgets.tiles.length)),
  },
  disk: {
    title: "disk.title",
    detail: () => t("dashboard.onDemand"),
  },
  memory: {
    title: "memory.title",
    detail: () => t("dashboard.onDemand"),
  },
  colorpicker: {
    title: "colorpicker.title",
    detail: () => (state.config.colorPicker.enabled ? shortcut(state.config.colorPicker.hotkey) : t("dashboard.onDemand")),
  },
  hotcoffee: {
    title: "hotcoffee.title",
    toggle: () => state.config.hotCoffee,
    detail: () =>
      t(state.config.hotCoffee.keepDisplay ? "hotcoffee.detailDisplay" : "hotcoffee.detailSystem"),
  },
};

export function initDashboard() {
  const views = Array.from(document.querySelectorAll<HTMLElement>(".module"), (box) => {
    const name = box.dataset.for ?? "";
    const card = cards[name];
    const meta = document.createElement("div");
    meta.className = "module-meta";

    const toggle = card.toggle ? document.createElement("input") : null;
    if (toggle) {
      toggle.type = "checkbox";
      toggle.className = "switch";
      toggle.setAttribute("role", "switch");
      toggle.addEventListener("change", () => {
        if (name === "widgets" && !widgetsAllowed()) {
          // To be bought: its page says it.
          toggle.checked = false;
          box.querySelector<HTMLElement>(".card-open")?.click();
          return;
        }
        const target = card.toggle?.();
        if (!target) return;
        target.enabled = toggle.checked;
        save();
      });
    }
    // Without a switch, a gap keeps the texts aligned.
    const gap = document.createElement("span");
    gap.className = "switch-gap";

    const detail = document.createElement("small");
    detail.dir = "auto";
    meta.append(toggle ?? gap, detail);
    box.append(meta);
    return { name, card, box, toggle, detail };
  });

  function draw() {
    for (const { name, card, box, toggle, detail } of views) {
      const enabled = card.toggle?.().enabled ?? true;
      box.classList.toggle("is-off", !enabled);
      if (toggle) {
        toggle.checked = enabled;
        toggle.title = joinColon(t("tool.enabled"), t(card.title));
        toggle.setAttribute("aria-label", toggle.title);
      }
      const refused = enabled && state.refused.includes(name);
      detail.textContent = refused ? `⚠ ${card.detail()}` : card.detail();
      detail.classList.toggle("is-refused", refused);
      detail.title = refused ? t("tool.refused") : "";
    }
  }

  // The shortcut letters depend on the keyboard layout.
  const show = () => {
    loadChars().then(
      () => state.config && draw(),
      (error) => showError("error.engine", error),
    );
  };

  renderers.push(draw);
  show();
  return { show, hide() {} };
}
