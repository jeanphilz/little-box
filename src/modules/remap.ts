// Module « Remappage » : une touche en envoie une autre, un raccourci, ou rien.

import { startCapture, stopCapture, type KeyEvent } from "../capture";
import { t } from "../i18n";
import { keyLabel, keyName, knownKeys, loadChars } from "../keyboard-layout";
import { keyboardView } from "../keyboard-view";
import { element, renderers, save, showError, state } from "../state";

const MAX_KEYS = 4;
/** Faux Ctrl que Windows ajoute devant AltGr. */
const ALTGR_CONTROL = 0x21d;

export function initRemap() {
  const enabled = element<HTMLInputElement>("remap-enabled");
  const list = element<HTMLUListElement>("remap-rules");
  const empty = element("remap-empty");
  const fromButton = element<HTMLButtonElement>("remap-from");
  const toButton = element<HTMLButtonElement>("remap-to");
  const pick = element<HTMLSelectElement>("remap-pick");
  const disable = element<HTMLInputElement>("remap-disable");
  const add = element<HTMLButtonElement>("remap-add");

  const remap = () => state.config.remap;

  let from: number | null = null;
  let to: number[] = [];
  let recording: "from" | "to" | null = null;

  const describe = (keys: number[]) =>
    keys.length ? keys.map(keyName).join(" + ") : t("remap.disabled");

  // Cliquer une touche du dessin ouvre sa règle, existante ou nouvelle.
  const keyboard = keyboardView(element("remap-keyboard"), (id) => {
    if (recording) finish();
    const rule = remap().rules.find((known) => known.from === id);
    from = id;
    to = rule ? [...rule.to] : [];
    disable.checked = rule !== undefined && rule.to.length === 0;
    element<HTMLDetailsElement>("remap-form").open = true;
    drawForm();
  });

  function drawKeyboard() {
    keyboard.draw((cap, id) => {
      cap.classList.toggle("is-selected", id === from);
      const rule = remap().rules.find((known) => known.from === id);
      if (!rule) return;
      cap.classList.add("is-remapped");
      cap.title = `${keyName(id)} → ${describe(rule.to)}`;
      const target = document.createElement("small");
      target.textContent = rule.to.length ? `→${rule.to.map(keyLabel).join("+")}` : "⊘";
      cap.append(target);
    });
  }

  function drawForm() {
    const idle = t("remap.record");
    const waiting = t("remap.waiting");
    fromButton.textContent =
      recording === "from" ? waiting : from === null ? idle : keyName(from);
    toButton.textContent = to.length ? describe(to) : recording === "to" ? waiting : idle;
    toButton.disabled = pick.disabled = disable.checked;
    add.disabled = from === null || (!disable.checked && to.length === 0) || recording !== null;
    drawKeyboard();
  }

  function drawRules() {
    empty.hidden = remap().rules.length > 0;
    list.replaceChildren(
      ...remap().rules.map((rule, index) => {
        const text = document.createElement("span");
        text.textContent = `${keyName(rule.from)}  →  ${describe(rule.to)}`;
        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "lb-btn";
        remove.textContent = "✕";
        remove.title = t("remap.remove", keyName(rule.from));
        remove.setAttribute("aria-label", remove.title);
        remove.addEventListener("click", () => {
          remap().rules.splice(index, 1);
          save();
        });
        const item = document.createElement("li");
        item.append(text, remove);
        return item;
      }),
    );
  }

  function drawPick() {
    pick.replaceChildren(
      new Option(t("remap.pick"), ""),
      ...knownKeys().map((id) => new Option(keyName(id), String(id))),
    );
  }

  function finish() {
    recording = null;
    stopCapture();
    drawForm();
  }

  /** La saisie d'un raccourci se termine au premier relâchement. */
  function onKey({ key, pressed }: KeyEvent) {
    if (key === ALTGR_CONTROL) return;
    if (recording === "from") {
      if (!pressed) return;
      from = key;
      finish();
    } else if (recording === "to") {
      if (pressed) {
        if (!to.includes(key) && to.length < MAX_KEYS) to.push(key);
        drawForm();
      } else if (to.includes(key)) {
        finish();
      }
    }
  }

  async function record(field: "from" | "to") {
    // Un second clic annule.
    if (recording === field) return finish();
    recording = field;
    if (field === "to") to = [];
    drawForm();
    try {
      await startCapture(onKey);
    } catch (error) {
      showError("error.engine", error);
    }
  }

  fromButton.addEventListener("click", () => record("from"));
  toButton.addEventListener("click", () => record("to"));
  disable.addEventListener("change", () => {
    if (recording === "to") finish();
    drawForm();
  });
  pick.addEventListener("change", () => {
    if (recording) finish();
    if (pick.value) to = [Number(pick.value)];
    pick.value = "";
    drawForm();
  });

  add.addEventListener("click", () => {
    if (from === null) return;
    const rule = { from, to: disable.checked ? [] : [...to] };
    // Une seule règle par touche : la nouvelle remplace l'ancienne.
    remap().rules = [...remap().rules.filter((known) => known.from !== from), rule];
    from = null;
    to = [];
    disable.checked = false;
    drawForm();
    save();
  });

  enabled.addEventListener("change", () => {
    remap().enabled = enabled.checked;
    save();
  });

  renderers.push(() => {
    enabled.checked = remap().enabled;
    drawPick();
    drawRules();
    drawForm();
  });

  return {
    async show() {
      try {
        await loadChars();
        drawPick();
        drawRules();
        drawForm();
      } catch (error) {
        showError("error.engine", error);
      }
    },
    hide() {
      if (recording) finish();
    },
  };
}
