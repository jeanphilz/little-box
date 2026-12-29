// What the bar says for a moment after it has changed something: "Wi-Fi, on".
// It then goes back to what it showed (`say` in view.ts).

import { colorIcon, type ColorIconName } from "../color-icons";

export interface Notice {
  icon: ColorIconName;
  name: string;
  /** Word next to the name. */
  state?: string;
  tone?: "on" | "off" | "wait" | "failed";
  /** Drawn as a gauge, in percent. */
  level?: number;
}

function span(className: string, content = "") {
  const node = document.createElement("span");
  node.className = className;
  node.textContent = content;
  node.dir = "auto";
  return node;
}

export function drawNotice(box: HTMLElement, { icon, name, state, tone, level }: Notice) {
  const title = document.createElement("strong");
  title.textContent = name;
  title.dir = "auto";
  // The gauge that is already there moves to its new level.
  let gauge = box.querySelector<HTMLElement>(".notice-level");
  const existing = box.querySelector("strong");
  if (level !== undefined && gauge && existing) {
    existing.replaceWith(title);
  } else {
    box.replaceChildren(colorIcon(icon), title);
    gauge = null;
  }
  if (level !== undefined) {
    if (!gauge) {
      gauge = span("notice-level");
      box.append(gauge);
    }
    gauge.style.setProperty("--level", String(level / 100));
  }
  box.querySelector(".notice-state")?.remove();
  if (state) {
    const word = span("notice-state", state);
    word.dataset.tone = tone ?? "on";
    box.append(word);
  }
}
