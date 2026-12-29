import { beforeEach, describe, expect, it, vi } from "vitest";

const answer = { hidden: [] as string[], other: [] as string[] };
let told = () => {};
vi.mock("@tauri-apps/api/core", () => ({ invoke: async () => ({ ...answer }) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, run: () => void) => {
    told = run;
  },
}));

import { initArrange, isHidden, standing } from "./arrange";

const group = (id: string, ...modules: string[]) =>
  `<div class="nav-group" id="${id}"><p class="nav-title"></p>${modules
    .map((name) => `<button class="nav-item" data-module="${name}"></button>`)
    .join("")}</div>`;
const cards = (id: string, ...modules: string[]) =>
  `<h2 class="cards-title"></h2><div class="cards" id="${id}">${modules
    .map((name) => `<div class="module" data-for="${name}"></div>`)
    .join("")}</div>`;
const names = (id: string) =>
  Array.from(
    document.querySelectorAll<HTMLElement>(`#${id} > :is(.nav-item, .module):not([hidden])`),
    (node) => node.dataset.module ?? node.dataset.for,
  );
const settled = () => new Promise((done) => setTimeout(done));

describe("modules arranged from the administration", () => {
  beforeEach(() => {
    document.body.innerHTML =
      group("nav-keyboard", "keytest", "remap", "keydisplay") +
      group("nav-system", "disk") +
      group("nav-other") +
      cards("cards-keyboard", "keytest", "remap", "keydisplay") +
      cards("cards-other");
  });

  it("puts a module under Others, takes one off, and brings both back in order", async () => {
    Object.assign(answer, { hidden: ["remap", "disk"], other: ["keytest", "remap"] });
    const changed = vi.fn();
    await initArrange(changed);
    expect(names("nav-keyboard")).toEqual(["keydisplay"]);
    expect(names("nav-other")).toEqual(["keytest"]);
    expect(names("cards-other")).toEqual(["keytest"]);
    expect(document.getElementById("nav-system")!.hidden).toBe(true);
    expect(isHidden("remap")).toBe(true);
    expect(changed).toHaveBeenCalledOnce();

    Object.assign(answer, { hidden: [], other: [] });
    told();
    await settled();
    expect(names("nav-keyboard")).toEqual(["keytest", "remap", "keydisplay"]);
    expect(document.getElementById("nav-other")!.hidden).toBe(true);
    const title = document.getElementById("cards-other")!.previousElementSibling as HTMLElement;
    expect(title.hidden).toBe(true);
  });

  it("keeps a module off even when it is also under Others", () => {
    expect(standing("remap", { hidden: ["remap"], other: ["remap"] })).toBe("hidden");
    expect(standing("disk", { hidden: [], other: [] })).toBe("home");
  });
});
