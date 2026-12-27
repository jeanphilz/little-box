// "Widgets" module: which tiles stand on the desktop, on which side, the city of
// the weather, and the purchase of those that the ready-made versions sell. Their sizes and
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

  function draw() {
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

  renderers.push(draw, picture);
  readOffer();
  return {
    show() {
      shown = true;
      picture();
      const clock = choices.find(({ kind }) => kind === "clock");
      ticking = setInterval(() => clock?.face.refresh(), 1000);
      readOffer();
    },
    hide() {
      shown = false;
      clearInterval(ticking);
    },
  };
}
