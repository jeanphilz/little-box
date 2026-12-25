// Getting started, on first launch and on demand: a welcome, then the modules,
// each with its short scene when pointed at.

import { colorIcon, type ColorIconName } from "../color-icons";
import { t, type Key } from "../i18n";
import { element, renderers, save, state, type Platform } from "../state";
import { installTitleBar } from "../titlebar";
import { playDemo } from "./demos";

interface Module {
  /** Name of the scene, which is also the icon and the tone of the module. */
  name: ColorIconName;
  title: Key;
  line: Key;
  /** On Linux, needs the keyboard engine. */
  keyboard?: boolean;
}

/** Length of the crossfade, as in the style sheet. */
const FADE = 300;

const module = (name: ColorIconName, keyboard = false): Module => ({
  name,
  title: `${name}.title` as Key,
  line: `${name}.about` as Key,
  keyboard,
});

const MODULES: Module[] = [
  module("launcher"),
  module("clipboard"),
  module("snippets", true),
  module("accents", true),
  module("remap", true),
  module("keydisplay", true),
  module("keytest", true),
  module("disk"),
  module("memory"),
  module("hotcoffee"),
];

/** The modules that work on this system. */
export function tourModules({ os, keyboardEngine }: Platform) {
  return MODULES.filter((known) => os !== "linux" || keyboardEngine || !known.keyboard);
}

/** `ready` resolves once nothing else asks for an answer (terms of use). */
export function initTour(ready: Promise<void>) {
  const dialog = element<HTMLDialogElement>("tour");
  const next = element<HTMLButtonElement>("tour-next");
  const demos = element("tour-demos");
  let shown: Module | null = null;
  let stop = () => {};
  let offered = false;
  const shell = element("shell");
  // The dialog leaves the title bar of the window out of reach: it has its own.
  installTitleBar(element("tour-titlebar"));

  /** Fades from the logo to the scene of a module, or back to the logo. */
  function preview(chosen: Module | null) {
    if (chosen === shown) return;
    shown = chosen;
    stop();
    stop = () => {};
    for (const old of demos.children) {
      old.classList.remove("is-shown");
      setTimeout(() => old.remove(), FADE);
    }
    if (chosen) {
      const scene = document.createElement("div");
      scene.className = "demo";
      scene.dataset.demo = chosen.name;
      scene.setAttribute("aria-hidden", "true");
      demos.append(scene);
      stop = playDemo(scene);
      // Laid out once while transparent, so that it fades in.
      void scene.offsetWidth;
      scene.classList.add("is-shown");
    }
    dialog.classList.toggle("has-demo", chosen !== null);
    element("tour-hero").dataset.tone = chosen?.name ?? "home";
    element("tour-line").textContent = t(chosen?.line ?? "tour.hint");
    for (const tile of element("tour-grid").children) {
      tile.classList.toggle("is-shown", (tile as HTMLElement).dataset.tone === chosen?.name);
    }
  }

  function tile(known: Module, index: number) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "tour-tile";
    button.dataset.tone = known.name;
    button.style.setProperty("--i", String(index));
    const title = document.createElement("span");
    title.textContent = t(known.title);
    button.append(colorIcon(known.name), title);
    // Pointer, keyboard and touch.
    for (const event of ["pointerenter", "focus", "click"]) {
      button.addEventListener(event, () => preview(known));
    }
    return button;
  }

  /** The welcome first, then the modules under the logo. */
  function page(name: "welcome" | "modules") {
    const modules = name === "modules";
    preview(null);
    dialog.dataset.page = name;
    element("tour-welcome").inert = modules;
    element("tour-modules").inert = !modules;
    element("tour-skip").hidden = modules;
    element("tour-back").hidden = !modules;
    next.textContent = t(modules ? "tour.done" : "tour.start");
    element("tour-hero").dataset.tone = "home";
    element("tour-line").textContent = t("tour.hint");
  }

  /** The tiles, in the language of the moment. */
  function fill() {
    element("tour-grid").replaceChildren(...tourModules(state.platform).map(tile));
  }

  const onModules = () => dialog.dataset.page === "modules";

  function open() {
    if (dialog.open) return;
    // Filled before the first page is shown: the window keeps its height.
    fill();
    page("welcome");
    dialog.showModal();
    next.focus();
  }

  element("tour-open").addEventListener("click", open);
  element("tour-skip").addEventListener("click", () => dialog.close());
  element("tour-back").addEventListener("click", () => {
    page("welcome");
    next.focus();
  });
  next.addEventListener("click", () => (onModules() ? dialog.close() : page("modules")));
  element("tour-grid").addEventListener("pointerleave", () => preview(null));
  element("tour-grid").addEventListener("focusout", ({ relatedTarget }) => {
    if (!element("tour-grid").contains(relatedTarget as Node | null)) preview(null);
  });
  // Skipped, finished or closed with Escape: it is not offered again.
  dialog.addEventListener("close", () => {
    preview(null);
    // The application appears once the welcome has gone.
    if (shell.classList.replace("is-held", "is-revealed")) offered = true;
    if (!state.config.general.showTour) return;
    state.config.general.showTour = false;
    save();
  });

  renderers.push(() => {
    // The language may have changed.
    if (dialog.open) {
      preview(null);
      fill();
      page(onModules() ? "modules" : "welcome");
    }
    if (offered) return;
    if (!state.config.general.showTour) {
      shell.classList.remove("is-held");
      return;
    }
    offered = true;
    ready.then(open);
  });
}
