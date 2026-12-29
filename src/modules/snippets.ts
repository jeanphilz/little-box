// "Text expander" module: abbreviations typed anywhere, replaced by a text.
// The keyboard side is in lb_core::snippets and in the hook of each system.

import { invoke } from "@tauri-apps/api/core";

import { appPicker } from "../app-picker";
import { t } from "../i18n";
import { iconElement, type IconName } from "../icons";
import { fold } from "../launcher/match";
import { element, renderers, save, showError, state, type Config } from "../state";

export type Snippet = Config["snippets"]["items"][number];

export const MAX_ABBREVIATION = 32;

export type Problem = "empty" | "spaces" | "long" | "taken" | "hidden" | "short";

/** What is wrong with an abbreviation. Only `short` can be saved anyway.
 * `hidden`: typed at once, "sig" fires before "sign" is complete. */
export function check(abbreviation: string, others: string[], instant: boolean): { problem: Problem; other?: string } | null {
  if (!abbreviation) return { problem: "empty" };
  if (/\s/.test(abbreviation)) return { problem: "spaces" };
  if ([...abbreviation].length > MAX_ABBREVIATION) return { problem: "long" };
  if (others.includes(abbreviation)) return { problem: "taken" };
  if (instant) {
    const other = others.find((known) => abbreviation.startsWith(known) || known.startsWith(abbreviation));
    if (other) return { problem: "hidden", other };
    if ([...abbreviation].length < 3 && /^[\p{L}\p{N}]+$/u.test(abbreviation)) return { problem: "short" };
  }
  return null;
}

export function initSnippets() {
  const enabled = element<HTMLInputElement>("snippets-enabled");
  const form = element<HTMLFormElement>("snippet-form");
  const formTitle = element("snippet-form-title");
  const abbreviation = element<HTMLInputElement>("snippet-abbreviation");
  const label = element<HTMLInputElement>("snippet-label");
  const text = element<HTMLTextAreaElement>("snippet-text");
  const note = element("snippet-note");
  const preview = element("snippet-preview");
  const add = element<HTMLButtonElement>("snippet-save");
  const cancel = element<HTMLButtonElement>("snippet-cancel");
  const filter = element<HTMLInputElement>("snippet-filter");
  const list = element<HTMLUListElement>("snippet-list");
  const empty = element("snippet-empty");
  const examples = element<HTMLButtonElement>("snippet-examples");
  const triggers = document.querySelectorAll<HTMLButtonElement>("[data-trigger]");
  const followCase = element<HTMLInputElement>("snippet-case");
  const plainEnter = element<HTMLInputElement>("snippet-enter");
  const trial = element<HTMLTextAreaElement>("snippet-try");

  const settings = () => state.config.snippets;
  /** Abbreviation being edited; `null` for a new one. */
  let editing: string | null = null;
  /** Nothing is said about a field that was not touched. */
  let touched = false;
  let sequence = 0;

  const others = () => settings().items.map((item) => item.abbreviation).filter((known) => known !== editing);

  function verify() {
    const found = check(abbreviation.value.trim(), others(), settings().trigger === "instant");
    const blocking = found && found.problem !== "short";
    note.hidden = !found || (!touched && found.problem === "empty");
    note.textContent = found ? t(`snippets.${found.problem}`, found.other ?? abbreviation.value.trim()) : "";
    note.classList.toggle("error", Boolean(blocking));
    note.classList.toggle("hint", !blocking);
    add.disabled = Boolean(blocking) || !text.value;
    return !add.disabled;
  }

  async function drawPreview() {
    const current = ++sequence;
    const shown = text.value ? await invoke<string>("snippet_preview", { text: text.value }) : "";
    if (current !== sequence) return;
    preview.textContent = shown || t("snippets.previewEmpty");
    preview.classList.toggle("is-empty", !shown);
  }

  function edit(item: Snippet | null) {
    editing = item?.abbreviation ?? null;
    touched = false;
    abbreviation.value = item?.abbreviation ?? "";
    label.value = item?.label ?? "";
    text.value = item?.text ?? "";
    drawForm();
    if (item) {
      form.scrollIntoView({ block: "nearest" });
      abbreviation.focus();
    }
  }

  function drawForm() {
    formTitle.textContent = editing === null ? t("snippets.new") : t("snippets.edit", editing);
    add.textContent = t(editing === null ? "snippets.add" : "snippets.save");
    cancel.hidden = editing === null;
    verify();
    drawPreview();
  }

  function iconButton(icon: IconName, name: string, action: () => void) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "lb-btn icon-button";
    button.title = name;
    button.setAttribute("aria-label", name);
    button.append(iconElement(icon));
    button.addEventListener("click", action);
    return button;
  }

  function drawList() {
    const { items } = settings();
    const words = fold(filter.value).split(/\s+/).filter(Boolean);
    const shown = items.filter((item) => {
      const all = fold(`${item.abbreviation} ${item.label} ${item.text}`);
      return words.every((word) => all.includes(word));
    });
    filter.hidden = items.length < 6 && !filter.value;
    examples.hidden = items.length > 0;
    empty.hidden = shown.length > 0;
    empty.textContent = t(items.length ? "snippets.notFound" : "snippets.none");
    list.replaceChildren(
      ...shown.map((item) => {
        const key = document.createElement("kbd");
        key.textContent = item.abbreviation;
        key.dir = "auto";
        const words = document.createElement("small");
        words.textContent = item.text.slice(0, 200).replace(/\s+/g, " ");
        words.dir = "auto";
        const open = document.createElement("button");
        open.type = "button";
        open.className = "rule-text snippet-row";
        open.title = t("snippets.edit", item.abbreviation);
        open.append(key);
        if (item.label) {
          const name = document.createElement("strong");
          name.textContent = item.label;
          name.dir = "auto";
          open.append(name);
        }
        open.append(words);
        open.addEventListener("click", () => edit(item));
        const row = document.createElement("li");
        row.append(
          open,
          iconButton("trash", t("snippets.remove", item.abbreviation), () => {
            settings().items = settings().items.filter((known) => known !== item);
            if (editing === item.abbreviation) edit(null);
            save();
          }),
        );
        return row;
      }),
    );
  }

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    touched = true;
    if (!verify()) return;
    const item = { abbreviation: abbreviation.value.trim(), label: label.value.trim(), text: text.value };
    const { items } = settings();
    const at = items.findIndex((known) => known.abbreviation === editing);
    if (at >= 0) items[at] = item;
    else items.push(item);
    // The first one is written to be used.
    if (items.length === 1) settings().enabled = true;
    edit(null);
    save();
  });
  cancel.addEventListener("click", () => edit(null));
  for (const field of [abbreviation, text]) {
    field.addEventListener("input", () => {
      touched = true;
      verify();
    });
  }
  text.addEventListener("input", drawPreview);
  filter.addEventListener("input", drawList);

  // Inserts a placeholder where the caret is.
  for (const button of document.querySelectorAll<HTMLButtonElement>("[data-insert]")) {
    button.addEventListener("click", () => {
      const snippet = button.dataset.insert;
      if (!snippet) return;
      text.setRangeText(snippet, text.selectionStart, text.selectionEnd, "end");
      text.focus();
      touched = true;
      verify();
      drawPreview();
    });
  }

  examples.addEventListener("click", () => {
    settings().items = [
      { abbreviation: ";mail", label: t("snippets.ex.mail"), text: t("snippets.ex.mailText") },
      { abbreviation: ";addr", label: t("snippets.ex.address"), text: t("snippets.ex.addressText") },
      { abbreviation: ";sig", label: t("snippets.ex.signature"), text: t("snippets.ex.signatureText") },
      { abbreviation: ";date", label: t("snippets.ex.date"), text: "{date}" },
      { abbreviation: ";link", label: t("snippets.ex.link"), text: "[{cursor}]({clipboard})" },
    ];
    save();
  });

  enabled.addEventListener("change", () => {
    settings().enabled = enabled.checked;
    save();
  });
  for (const button of triggers) {
    button.addEventListener("click", () => {
      settings().trigger = button.dataset.trigger as Config["snippets"]["trigger"];
      save();
    });
  }
  followCase.addEventListener("change", () => {
    settings().followCase = followCase.checked;
    save();
  });
  plainEnter.addEventListener("change", () => {
    settings().plainEnter = plainEnter.checked;
    save();
  });

  // little-box does not expand in its own windows, except in this field.
  const trying = (active: boolean) =>
    invoke("snippet_trying", { active }).catch((error) => showError("error.engine", error));
  trial.addEventListener("focus", () => trying(true));
  trial.addEventListener("blur", () => trying(false));

  appPicker(
    element("snippet-excluded-apps"),
    () => settings().excludedApps,
    (apps) => {
      settings().excludedApps = apps;
      save();
    },
  );

  renderers.push(() => {
    enabled.checked = settings().enabled;
    for (const button of triggers) {
      const active = button.dataset.trigger === settings().trigger;
      button.classList.toggle("lb-btn-solid", active);
      button.setAttribute("aria-pressed", String(active));
    }
    followCase.checked = settings().followCase;
    plainEnter.checked = settings().plainEnter;
    element("snippets-off").hidden = settings().enabled;
    drawForm();
    drawList();
  });

  return {
    show() {
      drawPreview();
    },
    hide() {
      trying(false);
    },
  };
}
