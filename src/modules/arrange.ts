// The administration arranges the modules, without a new version: some are
// turned off for everyone, others are put together under "Others". The menu and
// Home follow at once.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

interface Arrangement {
  hidden: string[];
  other: string[];
}

let hidden: string[] = [];
/** Turned off from the administration: it has neither page nor card. */
export const isHidden = (module: string) => hidden.includes(module);

/** Where a module stands: in its own group, under "Others", or nowhere. */
export function standing(module: string, { hidden, other }: Arrangement) {
  if (hidden.includes(module)) return "hidden";
  return other.includes(module) ? "other" : "home";
}

interface Entry {
  node: HTMLElement;
  module: string;
  /** Its own group, and what follows it there. */
  home: HTMLElement;
}

/** `changed`: the page that is open may have left. */
export function initArrange(changed: () => void) {
  const entries = (query: string, name: (node: HTMLElement) => string): Entry[] =>
    Array.from(document.querySelectorAll<HTMLElement>(query), (node) => ({ node, module: name(node), home: node.parentElement! }));
  const lists = [
    { entries: entries(".nav-group .nav-item", (node) => node.dataset.module!), other: document.getElementById("nav-other")! },
    { entries: entries(".cards .module", (node) => node.dataset.for!), other: document.getElementById("cards-other")! },
  ];

  function arrange(now: Arrangement) {
    hidden = now.hidden;
    for (const { entries, other } of lists) {
      // In the order of the page: each one goes back to its place.
      for (const { node, module, home } of entries) {
        const place = standing(module, now);
        node.hidden = place === "hidden";
        (place === "other" ? other : home).append(node);
      }
      for (const group of new Set([other, ...entries.map(({ home }) => home)])) {
        const empty = !group.querySelector(":scope > :is(.nav-item, .module):not([hidden])");
        group.hidden = empty;
        // On Home, the title is before its cards.
        const title = group.previousElementSibling;
        if (title instanceof HTMLElement && title.matches(".cards-title")) title.hidden = empty;
      }
    }
    changed();
  }

  const read = () =>
    invoke<Arrangement>("modules_view")
      .then(arrange)
      .catch((error) => console.error(error));
  listen("status-changed", read);
  return read();
}
