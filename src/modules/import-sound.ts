// Import of a custom sound: the browser decodes the file, the user chooses the
// start and the end, the application receives the samples.

import { invoke } from "@tauri-apps/api/core";

import { element, save, showError, state } from "../state";

const RATE = 44100;
const MAX_SECONDS = 2;
/** Final fade-out, to avoid a click at the cut. */
const FADE = RATE / 200;

/** File decoded to mono at the expected sample rate. */
async function decode(file: File): Promise<Float32Array> {
  const context = new AudioContext();
  try {
    const source = await context.decodeAudioData(await file.arrayBuffer());
    const offline = new OfflineAudioContext(1, Math.ceil(source.duration * RATE), RATE);
    const node = offline.createBufferSource();
    node.buffer = source;
    node.connect(offline.destination);
    node.start();
    return (await offline.startRendering()).getChannelData(0);
  } finally {
    context.close();
  }
}

export function initImportSound() {
  const file = element<HTMLInputElement>("sound-file");
  const editor = element("sound-editor");
  const canvas = element<HTMLCanvasElement>("waveform");
  const start = element<HTMLInputElement>("clip-start");
  const end = element<HTMLInputElement>("clip-end");
  const startValue = element<HTMLOutputElement>("clip-start-value");
  const endValue = element<HTMLOutputElement>("clip-end-value");

  let audio: Float32Array | null = null;

  const toSample = (ms: string) => Math.round((Number(ms) / 1000) * RATE);

  function clip(): Float32Array {
    if (!audio) return new Float32Array(0);
    const from = toSample(start.value);
    const to = Math.min(toSample(end.value), from + MAX_SECONDS * RATE);
    const part = audio.slice(from, to);
    const fade = Math.min(FADE, part.length);
    for (let i = 0; i < fade; i++) part[part.length - 1 - i] *= i / fade;
    return part;
  }

  function draw() {
    if (!audio) return;
    startValue.textContent = `${start.value} ms`;
    endValue.textContent = `${end.value} ms`;
    const context = canvas.getContext("2d");
    if (!context) return;
    const { width, height } = canvas;
    const ink = getComputedStyle(canvas).color;
    context.clearRect(0, 0, width, height);
    const step = audio.length / width;
    const from = toSample(start.value) / step;
    const to = toSample(end.value) / step;
    for (let x = 0; x < width; x++) {
      let peak = 0;
      for (let i = Math.floor(x * step); i < (x + 1) * step && i < audio.length; i++) {
        peak = Math.max(peak, Math.abs(audio[i]));
      }
      context.globalAlpha = x >= from && x <= to ? 1 : 0.25;
      context.fillStyle = ink;
      const bar = Math.max(1, peak * height);
      context.fillRect(x, (height - bar) / 2, 1, bar);
    }
  }

  file.addEventListener("change", async () => {
    const chosen = file.files?.[0];
    if (!chosen) return;
    try {
      audio = await decode(chosen);
    } catch (error) {
      editor.hidden = true;
      showError("error.sound", error);
      return;
    }
    showError();
    const duration = Math.round((audio.length / RATE) * 1000);
    // The start is placed at the first audible sample.
    const first = Math.max(0, audio.findIndex((value) => Math.abs(value) > 0.02));
    const from = Math.max(0, Math.floor((first / RATE) * 1000) - 2);
    start.max = end.max = String(duration);
    start.value = String(from);
    end.value = String(Math.min(duration, from + 150));
    editor.hidden = false;
    draw();
  });

  // The start stays before the end.
  start.addEventListener("input", () => {
    if (Number(start.value) >= Number(end.value)) end.value = String(Number(start.value) + 10);
    draw();
  });
  end.addEventListener("input", () => {
    if (Number(end.value) <= Number(start.value)) start.value = String(Number(end.value) - 10);
    draw();
  });

  element("clip-play").addEventListener("click", () => {
    const part = clip();
    if (!part.length) return;
    const context = new AudioContext({ sampleRate: RATE });
    const buffer = context.createBuffer(1, part.length, RATE);
    buffer.getChannelData(0).set(part);
    const gain = context.createGain();
    gain.gain.value = (state.config.sound.volume / 100) ** 2;
    const node = context.createBufferSource();
    node.buffer = buffer;
    node.connect(gain).connect(context.destination);
    node.onended = () => context.close();
    node.start();
  });

  element("clip-save").addEventListener("click", async () => {
    const samples = Array.from(clip(), (v) => Math.round(Math.max(-1, Math.min(1, v)) * 32767));
    if (!samples.length) return;
    try {
      await invoke("save_custom_sound", { samples });
      state.customSound = true;
      state.config.sound.sound = "custom";
      editor.hidden = true;
      file.value = "";
      await save();
    } catch (error) {
      showError("error.sound", error);
    }
  });
}
