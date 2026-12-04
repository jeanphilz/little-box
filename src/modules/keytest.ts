// Module « Test du clavier » : chaque touche a trois états (jamais pressée,
// pressée, déjà testée) et un historique des frappes.

import { startCapture, stopCapture, type KeyEvent } from "../capture";
import {
  COMPACT_COLUMNS,
  NUMPAD_COLUMNS,
  ROWS,
  keyLabel,
  keyName,
  keyboard,
  loadChars,
} from "../keyboard-layout";
import { element, renderers, showError } from "../state";

/** L'historique reste en mémoire : il peut contenir un mot de passe. */
const HISTORY_LIMIT = 200;

interface Stroke {
  key: number;
  at: Date;
  start: number;
  duration: number | null;
}

export function initKeytest() {
  const board = element("keyboard");
  const others = element("other-keys");
  const othersBox = element("other-keys-box");
  const counter = element("tested-count");
  const history = element<HTMLOListElement>("history");
  const empty = element("history-empty");
  const shapes = document.querySelectorAll<HTMLButtonElement>("[data-shape]");
  const numpad = element<HTMLInputElement>("numpad");

  const pressed = new Map<number, Stroke>();
  const tested = new Set<number>();
  let strokes: Stroke[] = [];
  // Préférences d'affichage, propres à cette page.
  let iso = localStorage.getItem("keytest.iso") === "true";
  numpad.checked = localStorage.getItem("keytest.numpad") !== "false";
  let elements = new Map<number, HTMLElement>();
  let visible = false;

  function mark(id: number) {
    const key = elements.get(id);
    if (!key) return;
    key.classList.toggle("is-pressed", pressed.has(id));
    key.classList.toggle("is-tested", tested.has(id));
  }

  function count() {
    const drawn = keyboard(iso, numpad.checked);
    const done = drawn.filter((key) => tested.has(key.id)).length;
    counter.textContent = `${done} / ${drawn.length}`;
  }

  function draw() {
    const layout = keyboard(iso, numpad.checked);
    elements = new Map();
    board.style.setProperty("--columns", String(numpad.checked ? NUMPAD_COLUMNS : COMPACT_COLUMNS));
    board.style.setProperty("--rows", String(ROWS));
    board.replaceChildren(
      ...layout.map((key) => {
        const cap = document.createElement("span");
        cap.className = "keycap";
        cap.textContent = keyLabel(key.id);
        cap.title = keyName(key.id);
        for (const name of ["x", "y", "w", "h"] as const) {
          cap.style.setProperty(`--${name}`, String(key[name]));
        }
        elements.set(key.id, cap);
        return cap;
      }),
    );
    // Touches pressées mais absentes du dessin.
    const unknown = [...new Set([...tested, ...pressed.keys()])].filter((id) => !elements.has(id));
    othersBox.hidden = unknown.length === 0;
    others.replaceChildren(
      ...unknown.map((id) => {
        const cap = document.createElement("span");
        cap.className = "keycap";
        cap.textContent = keyName(id);
        elements.set(id, cap);
        return cap;
      }),
    );
    for (const id of elements.keys()) mark(id);
    for (const button of shapes) {
      const active = (button.dataset.shape === "iso") === iso;
      button.classList.toggle("lb-btn-solid", active);
      button.setAttribute("aria-pressed", String(active));
    }
    count();
  }

  function line(stroke: Stroke) {
    const item = document.createElement("li");
    const cell = (text: string) => {
      const span = document.createElement("span");
      span.textContent = text;
      return span;
    };
    item.append(
      cell(keyName(stroke.key)),
      cell(`0x${stroke.key.toString(16).toUpperCase().padStart(2, "0")}`),
      cell(stroke.duration === null ? "…" : `${stroke.duration} ms`),
      cell(stroke.at.toLocaleTimeString()),
    );
    return item;
  }

  function drawHistory() {
    history.replaceChildren(...strokes.map(line));
    empty.hidden = strokes.length > 0;
  }

  function onKey({ key, pressed: down, time }: KeyEvent) {
    if (down) {
      // Répétition automatique : une seule ligne par appui.
      if (pressed.has(key)) return;
      const stroke: Stroke = { key, at: new Date(), start: time, duration: null };
      pressed.set(key, stroke);
      strokes = [stroke, ...strokes].slice(0, HISTORY_LIMIT);
    } else {
      const stroke = pressed.get(key);
      if (stroke) stroke.duration = (time - stroke.start) >>> 0;
      pressed.delete(key);
      tested.add(key);
    }
    if (elements.has(key)) {
      mark(key);
      count();
    } else {
      draw();
    }
    drawHistory();
  }

  element("keytest-reset").addEventListener("click", () => {
    pressed.clear();
    tested.clear();
    strokes = [];
    draw();
    drawHistory();
  });

  for (const button of shapes) {
    button.addEventListener("click", () => {
      iso = button.dataset.shape === "iso";
      localStorage.setItem("keytest.iso", String(iso));
      draw();
    });
  }

  numpad.addEventListener("change", () => {
    localStorage.setItem("keytest.numpad", String(numpad.checked));
    draw();
  });

  // Fenêtre quittée : les relâchements ne nous parviendront plus forcément.
  window.addEventListener("blur", () => {
    pressed.clear();
    for (const id of elements.keys()) mark(id);
  });

  // La disposition a pu changer pendant que la fenêtre était en arrière-plan.
  window.addEventListener("focus", () => {
    if (visible) loadChars().then(draw);
  });

  renderers.push(() => {
    draw();
    drawHistory();
  });

  return {
    async show() {
      visible = true;
      try {
        await loadChars();
        draw();
        await startCapture(onKey);
      } catch (error) {
        showError("error.engine", error);
      }
    },
    hide() {
      visible = false;
      pressed.clear();
      stopCapture();
    },
  };
}
