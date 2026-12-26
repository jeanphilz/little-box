import { beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock, listenMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  listenMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: listenMock,
}));

import { translate } from "./i18n";
import { keyboardView } from "./keyboard-view";
import { initKeytest } from "./modules/keytest";
import { initStatus } from "./modules/status";
import { renderers, state } from "./state";

describe("keyboard-view", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listenMock.mockReset();
    renderers.length = 0;
    localStorage.clear();
    translate("en");
    state.platform = { os: "linux", wayland: true, keyboardEngine: true, command: "little-box" };
    document.body.innerHTML = `<div id="host"></div>`;
  });

  it("renders compact 1u keycaps and vertical numpad Enter cleanly with accessible labels", () => {
    const host = document.getElementById("host");
    if (!host) throw new Error("missing host");
    const clicked: number[] = [];
    const view = keyboardView(host, (id) => clicked.push(id));

    view.draw(() => {});

    const caps = Array.from(host.querySelectorAll<HTMLButtonElement>(".keyboard .keycap"));
    expect(caps.length).toBe(104);

    const byTitle = new Map(caps.map((cap) => [cap.title, cap]));
    for (const name of ["PrtSc", "ScrLk", "Pause", "Home", "PgUp", "PgDn"]) {
      const cap = byTitle.get(name);
      expect(cap, `missing ${name}`).toBeDefined();
      expect(cap?.classList.contains("is-compact")).toBe(true);
      expect(cap?.textContent).toBe(name);
    }

    const numEnter = byTitle.get("Enter (keypad)");
    expect(numEnter).toBeDefined();
    expect(numEnter?.textContent).toBe("↵");
    expect(numEnter?.getAttribute("aria-label")).toBe("Enter (keypad)");
    expect(numEnter?.classList.contains("is-compact")).toBe(false);

    numEnter?.click();
    expect(clicked).toEqual([0x11c]);
  });

  it("keeps compact keycap classes when switching to ISO layout", () => {
    const host = document.getElementById("host");
    if (!host) throw new Error("missing host");
    const view = keyboardView(host, () => {});
    view.draw(() => {});

    const isoButton = Array.from(
      host.querySelectorAll<HTMLButtonElement>(".segmented button"),
    ).find((btn) => btn.textContent === "ISO");
    expect(isoButton).toBeDefined();
    isoButton?.click();

    const caps = Array.from(host.querySelectorAll<HTMLButtonElement>(".keyboard .keycap"));
    expect(caps.length).toBe(105);
    const prtSc = caps.find((cap) => cap.title === "PrtSc");
    expect(prtSc?.classList.contains("is-compact")).toBe(true);
  });

  it("applies compact classes and numpad Enter glyph in Keyboard test too", async () => {
    document.body.innerHTML = `
      <button type="button" data-shape="ansi">ANSI</button>
      <button type="button" data-shape="iso">ISO</button>
      <input id="numpad" type="checkbox" checked />
      <div class="keyboard-box"><div id="keyboard" class="keyboard"></div></div>
      <div id="other-keys-box" hidden><div id="other-keys"></div></div>
      <output id="tested-count"></output>
      <button type="button" id="keytest-reset">Reset</button>
      <p id="history-empty"></p>
      <ol id="history"></ol>
      <p id="error" hidden></p>
    `;
    invokeMock.mockResolvedValue([]);
    listenMock.mockResolvedValue(() => {});

    const keytest = initKeytest();
    await keytest.show();

    const caps = Array.from(document.querySelectorAll<HTMLElement>("#keyboard .keycap"));
    expect(caps.length).toBe(104);
    const byTitle = new Map(caps.map((cap) => [cap.title, cap]));
    for (const name of ["PrtSc", "ScrLk", "Pause", "Home", "PgUp", "PgDn"]) {
      expect(byTitle.get(name)?.classList.contains("is-compact")).toBe(true);
    }
    expect(byTitle.get("Enter (keypad)")?.textContent).toBe("↵");
    expect(byTitle.get("Enter (keypad)")?.classList.contains("is-compact")).toBe(false);
    keytest.hide();
  });

  it("opens and closes the structured Terms of use dialog on accept", async () => {
    document.body.innerHTML = `
      <div id="status-banner" hidden>
        <p id="status-message"></p>
        <ul id="status-features"></ul>
        <ul id="status-fixes"></ul>
        <button type="button" id="status-install">Install</button>
        <button type="button" id="status-later">Later</button>
        <p id="status-error" hidden></p>
      </div>
      <button type="button" id="news-open" hidden>What's new</button>
      <dialog id="news"><button type="button" id="news-close">Got it</button></dialog>
      <dialog id="terms" aria-labelledby="terms-title">
        <div class="terms-header">
          <h2 id="terms-title">Terms of use</h2>
          <p class="hint">Summary</p>
        </div>
        <div id="terms-text" tabindex="0"></div>
        <div class="terms-footer actions">
          <button type="button" id="terms-accept" class="lb-btn lb-btn-solid">Accept</button>
          <button type="button" id="terms-decline" class="lb-btn">Refuse</button>
        </div>
      </dialog>
    `;
    const baseView = {
      active: true,
      language: "en",
      needsDecision: true,
      termsVersion: 2,
      termsText: "Line 1\n\nLine 2",
      updateAvailable: false,
      required: false,
      offlineRequired: false,
      latest: "1.0.0",
      message: "",
      features: [],
      fixes: [],
      beta: false,
    };
    invokeMock
      .mockResolvedValueOnce(baseView)
      .mockResolvedValueOnce({ ...baseView, needsDecision: false });
    listenMock.mockResolvedValue(() => {});

    initStatus();
    await vi.waitFor(() => {
      const dialog = document.getElementById("terms") as HTMLDialogElement;
      expect(dialog.open).toBe(true);
    });

    const dialog = document.getElementById("terms") as HTMLDialogElement;
    expect(document.getElementById("terms-text")?.textContent).toBe("Line 1\n\nLine 2");

    document.getElementById("terms-accept")?.click();
    await vi.waitFor(() => {
      expect(dialog.open).toBe(false);
    });
    expect(invokeMock).toHaveBeenCalledWith("accept_terms", { version: 2 });
  });
});
