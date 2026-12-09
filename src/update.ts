import { listen } from "@tauri-apps/api/event";

import { showRequiredUpdate } from "./modules/status";

showRequiredUpdate().catch(() => {});
listen("status-changed", () => {
  showRequiredUpdate().catch(() => {});
});
