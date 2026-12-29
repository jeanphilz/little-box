// From the copy of the website to the one of the Microsoft Store, for what was
// bought there: what will happen, then where it is. See src-tauri/src/moving.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { t } from "../i18n";
import { element } from "../state";

type Stage = "waiting" | "older" | "leaving" | "byHand" | "stopped";

export function storeMove() {
  const dialog = element<HTMLDialogElement>("store-move");
  const go = element<HTMLButtonElement>("store-move-go");
  const status = element("store-move-status");

  function say(text: string) {
    status.textContent = text;
    status.hidden = !text;
  }

  element("store-move-later").addEventListener("click", () => dialog.close());
  // Also with Escape: nothing leaves behind the back of whoever gave up.
  dialog.addEventListener("close", () => {
    invoke("store_move_cancel").catch(() => {});
  });
  go.addEventListener("click", async () => {
    say(t("move.waiting"));
    // Again and again: the page of the Store may have been closed.
    await invoke("store_move").catch(() => say(t("widgets.buyFailed")));
  });
  listen<Stage>("store-move", ({ payload }) => {
    say(t(`move.${payload}`));
    go.disabled = payload === "leaving";
  });

  /** `installed`: the copy of the Store is already on this computer. */
  return (installed: boolean) => {
    const first = element("store-move-first");
    // The attribute too: the language can change afterwards.
    first.dataset.i18n = installed ? "move.there" : "move.first";
    first.textContent = t(installed ? "move.there" : "move.first");
    go.dataset.i18n = installed ? "move.switch" : "move.go";
    go.textContent = t(installed ? "move.switch" : "move.go");
    say("");
    go.disabled = false;
    if (!dialog.open) dialog.showModal();
  };
}
