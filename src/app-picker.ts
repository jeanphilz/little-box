// List of programs picked with the mouse: among the running programs, or by
// pointing to the file (.exe, or .desktop on Linux). Nothing to type.

import { invoke } from "@tauri-apps/api/core";

import { t } from "./i18n";
import { iconElement } from "./icons";
import { renderers, showError, state } from "./state";

interface RunningApp {
  exe: string;
  title: string;
}

function button(className: string, key: string, action: () => void) {
  const result = document.createElement("button");
  result.type = "button";
  result.className = className;
  result.setAttribute("data-i18n", key);
  result.addEventListener("click", action);
  return result;
}

export function appPicker(host: HTMLElement, read: () => string[], write: (apps: string[]) => void) {
  const chips = document.createElement("ul");
  chips.className = "chips";
  const empty = document.createElement("p");
  empty.className = "hint";
  empty.setAttribute("data-i18n", "apps.none");
  const choices = document.createElement("ul");
  choices.className = "app-choices";
  choices.hidden = true;

  const file = document.createElement("input");
  file.type = "file";
  file.hidden = true;

  const add = (exe: string) => {
    const name = exe.toLowerCase();
    if (!read().includes(name)) write([...read(), name]);
  };

  async function toggleRunning() {
    if (!choices.hidden) {
      choices.hidden = true;
      return;
    }
    try {
      const running = await invoke<RunningApp[]>("running_apps");
      const left = running.filter((app) => !read().includes(app.exe));
      choices.replaceChildren(
        ...left.map((app) => {
          const name = document.createElement("strong");
          name.textContent = app.exe;
          const title = document.createElement("small");
          title.textContent = app.title;
          title.dir = "auto";
          const choose = document.createElement("button");
          choose.type = "button";
          choose.append(name, title);
          choose.addEventListener("click", () => {
            choose.parentElement!.remove();
            add(app.exe);
          });
          const item = document.createElement("li");
          item.append(choose);
          return item;
        }),
      );
      if (left.length === 0) {
        const item = document.createElement("li");
        item.className = "hint";
        item.textContent = t("apps.noneRunning");
        choices.append(item);
      }
      choices.hidden = false;
    } catch (error) {
      showError("error.engine", error);
    }
  }

  file.addEventListener("change", () => {
    // On Linux, an application is identified by its launcher, without the extension.
    const chosen = file.files?.[0]?.name.replace(/\.desktop$/i, "");
    if (chosen) add(chosen);
    file.value = "";
  });

  const actions = document.createElement("div");
  actions.className = "segmented";
  actions.append(
    button("lb-btn", "apps.add", toggleRunning),
    button("lb-btn", "apps.browse", () => file.click()),
    file,
  );
  host.append(chips, empty, actions, choices);

  renderers.push(() => {
    file.accept = state.platform.os === "linux" ? ".desktop" : ".exe";
    const apps = read();
    empty.hidden = apps.length > 0;
    chips.replaceChildren(
      ...apps.map((app) => {
        const name = document.createElement("span");
        name.textContent = app;
        name.dir = "ltr";
        const remove = document.createElement("button");
        remove.type = "button";
        remove.append(iconElement("close"));
        remove.title = t("apps.remove", app);
        remove.setAttribute("aria-label", remove.title);
        remove.addEventListener("click", () => write(read().filter((known) => known !== app)));
        const chip = document.createElement("li");
        chip.append(name, remove);
        return chip;
      }),
    );
  });
}
