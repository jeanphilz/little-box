import { beforeEach, describe, expect, it } from "vitest";

import { initTips } from "./tips";

const marks = () => [...document.querySelectorAll<HTMLElement>(".tip-mark")];
const bubble = () => document.querySelector<HTMLElement>(".tip-bubble")!;

describe("the tips", () => {
  beforeEach(() => {
    document.body.innerHTML = `
      <header class="view-header"><div class="view-title"><h1>Page</h1></div><div><p class="hint tip">About the page</p></div></header>
      <details class="panel"><summary><h2>Panel</h2></summary>
        <p class="hint tip" id="other" hidden>Another system</p>
        <p class="hint tip">About the panel</p>
        <label class="line"><span>Setting</span><input type="checkbox" /></label>
        <p class="hint tip">About the setting</p>
      </details>
      <section class="panel"><h2>Section</h2><p class="hint tip">About the section</p></section>`;
    initTips()();
  });

  it("put one mark next to the name of each thing", () => {
    expect(marks().map((mark) => mark.previousElementSibling?.textContent)).toEqual([
      "Page",
      "Panel",
      "Setting",
      "Section",
    ]);
  });

  it("say only what is about this computer", () => {
    marks()[1].click();
    expect(bubble().hidden).toBe(false);
    expect(bubble().textContent).toBe("About the panel");
  });

  it("change neither the switch around them nor its name", () => {
    const input = document.querySelector("input")!;
    marks()[2].click();
    expect(input.checked).toBe(false);
    expect(document.getElementById(input.getAttribute("aria-labelledby")!)?.textContent).toBe(
      "Setting",
    );
  });

  it("leave with Escape", () => {
    marks()[0].click();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(bubble().hidden).toBe(true);
  });
});
