import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type ObserverCallback = (entries: Array<{ isIntersecting: boolean }>) => void;

describe("demos lifecycle", () => {
  let callbacks: Map<Element, ObserverCallback>;
  let hidden = false;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.resetModules();
    callbacks = new Map();
    hidden = false;

    Object.defineProperty(document, "hidden", {
      configurable: true,
      get: () => hidden,
    });

    vi.stubGlobal(
      "matchMedia",
      vi.fn(() => ({
        matches: false,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      })),
    );

    vi.stubGlobal(
      "IntersectionObserver",
      class {
        private cb: ObserverCallback;
        constructor(cb: ObserverCallback) {
          this.cb = cb;
        }
        observe(el: Element) {
          callbacks.set(el, this.cb);
        }
        disconnect() {}
      },
    );

    document.body.innerHTML = `
      <section class="view" id="view-accents">
        <div class="demo" data-demo="accents"></div>
      </section>
      <section class="view" id="view-remap" hidden>
        <div class="demo" data-demo="remap"></div>
      </section>
    `;
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("pauses hidden views and clears pending timers on page switch or document hide", async () => {
    const { initDemos, syncDemos } = await import("./demos");
    initDemos();

    const accentsView = document.getElementById("view-accents") as HTMLElement;
    const remapView = document.getElementById("view-remap") as HTMLElement;
    const accentsDemo = accentsView.querySelector<HTMLElement>("[data-demo]") as HTMLElement;
    const remapDemo = remapView.querySelector<HTMLElement>("[data-demo]") as HTMLElement;

    // Both start paused until visible and intersecting.
    expect(accentsDemo.classList.contains("is-paused")).toBe(true);
    expect(remapDemo.classList.contains("is-paused")).toBe(true);
    expect(vi.getTimerCount()).toBe(0);

    // Even if IntersectionObserver reports intersecting on a hidden view, it stays paused.
    callbacks.get(remapDemo)?.([{ isIntersecting: true }]);
    expect(remapDemo.classList.contains("is-paused")).toBe(true);
    expect(vi.getTimerCount()).toBe(0);

    // Visible active page starts running and schedules a timer.
    callbacks.get(accentsDemo)?.([{ isIntersecting: true }]);
    expect(accentsDemo.classList.contains("is-paused")).toBe(false);
    expect(vi.getTimerCount()).toBe(1);

    // Switching pages hides accentsView and immediately clears its pending timer.
    accentsView.hidden = true;
    remapView.hidden = false;
    syncDemos();
    expect(accentsDemo.classList.contains("is-paused")).toBe(true);
    expect(remapDemo.classList.contains("is-paused")).toBe(false);
    expect(vi.getTimerCount()).toBe(1);

    // Hiding the window stops all demos and leaves zero queued timers.
    hidden = true;
    document.dispatchEvent(new Event("visibilitychange"));
    expect(remapDemo.classList.contains("is-paused")).toBe(true);
    expect(vi.getTimerCount()).toBe(0);

    // Restoring visibility resumes only the active visible demo.
    hidden = false;
    document.dispatchEvent(new Event("visibilitychange"));
    expect(remapDemo.classList.contains("is-paused")).toBe(false);
    expect(accentsDemo.classList.contains("is-paused")).toBe(true);
    expect(vi.getTimerCount()).toBe(1);
  });
});
