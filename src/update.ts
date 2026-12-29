import { listen } from "@tauri-apps/api/event";

import { showUpdate } from "./modules/status";
import { installTitleBar } from "./titlebar";
import { blockReload } from "./webview-guard";

blockReload();

// It has no close button: a required update cannot be put off, and "Later" closes
// the announcement of the other ones.
const titlebar = document.getElementById("titlebar");
if (titlebar) installTitleBar(titlebar, false, false);

// This window never loads the settings: follow the system theme.
const dark = window.matchMedia("(prefers-color-scheme: dark)");
const follow = () => document.documentElement.classList.toggle("dark", dark.matches);
follow();
dark.addEventListener("change", follow);

showUpdate().catch(() => {});
listen("status-changed", () => {
  showUpdate().catch(() => {});
});
