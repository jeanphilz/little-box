// "Disk space" module: choice of a drive or a folder, scan, proportional map
// (in the spirit of WinDirStat), lists, file explorer and Recycle Bin. The
// computation is in crates/lb-core/src/disk.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { joinColon, t, type Key } from "../i18n";
import { element, renderers, showError, state } from "../state";

interface Places {
  drives: { path: string; label: string; total: number; free: number }[];
  home: string | null;
}

/** Why an item cannot be deleted, as `Reason` in lb-core/src/disk.rs. */
type Lock = "system" | "account" | "folder";

const LOCKS: Record<Lock, Key> = {
  system: "disk.lock.system",
  account: "disk.lock.account",
  folder: "disk.lock.folder",
};

interface Entry {
  kind: "folder" | "file" | "others";
  /** Folder number, or rank of the file in the displayed folder. */
  id: number;
  name: string;
  size: number;
  count: number;
  locked: Lock | null;
  /** Sizes: media, programs, documents and archives, other. */
  families: number[];
  children: Entry[];
}

interface Report {
  scan: number;
  view: {
    id: number;
    path: string;
    size: number;
    count: number;
    errors: number;
    crumbs: { id: number; name: string }[];
    entries: Entry[];
  };
  summary: {
    types: { extension: string; family: number; count: number; size: number }[];
    largest: {
      folder: number;
      file: number;
      path: string;
      family: number;
      size: number;
      locked: Lock | null;
    }[];
  };
}

/** Item targeted for the file explorer or the Recycle Bin. */
interface Target {
  folder: number;
  file: number | null;
  path: string;
  size: number;
  locked: Lock | null;
}

interface Row {
  /** File family; `null` for a folder. */
  family: number | null;
  name: string;
  detail: string;
  size: number;
  /** Share of the total, drawn as a bar under the name. */
  share: number;
  open?: () => void;
  target?: Target;
}

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

const FAMILIES = ["media", "programs", "documents", "other"];
const UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];
/** Name strip at the top of a block, and gap between two blocks. */
const HEADER = 17;
const GAP = 2;

function bytes(value: number) {
  let unit = 0;
  // From 1000 up, the next unit reads better ("0.98 GB").
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  return new Intl.NumberFormat(state.language, {
    style: "unit",
    unit: UNITS[unit],
    unitDisplay: "short",
    maximumFractionDigits: value < 10 ? 1 : 0,
  }).format(value);
}

const number = (value: number) => value.toLocaleString(state.language);

function percent(part: number, whole: number) {
  return new Intl.NumberFormat(state.language, {
    style: "percent",
    maximumFractionDigits: 1,
  }).format(whole ? part / whole : 0);
}

const mainFamily = (families: number[]) => families.indexOf(Math.max(...families));

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = "") {
  const created = document.createElement(tag);
  if (className) created.className = className;
  if (text) created.textContent = text;
  return created;
}

function icon(name: string) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "line-icon");
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#${name}`);
  svg.append(use);
  return svg;
}

function swatch(family: number) {
  const mark = node("i", "family");
  mark.dataset.family = FAMILIES[family];
  return mark;
}

/** Rectangles as square as possible, for sizes sorted in decreasing order. */
function squarify<T extends { size: number }>(items: T[], area: Rect): [T, Rect][] {
  const placed: [T, Rect][] = [];
  let { x, y, w, h } = area;
  let rest = items.reduce((sum, item) => sum + item.size, 0);
  let start = 0;
  while (start < items.length && rest > 0 && w > 0 && h > 0) {
    const scale = (w * h) / rest;
    const side = Math.min(w, h);
    const largest = items[start].size * scale;
    let end = start;
    let sum = 0;
    let worst = Infinity;
    // The row grows as long as its most elongated item does not get worse.
    while (end < items.length) {
      const smallest = items[end].size * scale;
      const next = sum + smallest;
      const ratio = Math.max((side * side * largest) / (next * next), (next * next) / (side * side * smallest));
      if (ratio > worst) break;
      worst = ratio;
      sum = next;
      end++;
    }
    const thick = sum / side;
    let offset = 0;
    for (const item of items.slice(start, end)) {
      const length = (item.size * scale) / thick;
      placed.push([
        item,
        w >= h ? { x, y: y + offset, w: thick, h: length } : { x: x + offset, y, w: length, h: thick },
      ]);
      offset += length;
      rest -= item.size;
    }
    if (w >= h) {
      x += thick;
      w -= thick;
    } else {
      y += thick;
      h -= thick;
    }
    start = end;
  }
  return placed;
}

const bySize = <T extends { size: number }>(items: T[]) =>
  items.filter((item) => item.size > 0).sort((a, b) => b.size - a.size);

function place(box: HTMLElement, { x, y, w, h }: Rect) {
  box.style.left = `${x}px`;
  box.style.top = `${y}px`;
  box.style.width = `${w}px`;
  box.style.height = `${h}px`;
}

export function initDisk() {
  const map = element("disk-map");
  const hover = element("disk-hover");
  const dialog = element<HTMLDialogElement>("disk-confirm");
  let places: Places = { drives: [], home: null };
  let report: Report | null = null;
  let busy = false;
  /** What each block of the map refers to. */
  const tiles = new WeakMap<Element, { text: string; open: number | null }>();

  function stage(name: "start" | "progress" | "result") {
    element("disk-start").hidden = name !== "start";
    element("disk-progress").hidden = name !== "progress";
    element("disk-result").hidden = name !== "result";
    // Nothing to read again while a scan is running.
    element("disk-refresh").hidden = name === "progress";
  }

  function message(text = "") {
    const box = element("disk-message");
    box.textContent = text;
    box.hidden = !text;
  }

  const entryName = (entry: Entry) =>
    entry.kind === "others" ? t("disk.small", number(entry.count)) : entry.name;

  function fullPath(name: string) {
    if (!report) return name;
    const folder = report.view.path;
    const separator = folder.includes("\\") ? "\\" : "/";
    return folder.replace(/[\\/]$/, "") + separator + name;
  }

  // ---------- Map ----------

  function tile(entry: Entry, rect: Rect, parent: number | null): HTMLElement {
    const box = node("div", "tile");
    const width = Math.max(rect.w - GAP, 1);
    const height = Math.max(rect.h - GAP, 1);
    place(box, { x: rect.x, y: rect.y, w: width, h: height });

    const name = entryName(entry);
    const total = report?.view.size ?? 0;
    const text = `${name} — ${bytes(entry.size)} (${percent(entry.size, total)})`;
    box.title = text;
    tiles.set(box, { text, open: entry.kind === "folder" ? entry.id : parent });

    const label = (className: string) => {
      const span = node("span", className, name);
      span.dir = "auto";
      box.append(span);
    };

    if (entry.kind === "folder" && parent === null && entry.children.length && width >= 48 && height >= 40) {
      // First level: the name, then the folder content.
      box.classList.add("is-group");
      label("tile-title");
      const inner = { x: GAP, y: HEADER, w: width - GAP, h: height - HEADER };
      for (const [child, area] of squarify(bySize([...entry.children]), inner)) {
        if (area.w >= 3 && area.h >= 3) box.append(tile(child, area, entry.id));
      }
    } else if (entry.kind === "folder") {
      // Folder not broken down: its colors show what it contains.
      const parts = bySize(entry.families.map((size, family) => ({ size, family })));
      for (const [part, area] of squarify(parts, { x: 0, y: 0, w: width, h: height })) {
        const fill = node("i", "part");
        fill.dataset.family = FAMILIES[part.family];
        place(fill, area);
        box.append(fill);
      }
      if (width >= 56 && height >= 24) label("tile-chip");
    } else {
      box.dataset.family = FAMILIES[mainFamily(entry.families)];
      if (width >= 56 && height >= 18) label("tile-label");
    }
    return box;
  }

  function drawMap() {
    const width = map.clientWidth;
    const height = map.clientHeight;
    if (!report || !width) return;
    map.replaceChildren();
    hover.textContent = t("disk.hover");
    // `GAP` extra: the gap of the last block leaves no margin.
    const area = { x: 0, y: 0, w: width + GAP, h: height + GAP };
    for (const [entry, rect] of squarify(bySize([...report.view.entries]), area)) {
      if (rect.w >= 3 && rect.h >= 3) map.append(tile(entry, rect, null));
    }
  }

  // ---------- Lists ----------

  function action(name: Key, iconName: string, run: () => void) {
    const button = node("button", "icon-button");
    button.type = "button";
    button.title = t(name);
    button.setAttribute("aria-label", button.title);
    button.append(icon(iconName));
    button.addEventListener("click", run);
    return button;
  }

  function row(data: Row) {
    const item = node("li", "disk-row");
    item.append(data.family === null ? icon("i-folder") : swatch(data.family));

    const text = node("div", "disk-name");
    const name = data.open ? node("button", "link", data.name) : node("span", "", data.name);
    const open = data.open;
    if (name instanceof HTMLButtonElement && open) {
      name.type = "button";
      name.addEventListener("click", open);
    }
    name.dir = "auto";
    const detail = node("small", "", data.detail);
    detail.dir = "auto";
    detail.title = data.detail;
    const share = node("span", "share");
    share.style.setProperty("--share", String(data.share));
    const { target } = data;
    text.append(name, detail);
    if (target?.locked) {
      const lock = node("small", "disk-lock");
      lock.append(icon("i-lock"), node("span", "", t(LOCKS[target.locked])));
      text.append(lock);
    }
    text.append(share);

    const actions = node("span", "disk-actions");
    if (target) {
      actions.append(
        action("disk.reveal", "i-reveal", () => reveal(target.folder, target.file)),
      );
      const remove = action("disk.trash", "i-trash", () => trash(target));
      if (target.locked) {
        remove.disabled = true;
        remove.title = t("disk.protected");
      }
      actions.append(remove);
    }
    item.append(text, node("span", "disk-size", bytes(data.size)), actions);
    return item;
  }

  function drawLists() {
    if (!report) return;
    const { view, summary } = report;

    const contents = view.entries.map((entry) => {
      const folder = entry.kind === "folder";
      const target: Target = {
        folder: folder ? entry.id : view.id,
        file: folder ? null : entry.id,
        path: fullPath(entry.name),
        size: entry.size,
        locked: entry.locked,
      };
      return row({
        family: folder ? null : mainFamily(entry.families),
        name: entryName(entry),
        detail: folder
          ? `${percent(entry.size, view.size)} · ${t("disk.files", number(entry.count))}`
          : percent(entry.size, view.size),
        size: entry.size,
        share: view.size ? entry.size / view.size : 0,
        open: folder ? () => visit(entry.id) : undefined,
        target: entry.kind === "others" ? undefined : target,
      });
    });
    element("disk-list").replaceChildren(
      ...(contents.length ? contents : [node("li", "hint", t("disk.empty"))]),
    );

    // Shares are relative to the whole scan, not to the displayed folder.
    const all = summary.types.reduce((sum, type) => Math.max(sum, type.size), 0);
    element("disk-types").replaceChildren(
      ...summary.types.map((type) =>
        row({
          family: type.family,
          name: type.extension ? `.${type.extension}` : t("disk.noExtension"),
          detail: t("disk.files", number(type.count)),
          size: type.size,
          share: all ? type.size / all : 0,
        }),
      ),
    );

    const biggest = summary.largest[0]?.size ?? 0;
    element("disk-largest").replaceChildren(
      ...summary.largest.map((file) =>
        row({
          family: file.family,
          name: file.path.slice(Math.max(file.path.lastIndexOf("\\"), file.path.lastIndexOf("/")) + 1),
          detail: file.path,
          size: file.size,
          share: biggest ? file.size / biggest : 0,
          target: { folder: file.folder, file: file.file, path: file.path, size: file.size, locked: file.locked },
        }),
      ),
    );
  }

  function drawResult() {
    if (!report) return;
    const { view } = report;
    const crumbs = view.crumbs.flatMap((crumb, index) => {
      const button = node("button", "link", crumb.name);
      button.type = "button";
      button.disabled = index === view.crumbs.length - 1;
      button.addEventListener("click", () => visit(crumb.id));
      return index ? [node("span", "separator", "›"), button] : [button];
    });
    element("disk-crumbs").replaceChildren(...crumbs);
    element("disk-total").textContent = `${bytes(view.size)} · ${t("disk.files", number(view.count))}`;
    const errors = element("disk-errors");
    errors.textContent = t("disk.errors", number(view.errors));
    errors.hidden = view.errors === 0;
    drawLists();
    drawMap();
  }

  // ---------- Actions ----------

  async function visit(folder: number) {
    if (!report || busy) return;
    const next = await invoke<Report | null>("disk_view", { scan: report.scan, folder });
    if (!next) return;
    report = next;
    message();
    drawResult();
  }

  async function reveal(folder: number, file: number | null) {
    if (report) await invoke("disk_reveal", { scan: report.scan, folder, file });
  }

  async function trash(target: Target) {
    if (!report || busy || dialog.open) return;
    element("disk-confirm-path").textContent = target.path;
    element("disk-confirm-size").textContent = bytes(target.size);
    dialog.returnValue = "";
    dialog.showModal();
    await new Promise((closed) => dialog.addEventListener("close", closed, { once: true }));
    if (dialog.returnValue !== "trash" || !report) return;

    busy = true;
    message();
    const ticket = asked;
    try {
      const next = await invoke<Report>("disk_trash", {
        scan: report.scan,
        folder: target.folder,
        file: target.file,
        shown: report.view.id,
      });
      // Another scan was requested in the meantime.
      if (ticket !== asked || !report) return;
      report = next;
      drawResult();
    } catch (error) {
      if (ticket !== asked) return;
      const known: Record<string, Key> = {
        protected: "disk.protected",
        missing: "disk.missing",
        "path too long": "disk.tooLong",
      };
      if (error !== "cancelled") {
        const key = known[String(error)];
        message(key ? t(key) : joinColon(t("error.disk"), String(error)));
      }
    } finally {
      busy = false;
    }
  }

  /** Request number: only the latest one updates the page. */
  let asked = 0;

  /** Start of the latest scan, to run it again. */
  let root = "";

  async function scan(path: string, shown?: string) {
    const ticket = ++asked;
    root = path;
    report = null;
    message();
    element("disk-advance").textContent = t("disk.scanning");
    stage("progress");
    try {
      const result = await invoke<Report | null>("disk_scan", { path, shown });
      if (ticket !== asked) return;
      report = result;
      stage(report ? "result" : "start");
      drawResult();
    } catch (error) {
      if (ticket !== asked) return;
      stage("start");
      message(joinColon(t("error.disk"), String(error)));
    }
  }

  /** Reads the disk again, staying on the shown folder. */
  function refresh() {
    if (busy || !element("disk-progress").hidden) return;
    message();
    show();
    if (report) scan(root, report.view.path);
  }

  const menu = element("disk-menu");
  element("disk-refresh").addEventListener("click", refresh);
  element("disk-menu-refresh").addEventListener("click", () => {
    menu.hidePopover();
    refresh();
  });
  element("content").addEventListener("contextmenu", (event) => {
    if (element("view-disk").hidden || !element("disk-progress").hidden) return;
    event.preventDefault();
    menu.showPopover();
    // Kept inside the window.
    menu.style.left = `${Math.min(event.clientX, innerWidth - menu.offsetWidth - 4)}px`;
    menu.style.top = `${Math.min(event.clientY, innerHeight - menu.offsetHeight - 4)}px`;
  });

  // ---------- Choice of the starting point ----------

  function placeButton(title: string, detail: string, path: string, used?: number) {
    const button = node("button", "place");
    button.type = "button";
    const name = node("strong", "", title);
    name.dir = "auto";
    const info = node("small", "", detail);
    info.dir = "auto";
    button.append(name, info);
    if (used !== undefined) {
      const meter = node("span", "share");
      meter.style.setProperty("--share", String(used));
      button.append(meter);
    }
    button.addEventListener("click", () => scan(path));
    return button;
  }

  function drawPlaces() {
    const buttons = places.drives.map((drive) =>
      placeButton(
        `${drive.label || t("disk.drive")} (${drive.path.replace(/\\$/, "")})`,
        t("disk.free", bytes(drive.free)).replace("{total}", bytes(drive.total)),
        drive.path,
        drive.total ? 1 - drive.free / drive.total : 0,
      ),
    );
    if (places.home) buttons.push(placeButton(t("disk.home"), places.home, places.home));
    element("disk-places").replaceChildren(...buttons);
  }

  element("disk-pick").addEventListener("click", async () => {
    const path = await invoke<string | null>("disk_pick");
    if (path) scan(path);
  });
  element("disk-cancel").addEventListener("click", () => invoke("disk_cancel"));
  element("disk-reveal").addEventListener("click", () => report && reveal(report.view.id, null));
  element("disk-new").addEventListener("click", () => {
    if (report) invoke("disk_forget", { scan: report.scan });
    report = null;
    message();
    stage("start");
    show();
  });

  map.addEventListener("pointerover", (event) => {
    const box = (event.target as Element).closest(".tile");
    hover.textContent = (box && tiles.get(box)?.text) || t("disk.hover");
  });
  map.addEventListener("pointerleave", () => (hover.textContent = t("disk.hover")));
  map.addEventListener("click", (event) => {
    const box = (event.target as Element).closest(".tile");
    const open = box ? tiles.get(box)?.open : null;
    if (open !== null && open !== undefined) visit(open);
  });
  new ResizeObserver(drawMap).observe(map);

  listen<{ files: number; bytes: number }>("disk-progress", ({ payload }) => {
    element("disk-advance").textContent =
      `${t("disk.scanning")} ${t("disk.files", number(payload.files))} · ${bytes(payload.bytes)}`;
  });

  renderers.push(() => {
    drawPlaces();
    drawResult();
  });

  function show() {
    invoke<Places>("disk_drives").then(
      (found) => {
        places = found;
        drawPlaces();
      },
      (error) => showError("error.engine", error),
    );
  }

  return { show, hide() {} };
}
