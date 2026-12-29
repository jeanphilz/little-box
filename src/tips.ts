// What a setting does is explained by a small mark next to its name rather than by
// a phrase under it: read with the mouse, the keyboard or a touch. The phrases
// stay in the page (`p.tip`), so that they are translated like all the others.

import { t } from "./i18n";

const ICON =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9.2"/><path d="M12 11v5.6"/><path d="M12 7.4v.1"/></svg>';
/** Room between the mark, its bubble and the edge of the window. */
const GAP = 8;

let serial = 0;
const named = (node: Element) => {
  node.id ||= `tip-${++serial}`;
  return node.id;
};

/** Where the mark of this phrase goes: next to the name of what it explains. */
function put(mark: HTMLElement, phrase: HTMLElement) {
  let before = phrase.previousElementSibling;
  while (before && !before.matches(".line, summary, h2, h3, .tip-line")) before = before.previousElementSibling;
  if (before?.matches(".line")) {
    const name = before.firstElementChild!;
    name.after(mark);
    // The name of the setting stays without that of the mark.
    if (before.matches("label")) before.querySelector("input, select")?.setAttribute("aria-labelledby", named(name));
  } else if (before?.matches("summary, .tip-line")) before.firstElementChild!.after(mark);
  else if (before) {
    const line = document.createElement("div");
    line.className = "tip-line";
    before.replaceWith(line);
    line.append(before, mark);
  } else {
    const title = phrase.closest(".view-header")?.querySelector("h1");
    if (!title) return false;
    title.after(mark);
  }
  return true;
}

export function initTips() {
  const bubble = document.createElement("div");
  bubble.className = "tip-bubble";
  bubble.id = "tip-bubble";
  bubble.setAttribute("role", "tooltip");
  bubble.hidden = true;
  document.body.append(bubble);
  let shown: HTMLElement | null = null;

  const hide = () => {
    shown?.removeAttribute("aria-describedby");
    shown = null;
    bubble.hidden = true;
  };

  function show(mark: HTMLElement) {
    // Those for another system, or another desktop, are hidden.
    const phrases = [...mark.parentElement!.querySelectorAll<HTMLElement>(":scope > .tip:not([hidden])")];
    bubble.replaceChildren(
      ...phrases.map((phrase) => {
        const line = document.createElement("p");
        line.textContent = phrase.textContent;
        return line;
      }),
    );
    shown = mark;
    bubble.hidden = false;
    mark.setAttribute("aria-describedby", bubble.id);
    const [at, size] = [mark.getBoundingClientRect(), bubble.getBoundingClientRect()];
    const left = Math.min(at.left + at.width / 2 - size.width / 2, innerWidth - size.width - GAP);
    const under = at.bottom + GAP + size.height < innerHeight;
    bubble.style.left = `${Math.max(GAP, left)}px`;
    bubble.style.top = `${under ? at.bottom + GAP : Math.max(GAP, at.top - GAP - size.height)}px`;
  }

  for (const phrase of document.querySelectorAll<HTMLElement>("p.tip")) {
    const mark = document.createElement("button");
    mark.type = "button";
    mark.className = "tip-mark";
    mark.innerHTML = ICON;
    if (!put(mark, phrase)) {
      // Nothing to explain by its side: the phrase stays.
      phrase.classList.remove("tip");
      continue;
    }
    // Two phrases about the same thing share their mark.
    const other = [...mark.parentElement!.children].find((node) => node !== mark && node.matches(".tip-mark"));
    if (other) {
      mark.remove();
      other.parentElement!.append(phrase);
      continue;
    }
    mark.after(phrase);
    mark.addEventListener("pointerenter", (event) => event.pointerType === "mouse" && show(mark));
    mark.addEventListener("pointerleave", (event) => event.pointerType === "mouse" && document.activeElement !== mark && hide());
    mark.addEventListener("focus", () => show(mark));
    mark.addEventListener("blur", hide);
    mark.addEventListener("click", (event) => {
      // Neither the switch nor the panel around it.
      event.preventDefault();
      show(mark);
    });
  }

  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape" || !shown) return;
      event.stopPropagation();
      hide();
    },
    true,
  );
  document.addEventListener("scroll", hide, { capture: true, passive: true });

  return () => {
    for (const mark of document.querySelectorAll(".tip-mark")) mark.setAttribute("aria-label", t("tip"));
  };
}
