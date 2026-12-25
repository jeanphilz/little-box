// Own icons of the applications, read once: a path never changes its icon.

import { invoke } from "@tauri-apps/api/core";

const known = new Map<string, Promise<string | null>>();

/** Address of the icon, or `null` without one. */
export function appIcon(path: string) {
  let url = known.get(path);
  if (!url) {
    url = invoke<ArrayBuffer>("launcher_icon", { path }).then(
      (bytes) => {
        // A PNG starts with 0x89; an SVG file is text.
        const png = new Uint8Array(bytes)[0] === 0x89;
        return URL.createObjectURL(new Blob([bytes], { type: png ? "image/png" : "image/svg+xml" }));
      },
      () => null,
    );
    known.set(path, url);
  }
  return url;
}

/** Puts the icon of an application in `box`, instead of what it shows. */
export async function showAppIcon(box: HTMLElement, path: string) {
  const url = await appIcon(path);
  if (!url) return;
  const image = document.createElement("img");
  image.className = "app-icon";
  image.alt = "";
  image.addEventListener("load", () => box.replaceChildren(image));
  image.src = url;
}
