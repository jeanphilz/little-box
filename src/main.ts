// Coquille de la fenêtre : menu à gauche, page à droite. L'accueil est le
// tableau de bord ; les paramètres de l'application (« general ») ne sont pas un
// module.
// Ajouter un module : une entrée dans le menu, une carte et une section dans
// index.html, un fichier dans modules/, son appel ci-dessous et sa carte dans
// dashboard.ts.

import { listen } from "@tauri-apps/api/event";

import { initAccents } from "./modules/accents";
import { initCustomKeys } from "./modules/custom-keys";
import { initDashboard } from "./modules/dashboard";
import { initDisk } from "./modules/disk";
import { initGeneral } from "./modules/general";
import { initKeytest } from "./modules/keytest";
import { initMemory } from "./modules/memory";
import { initRemap } from "./modules/remap";
import { initSounds } from "./modules/sounds";
import { initClipboard, initLauncher } from "./modules/tools";
import { element, load, showError } from "./state";

const buttons = Array.from(document.querySelectorAll<HTMLButtonElement>("[data-module]"));

/** Modules prévenus quand leur page s'ouvre et se ferme. La clé vide est l'accueil. */
const pages: Record<string, { show(): void; hide(): void }> = {};
let current = "";

function open(module: string) {
  if (module !== current) {
    pages[current]?.hide();
    current = module;
    // Après l'affichage : le dessin du clavier a besoin de sa largeur.
    queueMicrotask(() => pages[module]?.show());
  }
  const id = `view-${module || "home"}`;
  for (const view of document.querySelectorAll<HTMLElement>(".view")) {
    view.hidden = view.id !== id;
  }
  for (const button of buttons) {
    if (!button.classList.contains("nav-item")) continue;
    const active = button.dataset.module === module;
    button.classList.toggle("is-active", active);
    if (active) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  element("content").scrollTop = 0;
}

for (const button of buttons) {
  button.addEventListener("click", () => open(button.dataset.module ?? ""));
}

pages[""] = initDashboard();
initAccents();
pages.accents = initCustomKeys();
pages.general = initGeneral();
initSounds();
pages.keytest = initKeytest();
pages.remap = initRemap();
pages.clipboard = initClipboard();
pages.launcher = initLauncher();
pages.disk = initDisk();
pages.memory = initMemory();
listen("config-changed", load);
load().catch((error) => showError("error.engine", error));
