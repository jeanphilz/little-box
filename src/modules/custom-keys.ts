// Characters added when holding a key: click the key on the drawing, type the
// characters, choose the keyboard they apply to.

import { invoke } from "@tauri-apps/api/core";

import { t } from "../i18n";
import { CHARACTER_KEYS, keyLabel, keyName, loadChars } from "../keyboard-layout";
import { keyboardView } from "../keyboard-view";
import { clearPageError, element, renderers, save, showError, state } from "../state";

interface Layout {
  id: string;
  locale: string;
  sample: string;
}

const sameLayout = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

function formatLocale(locale: string, fallback: string): string {
  if (!locale || locale.toLowerCase() === "und") return fallback;
  const uiLanguage = document.documentElement.lang || "en";
  try {
    const language = new Intl.DisplayNames([uiLanguage], {
      type: "language",
      fallback: "none",
    });
    return language.of(locale) ?? (locale || fallback);
  } catch {
    return locale || fallback;
  }
}

export function initCustomKeys(): { show(): void; hide(): void } {
  const input = element<HTMLInputElement>("custom-chars");
  const choice = element<HTMLSelectElement>("custom-layout");
  const keyText = element("custom-key");
  const saveButton = element<HTMLButtonElement>("custom-save");
  const list = element<HTMLUListElement>("custom-list");
  const empty = element("custom-empty");

  let layouts: Layout[] = [];
  let selected: number | null = null;
  let visible = false;
  let loadToken = 0;

  const entries = () => state.config.accents.custom;
  const find = (key: number, layout: string) =>
    entries().find((entry) => entry.key === key && sameLayout(entry.layout, layout));

  function layoutName(id: string) {
    if (!id) return t("custom.allLayouts");
    const layout = layouts.find((known) => sameLayout(known.id, id));
    if (!layout) return id;
    const label = formatLocale(layout.locale, layout.id);
    return layout.sample ? `${label} (${layout.sample})` : label;
  }

  const keyboard = keyboardView(element("custom-keyboard"), (id) => {
    selected = id;
    fill();
    draw();
    input.focus();
  });

  /** Fills the field with what already exists for the chosen key and keyboard. */
  function fill() {
    input.value = selected === null ? "" : (find(selected, choice.value)?.chars ?? "");
  }

  function draw() {
    keyboard.draw((cap, id) => {
      const usable = CHARACTER_KEYS.includes(id);
      cap.disabled = !usable;
      cap.classList.toggle("is-selected", id === selected);
      const added = entries().filter((entry) => entry.key === id);
      if (added.length === 0) return;
      cap.classList.add("is-remapped");
      const chars = document.createElement("small");
      chars.textContent = [...added.map((entry) => entry.chars).join("")].slice(0, 4).join("");
      cap.append(chars);
    });

    keyText.textContent = selected === null ? t("custom.choose") : keyName(selected);
    input.disabled = choice.disabled = saveButton.disabled = selected === null;

    empty.hidden = entries().length > 0;
    list.replaceChildren(
      ...entries().map((entry) => {
        const text = document.createElement("button");
        text.type = "button";
        text.className = "rule-text";
        const key = document.createElement("strong");
        key.textContent = keyLabel(entry.key);
        const chars = document.createElement("span");
        chars.textContent = [...entry.chars].join(" ");
        chars.dir = "ltr";
        const where = document.createElement("small");
        where.textContent = layoutName(entry.layout);
        text.append(key, chars, where);
        text.addEventListener("click", () => {
          selected = entry.key;
          const matched = Array.from(choice.options).find((opt) =>
            sameLayout(opt.value, entry.layout),
          );
          choice.value = matched ? matched.value : entry.layout;
          fill();
          draw();
        });

        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "lb-btn";
        remove.textContent = "✕";
        remove.title = t("custom.remove", keyName(entry.key));
        remove.setAttribute("aria-label", remove.title);
        remove.addEventListener("click", () => {
          state.config.accents.custom = entries().filter((known) => known !== entry);
          fill();
          save();
        });

        const item = document.createElement("li");
        item.append(text, remove);
        return item;
      }),
    );
  }

  function drawChoice() {
    const value = choice.value;
    const ids = ["", ...layouts.map((layout) => layout.id)];
    // An uninstalled layout can still be chosen, so that it can be removed.
    for (const entry of entries()) {
      if (!ids.some((existing) => sameLayout(existing, entry.layout))) ids.push(entry.layout);
    }
    choice.replaceChildren(
      ...ids.map((id) => {
        const option = document.createElement("option");
        option.textContent = layoutName(id);
        option.value = id;
        return option;
      }),
    );
    const matched = ids.find((id) => sameLayout(id, value));
    choice.value = matched ?? "";
  }

  function store() {
    if (selected === null) return;
    const key = selected;
    const layout = choice.value;
    const chars = input.value.replace(/\s/g, "");
    const others = entries().filter(
      (entry) => entry.key !== key || !sameLayout(entry.layout, layout),
    );
    state.config.accents.custom = chars ? [...others, { key, chars, layout }] : others;
    save();
  }

  saveButton.addEventListener("click", store);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") store();
  });
  choice.addEventListener("change", fill);

  renderers.push(() => {
    drawChoice();
    draw();
  });

  return {
    async show() {
      visible = true;
      const token = ++loadToken;
      clearPageError();
      try {
        await loadChars();
        const next = await invoke<Layout[]>("keyboard_layouts");
        if (!visible || token !== loadToken) return;
        layouts = next;
      } catch (error) {
        if (!visible || token !== loadToken) return;
        showError("error.layouts", error);
      }
      drawChoice();
      draw();
    },
    hide() {
      visible = false;
      loadToken++;
      clearPageError();
    },
  };
}
