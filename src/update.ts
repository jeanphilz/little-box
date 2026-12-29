import { listen } from "@tauri-apps/api/event";

import { showRequiredUpdate } from "./modules/status";
import { installTitleBar } from "./titlebar";
import { blockReload } from "./webview-guard";

blockReload();

// This window only exists while an update is required: it has no close button.
const titlebar = document.getElementById("titlebar");
if (titlebar) installTitleBar(titlebar, false, false);

// This window never loads the settings: follow the system theme.
const dark = window.matchMedia("(prefers-color-scheme: dark)");
const follow = () => document.documentElement.classList.toggle("dark", dark.matches);
follow();
dark.addEventListener("change", follow);

showRequiredUpdate().catch(() => {});
listen("status-changed", () => {
  showRequiredUpdate().catch(() => {});
});
