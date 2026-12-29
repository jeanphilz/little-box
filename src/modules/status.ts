// Terms of use and optional update notice. Updates also have a window of their own.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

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
  store: boolean;
  latest: string;
  message: string;
  features: string[];
  fixes: string[];
  beta: boolean;
  news: boolean;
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
  element("news-open").hidden = !latest?.news;
}

/** What the update that was just installed brings. Seen once, the button goes. */
function openNews() {
  if (!latest) return;
  element("news-title").textContent = t("news.title", latest.latest);
  lines(element("news-features"), latest.features);
  lines(element("news-fixes"), latest.fixes);
  element<HTMLDialogElement>("news").showModal();
  latest.news = false;
  element("news-open").hidden = true;
  invoke("news_seen").catch(() => {});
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

/** False if the update did not install. On success the application restarts. */
async function install(error: HTMLElement, button: HTMLButtonElement) {
  if (installing) return true;
  installing = true;
  button.disabled = true;
  const label = button.textContent;
  button.textContent = t("status.installing");
  error.hidden = true;
  let done = true;
  try {
    await invoke("install_update");
  } catch {
    done = false;
    error.hidden = false;
    error.textContent = t("status.failed");
    button.disabled = false;
    button.textContent = label;
  }
  installing = false;
  return done;
}

export function initStatus() {
  element("news-open").addEventListener("click", openNews);
  element("news-close").addEventListener("click", () => element<HTMLDialogElement>("news").close());
  element("status-install").addEventListener("click", () => {
    // The Store only opens: nothing downloads here.
    if (latest?.store) invoke("install_update").catch(() => {});
    else install(element("status-error"), element("status-install")).catch(() => {});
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

/** The window of the updates. A required one stays until it is installed or withdrawn;
 * the other ones are announced once, and can wait. */
export async function showUpdate() {
  // A redraw would bring the buttons back in the middle of a download.
  if (installing) return;
  const view = await invoke<StatusView>("status_view");
  const leave = () => getCurrentWindow().close();
  if (!view.required && !view.updateAvailable) return leave();
  translate(view.language);
  const root = element("update-root");
  root.replaceChildren();
  const add = (tag: "h1" | "h2" | "p", text: string) => {
    const node = document.createElement(tag);
    node.textContent = text;
    root.append(node);
    return node;
  };
  add("h1", t("status.updateTitle"));
  if (view.required) {
    add("p", view.offlineRequired ? t("status.updateOffline") : t("status.updateForce"));
    add("p", t("status.paused"));
  } else add("p", t("status.available"));
  if (view.latest) add("p", view.latest).dir = "ltr";
  if (view.message) add("p", view.message);
  const addList = (heading: string, items: string[]) => {
    if (items.length === 0) return;
    add("h2", heading);
    const list = document.createElement("ul");
    lines(list, items);
    root.append(list);
  };
  addList(t("status.features"), view.features);
  addList(t("status.fixes"), view.fixes);

  const actions = document.createElement("p");
  actions.className = "actions";
  const button = (label: string, solid = false) => {
    const node = document.createElement("button");
    node.type = "button";
    node.className = solid ? "lb-btn lb-btn-solid" : "lb-btn";
    node.textContent = label;
    actions.append(node);
    return node;
  };
  const installButton = button(t(view.store ? "status.openStore" : "status.install"), true);
  const retry = button(t(view.required ? "status.retry" : "status.later"));
  // Offered once installing from here has failed.
  const download = button(t("status.download"));
  download.hidden = true;
  root.append(actions);
  const error = add("p", "");
  error.className = "error";
  error.hidden = true;
  error.setAttribute("role", "alert");

  const failed = () => {
    error.hidden = false;
    error.textContent = `${t("status.failed")} ${t("status.failedHint")}`;
    download.hidden = false;
  };
  installButton.addEventListener("click", async () => {
    if (view.store) {
      await invoke("install_update").catch(failed);
      return;
    }
    retry.disabled = true;
    if (!(await install(error, installButton))) failed();
    retry.disabled = false;
  });
  retry.addEventListener("click", async () => {
    if (!view.required) return leave();
    retry.disabled = true;
    retry.textContent = t("update.checking");
    // If the order was withdrawn, this window closes by itself.
    await invoke("retry_status").catch(() => {});
    await showUpdate();
  });
  download.addEventListener("click", () => {
    invoke("open_download").catch(() => {});
  });
}
