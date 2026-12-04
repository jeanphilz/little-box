// Accueil : sous chaque tuile, l'interrupteur du module et ce qu'il faut savoir
// de lui (raccourci, durée, son choisi…).

import { soundName, t, type Key } from "../i18n";
import { keyLabel, loadChars } from "../keyboard-layout";
import { renderers, save, showError, state } from "../state";

interface Card {
  title: Key;
  /** Réglage activable ; absent pour un module sans interrupteur. */
  toggle?: () => { enabled: boolean };
  detail: () => string;
}

const SPACE = 0x39;

/** Forme courte, sans préciser le côté : « Alt + ⇧ + V ». */
function shortcut(keys: number[]) {
  // Sous Wayland, le raccourci est celui créé dans le système.
  if (state.platform.wayland) return t("dashboard.wayland");
  return keys.map((id) => (id === SPACE ? t("keys.space") : keyLabel(id))).join(" + ");
}

/** Une entrée par tuile `data-for` de la page. */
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
  disk: {
    title: "disk.title",
    detail: () => t("dashboard.onDemand"),
  },
  memory: {
    title: "memory.title",
    detail: () => t("dashboard.onDemand"),
  },
};

export function initDashboard() {
  const views = Array.from(document.querySelectorAll<HTMLElement>(".module"), (box) => {
    const name = box.dataset.for!;
    const card = cards[name];
    const meta = document.createElement("div");
    meta.className = "module-meta";

    const toggle = card.toggle ? document.createElement("input") : null;
    if (toggle) {
      toggle.type = "checkbox";
      toggle.className = "switch";
      toggle.setAttribute("role", "switch");
      toggle.addEventListener("change", () => {
        card.toggle!().enabled = toggle.checked;
        save();
      });
    }
    // Sans interrupteur, un vide garde les textes alignés.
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
        toggle.title = `${t("tool.enabled")} : ${t(card.title)}`;
        toggle.setAttribute("aria-label", toggle.title);
      }
      const refused = enabled && state.refused.includes(name);
      detail.textContent = refused ? `⚠ ${card.detail()}` : card.detail();
      detail.classList.toggle("is-refused", refused);
      detail.title = refused ? t("tool.refused") : "";
    }
  }

  // Les lettres des raccourcis dépendent de la disposition du clavier.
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
