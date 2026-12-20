// Floating windows opened by a shortcut: clipboard and launcher.
// They close as soon as they lose focus.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { t, translate } from "./i18n";
import { engineLogo, fileIcon, iconElement, installIcons, type IconName } from "./icons";
import { engineInfo } from "./search-engines";
import { applyAppearance, element, type Config } from "./state";

interface Item {
  id: number;
  text: string;
  files: string[];
  pinned: boolean;
  image: { width: number; height: number; size: number } | null;
}

interface Entry {
  kind: "app" | "folder" | "file";
  name: string;
  path: string;
}

interface Results {
  calculation: string | null;
  entries: Entry[];
  indexing: boolean;
}

/** Keyboard-navigable list, with one selected row. */
function chooser(list: HTMLElement) {
  let selected = 0;
  let actions: ((alternate: boolean) => void)[] = [];

  function mark() {
    Array.from(list.children).forEach((row, index) => {
      row.classList.toggle("is-selected", index === selected);
      if (index === selected) row.scrollIntoView({ block: "nearest" });
    });
  }

  return {
    get index() {
      return selected;
    },
    set(rows: { row: HTMLElement; run: (alternate: boolean) => void }[], keep = false) {
      actions = rows.map((r) => r.run);
      selected = keep ? Math.max(0, Math.min(selected, rows.length - 1)) : 0;
      list.replaceChildren(...rows.map((r) => r.row));
      rows.forEach(({ row, run }, index) => {
        row.addEventListener("click", (event) => run(event.shiftKey));
        row.addEventListener("mousemove", () => {
          selected = index;
          mark();
        });
      });
      mark();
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

async function clipboard() {
  const list = element("clips");
  const choose = chooser(list);
  let items: Item[] = [];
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
    return block("text", image, text("small", detail));
  }

  function content(item: Item) {
    if (item.image) return picture(item.id, item.image);
    if (item.files.length) {
      const files = item.files.map((path) => {
        const name = path.split(/[\\/]/).pop() ?? path;
        return block("clip-file", iconElement(fileIcon(name)), text("span", name));
      });
      return block("text", block("clip-files", ...files));
    }
    const clip = block("clip-text", item.text.slice(0, 600));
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

  function show(next: Item[], keep = false) {
    items = next;
    element("clip-empty").hidden = items.length > 0;
    for (const [id, url] of thumbnails) {
      if (items.some((item) => item.id === id)) continue;
      thumbnails.delete(id);
      url.then(URL.revokeObjectURL, () => {});
    }
    choose.set(
      items.map((item) => {
        return {
          row: row(
            content(item),
            block(
              "actions",
              icon("close", t("clipboard.remove"), false, () => update("clip_remove", item.id)),
              icon("pin", t("clipboard.pin"), item.pinned, () => update("clip_pin", item.id)),
            ),
          ),
          run: () => invoke("clip_paste", { id: item.id }),
        };
      }),
      keep,
    );
  }

  element("clear").addEventListener("click", () => update("clip_clear"));
  window.addEventListener("keydown", (event) => {
    const item = items[choose.index];
    if (event.key === "Delete" && item) update("clip_remove", item.id);
    else if (event.ctrlKey && event.key.toLowerCase() === "p" && item) {
      event.preventDefault();
      update("clip_pin", item.id);
    } else choose.key(event);
  });
  await listen("history-changed", async () => show(await invoke<Item[]>("clip_list")));
  show(await invoke<Item[]>("clip_list"));
}

/** The launcher window follows the height of its content. */
function followHeight(section: HTMLElement) {
  new ResizeObserver(() => {
    // The window borders add to the height of the section.
    const border = document.body.offsetHeight - document.body.clientHeight;
    invoke("launcher_resize", { height: section.offsetHeight + border });
  }).observe(section);
}

/** Icons of the applications, read once: a path never changes its icon. */
const appIcons = new Map<string, Promise<string | null>>();

function appIcon(path: string) {
  let url = appIcons.get(path);
  if (!url) {
    url = invoke<ArrayBuffer>("launcher_icon", { path }).then(
      (bytes) => {
        // A PNG starts with 0x89; an SVG file is text.
        const png = new Uint8Array(bytes)[0] === 0x89;
        return URL.createObjectURL(new Blob([bytes], { type: png ? "image/png" : "image/svg+xml" }));
      },
      () => null,
    );
    appIcons.set(path, url);
  }
  return url;
}

/** Icon of an application: the generic one at once, replaced by its own. */
function applicationBadge(path: string) {
  const badge = text("span", "", "badge");
  badge.append(iconElement("app"));
  appIcon(path).then((url) => {
    if (!url) return;
    const image = document.createElement("img");
    image.className = "app-icon";
    image.alt = "";
    image.addEventListener("load", () => badge.replaceChildren(image));
    image.src = url;
  });
  return badge;
}

function badgeOf(node: Node) {
  const badge = text("span", "", "badge");
  badge.append(node);
  return badge;
}

async function launcher(config: Config) {
  const section = element("launcher");
  const query = element<HTMLInputElement>("query");
  const choose = chooser(element("found"));
  const engine = engineInfo(config.launcher);
  let sequence = 0;

  query.before(iconElement("search", "line-icon search-glyph"));

  function line(badge: Node, title: string, detail: string) {
    return row(badge, block("text", text("strong", title), text("small", detail)));
  }

  function badgeFor(entry: Entry) {
    if (entry.kind === "app") return applicationBadge(entry.path);
    return badgeOf(iconElement(entry.kind === "folder" ? "folder" : fileIcon(entry.name)));
  }

  async function search() {
    const current = ++sequence;
    const value = query.value.trim();
    const results = value
      ? await invoke<Results>("launcher_search", { query: value })
      : { calculation: null, entries: [], indexing: false };
    // A more recent keystroke takes priority.
    if (current !== sequence) return;
    element("indexing").hidden = !results.indexing;
    const rows = results.entries.map((entry) => ({
      row: line(badgeFor(entry), entry.name, entry.path),
      run: (reveal: boolean) => void invoke("launcher_open", { path: entry.path, reveal }),
    }));
    const calculation = results.calculation;
    if (calculation !== null) {
      rows.unshift({
        row: line(badgeOf(iconElement("calculator")), calculation, t("launcher.copy")),
        run: () => void invoke("launcher_copy", { text: calculation }),
      });
    }
    if (value) {
      rows.push({
        row: line(
          badgeOf(engineLogo(engine.id)),
          t("launcher.web", value),
          `${engine.name} · ${engine.host}`,
        ),
        run: () => void invoke("launcher_web", { query: value }),
      });
    }
    choose.set(rows);
    // With no input, the window is just a bar.
    section.classList.toggle("is-compact", rows.length === 0);
  }

  query.addEventListener("input", search);
  window.addEventListener("keydown", (event) => {
    if (!event.isComposing) choose.key(event);
  });
  await listen("index-ready", search);

  // The bar shown at startup does not close by itself.
  const close = element("close");
  close.hidden = !new URLSearchParams(location.search).has("bar");
  close.replaceChildren(iconElement("close"));
  close.addEventListener("click", () => invoke("popup_close"));
  followHeight(section);
}

async function start() {
  installIcons();
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape") invoke("popup_close");
  });
  const view = new URLSearchParams(location.search).get("view") === "launcher" ? "launcher" : "clipboard";
  const { config, language } = await invoke<{ config: Config; language: string }>("popup_state");
  applyAppearance(config);
  translate(language);
  element(view).hidden = false;
  document.body.classList.add(`is-${view}`);
  await (view === "launcher" ? launcher(config) : clipboard());
  await invoke("popup_ready");
  if (view === "launcher") element("query").focus();
}

start().catch((error) => {
  console.error(error);
  invoke("popup_ready");
});
