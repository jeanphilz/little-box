// Floating windows opened by a shortcut: clipboard and launcher.
// They close as soon as they lose focus.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { colorIcon, type ColorIconName } from "./color-icons";
import { copyTime } from "./copy-time";
import { setPlatform, t, translate } from "./i18n";
import { fileIcon, iconElement, installIcons, type IconName } from "./icons";
import { fold } from "./launcher/match";
import type { Context } from "./launcher/plugins";
import { launcher } from "./launcher/view";
import { fade, moving, slide, spring } from "./motion";
import { applyAppearance, element, type Config } from "./state";
import { blockReload } from "./webview-guard";

interface Item {
  id: number;
  text: string;
  files: string[];
  pinned: boolean;
  /** Milliseconds since 1970; 0 if unknown. */
  copiedAt: number;
  image: { width: number; height: number; size: number } | null;
}

/** Keyboard-navigable list, with one selected row. */
function chooser(list: HTMLElement) {
  let selected = 0;
  let nodes: HTMLElement[] = [];
  let actions: ((alternate: boolean) => void)[] = [];
  // The selection is one shape that slides from row to row, and takes its height.
  const pill = document.createElement("li");
  pill.className = "pill";
  pill.setAttribute("aria-hidden", "true");
  const place = spring((y) => {
    pill.style.transform = `translateY(${y}px)`;
  });
  const size = spring((height) => {
    pill.style.height = `${height}px`;
  });

  function mark(scroll = true) {
    nodes.forEach((row, index) => {
      row.classList.toggle("is-selected", index === selected);
    });
    const row = nodes[selected];
    const still = pill.hidden;
    pill.hidden = !row;
    if (!row) return;
    if (scroll) row.scrollIntoView({ block: "nearest" });
    const [top, height] = [row.offsetTop, row.offsetHeight];
    if (still) {
      place.set(top);
      size.set(height);
    } else {
      place.to(top);
      size.to(height);
    }
  }

  return {
    get index() {
      return selected;
    },
    mark,
    set(rows: { row: HTMLElement; run: (alternate: boolean) => void }[], keep = false) {
      if (!keep) pill.hidden = true;
      nodes = rows.map((r) => r.row);
      actions = rows.map((r) => r.run);
      selected = keep ? Math.max(0, Math.min(selected, rows.length - 1)) : 0;
      list.replaceChildren(pill, ...nodes);
      rows.forEach(({ row, run }, index) => {
        row.addEventListener("click", (event) => run(event.shiftKey));
        row.addEventListener("mousemove", () => {
          if (selected === index) return;
          selected = index;
          mark(false);
        });
      });
    },
    key(event: KeyboardEvent) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        const step = event.key === "ArrowDown" ? 1 : -1;
        selected = (selected + step + actions.length) % Math.max(actions.length, 1);
        mark();
      } else if (event.key === "Enter") {
        actions[selected]?.(event.shiftKey);
      } else {
        return;
      }
      event.preventDefault();
    },
  };
}

function row(...children: Node[]) {
  const item = document.createElement("li");
  item.className = "result";
  item.append(...children);
  return item;
}

function block(className: string, ...children: (Node | string)[]) {
  const div = document.createElement("div");
  div.className = className;
  div.append(...children);
  return div;
}

function text(tag: "strong" | "small" | "span", content: string, className = "") {
  const node = document.createElement(tag);
  node.textContent = content;
  node.className = className;
  // Copied content keeps its own writing direction.
  node.dir = "auto";
  return node;
}

/** Room that the time and the buttons take on the row under the pointer. */
const TOOLS = 150;

/** Date and time in full. */
function fullTime(at: number) {
  return new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: "full", timeStyle: "medium" }).format(at);
}

async function clipboard(load: () => Promise<Context>, enter: (section: HTMLElement) => void) {
  const list = element("clips");
  const choose = chooser(list);
  const query = element<HTMLInputElement>("clip-query");
  let items: Item[] = [];
  /** Those that have the words typed, in the order of the history. */
  let found: Item[] = [];
  /** Rows on screen, by item. */
  let lines = new Map<number, HTMLElement>();
  /** Items shown in full; the others keep one line. */
  const expanded = new Set<number>();
  /** Thumbnails already requested: an image never changes. */
  const thumbnails = new Map<number, Promise<string>>();

  function thumbnail(id: number) {
    let url = thumbnails.get(id);
    if (!url) {
      url = invoke<ArrayBuffer>("clip_image", { id }).then((png) =>
        URL.createObjectURL(new Blob([png], { type: "image/png" })),
      );
      thumbnails.set(id, url);
    }
    return url;
  }

  function picture(id: number, { width, height, size }: NonNullable<Item["image"]>) {
    const image = document.createElement("img");
    image.className = "clip-image";
    const detail = `${width} × ${height} · ${Math.max(1, Math.round(size / 1024))} KB`;
    image.alt = t("clipboard.image", detail);
    thumbnail(id).then(
      (url) => (image.src = url),
      (error) => console.error(error),
    );
    return [image, text("small", detail)];
  }

  function content(item: Item) {
    if (item.image) return block("text clip-picture", ...picture(item.id, item.image));
    if (item.files.length) {
      const names = item.files.map((path) => path.split(/[\\/]/).pop() || path);
      const others = names.length - 1;
      const shown = expanded.has(item.id) ? names : [others ? `${names[0]}  +${others}` : names[0]];
      const files = shown.map((name) => {
        const file = block("clip-file", name);
        file.dir = "auto";
        return file;
      });
      return block("text", block("clip-files", ...files));
    }
    // One line: its line breaks and its indentation become spaces.
    const full = expanded.has(item.id);
    const clip = block("clip-text", full ? item.text.slice(0, 20_000) : item.text.slice(0, 300).trim().replace(/\s+/g, " "));
    clip.dir = "auto";
    return block("text", clip);
  }

  function icon(name: IconName, label: string, pressed: boolean, action: () => void) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "icon";
    button.append(iconElement(name));
    button.title = label;
    button.setAttribute("aria-label", label);
    button.setAttribute("aria-pressed", String(pressed));
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      action();
    });
    return button;
  }

  const update = async (command: string, id?: number) => {
    show(await invoke<Item[]>(command, { id }), true);
  };

  /** Kind of the item: a drawing, or its own thumbnail. */
  function kind(item: Item) {
    if (item.image) return "image";
    return item.files.length ? (fileIcon(item.files[0]) as ColorIconName) : "text";
  }

  /** What one line cannot show. */
  function isLong(row: HTMLElement, item: Item) {
    if (item.image || expanded.has(item.id) || item.files.length > 1) return true;
    const clip = row.querySelector(".clip-text");
    return /\n/.test(item.text.trim()) || item.text.length > 300 || (!!clip && clip.scrollWidth > clip.clientWidth - TOOLS);
  }

  function expand(item: Item, open = !expanded.has(item.id)) {
    if (open) expanded.add(item.id);
    else expanded.delete(item.id);
    show(items, true);
  }

  function line(item: Item) {
    const full = expanded.has(item.id);
    const node = row(
      colorIcon(kind(item)),
      content(item),
      block(
        "actions",
        icon("chevron", t(full ? "clipboard.reduce" : "clipboard.expand"), full, () => expand(item)),
        icon("pin", t("clipboard.pin"), item.pinned, () => update("clip_pin", item.id)),
        icon("close", t("clipboard.remove"), false, () => update("clip_remove", item.id)),
      ),
    );
    if (item.copiedAt) {
      const time = document.createElement("time");
      time.dateTime = new Date(item.copiedAt).toISOString();
      time.textContent = copyTime(item.copiedAt);
      time.title = fullTime(item.copiedAt);
      node.querySelector(".actions")!.before(time);
    }
    node.classList.toggle("is-full", full);
    node.classList.toggle("is-pinned", item.pinned);
    return node;
  }

  function search() {
    const words = fold(query.value).split(/\s+/).filter(Boolean);
    found = !words.length
      ? items
      : items.filter(({ text, files, image }) => {
          const all = fold(image ? t("clipboard.image", "") : `${text.slice(0, 20_000)} ${files.join(" ")}`);
          return words.every((word) => all.includes(word));
        });
  }

  /** `still`: the rows change with each letter, without any movement. */
  function show(next: Item[], keep = false, still = false) {
    items = next;
    search();
    element("clip-empty").hidden = items.length > 0;
    element("clip-none").hidden = !items.length || found.length > 0;
    query.hidden = !items.length;
    for (const [id, url] of thumbnails) {
      if (items.some((item) => item.id === id)) continue;
      thumbnails.delete(id);
      url.then(URL.revokeObjectURL, () => {});
    }
    const before = lines;
    const from = new Map(Array.from(before, ([id, node]) => [id, node.offsetTop]));
    const move = slide(before);
    lines = new Map(found.map((item) => [item.id, line(item)]));
    const rows = Array.from(lines.values());
    choose.set(
      found.map((item, index) => ({ row: rows[index], run: () => invoke("clip_paste", { id: item.id }) })),
      keep,
    );
    // Measured together, once the rows are laid out.
    const long = rows.map((node, index) => isLong(node, found[index]));
    rows.forEach((node, index) => {
      node.classList.toggle("is-short", !long[index]);
      node.classList.toggle("is-new", !before.size && !still);
    });
    choose.mark();
    if (still || !before.size || !moving()) return;
    move(lines);
    for (const [id, node] of before) {
      // What is removed leaves by the side, and the others close up.
      if (lines.has(id) || from.get(id)! > list.scrollTop + list.clientHeight) continue;
      node.classList.add("is-gone");
      node.style.top = `${from.get(id)}px`;
      list.append(node);
      fade(node, { transform: "translateX(24px)" });
    }
  }

  element("clear").addEventListener("click", () => update("clip_clear"));
  query.addEventListener("input", () => show(items, false, true));
  window.addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    const item = found[choose.index];
    // In the middle of the words typed, these keys are for them.
    const typing = event.target === query && query.selectionEnd !== query.value.length;
    if (event.key === "Delete" && item && !typing) update("clip_remove", item.id);
    else if (event.ctrlKey && event.key.toLowerCase() === "p" && item) {
      event.preventDefault();
      update("clip_pin", item.id);
    } else if ((event.key === "ArrowRight" || event.key === "ArrowLeft") && item && !typing) {
      // The arrow that points to the text's end opens, the other one closes.
      const open = (event.key === "ArrowRight") === (document.documentElement.dir !== "rtl");
      if (open === expanded.has(item.id)) return;
      event.preventDefault();
      expand(item, open);
    } else choose.key(event);
  });
  await listen("history-changed", async () => show(await invoke<Item[]>("clip_list")));

  /** `again`: asked for once more while it was leaving. */
  async function open(again = false) {
    if (again) applyAppearance((await load()).config);
    lines = new Map();
    expanded.clear();
    query.value = "";
    show(await invoke<Item[]>("clip_list"));
    const section = element("clipboard");
    enter(section);
    await invoke("popup_ready");
    query.focus();
    choose.mark();
  }
  await listen("popup-open", () => open(true));
  await open();
}

/** Opens with a small bounce. The class stays for the time of the animation. */
function enter(section: HTMLElement) {
  section.classList.remove("is-leaving", "is-entering");
  if (!moving()) return;
  // Read, so that the animation starts again.
  void section.offsetWidth;
  section.classList.add("is-entering");
}

async function start() {
  blockReload();
  installIcons();
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape") invoke("popup_close");
  });
  const view = new URLSearchParams(location.search).get("view") === "launcher" ? "launcher" : "clipboard";
  const os = navigator.userAgent.includes("Windows") ? "windows" : "linux";
  setPlatform(os);
  const load = async (): Promise<Context> => {
    const { config, language, hidden } = await invoke<{ config: Config; language: string; hidden: string[] }>("popup_state");
    translate(language);
    return { config, language, os, hidden };
  };
  const context = await load();
  applyAppearance(context.config);
  const section = element(view);
  section.hidden = false;
  document.body.classList.add(`is-${view}`);
  if (new URLSearchParams(location.search).has("glass")) {
    document.body.classList.add("is-glass");
    // A click beside it, on the transparent margin.
    window.addEventListener("pointerdown", (event) => {
      if (!section.contains(event.target as Node)) invoke("popup_close");
    });
  }
  // The window goes away a moment later (`LEAVING` in tools.rs).
  await listen("popup-leave", () => section.classList.add("is-leaving"));
  if (view === "launcher") return launcher(context, load, enter);
  await clipboard(load, enter);
}

start().catch((error) => {
  console.error(error);
  invoke("popup_ready");
});
