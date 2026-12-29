// From the copy of the website, which sells nothing, to the one of the Microsoft
// Store: what will happen, then where it is. See src-tauri/src/moving.rs.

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

  return () => {
    say("");
    go.disabled = false;
    if (!dialog.open) dialog.showModal();
  };
}
