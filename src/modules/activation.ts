// The activation keys, in the settings: a key is sent, the owner of little-box
// agrees, and what is sold opens on this computer. A purchase outside the
// Microsoft Store is a key too, that the payment agrees to.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { t } from "../i18n";
import { element, renderers } from "../state";

interface View {
  offered: boolean;
  state: "none" | "pending" | "active" | "refused" | "unknown" | "used" | "revoked";
  end: string;
  checkout: boolean;
  /** Another one still waits, a payment first. */
  aside: { end: string; checkout: boolean } | null;
}

/** A little more than what the application waits between two questions. */
const EVERY = 32_000;
const ERRORS = ["format", "wait", "failed"] as const;

/** Set once the page is there. */
let pay: () => Promise<void> = async () => {};
/** Opens the page of the payment, then follows it. */
export const startCheckout = () => pay();

/** `openPage`: shows the settings, where the keys are. */
export function initActivation(openPage: () => void) {
  const form = element<HTMLFormElement>("activation-form");
  const key = element<HTMLInputElement>("activation-key");
  const send = element<HTMLButtonElement>("activation-send");
  const check = element<HTMLButtonElement>("activation-check");
  const failure = element("activation-error");
  /** In the golden window: another way than to pay. */
  const have = element("gold-key");
  /** In the golden window: where the payment is. */
  const payment = element("gold-payment");
  let paying = false;
  let opening = false;
  /** The question that goes on. */
  let asked: Promise<void> = Promise.resolve();
  let view: View | null = null;
  let failed: (typeof ERRORS)[number] | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function draw() {
    element("activation-panel").hidden = have.hidden = !view?.offered;
    if (!view) return;
    const { state, end, aside } = view;
    const asking = state !== "pending" && state !== "active";
    const refused = state === "refused" || state === "unknown" || state === "used";
    const bought = view.checkout && (refused || state === "pending");
    const paid = refused ? "payFailed" : "paying";
    const word = bought ? paid : state;
    element("activation-state").textContent = word === "none" ? "" : t(`activation.${word}`, end);
    const other = element("activation-aside");
    other.hidden = !aside || state === "active";
    other.textContent = aside ? t(aside.checkout ? "activation.paying" : "activation.pending", aside.end) : "";
    form.hidden = element("activation-privacy").hidden = !asking;
    element("activation-waits").hidden = state !== "pending";
    failure.hidden = !failed;
    failure.textContent = failed ? t(`activation.${failed}`) : "";
    const trouble = paying ? failed : null;
    payment.hidden = !trouble && !bought;
    payment.textContent = trouble ? t(`activation.${trouble}`) : bought ? t(`activation.${paid}`) : "";
    payment.classList.toggle("gold-error", Boolean(trouble || (bought && refused)));
  }

  /** The answer comes from a person: it is looked for while the page is there. */
  function wait() {
    clearTimeout(timer);
    const waits = view?.state === "pending" || view?.state === "revoked" || (view?.aside && view.state !== "active");
    if (waits) timer = setTimeout(() => (document.hidden ? wait() : ask("activation_check", {}, true)), EVERY);
  }

  function ask(command: string, values: Record<string, unknown> = {}, quietly = false) {
    asked = question(command, values, quietly);
    return asked;
  }

  async function question(command: string, values: Record<string, unknown>, quietly: boolean) {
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

  pay = async () => {
    if (opening) return;
    opening = true;
    // A look at the payment may go on: this click is not lost.
    await asked;
    paying = true;
    // It may have found it paid.
    if (view?.state !== "active") await ask("activation_buy");
    opening = false;
  };
  // Back from the browser: the payment may be done.
  const back = () => {
    const unpaid = (view?.checkout && view.state === "pending") || (view?.aside?.checkout && view.state !== "active");
    if (!document.hidden && !send.disabled && unpaid) ask("activation_check", {}, true);
  };
  window.addEventListener("focus", back);
  document.addEventListener("visibilitychange", back);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    paying = false;
    await ask("activation_send", { key: key.value });
    if (view?.state === "pending" || view?.state === "active") key.value = "";
  });
  check.addEventListener("click", () => ask("activation_check"));
  element("activation-other").addEventListener("click", async () => {
    await ask("activation_forget");
    key.focus();
  });
  have.addEventListener("click", () => {
    element<HTMLDialogElement>("gold").close();
    openPage();
    const panel = element<HTMLDetailsElement>("activation-panel");
    panel.open = true;
    panel.scrollIntoView({ block: "center" });
    // A key that waits is followed there.
    (form.hidden ? check : key).focus({ preventScroll: true });
  });
  listen("status-changed", () => ask("activation_view", {}, true));
  renderers.push(draw);
  ask("activation_view", {}, true).then(() => {
    if (view?.offered && (view.state !== "none" || view.aside)) ask("activation_check", {}, true);
  });
}
