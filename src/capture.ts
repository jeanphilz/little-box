// Keys sent by the application during a test or while a rule is being recorded.
// Only one recipient at a time.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { PAGE_CODES } from "./keyboard-layout";
import { state } from "./state";

export interface KeyEvent {
  key: number;
  pressed: boolean;
  /** System clock, in milliseconds. */
  time: number;
}

let handler: ((event: KeyEvent) => void) | null = null;

listen<KeyEvent>("key", (event) => handler?.(event.payload));

/** No keyboard hook on Linux: the page itself reads the keys it receives,
    which is enough to record a shortcut. */
let release: (() => void) | null = null;

function capturePage() {
  const send = (event: KeyboardEvent) => {
    // AltGr types characters: it is not the Alt key.
    const key = event.key === "AltGraph" ? undefined : PAGE_CODES[event.code];
    event.preventDefault();
    event.stopPropagation();
    if (key !== undefined && !event.repeat) {
      handler?.({ key, pressed: event.type === "keydown", time: event.timeStamp });
    }
  };
  const events = ["keydown", "keyup"] as const;
  for (const name of events) window.addEventListener(name, send, true);
  return () => {
    for (const name of events) window.removeEventListener(name, send, true);
  };
}

export async function startCapture(next: (event: KeyEvent) => void) {
  handler = next;
  release?.();
  release = null;
  if (state.platform.os === "linux" && !state.platform.keyboardEngine) {
    release = capturePage();
  } else {
    await invoke("set_key_capture", { active: true });
  }
}

export async function stopCapture() {
  handler = null;
  release?.();
  release = null;
  await invoke("set_key_capture", { active: false });
}
