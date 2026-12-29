// Getting started, on first launch and on demand: a welcome, then the modules,
// a few cards per page. Each card plays its short scene when pointed at.

import { colorIcon, type ColorIconName } from "../color-icons";
import { t, type Key } from "../i18n";
import { element, renderers, save, state, type Platform } from "../state";
import { installTitleBar } from "../titlebar";
import { isHidden } from "./arrange";
import { playDemo } from "./demos";
import { isPaid } from "./widgets";

interface Module {
  /** Name of the scene. */
  name: string;
  /** Also the tone of its card. */
  icon: ColorIconName;
  title: Key;
  line: Key;
  /** On Linux, needs the keyboard engine. */
  keyboard?: boolean;
}

interface Page {
  name: "core" | "desk" | "more";
  modules: Module[];
}

/** Each card in turn, while none is pointed at. */
const TURN = 4200;

const module = (name: ColorIconName, keyboard = false): Module => ({
  name,
  icon: name,
  title: `${name}.title` as Key,
  line: `${name}.about` as Key,
  keyboard,
});

const PAGES: Page[] = [
  {
    name: "core",
    modules: [
      module("launcher"),
      module("clipboard"),
      module("snippets", true),
      module("accents", true),
      module("remap", true),
      module("colorpicker"),
    ],
  },
  {
    name: "desk",
    modules: [
      module("widgets"),
      { name: "capsule", icon: "time", title: "capsule.title", line: "capsule.about" },
      { name: "player", icon: "music", title: "player.title", line: "player.hint" },
      module("hotcoffee"),
    ],
  },
  { name: "more", modules: [module("disk"), module("memory"), module("keydisplay", true), module("keytest", true)] },
];

/** The pages, with the modules that work on this system. */
export function tourPages({ os, keyboardEngine }: Platform, hidden: (name: string) => boolean = () => false) {
  return PAGES.map(({ name, modules }) => ({
    name,
    modules: modules.filter(
      (known) =>
        (os !== "linux" || keyboardEngine || !known.keyboard) &&
        !hidden(known.name) &&
        !(["capsule", "player"].includes(known.name) && hidden("widgets")),
    ),
  })).filter(({ modules }) => modules.length);
}

/** `ready` resolves once nothing else asks for an answer (terms of use). */
export function initTour(ready: Promise<void>) {
  const dialog = element<HTMLDialogElement>("tour");
  const next = element<HTMLButtonElement>("tour-next");
  const cards = element("tour-cards");
  const steps = element("tour-steps");
  const shell = element("shell");
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  let pages = tourPages({ os: "windows", keyboardEngine: true, wayland: false, command: "" });
  /** 0 is the welcome. */
  let at = 0;
  let shown: HTMLElement | null = null;
  let stop = () => {};
  let turns: ReturnType<typeof setTimeout> | undefined;
  let offered = false;
  // The dialog leaves the title bar of the window out of reach: it has its own.
  installTitleBar(element("tour-titlebar"));

  /** Plays the scene of a card in place of its icon. */
  function preview(card: HTMLElement | null) {
    if (card === shown) return;
    stop();
    stop = () => {};
    shown?.classList.remove("is-shown");
    shown?.querySelector(".demo")?.remove();
    shown = card;
    const known = pages[at - 1]?.modules[card ? [...cards.children].indexOf(card) : -1];
    if (card && known) {
      const scene = document.createElement("div");
      scene.className = "demo";
      scene.dataset.demo = known.name;
      scene.setAttribute("aria-hidden", "true");
      card.append(scene);
      card.classList.add("is-shown");
      stop = playDemo(scene);
    }
    dialog.dataset.tone = known?.icon ?? "home";
    element("tour-line").textContent = t(known?.line ?? "tour.hint");
  }

  function rest() {
    clearTimeout(turns);
    turns = undefined;
  }

  /** The cards take turns, until one is pointed at. */
  function takeTurns() {
    rest();
    if (!at || calm.matches) return;
    const forward = () => {
      turns = setTimeout(forward, TURN);
      if (document.hidden) return;
      const all = [...cards.children] as HTMLElement[];
      preview(all[(shown ? all.indexOf(shown) + 1 : 0) % all.length]);
    };
    // The first one once the cards are in place.
    turns = setTimeout(forward, shown ? TURN : 1000);
  }

  function cardOf(known: Module, index: number) {
    const card = document.createElement("button");
    card.type = "button";
    card.className = "tour-card";
    card.dataset.tone = known.icon;
    card.style.setProperty("--i", String(index));
    const title = document.createElement("span");
    title.textContent = t(known.title);
    card.append(colorIcon(known.icon), title);
    card.setAttribute("aria-description", t(known.line));
    if (isPaid(known.name)) {
      const premium = document.createElement("span");
      premium.className = "premium";
      premium.textContent = t("widgets.premium");
      card.append(premium);
    }
    // Pointer, keyboard and touch.
    for (const event of ["pointerenter", "focus", "click"]) {
      card.addEventListener(event, () => {
        rest();
        preview(card);
      });
    }
    return card;
  }

  function turn(to: number) {
    preview(null);
    at = to;
    const page = pages[at - 1];
    dialog.dataset.page = page?.name ?? "welcome";
    element("tour-welcome").inert = !!page;
    element("tour-features").inert = !page;
    element("tour-back").hidden = !page;
    element("tour-skip").hidden = at === pages.length;
    next.textContent = t(at === pages.length ? "tour.done" : page ? "tour.next" : "tour.start");
    if (steps.childElementCount !== pages.length + 1) {
      steps.replaceChildren(...[null, ...pages].map(() => document.createElement("span")));
    }
    for (const [index, step] of [...steps.children].entries()) step.classList.toggle("is-here", index === at);
    if (page) {
      element("tour-tag").textContent = t(`tour.${page.name}Tag`);
      element("tour-title").textContent = t(`tour.${page.name}Title`);
      element("tour-text").textContent = t(`tour.${page.name}Text`);
      cards.style.setProperty("--across", page.modules.length === 4 ? "2" : "3");
      cards.replaceChildren(...page.modules.map(cardOf));
    }
    dialog.dataset.tone = "home";
    element("tour-line").textContent = t("tour.hint");
    takeTurns();
  }

  function open() {
    if (dialog.open) return;
    pages = tourPages(state.platform, isHidden);
    turn(0);
    dialog.showModal();
    next.focus();
  }

  element("tour-open").addEventListener("click", open);
  element("tour-skip").addEventListener("click", () => dialog.close());
  element("tour-back").addEventListener("click", () => {
    turn(at - 1);
    next.focus();
  });
  next.addEventListener("click", () => (at === pages.length ? dialog.close() : turn(at + 1)));
  cards.addEventListener("pointerleave", takeTurns);
  cards.addEventListener("focusout", ({ relatedTarget }) => {
    if (!cards.contains(relatedTarget as Node | null)) takeTurns();
  });
  // Skipped, finished or closed with Escape: it is not offered again.
  dialog.addEventListener("close", () => {
    rest();
    preview(null);
    // The application appears once the welcome has gone.
    if (shell.classList.replace("is-held", "is-revealed")) offered = true;
    if (!state.config.general.showTour) return;
    state.config.general.showTour = false;
    save();
  });

  /** Drawn again only when its words change. */
  let language = "";
  renderers.push(() => {
    if (dialog.open && language !== document.documentElement.lang) turn(at);
    language = document.documentElement.lang;
    if (offered) return;
    if (!state.config.general.showTour) {
      shell.classList.remove("is-held");
      return;
    }
    offered = true;
    ready.then(open);
  });
}
