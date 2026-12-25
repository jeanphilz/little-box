// Drawn, clickable keyboard, with a choice of shape. The shape is shared with
// the keyboard test.

import {
  COMPACT_COLUMNS,
  NUMPAD_COLUMNS,
  ROWS,
  isCompactKeycap,
  keyName,
  keyboard,
  keycapLabel,
} from "./keyboard-layout";

export interface Keyboard {
  /** Redraws; `decorate` completes each key (state, text, disabling). */
  draw(decorate: (cap: HTMLButtonElement, id: number) => void): void;
}

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className: string) {
  const result = document.createElement(tag);
  result.className = className;
  return result;
}

export function keyboardView(host: HTMLElement, onKey: (id: number) => void): Keyboard {
  let decorate: (cap: HTMLButtonElement, id: number) => void = () => {};

  const shapes = node("div", "segmented");
  shapes.setAttribute("role", "group");
  shapes.setAttribute("data-i18n-label", "keytest.shape");
  const shapeButtons = ["ANSI", "ISO"].map((name) => {
    const button = node("button", "lb-btn");
    button.type = "button";
    button.textContent = name;
    button.addEventListener("click", () => {
      localStorage.setItem("keytest.iso", String(name === "ISO"));
      draw(decorate);
    });
    return button;
  });
  shapes.append(...shapeButtons);

  const numpad = node("input", "");
  numpad.type = "checkbox";
  const numpadText = node("span", "");
  numpadText.setAttribute("data-i18n", "keytest.numpad");
  const numpadLabel = node("label", "check");
  numpadLabel.append(numpad, numpadText);
  numpad.addEventListener("change", () => {
    localStorage.setItem("keytest.numpad", String(numpad.checked));
    draw(decorate);
  });

  const controls = node("div", "line");
  controls.append(shapes, numpadLabel);
  const board = node("div", "keyboard");
  const box = node("div", "keyboard-box");
  box.dir = "ltr";
  box.append(board);
  host.append(controls, box);

  function draw(next: (cap: HTMLButtonElement, id: number) => void) {
    decorate = next;
    const iso = localStorage.getItem("keytest.iso") === "true";
    numpad.checked = localStorage.getItem("keytest.numpad") !== "false";
    shapeButtons.forEach((button, index) => {
      const active = (index === 1) === iso;
      button.classList.toggle("lb-btn-solid", active);
      button.setAttribute("aria-pressed", String(active));
    });
    board.style.setProperty("--columns", String(numpad.checked ? NUMPAD_COLUMNS : COMPACT_COLUMNS));
    board.style.setProperty("--rows", String(ROWS));
    board.replaceChildren(
      ...keyboard(iso, numpad.checked).map((key) => {
        const cap = node("button", "keycap");
        cap.type = "button";
        const label = node("span", "");
        const text = keycapLabel(key.id);
        label.textContent = text;
        cap.classList.toggle("is-compact", isCompactKeycap(key, text));
        cap.append(label);
        const name = keyName(key.id);
        cap.title = name;
        cap.setAttribute("aria-label", name);
        for (const name of ["x", "y", "w", "h"] as const) {
          cap.style.setProperty(`--${name}`, String(key[name]));
        }
        cap.addEventListener("click", () => onKey(key.id));
        decorate(cap, key.id);
        return cap;
      }),
    );
  }

  return { draw };
}
