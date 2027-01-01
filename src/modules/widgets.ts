// "Widgets" module: which tiles stand on the desktop, on which screen,
// the city of the weather, and the purchase of those that the ready-made versions sell. Their sizes and
// their order are chosen on the desktop itself.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { joinColon, t, type Key } from "../i18n";
import { iconElement } from "../icons";
import { element, renderers, save, state, type Capsule, type Config } from "../state";
import { KINDS, room, SIZES, type Kind, type Size } from "../widgets/layout";
import { sample, sampleCountdown } from "../widgets/samples";
import { cityOf, daysLeft, ZONES } from "../widgets/extras";
import { battery } from "../capsule/icons";
import type { Chosen, Face } from "../widgets/face";
import { isHidden } from "./arrange";
import { createFace } from "../widgets/tiles";
import { storeMove } from "./moving";
import { startCheckout } from "./activation";
import { drawBeams, drawPrice, goldWindow } from "./premium";

type Place = NonNullable<Config["widgets"]["place"]>;
interface Offer {
  /** The capsule is sold too. */
  capsule: boolean;
  /** Sold, bought or not. */
  premium: Kind[];
  owned: boolean;
  price: string | null;
  /** This copy comes from the Microsoft Store, which sells by itself. */
  store: boolean;
  /** Outside the Store, the service takes the payment. */
  checkout: boolean;
  /** The copy of the Store is also on this computer. */
  installed: boolean;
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
let offer: Offer = { premium: [], capsule: false, owned: false, price: null, store: true, checkout: false, installed: false };
const locked = (kind: Kind) => !offer.owned && offer.premium.includes(kind);
/** At least one can be used. */
export const widgetsAllowed = () => !KINDS.every(locked);
const isCapsuleLocked = () => !offer.owned && offer.capsule;
/** Asks for the purchase. */
export const isPaid = (name: string) => name === "capsule" && isCapsuleLocked();

/** The page of one widget, or of the capsule. */
type Page = Kind | "capsule";
let turnTo: (page: Page | null) => void = () => {};
/** Opens the page of this widget, asked for from the desktop. */
export const openWidget = (page: Page) => turnTo(page);

export function initWidgets() {
  const enabled = element<HTMLInputElement>("widgets-enabled");
  const list = element("widgets-list");
  const form = element<HTMLFormElement>("widgets-city-form");
  const query = element<HTMLInputElement>("widgets-city");
  const found = element("widgets-cities");
  const chosen = element("widgets-place");
  const forget = element<HTMLButtonElement>("widgets-city-forget");
  const status = element("widgets-city-status");
  const shop = element("widgets-shop");
  const buy = element<HTMLButtonElement>("widgets-buy");
  const thanks = element("widgets-owned");
  const refusals = [element("widgets-shop-status"), element("gold-status")];
  const reward = goldWindow(purchase);
  const move = storeMove();
  const gold = element<HTMLDialogElement>("gold");
  /** For whoever bought in the Store, and for what it sends. */
  const bought = element("gold-store");
  const privacy = element("gold-privacy");
  const hints = document.querySelectorAll<HTMLElement>('[data-i18n="widgets.shopHint"]');
  let lit = false;
  let buying = false;
  const nothing = element("widgets-nothing");
  const note = element<HTMLTextAreaElement>("widgets-note");
  const folder = element("widgets-photos-folder");
  const forgetFolder = element<HTMLButtonElement>("widgets-photos-forget");
  const zoneList = element("widgets-zones");
  const zone = element<HTMLSelectElement>("widgets-zone");
  const day = element<HTMLInputElement>("widgets-countdown-date");
  const occasion = element<HTMLInputElement>("widgets-countdown-name");
  const forgetDay = element<HTMLButtonElement>("widgets-countdown-forget");
  const restart = element("widgets-restart");
  const unsupported = element("widgets-unsupported");
  const full = element("widgets-full");
  const screenPanel = element("widgets-screen");
  const screenList = element("widgets-screens");
  const screenGone = element("widgets-screen-gone");
  let desk: Screens = { screens: [], support: "ready", missing: [] };

  const widgets = () => state.config.widgets;
  const has = (kind: Kind) => widgets().tiles.some((tile) => tile.kind === kind);

  function chosenFor(): Chosen {
    return {
      city: widgets().place?.name ?? t("widgets.city"),
      note: widgets().note || t("widgets.noteSample"),
      zones: widgets().zones,
      countdown: widgets().countdown.date ? widgets().countdown : sampleCountdown(widgets().countdown.name || t("widgets.countdownSample")),
    };
  }

  function picturing(kind: Kind, size: Size) {
    const desk = document.createElement("div");
    desk.className = state.platform?.os === "linux" ? "desk is-plain" : "desk";
    desk.inert = true;
    const tile = document.createElement("div");
    tile.className = "tile";
    tile.dataset.kind = kind;
    tile.dataset.size = size;
    const [width, height] = room(size);
    tile.style.width = `${width}px`;
    tile.style.height = `${height}px`;
    desk.append(tile);
    return { desk, tile };
  }

  /** What every card has: its button opens the page, its mark is a switch. */
  function card(page: Page) {
    const choice = document.createElement("div");
    choice.className = "widget-choice";
    const open = document.createElement("button");
    open.type = "button";
    open.className = "widget-open";
    open.addEventListener("click", () => turn(page));
    const mark = document.createElement("label");
    mark.className = "mark";
    mark.append(iconElement("check"));
    const name = document.createElement("span");
    choice.append(open, mark);
    return { choice, open, mark, name };
  }

  // Each choice is the tile itself, in small.
  const choices = KINDS.map((kind) => {
    const size = SIZES[kind][0];
    const { choice, open, name, mark } = card(kind);
    const toggle = document.createElement("input");
    toggle.type = "checkbox";
    toggle.addEventListener("change", async () => {
      const wanted = toggle.checked;
      toggle.checked = has(kind);
      await put(kind, wanted);
    });
    const { desk, tile } = picturing(kind, size);
    const premium = document.createElement("span");
    premium.className = "premium";
    mark.prepend(toggle);
    open.append(desk, name);
    choice.append(premium);
    list.append(choice);
    return { kind, size, choice, premium, name, mark, toggle, face: createFace(kind, tile, chosenFor, sample) };
  });

  /** On the desktop, or off it. The first one also turns the widgets on. */
  async function put(kind: Kind, wanted: boolean) {
    if (wanted && locked(kind)) {
      await showOffer(kind);
      if (locked(kind)) return draw();
    }
    const others = widgets().tiles.filter((tile) => tile.kind !== kind);
    if (wanted && !widgets().tiles.length) widgets().enabled = true;
    widgets().tiles = wanted ? [...others, { kind, size: size(kind) }] : others;
    save();
  }

  // The capsule has its card among them.
  const pill = card("capsule");
  const pillToggle = document.createElement("input");
  pillToggle.type = "checkbox";
  pillToggle.addEventListener("change", () => putCapsule(pillToggle.checked));
  pill.mark.prepend(pillToggle);
  pill.open.append(pillPicture(), pill.name);
  const pillPremium = document.createElement("span");
  pillPremium.className = "premium";
  pill.choice.append(pillPremium);
  list.append(pill.choice);

  async function putCapsule(wanted: boolean) {
    if (wanted && isCapsuleLocked()) {
      await showOffer();
      if (isCapsuleLocked()) return draw();
    }
    widgets().capsule.enabled = wanted;
    if (wanted) widgets().enabled = true;
    save();
  }

  function pillPicture() {
    const box = document.createElement("div");
    box.className = state.platform?.os === "linux" ? "pill-picture is-plain" : "pill-picture";
    box.innerHTML = `<div>${battery(64)}<b>64 %</b></div>`;
    return box;
  }

  /* ---------- The page of one widget ---------- */

  const gallery = element("widgets-gallery");
  const sheet = element("widget-page");
  const look = element("widget-look");
  const switched = element<HTMLInputElement>("widget-shown");
  const sizes = element("widget-sizes");
  const chime = element<HTMLInputElement>("capsule-sound");
  const rest = element<HTMLInputElement>("capsule-saver");
  let page: Page | null = null;
  /** Of the tile drawn on its page. */
  let large: { kind: Kind; size: Size; face: Face } | null = null;
  /** Sizes chosen before the widget is on the desktop. */
  const planned = new Map<Kind, Size>();
  const size = (kind: Kind) => widgets().tiles.find((tile) => tile.kind === kind)?.size ?? planned.get(kind) ?? SIZES[kind][0];

  function turn(next: Page | null) {
    const from = page;
    page = next;
    gallery.hidden = page !== null;
    sheet.hidden = page === null;
    drawPage();
    if (page) element("widget-back").focus({ preventScroll: true });
    else if (from) (from === "capsule" ? pill : choices.find(({ kind }) => kind === from))?.choice.querySelector("button")?.focus();
    if (page) element("content").scrollTop = 0;
  }
  turnTo = turn;
  element("widget-back").addEventListener("click", () => turn(null));
  sheet.addEventListener("keydown", (event) => {
    if (event.key === "Escape") turn(null);
  });
  switched.addEventListener("change", () => {
    const wanted = switched.checked;
    if (page === "capsule") putCapsule(wanted);
    else if (page) {
      if (wanted && !locked(page)) widgets().enabled = true;
      put(page, wanted);
    }
  });
  rest.addEventListener("change", () => {
    widgets().capsule.saver = rest.checked;
    save();
  });
  chime.addEventListener("change", () => {
    widgets().capsule.sound = chime.checked;
    save();
  });

  /** Buttons of which one is chosen. */
  function options<T>(holder: HTMLElement, all: [T, string][], now: T, choose: (value: T) => void) {
    holder.replaceChildren(
      ...all.map(([value, label]) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = value === now ? "lb-btn lb-btn-solid" : "lb-btn";
        button.setAttribute("aria-pressed", String(value === now));
        button.textContent = label;
        button.addEventListener("click", () => {
          const at = [...holder.children].indexOf(button);
          choose(value);
          (holder.children[at] as HTMLElement).focus();
        });
        return button;
      }),
    );
  }

  function resize(kind: Kind, next: Size) {
    planned.set(kind, next);
    const tile = widgets().tiles.find((tile) => tile.kind === kind);
    if (tile) tile.size = next;
    save();
    drawPage();
  }

  function drawPage() {
    // Switched off by the service while its page was open.
    if (page === "capsule" && isHidden("capsule")) return turn(null);
    if (!page) {
      large?.face.pause?.();
      large = null;
      look.replaceChildren();
      return;
    }
    const isCapsule = page === "capsule";
    element("widget-name").textContent = t(isCapsule ? "capsule.title" : `widgets.${page as Kind}`);
    element("widget-about").textContent = t(isCapsule ? "capsule.about" : page === "usage" ? "widgets.usageHint" : "widgets.moveHint");
    switched.checked = widgets().enabled && (isCapsule ? widgets().capsule.enabled && !isCapsuleLocked() : has(page as Kind) && !locked(page as Kind));
    for (const [kind, panel] of [["notes", "note"], ["photos", "photos"], ["world", "zones"], ["countdown", "countdown"], ["weather", "weather"], ["music", "music"], ["capsule", "capsule"], ["capsule", "tells"]]) {
      // The lyrics are all there is to choose for the music, and Linux has none.
      element(`widgets-${panel}-panel`).hidden = page !== kind || (kind === "music" && state.platform?.os === "linux");
    }
    if (page === "capsule") {
      element("widget-size-panel").hidden = true;
      large = null;
      look.replaceChildren(pillPicture());
      return drawCapsule();
    }
    const kind = page;
    element("widget-size-panel").hidden = SIZES[kind].length < 2;
    const inOrder = (["small", "medium", "large"] as const).filter((one) => SIZES[kind].includes(one));
    options(sizes, inOrder.map((one) => [one, t(`widgets.${one}`)] as [Size, string]), size(kind), (next) => resize(kind, next));
    if (large?.kind !== kind || large.size !== size(kind)) {
      large?.face.pause?.();
      const { desk, tile } = picturing(kind, size(kind));
      look.replaceChildren(desk);
      large = { kind, size: size(kind), face: createFace(kind, tile, chosenFor, sample) };
    }
    large.face.draw(large.size);
    large.face.refresh();
  }

  function drawCapsule() {
    const { capsule } = widgets();
    const change = <K extends keyof Capsule>(key: K) => (value: Capsule[K]) => {
      capsule[key] = value;
      save();
      drawPage();
    };
    const corners = ["top-left", "top-center", "top-right", "bottom-left", "bottom-right"] as const;
    options(element("capsule-corners"), corners.map((corner) => [corner, ""]), capsule.corner, change("corner"));
    corners.forEach((corner, at) => {
      const button = element("capsule-corners").children[at] as HTMLElement;
      button.className = `corner-scene is-${corner}`;
      // The gesture itself: the pointer goes to the edge, and the capsule comes out.
      button.innerHTML = '<span class="scene-screen"><i class="scene-window"></i><i class="scene-edge"></i><i class="scene-pill"></i><svg viewBox="0 0 12 16" aria-hidden="true"><path d="M1 1v12l3.2-2.900 2 4.600 2.100-.9-2-4.500H11z"/></svg></span><span class="scene-name"></span>';
      button.lastElementChild!.textContent = t(`capsule.${corner}`);
    });
    options(element("capsule-level"), [[true, t("capsule.front")], [false, t("capsule.behind")]], capsule.front, change("front"));
    options(element("capsule-when"), [[false, t("capsule.events")], [true, t("capsule.always")]], capsule.stays, change("stays"));
    chime.checked = capsule.sound;
    rest.checked = capsule.saver;
    const told = ["notice", "volume", "light", "charge", "low", "device", "wifi", "shot", "download", "timer", "music"] as const;
    const holder = element("capsule-tells");
    if (!holder.childElementCount) {
      for (const name of told) {
        const label = document.createElement("label");
        label.className = "check";
        // Only Windows tells it.
        label.hidden = (name === "light" || name === "notice") && state.platform?.os === "linux";
        const box = document.createElement("input");
        box.type = "checkbox";
        box.addEventListener("change", () => {
          const others = widgets().capsule.without.filter((other) => other !== name);
          widgets().capsule.without = box.checked ? others : [...others, name];
          save();
        });
        label.append(box, document.createElement("span"));
        holder.append(label);
      }
    }
    told.forEach((name, at) => {
      const label = holder.children[at];
      label.querySelector("input")!.checked = !capsule.without.includes(name);
      label.querySelector("span")!.textContent = t(`capsule.act.${name}`);
    });
  }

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
    nothing.hidden = !widgets().enabled || !widgetsAllowed() || widgets().capsule.enabled || widgets().tiles.some(({ kind }) => !locked(kind));
    enabled.checked = widgets().enabled && widgetsAllowed();
    enabled.disabled = !widgetsAllowed();
    for (const { kind, choice, premium, name, mark, toggle } of choices) {
      choice.classList.toggle("is-locked", locked(kind));
      premium.hidden = !offer.premium.includes(kind);
      premium.replaceChildren(...(locked(kind) ? [iconElement("lock")] : []), t("widgets.premium"));
      name.textContent = t(`widgets.${kind}`);
      toggle.checked = has(kind) && !locked(kind);
      mark.title = t("widgets.shown");
      toggle.setAttribute("aria-label", `${name.textContent} · ${mark.title}`);
    }
    pill.choice.hidden = isHidden("capsule");
    pill.name.textContent = t("capsule.title");
    pill.mark.title = t("widgets.shown");
    pillToggle.setAttribute("aria-label", `${pill.name.textContent} · ${pill.mark.title}`);
    pillToggle.checked = widgets().capsule.enabled && !isCapsuleLocked();
    pill.choice.classList.toggle("is-locked", isCapsuleLocked());
    pillPremium.hidden = !offer.capsule;
    pillPremium.replaceChildren(...(isCapsuleLocked() ? [iconElement("lock")] : []), t("widgets.premium"));
    drawContents();
    const { place } = widgets();
    chosen.textContent = place ? joinColon(t("widgets.city"), [place.name, place.region].filter(Boolean).join(", ")) : t("widgets.noPlace");
    forget.hidden = !place;
    shop.hidden = offer.owned || !(offer.premium.length || offer.capsule);
    thanks.hidden = !offer.owned;
    drawPrice(buy, offer.price, offer.installed);
    bought.hidden = privacy.hidden = offer.store || !offer.checkout;
    // The Store opens every computer of the account; a key, the one where it is used.
    for (const hint of hints) {
      hint.dataset.i18n = !offer.store && offer.checkout ? "widgets.shopHintKey" : "widgets.shopHint";
      hint.textContent = t(hint.dataset.i18n as Key);
    }
    if (!shop.hidden && !lit) {
      lit = true;
      drawBeams(element<HTMLCanvasElement>("shop-beams"));
    }
  }

  /** What some of the widgets show, once they are chosen. */
  function drawContents() {
    drawPage();
    // Not under the hand of who writes.
    if (document.activeElement !== note) note.value = widgets().note;
    if (document.activeElement !== day) day.value = widgets().countdown.date;
    if (document.activeElement !== occasion) occasion.value = widgets().countdown.name;
    forgetDay.hidden = !widgets().countdown.date;
    folder.textContent = widgets().photos;
    folder.hidden = forgetFolder.hidden = !widgets().photos;
    const chosen = widgets().zones.length ? widgets().zones : ZONES;
    zoneList.replaceChildren(
      ...chosen.map((name) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "lb-btn";
        button.append(cityOf(name), iconElement("close"));
        button.title = t("widgets.remove", cityOf(name));
        button.setAttribute("aria-label", button.title);
        // Without any, the big cities would be back.
        button.disabled = chosen.length === 1;
        button.addEventListener("click", () => zones(chosen.filter((other) => other !== name)));
        return button;
      }),
    );
    zone.disabled = chosen.length > 3;
    if (!zone.options.length) {
      const names = Intl.supportedValuesOf("timeZone").filter((name) => name.includes("/") && !name.startsWith("Etc/"));
      const known = names.map((name) => ({ name, city: cityOf(name) })).sort((a, b) => a.city.localeCompare(b.city));
      zone.add(new Option("", ""));
      for (const { name, city } of known) zone.add(new Option(`${city} (${name.split("/")[0]})`, name));
    }
    zone.options[0].text = t("widgets.zonesAdd");
    zone.value = "";
  }

  function zones(next: string[]) {
    widgets().zones = next;
    save();
  }
  zone.addEventListener("change", () => {
    const chosen = widgets().zones.length ? widgets().zones : ZONES;
    if (zone.value && !chosen.includes(zone.value)) zones([...chosen, zone.value]);
  });

  let writing: ReturnType<typeof setTimeout> | undefined;
  const keep = () => {
    clearTimeout(writing);
    if (widgets().note === note.value) return;
    widgets().note = note.value;
    save();
  };
  note.addEventListener("input", () => {
    clearTimeout(writing);
    writing = setTimeout(keep, 600);
  });
  note.addEventListener("change", keep);

  let naming: ReturnType<typeof setTimeout> | undefined;
  const keepOccasion = () => {
    clearTimeout(naming);
    if (widgets().countdown.name === occasion.value) return;
    widgets().countdown.name = occasion.value;
    save();
  };
  occasion.addEventListener("input", () => {
    clearTimeout(naming);
    naming = setTimeout(keepOccasion, 600);
  });
  occasion.addEventListener("change", keepOccasion);
  day.addEventListener("change", () => {
    // A day that is only half written is not one yet.
    if (!day.validity.valid || (day.value && daysLeft(day.value) === null) || widgets().countdown.date === day.value) return;
    widgets().countdown.date = day.value;
    save();
  });
  forgetDay.addEventListener("click", () => {
    widgets().countdown.date = "";
    save();
    day.focus();
    day.value = "";
  });

  element("widgets-photos-pick").addEventListener("click", async () => {
    const path = await invoke<string | null>("disk_pick");
    if (!path) return;
    widgets().photos = path;
    save();
  });
  forgetFolder.addEventListener("click", () => {
    widgets().photos = "";
    save();
  });

  async function readOffer() {
    offer = await invoke<Offer>("widgets_offer").catch(() => offer);
    if (state.config) draw();
    // Paid, in the browser or with a key: nothing is left to sell.
    if (offer.owned && gold.open) gold.close();
  }

  enabled.addEventListener("change", () => {
    widgets().enabled = enabled.checked;
    save();
  });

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

  /** What is sold, the one that was asked for in the middle of the hand. */
  function showOffer(wanted?: Kind) {
    for (const refused of refusals) refused.hidden = true;
    const sold = KINDS.filter((kind) => locked(kind) && kind !== wanted);
    if (wanted) sold.splice(Math.min(2, Math.ceil(sold.length / 2)), 0, wanted);
    return reward.open(sold, offer.price, isCapsuleLocked(), offer.installed);
  }

  /** Whether the widgets can be used now. */
  async function purchase() {
    if (!offer.store && offer.checkout) {
      // It stays open while the payment is made.
      await startCheckout();
      return false;
    }
    if (!offer.store) {
      move(offer.installed);
      // The golden window gives its place.
      return true;
    }
    if (buying) return false;
    buying = true;
    for (const refused of refusals) refused.hidden = true;
    try {
      await invoke("widgets_buy");
      await readOffer();
    } catch {
      for (const refused of refusals) {
        refused.textContent = t("widgets.buyFailed");
        refused.hidden = false;
      }
    }
    buying = false;
    return offer.owned;
  }
  buy.addEventListener("click", () => showOffer());
  bought.addEventListener("click", () => {
    gold.close();
    move(offer.installed);
  });
  /** "Open", in the Store, leads here while this copy runs: it offers the way. */
  async function followStore() {
    if (!(await invoke<boolean>("store_copy_opened").catch(() => false))) return;
    await readOffer();
    const sells = offer.premium.length > 0 || offer.capsule;
    if (offer.store || offer.owned || !sells) return;
    if (gold.open) gold.close();
    move(offer.installed);
  }
  listen("store-copy-opened", followStore);
  // The administration has changed what is sold.
  listen("status-changed", readOffer);
  // A screen was plugged in, or unplugged.
  listen("screens-changed", readScreens);

  renderers.push(draw, picture);
  readOffer();
  // It may have been started before this window was there.
  followStore();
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
      turn(null);
      clearInterval(ticking);
    },
  };
}
