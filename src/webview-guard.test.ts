import { beforeAll, describe, expect, it } from "vitest";

import { blockReload } from "./webview-guard";

const press = (init: KeyboardEventInit) => {
  const event = new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true });
  document.body.dispatchEvent(event);
  return event.defaultPrevented;
};

const rightClick = (element: Element) => {
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
  element.dispatchEvent(event);
  return event.defaultPrevented;
};

describe("blockReload", () => {
  beforeAll(() => {
    blockReload();
    document.body.innerHTML =
      '<p>text</p><input type="text"><input type="checkbox"><textarea></textarea>';
  });

  it("stops the keys that reload the page", () => {
    expect(press({ key: "F5" })).toBe(true);
    expect(press({ key: "r", ctrlKey: true })).toBe(true);
    expect(press({ key: "R", ctrlKey: true, shiftKey: true })).toBe(true);
  });

  it("leaves typing alone, AltGr included", () => {
    expect(press({ key: "r" })).toBe(false);
    expect(press({ key: "r", ctrlKey: true, altKey: true })).toBe(false);
  });

  it("keeps the menu of the webview only in fields", () => {
    expect(rightClick(document.querySelector("p")!)).toBe(true);
    expect(rightClick(document.querySelector("[type=checkbox]")!)).toBe(true);
    expect(rightClick(document.querySelector("[type=text]")!)).toBe(false);
    expect(rightClick(document.querySelector("textarea")!)).toBe(false);
  });
});
