// Touches envoyées par l'application pendant un test ou la saisie d'une règle.
// Un seul destinataire à la fois.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface KeyEvent {
  key: number;
  pressed: boolean;
  /** Horloge du système, en millisecondes. */
  time: number;
}

let handler: ((event: KeyEvent) => void) | null = null;

listen<KeyEvent>("key", (event) => handler?.(event.payload));

export async function startCapture(next: (event: KeyEvent) => void) {
  handler = next;
  await invoke("set_key_capture", { active: true });
}

export async function stopCapture() {
  handler = null;
  await invoke("set_key_capture", { active: false });
}
