// "Sounds" module: one of ten mechanical sounds, played on each keystroke.

import { invoke } from "@tauri-apps/api/core";

import { appPicker } from "../app-picker";
import { soundName, t } from "../i18n";
import { element, renderers, save, state } from "../state";
import { initImportSound } from "./import-sound";

export function initSounds() {
  initImportSound();
  const enabled = element<HTMLInputElement>("sound-enabled");
  const list = element<HTMLUListElement>("sound-list");
  const volume = element<HTMLInputElement>("volume");
  const volumeValue = element<HTMLOutputElement>("volume-value");
  const release = element<HTMLInputElement>("sound-release");

  const sound = () => state.config.sound;
  appPicker(
    element("sound-excluded-apps"),
    () => sound().excludedApps,
    (apps) => {
      sound().excludedApps = apps;
      save();
    },
  );
  const preview = (id: string) => invoke("preview_sound", { sound: id, volume: sound().volume });

  function renderList() {
    list.replaceChildren(
      ...[...state.sounds, ...(state.customSound ? ["custom"] : [])].map((id) => {
        const radio = document.createElement("input");
        radio.type = "radio";
        radio.name = "sound";
        radio.checked = sound().sound === id;
        radio.addEventListener("change", () => {
          sound().sound = id;
          preview(id);
          save();
        });

        const label = document.createElement("label");
        label.append(radio, soundName(id));

        const play = document.createElement("button");
        play.type = "button";
        play.className = "lb-btn";
        play.textContent = "▶";
        play.title = t("sound.listen", soundName(id));
        play.setAttribute("aria-label", play.title);
        play.addEventListener("click", () => preview(id));

        const item = document.createElement("li");
        item.append(label, play);
        return item;
      }),
    );
  }

  renderers.push(() => {
    const config = sound();
    enabled.checked = config.enabled;
    volume.value = String(config.volume);
    volumeValue.textContent = `${config.volume} %`;
    release.checked = config.release;
    renderList();
  });

  enabled.addEventListener("change", () => {
    sound().enabled = enabled.checked;
    save();
  });
  release.addEventListener("change", () => {
    sound().release = release.checked;
    save();
  });
  volume.addEventListener("input", () => {
    volumeValue.textContent = `${volume.value} %`;
  });
  volume.addEventListener("change", () => {
    sound().volume = Number(volume.value);
    preview(sound().sound);
    save();
  });
}
