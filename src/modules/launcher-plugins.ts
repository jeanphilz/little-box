// Launcher settings: plugins, quick links, animations, habits.

import { invoke } from "@tauri-apps/api/core";

import { colorIcon } from "../color-icons";
import { t } from "../i18n";
import { iconElement } from "../icons";
import { plugins } from "../launcher/plugins";
import { validTemplate } from "../search-engines";
import { element, renderers, save, state } from "../state";

export function initLauncherPlugins() {
  const list = element<HTMLUListElement>("launcher-plugins");
  const links = element<HTMLUListElement>("launcher-links");
  const form = element<HTMLFormElement>("link-form");
  const keyword = element<HTMLInputElement>("link-keyword");
  const name = element<HTMLInputElement>("link-name");
  const address = element<HTMLInputElement>("link-url");
  const invalid = element("link-invalid");
  const launcher = () => state.config.launcher;

  function pluginRow({ id, icon, prefix }: ReturnType<typeof plugins>[number]) {
    const title = document.createElement("strong");
    title.textContent = t(`plugin.${id}`);
    const about = document.createElement("small");
    about.textContent = t(`plugin.${id}.about`);
    const words = document.createElement("span");
    words.className = "option-text";
    words.append(title, about);
    const toggle = document.createElement("input");
    toggle.type = "checkbox";
    toggle.className = "switch";
    toggle.setAttribute("role", "switch");
    toggle.checked = !launcher().disabledPlugins.includes(id);
    toggle.addEventListener("change", () => {
      const others = launcher().disabledPlugins.filter((known) => known !== id);
      launcher().disabledPlugins = toggle.checked ? others : [...others, id];
      save();
    });
    const line = document.createElement("label");
    line.append(colorIcon(icon), words);
    if (prefix) {
      const key = document.createElement("kbd");
      key.textContent = prefix;
      key.title = t("launcher.prefix");
      line.append(key);
    }
    line.append(toggle);
    const row = document.createElement("li");
    row.append(line);
    return row;
  }

  function linkRow(link: { keyword: string; name: string; url: string }) {
    const key = document.createElement("kbd");
    key.textContent = link.keyword;
    const title = document.createElement("strong");
    title.textContent = link.name;
    title.dir = "auto";
    const url = document.createElement("small");
    url.textContent = link.url;
    url.dir = "ltr";
    const words = document.createElement("span");
    words.className = "option-text";
    words.append(title, url);
    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "lb-btn icon-button";
    remove.title = t("links.remove", link.name);
    remove.setAttribute("aria-label", remove.title);
    remove.append(iconElement("trash"));
    remove.addEventListener("click", () => {
      launcher().links = launcher().links.filter((known) => known !== link);
      save();
    });
    const row = document.createElement("li");
    row.append(key, words, remove);
    return row;
  }

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const link = {
      keyword: keyword.value.trim().toLowerCase(),
      name: name.value.trim() || keyword.value.trim(),
      url: address.value.trim(),
    };
    const usable = /^\S+$/.test(link.keyword) && validTemplate(link.url);
    invalid.hidden = usable;
    if (!usable) return;
    // The same keyword replaces the previous site.
    launcher().links = [...launcher().links.filter((known) => known.keyword !== link.keyword), link];
    form.reset();
    save();
  });

  const options = [
    ["launcher-animations", "animations"],
    ["launcher-ready", "keepReady"],
    ["launcher-learn", "learn"],
    ["launcher-everything", "everything"],
    ["launcher-media", "media"],
    ["launcher-folders-shown", "foldersShown"],
  ] as const;
  for (const [id, key] of options) {
    const box = element<HTMLInputElement>(id);
    box.addEventListener("change", () => {
      launcher()[key] = box.checked;
      save();
    });
    renderers.push(() => {
      box.checked = launcher()[key];
    });
  }

  const forget = element<HTMLButtonElement>("launcher-forget");
  forget.addEventListener("click", async () => {
    await invoke("launcher_forget");
    forget.textContent = t("launcher.forgotten");
  });

  const everything = element("launcher-everything-state");
  renderers.push(async () => {
    element("launcher-everything-box").hidden = state.platform.os !== "windows";
    if (state.platform.os !== "windows") return;
    const found = await invoke<boolean>("everything_found");
    everything.textContent = t(found ? "launcher.everythingFound" : "launcher.everythingMissing");
  });

  renderers.push(() => {
    list.replaceChildren(...plugins(state.platform.os).map(pluginRow));
    links.replaceChildren(...launcher().links.map(linkRow));
    forget.textContent = t("launcher.forget");
  });
}
