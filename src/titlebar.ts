// Title bar drawn by the page: the windows have no system frame
// (`decorations(false)` in Rust). Dragging and double-clicking the bar are
// handled by Tauri through `data-tauri-drag-region`.

import { getCurrentWindow } from "@tauri-apps/api/window";

import type { Key } from "./i18n";

const SVG = "http://www.w3.org/2000/svg";

const SHAPES = {
  minimize: "M2 6h8",
  maximize: "M3.2 2h5.6A1.2 1.2 0 0 1 10 3.2v5.6A1.2 1.2 0 0 1 8.8 10H3.2A1.2 1.2 0 0 1 2 8.8V3.2A1.2 1.2 0 0 1 3.2 2z",
  restore: "M4 4V3.2A1.2 1.2 0 0 1 5.2 2h3.6A1.2 1.2 0 0 1 10 3.2v3.6A1.2 1.2 0 0 1 8.8 8H8M3.2 4h3.6A1.2 1.2 0 0 1 8 5.2v3.6A1.2 1.2 0 0 1 6.8 10H3.2A1.2 1.2 0 0 1 2 8.8V5.2A1.2 1.2 0 0 1 3.2 4z",
  close: "m2.5 2.5 7 7M9.5 2.5l-7 7",
};

function button(shape: keyof typeof SHAPES, label: Key, action: () => void) {
  const node = document.createElement("button");
  node.type = "button";
  node.className = `window-button window-${shape}`;
  node.setAttribute("data-i18n-label", label);
  // As in a system title bar: the keyboard has Alt+F4 and Win+arrows.
  node.tabIndex = -1;
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 12 12");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", SHAPES[shape]);
  svg.append(path);
  node.append(svg);
  node.addEventListener("click", action);
  return node;
}

/** Fills the title bar of the page. */
export function installTitleBar(bar: HTMLElement, resizable = true, closable = true) {
  const current = getCurrentWindow();
  const buttons = document.createElement("div");
  buttons.className = "window-buttons";
  buttons.append(button("minimize", "window.minimize", () => current.minimize()));

  if (resizable) {
    const size = button("maximize", "window.maximize", () => current.toggleMaximize());
    const follow = async () => {
      const full = await current.isMaximized();
      size.querySelector("path")!.setAttribute("d", SHAPES[full ? "restore" : "maximize"]);
      document.documentElement.classList.toggle("is-maximized", full);
    };
    buttons.append(size);
    current.onResized(follow);
    follow();
  }

  // Goes through the same path as Alt+F4: hide or quit, as chosen in the settings.
  if (closable) buttons.append(button("close", "tool.close", () => current.close()));
  bar.append(buttons);
}
