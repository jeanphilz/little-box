// Module « Mémoire » : applications les plus gourmandes, pause, mode efficacité,
// fermeture, profil « petit PC » et services. Les règles de sécurité sont dans
// crates/lb-core/src/memory.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { appPicker } from "../app-picker";
import { t, type Key } from "../i18n";
import { element, renderers, save, showError, state } from "../state";

interface Row {
  id: string;
  name: string;
  memory: number;
  count: number;
  window: boolean;
  paused: boolean;
  efficient: boolean;
  accessible: boolean;
}

interface Snapshot {
  total: number;
  available: number;
  apps: Row[];
  services: { id: string; running: boolean; stopped: boolean }[];
  profileActive: boolean;
  changed: boolean;
}

interface Outcome {
  busy: string[];
  failed: string[];
  services: string | null;
}

/** Applications affichées : au-delà, ou sous ce poids, le gain est négligeable. */
const SHOWN = 40;
const SMALL = 10 * 1024 ** 2;
const REFRESH_MS = 4000;

function gigabytes(value: number) {
  const unit = value >= 1024 ** 3 ? "gigabyte" : "megabyte";
  return new Intl.NumberFormat(state.language, {
    style: "unit",
    unit,
    unitDisplay: "short",
    maximumFractionDigits: unit === "gigabyte" ? 1 : 0,
  }).format(value / (unit === "gigabyte" ? 1024 ** 3 : 1024 ** 2));
}

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = "") {
  const created = document.createElement(tag);
  if (className) created.className = className;
  if (text) created.textContent = text;
  return created;
}

export function initMemory() {
  const list = element("memory-apps");
  let snapshot: Snapshot | null = null;
  let timer = 0;
  let busy = false;

  function message(text = "") {
    const box = element("memory-message");
    box.textContent = text;
    box.hidden = !text;
  }

  function describe(error: unknown) {
    const known: Record<string, Key> = {
      elevated: "memory.elevated",
      missing: "memory.missing",
      "no window": "memory.noWindow",
      cancelled: "memory.cancelled",
    };
    const key = known[String(error)];
    return key ? t(key) : `${t("error.memory")} : ${error}`;
  }

  async function read() {
    try {
      snapshot = await invoke<Snapshot>("memory_state");
      draw();
    } catch (error) {
      showError("error.engine", error);
    }
  }

  /** Une action à la fois, puis la liste est relue. */
  async function act(command: string, args?: Record<string, unknown>) {
    if (busy) return undefined;
    busy = true;
    message();
    draw();
    try {
      return await invoke<Outcome | null>(command, args);
    } catch (error) {
      message(describe(error));
      return undefined;
    } finally {
      busy = false;
      await read();
    }
  }

  function button(key: Key, run: () => void, pressed = false) {
    const created = node("button", pressed ? "lb-btn lb-btn-solid" : "lb-btn", t(key));
    created.type = "button";
    created.disabled = busy;
    created.addEventListener("click", run);
    return created;
  }

  function appRow(app: Row) {
    const item = node("li", "memory-row");
    const text = node("div", "disk-name");
    const name = node("span", "", app.name);
    name.dir = "auto";
    for (const [shown, key] of [
      [app.paused, "memory.paused"],
      [app.efficient, "memory.efficient"],
    ] as const) {
      if (shown) name.append(node("span", "badge", t(key)));
    }
    const detail = node("small", "", `${app.id} · ${t("memory.processes", String(app.count))}`);
    detail.dir = "ltr";
    text.append(name, detail);

    const send = (action: string) => () => act("memory_app", { id: app.id, action });
    const pause = button(app.paused ? "memory.resume" : "memory.pause", send(app.paused ? "resume" : "pause"), app.paused);
    const slow = button("memory.slow", send(app.efficient ? "speed" : "slow"), app.efficient);
    slow.setAttribute("aria-pressed", String(app.efficient));
    const close = button("memory.close", send("close"));
    if (!app.accessible) {
      // Windows refuse aussi la demande de fermeture.
      for (const refused of [pause, slow, close]) {
        refused.disabled = true;
        refused.title = t("memory.elevated");
      }
    }
    if (app.accessible && !app.window && !app.paused) {
      close.disabled = true;
      close.title = t("memory.noWindow");
    }
    // Ni mode efficacité sous Linux, ni fermeture sous Wayland.
    const actions = node("div", "memory-actions");
    actions.append(pause);
    if (state.platform.os === "windows") actions.append(slow);
    if (!state.platform.wayland) actions.append(close);

    item.append(text, node("span", "disk-size", gigabytes(app.memory)), actions);
    return item;
  }

  function draw() {
    if (!state.config) return;
    const { apps: chosenApps, services: chosenServices } = state.config.memory;
    element("memory-profile-summary").textContent = t("memory.summary", String(chosenApps.length)).replace(
      "{services}",
      String(chosenServices.length),
    );
    if (!snapshot) return;

    const used = snapshot.total - snapshot.available;
    element("memory-total").textContent = t("memory.used", gigabytes(used)).replace(
      "{total}",
      gigabytes(snapshot.total),
    );
    element("memory-meter").style.setProperty("--share", String(snapshot.total ? used / snapshot.total : 0));
    element("memory-resume-all").hidden = !snapshot.changed;

    const profile = element<HTMLButtonElement>("memory-profile");
    profile.textContent = t(snapshot.profileActive ? "memory.deactivate" : "memory.activate");
    profile.disabled = busy || (!snapshot.profileActive && !chosenApps.length && !chosenServices.length);
    element("memory-restart").hidden = snapshot.profileActive || !snapshot.services.some((s) => s.stopped);

    element("memory-services").replaceChildren(
      ...snapshot.services.map((service) => {
        const box = node("input");
        box.type = "checkbox";
        box.checked = chosenServices.includes(service.id);
        box.addEventListener("change", () => {
          state.config.memory.services = box.checked
            ? [...chosenServices, service.id]
            : chosenServices.filter((id) => id !== service.id);
          save();
        });
        const label = node("label");
        label.append(box, node("span", "", t(`memory.service.${service.id}` as Key)));
        const status = service.stopped ? "memory.stoppedByUs" : service.running ? "memory.running" : "memory.stopped";
        const item = node("li");
        item.append(label, node("small", "hint", t(status)));
        return item;
      }),
    );

    // Celles en pause restent en tête : leur mémoire diminue, pas leur intérêt.
    const apps = snapshot.apps
      .filter((app) => app.memory >= SMALL || app.paused || app.efficient)
      .sort((a, b) => Number(b.paused) - Number(a.paused));
    list.replaceChildren(...apps.slice(0, SHOWN).map(appRow));
  }

  element("memory-resume-all").addEventListener("click", () => act("memory_resume_all"));
  element("memory-restart").addEventListener("click", () => act("memory_restart_services"));
  element("memory-profile").addEventListener("click", async () => {
    const on = !snapshot?.profileActive;
    const outcome = await act("memory_profile", { on });
    if (!outcome) return;
    const notes = [
      outcome.busy.length && t("memory.skipped", outcome.busy.join(", ")),
      outcome.failed.length && t("memory.failed", outcome.failed.join(", ")),
      outcome.services && describe(outcome.services),
    ];
    message(notes.filter(Boolean).join(" "));
  });

  appPicker(
    element("memory-profile-apps"),
    () => state.config.memory.apps,
    (apps) => {
      state.config.memory.apps = apps;
      save();
    },
  );

  listen("memory-changed", () => {
    if (timer) read();
  });
  renderers.push(draw);

  function show() {
    message();
    read();
    // La liste ne bouge pas sous le pointeur.
    timer = window.setInterval(() => {
      if (!busy && !list.matches(":hover") && !document.hidden) read();
    }, REFRESH_MS);
  }

  function hide() {
    window.clearInterval(timer);
    timer = 0;
  }

  return { show, hide };
}
