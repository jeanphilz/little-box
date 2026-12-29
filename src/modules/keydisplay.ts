// "Key display" module: the keys typed are drawn on the screen, either all of
// them or only the chosen combinations.

import { appPicker } from "../app-picker";
import { startCapture, stopCapture, type KeyEvent } from "../capture";
import { t } from "../i18n";
import { keyLabel, keyName, loadChars } from "../keyboard-layout";
import { element, renderers, save, showError, state } from "../state";

const CTRL = 0x1d;
const SHIFT = 0x2a;
const ALT = 0x38;
const WIN = 0x15b;
/** Left and right side of each modifier share a name on screen. */
const MODIFIERS = new Map<number, string>([
  [CTRL, "Ctrl"], [0x11d, "Ctrl"], [SHIFT, "Shift"], [0x36, "Shift"],
  [ALT, "Alt"], [0x138, "Alt"], [WIN, "Win"], [0x15c, "Win"],
]);
const RIGHT_ALT = 0x138;
/** Fake Ctrl that Windows adds before AltGr. */
const ALTGR_CONTROL = 0x21d;
const MAX_MODIFIERS = 3;
const SPACE = 0x39;

/** One keystroke or combination of the preview. */
interface Group {
  caps: string[];
  count?: number;
  typed?: boolean;
}

/** Keycaps joined by a "+" that has no keycap behind it, as on screen
    (crates/lb-win/src/overlay.rs). */
function drawGroups(host: HTMLElement, groups: Group[]) {
  host.replaceChildren(
    ...groups.map(({ caps, count, typed }) => {
      const group = document.createElement("span");
      group.className = typed ? "shown-group is-typed" : "shown-group";
      caps.forEach((cap, index) => {
        if (index > 0) {
          const plus = document.createElement("span");
          plus.className = "shown-plus";
          plus.textContent = "+";
          group.append(plus);
        }
        const key = document.createElement("kbd");
        key.className = "shown-key";
        key.textContent = cap;
        group.append(key);
      });
      if (count) {
        const times = document.createElement("span");
        times.className = "shown-count";
        times.textContent = `×${count}`;
        group.append(times);
      }
      return group;
    }),
  );
}

export function initKeyDisplay() {
  const enabled = element<HTMLInputElement>("keydisplay-enabled");
  const preview = element("keydisplay-preview");
  const modeHint = element("keydisplay-mode-hint");
  const rulesPanel = element<HTMLDetailsElement>("keydisplay-rules-panel");
  const record = element<HTMLButtonElement>("keydisplay-record");
  const empty = element("keydisplay-empty");
  const list = element<HTMLUListElement>("keydisplay-rules");
  const scale = element<HTMLInputElement>("keydisplay-scale");
  const scaleValue = element<HTMLOutputElement>("keydisplay-scale-value");
  const duration = element<HTMLInputElement>("keydisplay-duration");
  const durationValue = element<HTMLOutputElement>("keydisplay-duration-value");
  const modes = document.querySelectorAll<HTMLButtonElement>("[data-display-mode]");
  const positions = document.querySelectorAll<HTMLButtonElement>("[data-position]");

  const display = () => state.config.keyDisplay;

  let held: number[] = [];
  let altgr = false;
  let recording = false;

  appPicker(
    element("keydisplay-excluded-apps"),
    () => display().excludedApps,
    (apps) => {
      display().excludedApps = apps;
      save();
    },
  );

  const screenLabel = (id: number) => MODIFIERS.get(id) ?? (id === SPACE ? "␣" : keyLabel(id));
  /** In lists, the keypad keys are told apart from the others. */
  const listLabel = (id: number) => MODIFIERS.get(id) ?? keyName(id);

  function drawPreview() {
    const { mode, chosen, position } = display();
    const example: Group = { caps: ["Ctrl", "C"] };
    const groups: Group[] =
      mode === "all"
        ? [
            ...["o", "k"].map((ch) => ({ caps: [ch], typed: true })),
            { caps: ["Ctrl", "S"], count: 2 },
          ]
        : chosen.slice(0, 1).map((rule) => ({ caps: rule.map(screenLabel) }));
    drawGroups(preview, groups.length ? groups : [example]);
    if (preview.parentElement) preview.parentElement.dataset.at = position;
    preview.style.zoom = String(display().scale / 100);
  }

  function drawRecord() {
    record.textContent = !recording
      ? t("keydisplay.record")
      : held.length
        ? `${held.map(listLabel).join(" + ")} + …`
        : t("remap.waiting");
  }

  function drawRules() {
    const { chosen } = display();
    empty.hidden = chosen.length > 0;
    list.replaceChildren(
      ...chosen.map((rule, index) => {
        const keys = document.createElement("span");
        keys.className = "shown-keys is-small";
        keys.dir = "ltr";
        drawGroups(keys, [{ caps: rule.map(listLabel) }]);

        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "lb-btn";
        remove.textContent = "✕";
        remove.title = t("keydisplay.remove", rule.map(listLabel).join(" + "));
        remove.setAttribute("aria-label", remove.title);
        remove.addEventListener("click", () => {
          display().chosen.splice(index, 1);
          save();
        });

        const item = document.createElement("li");
        item.append(keys, remove);
        return item;
      }),
    );
  }

  /** Highlights the selected button of a choice group. */
  function mark(button: HTMLButtonElement, active: boolean) {
    button.classList.toggle("lb-btn-solid", active);
    button.setAttribute("aria-pressed", String(active));
  }

  function showValues() {
    scaleValue.textContent = `${scale.value} %`;
    durationValue.textContent = `${duration.value} s`;
  }

  function draw() {
    const config = display();
    enabled.checked = config.enabled;
    for (const button of modes) mark(button, button.dataset.displayMode === config.mode);
    for (const button of positions) mark(button, button.dataset.position === config.position);
    modeHint.textContent = t(config.mode === "all" ? "keydisplay.allHint" : "keydisplay.chosenHint");
    rulesPanel.hidden = config.mode !== "chosen";
    scale.value = String(config.scale);
    duration.value = String(config.durationSecs);
    showValues();
    drawPreview();
    drawRules();
    drawRecord();
  }

  function finish() {
    if (!recording) return;
    recording = false;
    held = [];
    altgr = false;
    stopCapture();
    drawRecord();
  }

  function add(keys: number[]) {
    // The application removes duplicates and puts the keys in order.
    display().chosen.push(keys);
    finish();
    save();
  }

  /** Modifiers then another key, or modifiers released on their own. */
  function onKey({ key, pressed }: KeyEvent) {
    // AltGr types characters: it is not part of a combination.
    if (key === ALTGR_CONTROL) {
      altgr = pressed;
      return;
    }
    if (key === RIGHT_ALT && altgr) return;
    if (!pressed) {
      if (held.includes(key)) add([...held]);
      return;
    }
    if (!MODIFIERS.has(key)) {
      add([...held, key]);
      return;
    }
    if (!held.includes(key) && held.length < MAX_MODIFIERS) held.push(key);
    drawRecord();
  }

  record.addEventListener("click", async () => {
    // A second click cancels.
    if (recording) return finish();
    recording = true;
    held = [];
    drawRecord();
    try {
      await startCapture(onKey);
    } catch (error) {
      showError("error.engine", error);
    }
  });

  enabled.addEventListener("change", () => {
    display().enabled = enabled.checked;
    save();
  });
  for (const button of modes) {
    button.addEventListener("click", () => {
      finish();
      display().mode = button.dataset.displayMode === "chosen" ? "chosen" : "all";
      if (display().mode === "chosen") rulesPanel.open = true;
      save();
    });
  }
  for (const button of positions) {
    button.addEventListener("click", () => {
      if (!button.dataset.position) return;
      display().position = button.dataset.position;
      save();
    });
  }
  scale.addEventListener("input", () => {
    display().scale = Number(scale.value);
    showValues();
    drawPreview();
  });
  duration.addEventListener("input", showValues);
  scale.addEventListener("change", () => save());
  duration.addEventListener("change", () => {
    display().durationSecs = Number(duration.value);
    save();
  });

  renderers.push(draw);

  return {
    // The names of the keys depend on the keyboard layout.
    show() {
      loadChars().then(draw, (error) => showError("error.engine", error));
    },
    hide: finish,
  };
}
