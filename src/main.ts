// Coquille de la fenêtre : grille des modules, puis rail latéral. Les paramètres
// de l'application (« general ») ne sont pas un module : bouton dans le coin.
// Ajouter un module : une tuile (dans sa famille) et une section dans index.html,
// un fichier dans modules/, son appel ci-dessous et sa carte dans dashboard.ts.

import { listen } from "@tauri-apps/api/event";

import { initAccents } from "./modules/accents";
import { initDashboard } from "./modules/dashboard";
import { initGeneral } from "./modules/general";
import { initKeytest } from "./modules/keytest";
import { initRemap } from "./modules/remap";
import { initSounds } from "./modules/sounds";
import { initClipboard, initLauncher } from "./modules/tools";
import { element, load, showError } from "./state";

const shell = element("shell");
const tiles = Array.from(document.querySelectorAll<HTMLButtonElement>(".tile"));
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

/** Anime les tuiles de leur ancienne place vers la nouvelle. */
function animateTiles(change: () => void) {
  const before = tiles.map((tile) => tile.getBoundingClientRect());
  change();
  if (reducedMotion.matches) return;
  tiles.forEach((tile, index) => {
    const from = before[index];
    const to = tile.getBoundingClientRect();
    if (!from.width || !to.width) return;
    tile.animate(
      [{ translate: `${from.left - to.left}px ${from.top - to.top}px` }, { translate: "0 0" }],
      { duration: 220, easing: "cubic-bezier(0.2, 0.9, 0.3, 1)" },
    );
  });
}

/** Modules prévenus quand leur page s'ouvre et se ferme. */
const pages: Record<string, { show(): void; hide(): void }> = {};
let current = "";

function open(module: string) {
  if (module !== current) {
    pages[current]?.hide();
    current = module;
    // Après l'affichage : le dessin du clavier a besoin de sa largeur.
    queueMicrotask(() => pages[module]?.show());
  }
  const change = () => {
    shell.classList.toggle("lb-rail-mode", module !== "");
    for (const view of document.querySelectorAll<HTMLElement>(".view")) {
      view.hidden = view.id !== `view-${module}`;
    }
    for (const tile of tiles) {
      const active = module !== "" && tile.dataset.module === module;
      tile.classList.toggle("is-active", active);
      if (active) tile.setAttribute("aria-current", "page");
      else tile.removeAttribute("aria-current");
    }
    element("content").scrollTop = 0;
  };
  // Seul le passage entre grille et rail déplace les tuiles.
  if (shell.classList.contains("lb-rail-mode") === (module !== "")) change();
  else animateTiles(change);
}

for (const tile of tiles) {
  tile.addEventListener("click", () => open(tile.dataset.module ?? ""));
}

// La clé vide est l'accueil.
pages[""] = initDashboard();
initAccents();
initGeneral();
initSounds();
pages.keytest = initKeytest();
pages.remap = initRemap();
pages.clipboard = initClipboard();
pages.launcher = initLauncher();
listen("config-changed", load);
load().catch((error) => showError("error.engine", error));
