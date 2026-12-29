// The activation keys, in the settings: a key is sent, the owner of little-box
// agrees, and what is sold opens on this computer.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { t } from "../i18n";
import { element, renderers } from "../state";

interface View {
  offered: boolean;
  state: "none" | "pending" | "active" | "refused" | "unknown" | "used" | "revoked";
  end: string;
}

/** A little more than what the application waits between two questions. */
const EVERY = 32_000;
const ERRORS = ["format", "wait", "failed"] as const;

export function initActivation() {
  const form = element<HTMLFormElement>("activation-form");
  const key = element<HTMLInputElement>("activation-key");
  const send = element<HTMLButtonElement>("activation-send");
  const check = element<HTMLButtonElement>("activation-check");
  const failure = element("activation-error");
  let view: View | null = null;
  let failed: (typeof ERRORS)[number] | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function draw() {
    element("activation-panel").hidden = !view?.offered;
    if (!view) return;
    const { state, end } = view;
    const asking = state !== "pending" && state !== "active";
    element("activation-state").textContent = state === "none" ? "" : t(`activation.${state}`, end);
    form.hidden = element("activation-privacy").hidden = !asking;
    element("activation-waits").hidden = state !== "pending";
    failure.hidden = !failed;
    failure.textContent = failed ? t(`activation.${failed}`) : "";
  }

  /** The answer comes from a person: it is looked for while the page is there. */
  function wait() {
    clearTimeout(timer);
    if (view?.state === "pending" || view?.state === "revoked") timer = setTimeout(() => (document.hidden ? wait() : ask("activation_check", {}, true)), EVERY);
  }

  async function ask(command: string, values: Record<string, unknown> = {}, quietly = false) {
    send.disabled = check.disabled = true;
    try {
      view = await invoke<View>(command, values);
      failed = null;
    } catch (error) {
      if (!quietly) failed = ERRORS.find((known) => known === error) ?? "failed";
    }
    send.disabled = check.disabled = false;
    draw();
    wait();
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    await ask("activation_send", { key: key.value });
    if (view?.state === "pending" || view?.state === "active") key.value = "";
  });
  check.addEventListener("click", () => ask("activation_check"));
  element("activation-other").addEventListener("click", async () => {
    await ask("activation_forget");
    key.focus();
  });
  listen("status-changed", () => ask("activation_view", {}, true));
  renderers.push(draw);
  ask("activation_view", {}, true).then(() => {
    if (view?.offered && view.state !== "none") ask("activation_check", {}, true);
  });
}
