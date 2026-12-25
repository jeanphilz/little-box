// Terms of use and optional update notice. The required update has its own window.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { t, translate } from "../i18n";
import { element, renderers } from "../state";

export interface StatusView {
  active: boolean;
  language: string;
  needsDecision: boolean;
  termsVersion: number;
  termsText: string;
  updateAvailable: boolean;
  required: boolean;
  offlineRequired: boolean;
  latest: string;
  message: string;
  features: string[];
  fixes: string[];
  beta: boolean;
}

let latest: StatusView | null = null;
let dismissed = false;
let installing = false;

function lines(list: HTMLElement, items: string[]) {
  list.replaceChildren();
  for (const item of items) {
    const line = document.createElement("li");
    line.textContent = item;
    list.append(line);
  }
  const heading = list.previousElementSibling;
  if (heading instanceof HTMLElement) heading.hidden = items.length === 0;
  list.hidden = items.length === 0;
}

function drawBeta() {
  const show = Boolean(latest?.active && latest.beta);
  for (const badge of document.querySelectorAll<HTMLElement>(".badge-beta")) {
    badge.hidden = !show;
    badge.textContent = t("status.beta");
  }
}

function draw() {
  drawBanner();
  drawTerms();
  drawBeta();
}

function drawBanner() {
  const banner = element("status-banner");
  const view = latest;
  const show = Boolean(view?.active && view.updateAvailable && !dismissed);
  banner.hidden = !show;
  if (!view || !show) return;
  const message = element("status-message");
  message.hidden = view.message.length === 0;
  message.textContent = view.message;
  lines(element("status-features"), view.features);
  lines(element("status-fixes"), view.fixes);
}

let settle: () => void;
/** Resolves once the terms of use ask for nothing. */
export const termsSettled = new Promise<void>((done) => {
  settle = done;
});

function drawTerms() {
  const dialog = element<HTMLDialogElement>("terms");
  const view = latest;
  if (!view?.active || !view.needsDecision || view.termsText.length === 0) {
    if (dialog.open) dialog.close();
    if (view) settle();
    return;
  }
  element("terms-text").textContent = view.termsText;
  if (!dialog.open) dialog.showModal();
}

async function refresh() {
  latest = await invoke<StatusView>("status_view");
  draw();
}

async function install(error: HTMLElement, button: HTMLButtonElement) {
  if (installing) return;
  installing = true;
  button.disabled = true;
  const label = button.textContent;
  button.textContent = t("status.installing");
  error.hidden = true;
  try {
    await invoke("install_update");
  } catch {
    error.hidden = false;
    error.textContent = t("status.failed");
    button.disabled = false;
    button.textContent = label;
  }
  installing = false;
}

export function initStatus() {
  element("status-install").addEventListener("click", () => {
    install(element("status-error"), element("status-install")).catch(() => {});
  });
  element("status-later").addEventListener("click", () => {
    dismissed = true;
    draw();
  });
  element("terms-accept").addEventListener("click", () => {
    const version = latest?.termsVersion ?? 0;
    invoke<StatusView>("accept_terms", { version })
      .then((view) => {
        latest = view;
        draw();
      })
      .catch(() => {});
  });
  element("terms-decline").addEventListener("click", () => {
    const version = latest?.termsVersion ?? 0;
    invoke<StatusView>("decline_terms", { version })
      .then((view) => {
        latest = view;
        draw();
      })
      .catch(() => {});
  });
  renderers.push(() => {
    refresh().catch(() => {});
  });
  listen("status-changed", () => {
    dismissed = false;
    refresh().catch(() => {});
  });
  // Without an answer there are no terms to ask for: nothing must wait on them.
  refresh().catch(() => settle());
}

/** Required-update window. Closing it is refused while the update stays required. */
export async function showRequiredUpdate() {
  const view = await invoke<StatusView>("status_view");
  translate(view.language);
  const root = element("update-root");
  root.replaceChildren();
  const title = document.createElement("h1");
  title.textContent = t("status.updateTitle");
  const lead = document.createElement("p");
  lead.textContent = view.offlineRequired ? t("status.updateOffline") : t("status.updateForce");
  root.append(title, lead);
  if (view.latest) {
    const version = document.createElement("p");
    version.dir = "ltr";
    version.textContent = view.latest;
    root.append(version);
  }
  if (view.message) {
    const message = document.createElement("p");
    message.textContent = view.message;
    root.append(message);
  }
  const addList = (heading: string, items: string[]) => {
    if (items.length === 0) return;
    const name = document.createElement("h2");
    name.textContent = heading;
    const list = document.createElement("ul");
    lines(list, items);
    root.append(name, list);
  };
  addList(t("status.features"), view.features);
  addList(t("status.fixes"), view.fixes);
  const actions = document.createElement("p");
  actions.className = "actions";
  const installButton = document.createElement("button");
  installButton.type = "button";
  installButton.className = "lb-btn lb-btn-solid";
  installButton.textContent = t("status.install");
  const retry = document.createElement("button");
  retry.type = "button";
  retry.className = "lb-btn";
  retry.textContent = t("status.retry");
  const error = document.createElement("p");
  error.className = "error";
  error.hidden = true;
  error.setAttribute("role", "alert");
  installButton.addEventListener("click", () => {
    install(error, installButton).catch(() => {});
  });
  retry.addEventListener("click", () => {
    invoke("retry_status")
      .then(() => showRequiredUpdate())
      .catch(() => {});
  });
  actions.append(installButton, retry);
  root.append(actions, error);
}
