// Touches envoyées par l'application pendant un test ou la saisie d'une règle.
// Un seul destinataire à la fois.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { PAGE_CODES } from "./keyboard-layout";
import { state } from "./state";

export interface KeyEvent {
  key: number;
  pressed: boolean;
  /** Horloge du système, en millisecondes. */
  time: number;
}

let handler: ((event: KeyEvent) => void) | null = null;

listen<KeyEvent>("key", (event) => handler?.(event.payload));

/** Sous Linux, pas de hook clavier : la page lit elle-même les touches qu'elle
    reçoit, ce qui suffit pour saisir un raccourci. */
let release: (() => void) | null = null;

function capturePage() {
  const send = (event: KeyboardEvent) => {
    // AltGr écrit des caractères : ce n'est pas la touche Alt.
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
  if (state.platform.os === "linux") release = capturePage();
  else await invoke("set_key_capture", { active: true });
}

export async function stopCapture() {
  handler = null;
  release?.();
  release = null;
  await invoke("set_key_capture", { active: false });
}
