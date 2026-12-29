// The small player above the windows: the picture, the song and its buttons. It
// is held anywhere else to be moved. The lyrics stay on the widget.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { setPlatform, t, translate, type Key } from "../i18n";
import { iconElement, installIcons, type IconName } from "../icons";
import { paint } from "../launcher/art";
import type { Playing } from "../launcher/media";
import { applyAppearance, type Config } from "../state";
import { blockReload } from "../webview-guard";

interface State {
  config: Config;
  language: string;
  os: "windows" | "linux";
  playing: Playing | null;
}

const player = document.getElementById("player")!;
const back = document.createElement("canvas");
back.className = "back";
const cover = document.createElement("div");
cover.className = "cover";
const words = document.createElement("div");
words.className = "words";
const [title, artist] = [document.createElement("strong"), document.createElement("small")];
title.dir = artist.dir = "auto";
words.append(title, artist);
const passed = document.createElement("div");
passed.className = "passed";

let now: Playing | null = null;
let shownIcon = "";

function button(run: () => void) {
  const node = document.createElement("button");
  node.type = "button";
  node.addEventListener("click", run);
  return node;
}
function dress(node: HTMLButtonElement, icon: IconName, name: Key) {
  node.replaceChildren(iconElement(icon));
  node.title = t(name);
  node.setAttribute("aria-label", node.title);
}
const command = (id: string) => invoke("media_command", { source: now?.source ?? null, command: id });
const previous = button(() => command("previous"));
const toggle = button(async () => {
  if (!now) return;
  now.playing = !now.playing;
  dressToggle();
  await command("toggle");
});
const next = button(() => command("next"));
const leave = button(() => invoke("player_close"));
leave.className = "leave";
const buttons = document.createElement("div");
buttons.className = "buttons";
buttons.append(previous, toggle, next, leave);
player.append(back, cover, words, buttons, passed);

function dressToggle() {
  const icon = now?.playing ? "pause" : "play";
  if (shownIcon === icon) return;
  shownIcon = icon;
  dress(toggle, icon, now?.playing ? "widgets.pause" : "widgets.start");
}

let pictured = "";
let url = "";
async function picture() {
  if (!now) return;
  const name = `${now.source} ${now.title} ${now.artist}`;
  if (name === pictured) return;
  pictured = name;
  // A browser tells the title before the picture.
  for (let turn = 0; turn < 4 && pictured === name; turn++) {
    const bytes = await invoke<ArrayBuffer>("media_picture", { source: now.source, icon: null, cover: true }).catch(() => null);
    if (pictured !== name) return;
    if (bytes?.byteLength) {
      const image = new Image();
      const fresh = URL.createObjectURL(new Blob([bytes]));
      image.src = fresh;
      if (await image.decode().then(() => true, () => false)) {
        if (url) URL.revokeObjectURL(url);
        url = fresh;
        cover.style.backgroundImage = `url("${url}")`;
        paint(back, image, 300, 56, 110);
        back.hidden = false;
        if (turn) return;
      } else URL.revokeObjectURL(fresh);
    } else if (turn === 3) {
      cover.style.backgroundImage = "";
      back.hidden = true;
    }
    await new Promise((done) => setTimeout(done, 900));
  }
}

async function load() {
  const state = await invoke<State>("player_state");
  setPlatform(state.os);
  translate(state.language);
  applyAppearance(state.config);
  const { playing } = state;
  if (!playing) return;
  now = playing;
  title.textContent = now.title;
  artist.textContent = now.artist || now.app;
  artist.hidden = !artist.textContent;
  previous.disabled = !now.previous;
  next.disabled = !now.next;
  toggle.disabled = !now.toggle;
  dress(previous, "previous", "media.previous");
  dress(next, "next", "media.next");
  dress(leave, "close", "player.close");
  dressToggle();
  passed.hidden = !now.duration;
  passed.style.scale = `${now.duration ? Math.min(1, now.position / now.duration) : 0} 1`;
  picture();
}

player.addEventListener("pointerdown", (event) => {
  if (event.button === 0 && !(event.target as Element).closest("button")) invoke("player_drag");
});
document.addEventListener("contextmenu", (event) => event.preventDefault());

async function start() {
  blockReload();
  installIcons();
  await listen("player-changed", load);
  await load();
  await invoke("player_ready");
}

start().catch(console.error);
