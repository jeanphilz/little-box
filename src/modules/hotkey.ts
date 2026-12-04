// Saisie d'un raccourci global : des modificateurs, puis une autre touche.

import { startCapture, stopCapture, type KeyEvent } from "../capture";
import { t } from "../i18n";
import { keyName, loadChars } from "../keyboard-layout";
import { element, renderers, save, showError, state } from "../state";

const MODIFIERS = [0x1d, 0x11d, 0x2a, 0x36, 0x38, 0x138, 0x15b, 0x15c];
const SHIFTS = [0x2a, 0x36];
const ESCAPE = 0x01;
const ALTGR_CONTROL = 0x21d;

export function hotkeyField(
  id: string,
  tool: "clipboard" | "launcher",
): { show(): void; hide(): void } {
  const button = element<HTMLButtonElement>(`${id}-hotkey`);
  const refused = element(`${id}-refused`);
  const overridden = element(`${id}-overridden`);
  let held: number[] = [];
  let recording = false;
  // « Alt + Maj + V » se lit de gauche à droite, même en arabe.
  button.dir = "ltr";

  function draw() {
    const keys = recording ? held : state.config[tool].hotkey;
    button.textContent = keys.length ? keys.map(keyName).join(" + ") : t("remap.waiting");
    refused.hidden = !state.refused.includes(tool);
    overridden.hidden = !state.overridden.includes(tool);
  }

  function finish() {
    if (!recording) return;
    recording = false;
    held = [];
    stopCapture();
    draw();
  }

  function onKey({ key, pressed }: KeyEvent) {
    if (key === ALTGR_CONTROL) return;
    if (!pressed) {
      held = held.filter((k) => k !== key);
    } else if (MODIFIERS.includes(key)) {
      if (!held.includes(key) && held.length < 3) held.push(key);
    } else if (held.some((modifier) => !SHIFTS.includes(modifier))) {
      // Maj seule prendrait la place d'une majuscule.
      state.config[tool].hotkey = [...held, key];
      finish();
      save();
      return;
    } else if (key === ESCAPE) {
      finish();
      return;
    }
    draw();
  }

  button.addEventListener("click", async () => {
    if (recording) return finish();
    recording = true;
    held = [];
    draw();
    try {
      await startCapture(onKey);
    } catch (error) {
      showError("error.engine", error);
    }
  });

  renderers.push(draw);
  return {
    show() {
      loadChars().then(draw, (error) => showError("error.engine", error));
    },
    hide: finish,
  };
}
