// Window shell: menu on the left, page on the right. Home is the dashboard; the
// application settings ("general") are not a module.
// To add a module: an entry in the menu, a card and a section in index.html, a
// file in modules/, its call below and its card in dashboard.ts.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { installIcons } from "./icons";
import { initActivation } from "./modules/activation";
import { initAccents } from "./modules/accents";
import { initArrange, isHidden } from "./modules/arrange";
import { initCustomKeys } from "./modules/custom-keys";
import { initDemos, syncDemos } from "./modules/demos";
import { initDashboard } from "./modules/dashboard";
import { initDisk } from "./modules/disk";
import { initGeneral } from "./modules/general";
import { initHotCoffee } from "./modules/hotcoffee";
import { initKeyDisplay } from "./modules/keydisplay";
import { initKeytest } from "./modules/keytest";
import { initMemory } from "./modules/memory";
import { initStatus, termsSettled } from "./modules/status";
import { initRemap } from "./modules/remap";
// Keyboard sounds are hidden for now (see index.html and the Rust hook).
// import { initSounds } from "./modules/sounds";
import { initLauncherPlugins } from "./modules/launcher-plugins";
import { initSnippets } from "./modules/snippets";
import { initTips } from "./tips";
import { initColorPicker } from "./modules/color-picker";
import { initClipboard, initLauncher } from "./modules/tools";
import { initTour } from "./modules/tour";
import { initWidgets, openWidget } from "./modules/widgets";
import { spring } from "./motion";
import { clearPageError, element, load, renderers, showError } from "./state";
import { installTitleBar } from "./titlebar";
import { blockReload } from "./webview-guard";

blockReload();
installIcons();
installTitleBar(element("titlebar"));

const buttons = Array.from(document.querySelectorAll<HTMLButtonElement>("[data-module]"));
const tracked = new Set([
  "accents",
  "keytest",
  "sounds",
  "remap",
  "keydisplay",
  "clipboard",
  "launcher",
  "disk",
  "memory",
]);

/** Modules notified when their page opens and closes. The empty key is Home. */
const pages: Record<string, { show(): void; hide(): void }> = {};
let current = "";

function open(module: string) {
  if (module !== current) {
    if (tracked.has(module)) {
      invoke("record_feature", { feature: module }).catch(() => {});
    }
    pages[current]?.hide();
    clearPageError();
    current = module;
    // After display: the keyboard drawing needs its width.
    queueMicrotask(() => pages[module]?.show());
  }
  const id = `view-${module || "home"}`;
  for (const view of document.querySelectorAll<HTMLElement>(".view")) {
    view.hidden = view.id !== id;
  }
  syncDemos();
  for (const button of buttons) {
    if (!button.classList.contains("nav-item")) continue;
    const active = button.dataset.module === module;
    button.classList.toggle("is-active", active);
    if (active) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  element("content").scrollTop = 0;
  followMenu();
}

// The mark of the current page is one shape that slides along the menu.
const menu = document.querySelector<HTMLElement>(".menu");
const pill = document.querySelector<HTMLElement>(".nav-pill");
const place = spring((y) => {
  if (pill) pill.style.transform = `translateY(${y}px)`;
});
function followMenu(still = false) {
  const item = menu?.querySelector<HTMLElement>(".nav-item.is-active");
  if (!item || !menu || !pill) return;
  const top = item.getBoundingClientRect().top - menu.getBoundingClientRect().top + menu.scrollTop;
  pill.style.height = `${item.offsetHeight}px`;
  if (!still) place.to(top);
  else if (top !== place.target) place.set(top);
}
if (menu) new ResizeObserver(() => followMenu(true)).observe(menu);
renderers.push(() => followMenu(true));

for (const button of buttons) {
  button.addEventListener("click", () => open(button.dataset.module ?? ""));
}

pages[""] = initDashboard();
initAccents();
pages.accents = initCustomKeys();
pages.general = initGeneral();
initActivation(() => open("general"));
// initSounds();
pages.keytest = initKeytest();
pages.remap = initRemap();
pages.keydisplay = initKeyDisplay();
pages.snippets = initSnippets();
pages.widgets = initWidgets();
pages.clipboard = initClipboard();
pages.launcher = initLauncher();
initLauncherPlugins();
pages.disk = initDisk();
pages.memory = initMemory();
initHotCoffee();
pages.colorpicker = initColorPicker();
initDemos();
renderers.push(initTips());
initStatus();
initTour(termsSettled);
const arranged = initArrange(() => {
  if (isHidden(current)) open("");
  else followMenu(true);
});
listen("config-changed", load);

/** Page asked by the launcher, at opening or later. */
function openPage(page: string) {
  // A tile opens what it shows, on the page of the widgets.
  const [spot, kind] = ({ widgetsnote: ["widgets-note", "notes"], widgetsphotos: ["widgets-photos-pick", "photos"], widgetscountdown: ["widgets-countdown-date", "countdown"] } as const)[page] ?? [];
  if (spot && kind && !isHidden("widgets")) {
    open("widgets");
    openWidget(kind);
    return element(spot).focus();
  }
  if (!isHidden(page) && buttons.some((button) => button.dataset.module === page)) open(page);
}
listen<string>("open-page", ({ payload }) => openPage(payload));
load()
  .then(() => arranged)
  .then(() => openPage(new URLSearchParams(location.search).get("page") ?? ""))
  .catch((error) => {
    element("shell").classList.remove("is-held");
    showError("error.engine", error, { persistent: true });
  });
