// Module « Accents » : réglages et aperçu de la fenêtre.

import { invoke } from "@tauri-apps/api/core";

import { appPicker } from "../app-picker";
import { t, tableName } from "../i18n";
import { element, renderers, save, state } from "../state";

export function initAccents() {
  const enabled = element<HTMLInputElement>("enabled");
  const hold = element<HTMLInputElement>("hold");
  const holdValue = element<HTMLOutputElement>("hold-value");
  const autoHide = element<HTMLInputElement>("auto-hide");
  const autoHideOptions = element("auto-hide-options");
  const autoHideSecs = element<HTMLInputElement>("auto-hide-secs");
  const autoHideValue = element<HTMLOutputElement>("auto-hide-value");
  const scale = element<HTMLInputElement>("scale");
  const scaleValue = element<HTMLOutputElement>("scale-value");
  const letter = element<HTMLInputElement>("preview-letter");
  const preview = element("popup-preview");
  const previewEmpty = element("preview-empty");
  const list = element<HTMLUListElement>("languages");
  const fullscreen = element<HTMLInputElement>("fullscreen");

  const accents = () => state.config.accents;

  appPicker(
    element("excluded-apps"),
    () => accents().excludedApps,
    (apps) => {
      accents().excludedApps = apps;
      save();
    },
  );

  function showValues() {
    holdValue.textContent = `${hold.value} ms`;
    autoHideValue.textContent = `${autoHideSecs.value} s`;
    scaleValue.textContent = `${scale.value} %`;
    preview.style.zoom = String(Number(scale.value) / 100);
  }

  async function renderPreview() {
    const variants = letter.value
      ? await invoke<string[]>("preview_variants", {
          letter: letter.value,
          languages: accents().languages,
        })
      : [];
    preview.replaceChildren(
      ...variants.map((variant, index) => {
        const cell = document.createElement("span");
        const digit = document.createElement("small");
        digit.textContent = index < 9 ? String(index + 1) : " ";
        cell.append(variant, digit);
        return cell;
      }),
    );
    preview.hidden = variants.length === 0;
    previewEmpty.hidden = variants.length > 0;
  }

  function button(label: string, symbol: string, disabled: boolean, action: () => void) {
    const result = document.createElement("button");
    result.type = "button";
    result.className = "lb-btn";
    result.textContent = symbol;
    result.title = label;
    result.setAttribute("aria-label", label);
    result.disabled = disabled;
    result.addEventListener("click", action);
    return result;
  }

  // Les langues cochées d'abord, dans leur ordre de priorité.
  function renderLanguages() {
    const selected = accents().languages;
    const ordered = [
      ...selected,
      ...state.accentLanguages.filter((id) => !selected.includes(id)),
    ];

    list.replaceChildren(
      ...ordered.map((id) => {
        const index = selected.indexOf(id);
        const name = tableName(id);

        const checkbox = document.createElement("input");
        checkbox.type = "checkbox";
        checkbox.checked = index >= 0;
        checkbox.addEventListener("change", () => {
          if (checkbox.checked) selected.push(id);
          else selected.splice(index, 1);
          save();
        });

        const label = document.createElement("label");
        label.append(checkbox, name);
        const item = document.createElement("li");
        item.append(label);

        if (index >= 0) {
          const move = (offset: number) => () => {
            selected.splice(index, 1);
            selected.splice(index + offset, 0, id);
            save();
          };
          item.append(
            button(t("accents.moveUp", name), "↑", index === 0, move(-1)),
            button(t("accents.moveDown", name), "↓", index === selected.length - 1, move(1)),
          );
        }
        return item;
      }),
    );
  }

  renderers.push(() => {
    const config = accents();
    enabled.checked = config.enabled;
    hold.value = String(config.holdMs);
    autoHide.checked = config.autoHide;
    autoHideOptions.hidden = !config.autoHide;
    autoHideSecs.value = String(config.autoHideSecs);
    scale.value = String(config.popupScale);
    fullscreen.checked = config.disableInFullscreen;
    element("accents-conflict").hidden = !(config.enabled && state.quickAccent);
    showValues();
    renderLanguages();
    renderPreview();
  });

  // Pendant le glissement : l'aperçu suit ; au relâchement : on enregistre.
  for (const slider of [hold, autoHideSecs, scale]) {
    slider.addEventListener("input", showValues);
    slider.addEventListener("change", () => {
      accents().holdMs = Number(hold.value);
      accents().autoHideSecs = Number(autoHideSecs.value);
      accents().popupScale = Number(scale.value);
      save();
    });
  }

  const checkboxes = [
    [enabled, "enabled"],
    [autoHide, "autoHide"],
    [fullscreen, "disableInFullscreen"],
  ] as const;
  for (const [checkbox, key] of checkboxes) {
    checkbox.addEventListener("change", () => {
      accents()[key] = checkbox.checked;
      save();
    });
  }

  letter.addEventListener("input", renderPreview);
  letter.addEventListener("focus", () => letter.select());
}
