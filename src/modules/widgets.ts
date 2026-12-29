// "Widgets" module: which tiles stand on the desktop, on which side of which
// screen, the city of the weather, and the purchase of those that the ready-made versions sell. Their sizes and
// their order are chosen on the desktop itself.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { joinColon, t } from "../i18n";
import { iconElement } from "../icons";
import { element, renderers, save, state, type Config } from "../state";
import { KINDS, room, SIZES, type Kind } from "../widgets/layout";
import { sample } from "../widgets/samples";
import { createFace } from "../widgets/tiles";

type Place = NonNullable<Config["widgets"]["place"]>;
interface Offer {
  /** Sold, bought or not. */
  premium: Kind[];
  owned: boolean;
  price: string | null;
}

/** As `Screen` in src-tauri/src/widgets.rs, in pixels of the desktop. */
interface Screen {
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  main: boolean;
  /** The widgets are there. */
  used: boolean;
}
interface Screens {
  screens: Screen[];
  /** Whether the widgets can stay on this desktop, or only after a restart. */
  support: "ready" | "restart" | "none";
  /** Chosen, but the desktop has no room for them. */
  missing: Kind[];
}

/** Until it is known, nothing is refused. */
let offer: Offer = { premium: [], owned: false, price: null };
const locked = (kind: Kind) => !offer.owned && offer.premium.includes(kind);
/** At least one can be used. */
export const widgetsAllowed = () => !KINDS.every(locked);

export function initWidgets() {
  const enabled = element<HTMLInputElement>("widgets-enabled");
  const list = element("widgets-list");
  const sides = document.querySelectorAll<HTMLButtonElement>("[data-widgets-side]");
  const form = element<HTMLFormElement>("widgets-city-form");
  const query = element<HTMLInputElement>("widgets-city");
  const found = element("widgets-cities");
  const chosen = element("widgets-place");
  const forget = element<HTMLButtonElement>("widgets-city-forget");
  const status = element("widgets-city-status");
  const shop = element("widgets-shop");
  const buy = element<HTMLButtonElement>("widgets-buy");
  const thanks = element("widgets-owned");
  const refused = element("widgets-shop-status");
  const nothing = element("widgets-nothing");
  const restart = element("widgets-restart");
  const unsupported = element("widgets-unsupported");
  const full = element("widgets-full");
  const screenPanel = element("widgets-screen");
  const screenList = element("widgets-screens");
  const screenGone = element("widgets-screen-gone");
  let desk: Screens = { screens: [], support: "ready", missing: [] };

  const widgets = () => state.config.widgets;
  const has = (kind: Kind) => widgets().tiles.some((tile) => tile.kind === kind);

  // Each choice is the tile itself, in small.
  const choices = KINDS.map((kind) => {
    const size = SIZES[kind][0];
    const choice = document.createElement("label");
    choice.className = "widget-choice";
    const toggle = document.createElement("input");
    toggle.type = "checkbox";
    toggle.addEventListener("change", async () => {
      if (locked(kind)) {
        toggle.checked = false;
        await purchase();
        if (locked(kind)) return;
        toggle.checked = true;
      }
      const others = widgets().tiles.filter((tile) => tile.kind !== kind);
      widgets().tiles = toggle.checked ? [...others, { kind, size }] : others;
      save();
    });
    const desk = document.createElement("div");
    desk.className = "desk";
    desk.inert = true;
    const tile = document.createElement("div");
    tile.className = "tile";
    tile.dataset.kind = kind;
    tile.dataset.size = size;
    const [width, height] = room(size);
    tile.style.width = `${width}px`;
    tile.style.height = `${height}px`;
    desk.append(tile);
    const premium = document.createElement("span");
    premium.className = "premium";
    const mark = document.createElement("span");
    mark.className = "mark";
    mark.append(iconElement("check"));
    const name = document.createElement("span");
    choice.append(toggle, desk, premium, mark, name);
    list.append(choice);
    const city = () => widgets().place?.name ?? t("widgets.city");
    return { kind, size, choice, premium, name, toggle, face: createFace(kind, tile, city, sample) };
  });

  /** Drawn only while they are on screen. */
  let shown = false;
  let ticking: ReturnType<typeof setInterval> | undefined;
  function picture() {
    if (!shown) return;
    for (const { face, size } of choices) {
      face.draw(size);
      face.refresh();
    }
  }

  /** The screens as they are placed, the one of the button in colour. */
  function plan(chosen: Screen) {
    const { screens } = desk;
    const [left, top] = [Math.min(...screens.map(({ x }) => x)), Math.min(...screens.map(({ y }) => y))];
    const wide = Math.max(...screens.map(({ x, width }) => x + width)) - left;
    const tall = Math.max(...screens.map(({ y, height }) => y + height)) - top;
    const scale = Math.min(160 / wide, 96 / tall);
    const [offX, offY] = [(160 - wide * scale) / 2, (96 - tall * scale) / 2];
    const rects = screens.map(
      ({ x, y, width, height, name }) =>
        `<rect x="${offX + (x - left) * scale + 2}" y="${offY + (y - top) * scale + 2}" width="${width * scale - 4}" height="${height * scale - 4}" rx="6" class="${name === chosen.name ? "shape-mark" : "shape-screen"}"/>`,
    );
    return `<svg viewBox="0 0 160 96" aria-hidden="true">${rects.join("")}</svg>`;
  }

  function drawScreens() {
    const { screens } = desk;
    const wanted = widgets().screen;
    const gone = !!wanted && !!screens.length && !screens.some(({ name }) => name === wanted);
    // With one screen, there is nothing to choose.
    screenPanel.hidden = screens.length < 2 && !gone;
    screenGone.hidden = !gone;
    full.hidden = !desk.missing.length || !widgets().enabled;
    full.textContent = t("widgets.full", desk.missing.map((kind) => t(`widgets.${kind}`)).join(", "));
    unsupported.hidden = desk.support !== "none";
    restart.hidden = desk.support !== "restart" || !widgets().enabled || !widgets().tiles.length;
    screenList.replaceChildren(
      ...screens.map((screen, index) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "icon-look shape";
        button.setAttribute("aria-pressed", String(screen.used));
        button.innerHTML = plan(screen);
        const label = document.createElement("span");
        label.textContent = screen.main ? t("widgets.screenMain") : t("widgets.screenNumber", String(index + 1));
        const size = document.createElement("small");
        size.textContent = `${screen.width} × ${screen.height}`;
        button.append(label, size);
        button.addEventListener("click", async () => {
          widgets().screen = screen.main ? "" : screen.name;
          await save();
          readScreens();
        });
        return button;
      }),
    );
  }

  async function readScreens() {
    desk = await invoke<Screens>("widgets_screens").catch(() => desk);
    if (state.config) drawScreens();
  }

  function draw() {
    drawScreens();
    nothing.hidden = !widgets().enabled || !widgetsAllowed() || widgets().tiles.some(({ kind }) => !locked(kind));
    enabled.checked = widgets().enabled && widgetsAllowed();
    enabled.disabled = !widgetsAllowed();
    for (const { kind, choice, premium, name, toggle } of choices) {
      choice.classList.toggle("is-locked", locked(kind));
      premium.hidden = !offer.premium.includes(kind);
      premium.replaceChildren(...(locked(kind) ? [iconElement("lock")] : []), t("widgets.premium"));
      name.textContent = t(`widgets.${kind}`);
      toggle.checked = has(kind) && !locked(kind);
    }
    for (const side of sides) {
      const active = side.dataset.widgetsSide === widgets().side;
      side.setAttribute("aria-pressed", String(active));
    }
    const { place } = widgets();
    chosen.textContent = place ? joinColon(t("widgets.city"), [place.name, place.region].filter(Boolean).join(", ")) : t("widgets.noPlace");
    forget.hidden = !place;
    shop.hidden = offer.owned || !offer.premium.length;
    thanks.hidden = !offer.owned;
    buy.textContent = offer.price ? t("widgets.buyFor", offer.price) : t("widgets.buy");
  }

  async function readOffer() {
    offer = await invoke<Offer>("widgets_offer").catch(() => offer);
    if (state.config) draw();
  }

  enabled.addEventListener("change", () => {
    widgets().enabled = enabled.checked;
    save();
  });
  for (const side of sides) {
    side.addEventListener("click", () => {
      widgets().side = side.dataset.widgetsSide as "left" | "right";
      widgets().tiles = widgets().tiles.map(({ kind, size }) => ({ kind, size }));
      save();
    });
  }

  restart.querySelector("button")?.addEventListener("click", () => invoke("widgets_restart"));

  function choose(place: Place | null) {
    widgets().place = place;
    found.replaceChildren();
    query.value = "";
    save();
  }
  forget.addEventListener("click", () => choose(null));

  // Asked for only here: nothing is sent while typing.
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const name = query.value.trim();
    if (!name) return;
    found.replaceChildren();
    status.textContent = t("notice.wait");
    try {
      const places = await invoke<Place[]>("widgets_cities", { name });
      if (query.value.trim() !== name) return;
      status.textContent = places.length ? "" : t("widgets.cityNone");
      found.replaceChildren(
        ...places.map((place) => {
          const button = document.createElement("button");
          button.type = "button";
          button.className = "lb-btn";
          button.dir = "auto";
          button.textContent = [place.name, place.region].filter(Boolean).join(", ");
          button.addEventListener("click", () => choose(place));
          return button;
        }),
      );
    } catch {
      status.textContent = t("widgets.cityFailed");
    }
  });

  async function purchase() {
    if (buy.disabled) return;
    buy.disabled = true;
    refused.hidden = true;
    try {
      await invoke("widgets_buy");
      await readOffer();
    } catch {
      refused.textContent = t("widgets.buyFailed");
      refused.hidden = false;
    }
    buy.disabled = false;
  }
  buy.addEventListener("click", purchase);
  // The administration has changed what is sold.
  listen("status-changed", readOffer);
  // A screen was plugged in, or unplugged.
  listen("screens-changed", readScreens);

  renderers.push(draw, picture);
  readOffer();
  return {
    show() {
      shown = true;
      picture();
      const clocks = choices.filter(({ kind }) => kind === "clock" || kind === "digital");
      ticking = setInterval(() => {
        for (const { face } of clocks) face.refresh();
      }, 1000);
      readOffer();
      readScreens();
    },
    hide() {
      shown = false;
      clearInterval(ticking);
    },
  };
}
