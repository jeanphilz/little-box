// Key drawing and key names. The identifiers are those of
// src-tauri/crates/lb-core/src/keys.rs: scancode, +0x100 if extended.

import { invoke } from "@tauri-apps/api/core";

import { t, type Key } from "./i18n";
import { state } from "./state";

export interface PlacedKey {
  id: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Labels of the keys that do not type a character. */
const LABELS: Record<number, string> = {
  0x01: "Esc", 0x0e: "⌫", 0x0f: "Tab", 0x1c: "Enter", 0x1d: "Ctrl", 0x2a: "⇧", 0x36: "⇧",
  0x38: "Alt", 0x39: "", 0x3a: "Caps", 0x3b: "F1", 0x3c: "F2", 0x3d: "F3", 0x3e: "F4",
  0x3f: "F5", 0x40: "F6", 0x41: "F7", 0x42: "F8", 0x43: "F9", 0x44: "F10", 0x45: "Pause",
  0x46: "ScrLk", 0x57: "F11", 0x58: "F12", 0x11d: "Ctrl", 0x138: "Alt", 0x15b: "Win",
  0x15c: "Win", 0x15d: "≣", 0x137: "PrtSc", 0x152: "Ins", 0x147: "Home", 0x149: "PgUp",
  0x153: "Del", 0x14f: "End", 0x151: "PgDn", 0x148: "↑", 0x14b: "←", 0x150: "↓", 0x14d: "→",
  0x145: "Num", 0x135: "/", 0x37: "*", 0x4a: "-", 0x4e: "+", 0x11c: "Enter", 0x47: "7",
  0x48: "8", 0x49: "9", 0x4b: "4", 0x4c: "5", 0x4d: "6", 0x4f: "1", 0x50: "2", 0x51: "3",
  0x52: "0", 0x53: ".",
  // Media keys, with or without a scancode.
  0x120: "Mute", 0x12e: "Vol −", 0x130: "Vol +", 0x122: "▶❚❚", 0x119: "⏭", 0x110: "⏮",
  0x124: "⏹", 0x2ad: "Mute", 0x2ae: "Vol −", 0x2af: "Vol +", 0x2b0: "⏭", 0x2b1: "⏮",
  0x2b2: "⏹", 0x2b3: "▶❚❚",
};

const LEFT = [0x1d, 0x2a, 0x38, 0x15b];
const RIGHT = [0x11d, 0x36, 0x138, 0x15c];
const NUMPAD = [
  0x145, 0x135, 0x37, 0x4a, 0x4e, 0x11c, 0x47, 0x48, 0x49, 0x4b, 0x4c, 0x4d, 0x4f, 0x50, 0x51,
  0x52, 0x53,
];
const MEDIA = [0x120, 0x12e, 0x130, 0x122, 0x119, 0x110];

/** Keys that type a character, depending on the system layout. */
export const CHARACTER_KEYS = [
  0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x10, 0x11,
  0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x2b, 0x1e, 0x1f, 0x20, 0x21,
  0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x56, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32,
  0x33, 0x34, 0x35,
];

const chars = new Map<number, string>();

export async function loadChars() {
  const found = await invoke<[number, string][]>("key_chars", { ids: CHARACTER_KEYS });
  chars.clear();
  for (const [id, ch] of found) {
    const upper = ch.toUpperCase();
    chars.set(id, upper.length === 1 ? upper : ch);
  }
}

/** Key identifier from `KeyboardEvent.code` (physical position), used where the
    page itself reads the keyboard. */
export const PAGE_CODES: Record<string, number> = Object.fromEntries(
  (
    [
      [0x01, "Escape Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace Tab"],
      [0x10, "KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Enter ControlLeft"],
      [0x1e, "KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Backquote ShiftLeft Backslash"],
      [0x2c, "KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight NumpadMultiply AltLeft Space CapsLock"],
      [0x3b, "F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 Pause ScrollLock Numpad7 Numpad8 Numpad9 NumpadSubtract"],
      [0x4b, "Numpad4 Numpad5 Numpad6 NumpadAdd Numpad1 Numpad2 Numpad3 Numpad0 NumpadDecimal"],
      [0x56, "IntlBackslash F11 F12"],
      [0x11c, "NumpadEnter ControlRight"],
      [0x135, "NumpadDivide"],
      [0x137, "PrintScreen AltRight"],
      [0x145, "NumLock"],
      [0x147, "Home ArrowUp PageUp"],
      [0x14b, "ArrowLeft"],
      [0x14d, "ArrowRight"],
      [0x14f, "End ArrowDown PageDown Insert Delete"],
      [0x15b, "MetaLeft MetaRight ContextMenu"],
      // Former name of the Super keys.
      [0x15b, "OSLeft OSRight"],
    ] as const
  ).flatMap(([first, codes]) => codes.split(" ").map((code, index) => [code, first + index])),
);

/** Compact glyphs printed on drawn keycaps whose shape is too narrow for the full label. */
const KEYCAP_LABELS: Record<number, string> = {
  // Numpad Enter is a vertical 1u x 2u keycap; keyName() still reports "Enter (keypad)".
  0x11c: "↵",
};

/** What is printed on the key. */
export function keyLabel(id: number): string {
  if (state.platform?.os === "linux" && (id === 0x15b || id === 0x15c)) return "Super";
  return LABELS[id] ?? chars.get(id) ?? `0x${id.toString(16).toUpperCase()}`;
}

/** What is printed on the drawn keycap (uses a compact glyph on narrow vertical keys). */
export function keycapLabel(id: number): string {
  return KEYCAP_LABELS[id] ?? keyLabel(id);
}

/** Whether a drawn keycap needs compact typography to fit its label without clipping. */
export function isCompactKeycap(key: Pick<PlacedKey, "w">, label: string): boolean {
  return key.w <= 1 && [...label].length >= 4;
}

/** Unambiguous name: side and numeric keypad specified. */
export function keyName(id: number): string {
  if (id === 0x39) return t("keys.space");
  const suffix: Key | null = LEFT.includes(id)
    ? "keys.left"
    : RIGHT.includes(id)
      ? "keys.right"
      : NUMPAD.includes(id)
        ? "keys.numpad"
        : null;
  return suffix ? `${keyLabel(id)} (${t(suffix)})` : keyLabel(id);
}

/** Side-agnostic formatting for global shortcuts shown on Home cards and settings pages. */
export function formatShortcut(keys: number[]): string {
  return keys
    .map((id) => {
      if (id === 0x39) return t("keys.space");
      if (id === 0x1d || id === 0x11d) return "Ctrl";
      if (id === 0x2a || id === 0x36) return "Shift";
      if (id === 0x38 || id === 0x138) return "Alt";
      if (id === 0x15b || id === 0x15c) return keyLabel(id);
      if (NUMPAD.includes(id)) return keyName(id);
      return keyLabel(id);
    })
    .join(" + ");
}

/** All the keys offered in the selection lists. */
export function knownKeys(): number[] {
  return [...new Set([...keyboard(true, true).map((key) => key.id), ...MEDIA])];
}

/** A key in a row: identifier alone, or with its width and height. `null`: a
    gap of the given width. */
type Item = number | [number | null, number, number?];

function row(x: number, y: number, items: Item[]): PlacedKey[] {
  const placed: PlacedKey[] = [];
  for (const item of items) {
    const [id, w, h] = typeof item === "number" ? [item, 1, 1] : item;
    if (id !== null) placed.push({ id, x, y, w, h: h ?? 1 });
    x += w;
  }
  return placed;
}

export const NUMPAD_COLUMNS = 22.5;
export const COMPACT_COLUMNS = 18.25;
export const ROWS = 6.25;

/** Keyboard with or without a numeric keypad, ANSI or ISO shape. */
export function keyboard(iso: boolean, numpad: boolean): PlacedKey[] {
  const shift: Item[] = iso ? [[0x2a, 1.25], 0x56] : [[0x2a, 2.25]];
  const keys = [
    ...row(0, 0, [0x01, [null, 1], 0x3b, 0x3c, 0x3d, 0x3e, [null, 0.5], 0x3f, 0x40, 0x41, 0x42,
      [null, 0.5], 0x43, 0x44, 0x57, 0x58]),
    ...row(0, 1.25, [0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
      [0x0e, 2]]),
    ...row(0, 2.25, [[0x0f, 1.5], 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19,
      0x1a, 0x1b]),
    ...row(0, 3.25, [[0x3a, 1.75], 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27,
      0x28]),
    // The ISO Enter key spans two rows.
    ...(iso
      ? [...row(13.75, 2.25, [[0x1c, 1.25, 2]]), ...row(12.75, 3.25, [0x2b])]
      : [...row(13.5, 2.25, [[0x2b, 1.5]]), ...row(12.75, 3.25, [[0x1c, 2.25]])]),
    ...row(0, 4.25, [...shift, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35,
      [0x36, 2.75]]),
    ...row(0, 5.25, [[0x1d, 1.25], [0x15b, 1.25], [0x38, 1.25], [0x39, 6.25], [0x138, 1.25],
      [0x15c, 1.25], [0x15d, 1.25], [0x11d, 1.25]]),
    ...row(15.25, 0, [0x137, 0x46, 0x45]),
    ...row(15.25, 1.25, [0x152, 0x147, 0x149]),
    ...row(15.25, 2.25, [0x153, 0x14f, 0x151]),
    ...row(16.25, 4.25, [0x148]),
    ...row(15.25, 5.25, [0x14b, 0x150, 0x14d]),
  ];
  if (!numpad) return keys;
  return [
    ...keys,
    ...row(18.5, 1.25, [0x145, 0x135, 0x37, 0x4a]),
    ...row(18.5, 2.25, [0x47, 0x48, 0x49, [0x4e, 1, 2]]),
    ...row(18.5, 3.25, [0x4b, 0x4c, 0x4d]),
    ...row(18.5, 4.25, [0x4f, 0x50, 0x51, [0x11c, 1, 2]]),
    ...row(18.5, 5.25, [[0x52, 2], 0x53]),
  ];
}
