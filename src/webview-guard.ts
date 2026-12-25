// The webview offers to reload the page, by its menu and by its keys: in an
// application, that only throws away what is on screen.

/** Fields keep the menu of the webview: copy and paste. */
const EDITABLE = "input:not([type=checkbox], [type=radio], [type=range]), textarea, [contenteditable]";

export function blockReload(target: Window = window) {
  target.addEventListener("contextmenu", (event) => {
    if (!(event.target instanceof Element && event.target.closest(EDITABLE))) event.preventDefault();
  });
  target.addEventListener(
    "keydown",
    (event) => {
      // With Alt, it is AltGr typing a character.
      const shortcut = (event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "r";
      if (shortcut || event.key === "F5" || event.key === "BrowserRefresh") event.preventDefault();
    },
    { capture: true },
  );
}
