// The golden window that shows what can be bought, as a reward to open: the
// tiles themselves in a hand of cards, a few thin reflections on black, and the
// price in black on the only plate of gold. Nothing is drawn before it opens.

import { t } from "../i18n";
import { iconElement } from "../icons";
import { element } from "../state";
import { room, SIZES, type Kind } from "../widgets/layout";
import { sample } from "../widgets/samples";
import { createFace } from "../widgets/tiles";

/** From the shadow to the light. */
const GOLD = [
  [10, 10, 11],
  [48, 32, 13],
  [137, 96, 33],
  [214, 172, 84],
  [245, 227, 178],
];
/** Cards in the hand: more would hide each other. */
const HAND = 5;
/** Width of a card, whatever its tile. */
const CARD = 92;

/** Colour of the light at this strength, from 0 to 1. */
export function gold(strength: number) {
  const at = Math.min(Math.max(strength, 0), 1) * (GOLD.length - 1);
  const low = Math.min(Math.floor(at), GOLD.length - 2);
  return GOLD[low].map((value, index) => Math.round(value + (GOLD[low + 1][index] - value) * (at - low)));
}

/** Beams that rise to the right and dissolve into grains. Drawn once: only the
 * whole picture moves afterwards. */
export function drawBeams(canvas: HTMLCanvasElement) {
  const { width, height } = canvas;
  const context = canvas.getContext("2d");
  if (!context) return;
  const image = context.createImageData(width, height);
  const step = height / 3.1;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const across = (x * 0.62 + y * 0.78) / step;
      const along = (x * 0.78 - y * 0.62) / width;
      const beam = Math.floor(across);
      const inside = across - beam;
      // Each beam is lit on one side, and starts and ends where it wants.
      const body = Math.min(1, inside * 16) * Math.exp(-inside * 3.1);
      const middle = 0.34 + Math.sin(beam * 2.4) * 0.16;
      const reach = 0.3 + Math.cos(beam * 1.7) * 0.1 + Math.sin(inside * 3) * 0.07;
      const far = Math.max(0, Math.abs(along - middle) / reach - 0.55) / 0.45;
      const grain = Math.random();
      const light = body * Math.max(0, 1 - far) * (far > grain * 1.15 ? 0.3 : 1);
      const [red, green, blue] = gold(light * 0.88 + (grain - 0.5) * 0.05);
      image.data.set([red, green, blue, 255], (y * width + x) * 4);
    }
  }
  context.putImageData(image, 0, 0);
}

/** A tile as a card: the same width for all, its own proportions. */
function card(kind: Kind) {
  const size = SIZES[kind][0];
  const [width, height] = room(size);
  const node = document.createElement("div");
  node.className = "gold-card";
  const desk = document.createElement("div");
  desk.className = "desk";
  desk.style.zoom = String(CARD / Math.max(width, height));
  const tile = document.createElement("div");
  tile.className = "tile";
  tile.dataset.kind = kind;
  tile.dataset.size = size;
  tile.style.width = `${width}px`;
  tile.style.height = `${height}px`;
  desk.append(tile);
  const name = document.createElement("span");
  name.textContent = t(`widgets.${kind}`);
  node.append(desk, name);
  const face = createFace(kind, tile, () => ({ city: t("widgets.city"), note: t("widgets.noteSample"), zones: [] }), sample);
  face.draw(size);
  face.refresh();
  return node;
}

/** The plate of the price: black on gold. Without a price, only what it opens:
 * the Store, or its copy when it is `installed` here. */
export function drawPrice(button: HTMLElement, price: string | null, installed: boolean) {
  const label = document.createElement("span");
  const once = document.createElement("small");
  once.textContent = t("widgets.once");
  const opens = installed ? "move.switch" : "widgets.buy";
  label.append(t(price ? "widgets.unlock" : opens), once);
  button.replaceChildren(label);
  if (!price) return;
  const amount = document.createElement("strong");
  // An amount reads the same way in every language.
  amount.dir = "ltr";
  amount.textContent = price;
  button.append(amount);
}

/** `purchase` resolves once the purchase has answered or started: true closes
 * the window. */
export function goldWindow(purchase: () => Promise<boolean>) {
  const dialog = element<HTMLDialogElement>("gold");
  const hand = element("gold-hand");
  const buy = element<HTMLButtonElement>("gold-buy");
  const close = element<HTMLButtonElement>("gold-close");
  let drawn = false;
  close.replaceChildren(iconElement("close"));
  close.addEventListener("click", () => dialog.close());
  buy.addEventListener("click", async () => {
    if (await purchase()) dialog.close();
  });
  dialog.addEventListener("click", ({ target }) => {
    // Beside the window: its own area is covered by its content.
    if (target === dialog) dialog.close();
  });
  // The cards leave with it: nothing stays behind a closed window.
  dialog.addEventListener("close", () => hand.replaceChildren());

  return {
    /** Resolves once it is closed. */
    open(kinds: Kind[], price: string | null, capsule: boolean, installed: boolean) {
      if (!drawn) drawBeams(element<HTMLCanvasElement>("gold-beams"));
      drawn = true;
      drawPrice(buy, price, installed);
      const cards = kinds.slice(0, HAND).map(card);
      for (const [index, node] of cards.entries()) node.style.setProperty("--turn", String(index - (cards.length - 1) / 2));
      hand.replaceChildren(...cards);
      // The hand shows a few of them: all are named.
      const names = [...kinds.map((kind) => t(`widgets.${kind}`)), ...(capsule ? [t("capsule.title")] : [])];
      element("gold-list").replaceChildren(
        ...names.map((name) => {
          const item = document.createElement("li");
          item.textContent = name;
          return item;
        }),
      );
      dialog.showModal();
      // None of its buttons is chosen in advance.
      dialog.focus();
      return new Promise<void>((done) => dialog.addEventListener("close", () => done(), { once: true }));
    },
  };
}
