import { beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

import { translate } from "./i18n";
import {
  CHARACTER_KEYS,
  COMPACT_COLUMNS,
  NUMPAD_COLUMNS,
  PAGE_CODES,
  ROWS,
  formatShortcut,
  isCompactKeycap,
  keyLabel,
  keyName,
  keyboard,
  keycapLabel,
  knownKeys,
  loadChars,
} from "./keyboard-layout";
import { state } from "./state";

describe("keyboard-layout", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    translate("en");
    state.platform = { os: "windows", wayland: false, command: "little-box" };
  });

  it.each([
    { iso: false, numpad: false, maxCols: COMPACT_COLUMNS },
    { iso: true, numpad: false, maxCols: COMPACT_COLUMNS },
    { iso: false, numpad: true, maxCols: NUMPAD_COLUMNS },
    { iso: true, numpad: true, maxCols: NUMPAD_COLUMNS },
  ])(
    "produces valid non-overlapping geometry for iso=$iso numpad=$numpad",
    ({ iso, numpad, maxCols }) => {
      const keys = keyboard(iso, numpad);
      const seenIds = new Set<number>();

      for (const key of keys) {
        expect(key.w).toBeGreaterThan(0);
        expect(key.h).toBeGreaterThan(0);
        expect(key.x).toBeGreaterThanOrEqual(0);
        expect(key.y).toBeGreaterThanOrEqual(0);
        expect(key.x + key.w).toBeLessThanOrEqual(maxCols);
        expect(key.y + key.h).toBeLessThanOrEqual(ROWS);
        expect(seenIds.has(key.id)).toBe(false);
        seenIds.add(key.id);
      }

      for (let i = 0; i < keys.length; i++) {
        for (let j = i + 1; j < keys.length; j++) {
          const a = keys[i];
          const b = keys[j];
          const overlapsX = a.x < b.x + b.w && b.x < a.x + a.w;
          const overlapsY = a.y < b.y + b.h && b.y < a.y + a.h;
          expect(overlapsX && overlapsY).toBe(false);
        }
      }
    },
  );

  it("maps standard physical KeyboardEvent.code values to scancodes", () => {
    expect(PAGE_CODES.Escape).toBe(0x01);
    expect(PAGE_CODES.KeyA).toBe(0x1e);
    expect(PAGE_CODES.Space).toBe(0x39);
    expect(PAGE_CODES.ControlRight).toBe(0x11d);
    expect(PAGE_CODES.MetaLeft).toBe(0x15b);
    expect(PAGE_CODES.OSLeft).toBe(0x15b);
  });

  it("formats OS-specific labels, loaded chars, and side/numpad names", async () => {
    expect(keyLabel(0x15b)).toBe("Win");
    state.platform.os = "linux";
    expect(keyLabel(0x15b)).toBe("Super");
    expect(keyLabel(0x15c)).toBe("Super");
    expect(keyLabel(0x999)).toBe("0x999");

    invokeMock.mockResolvedValueOnce([
      [0x1e, "a"],
      [0x10, "é"],
    ]);
    await loadChars();

    expect(invokeMock).toHaveBeenCalledWith("key_chars", { ids: CHARACTER_KEYS });
    expect(keyLabel(0x1e)).toBe("A");
    expect(keyLabel(0x10)).toBe("É");
    expect(keyName(0x39)).toBe("Space");
    expect(formatShortcut([0x1d, 0x138, 0x2a, 0x39])).toBe("Ctrl + Alt + Shift + Space");
    expect(formatShortcut([0x38, 0x11c])).toBe("Alt + Enter (keypad)");
    expect(keyName(0x1d)).toBe("Ctrl (left)");
    expect(keyName(0x11d)).toBe("Ctrl (right)");
    expect(keyName(0x47)).toBe("7 (keypad)");
  });

  it("returns unique known keys including media keys", () => {
    const keys = knownKeys();
    expect(new Set(keys).size).toBe(keys.length);
    expect(keys).toContain(0x120);
    expect(keys).toContain(0x01);
  });

  it("uses a compact glyph on vertical numpad Enter while keeping full keyName", () => {
    expect(keycapLabel(0x11c)).toBe("↵");
    expect(keyLabel(0x11c)).toBe("Enter");
    expect(keyName(0x11c)).toBe("Enter (keypad)");
    expect(keycapLabel(0x1c)).toBe("Enter");
  });

  it("marks dense 1u keycaps as compact across ANSI and ISO layouts", () => {
    for (const iso of [false, true]) {
      const keys = keyboard(iso, true);
      const compactIds = keys
        .filter((key) => isCompactKeycap(key, keycapLabel(key.id)))
        .map((key) => key.id);

      // Dense 1u navigation/system labels must be marked compact.
      expect(compactIds).toEqual(expect.arrayContaining([0x137, 0x46, 0x45, 0x147, 0x149, 0x151]));
      // Wide keys and vertical numpad Enter (rendered as "↵") stay at normal size.
      expect(compactIds).not.toContain(0x11c);
      expect(compactIds).not.toContain(0x1c);
      expect(compactIds).not.toContain(0x3a);
      expect(compactIds).not.toContain(0x01);
    }
  });

  it("formats global shortcuts consistently without left/right suffixes", async () => {
    invokeMock.mockResolvedValueOnce([[0x2f, "v"]]);
    await loadChars();

    expect(formatShortcut([0x1d, 0x38, 0x39])).toBe("Ctrl + Alt + Space");
    expect(formatShortcut([0x11d, 0x138, 0x39])).toBe("Ctrl + Alt + Space");
    expect(formatShortcut([0x38, 0x2a, 0x2f])).toBe("Alt + Shift + V");
    expect(formatShortcut([0x38, 0x36, 0x2f])).toBe("Alt + Shift + V");
    expect(formatShortcut([0x15b, 0x39])).toBe("Win + Space");
    state.platform.os = "linux";
    expect(formatShortcut([0x15b, 0x39])).toBe("Super + Space");
    expect(formatShortcut([0x1d, 0x47])).toBe("Ctrl + 7 (keypad)");
  });
});
