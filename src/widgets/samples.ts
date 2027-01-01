// What the tiles show in the settings, where they are only pictures of
// themselves: nothing is read from the computer, nothing is asked for.

import type { Playing } from "../playing";
import type { Battery } from "../launcher/quick";
import type { TimerState, Usage, Wifi } from "./extras";
import type { Ask, Countdown } from "./face";
import type { Weather } from "./tiles";

/** Drawn for little-box: nobody's album. */
const COVER = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300" width="300" height="300"><defs><linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0e2a47"/><stop offset=".55" stop-color="#d9603b"/><stop offset="1" stop-color="#f5b35c"/></linearGradient></defs><rect width="300" height="300" fill="url(#a)"/><circle cx="150" cy="158" r="62" fill="#ffe3b0"/><path d="M0 196c50-22 96-20 150-4s104 14 150-8v116H0z" fill="#7c2f3c"/><path d="M0 232c60-18 110-8 160 2s96 6 140-8v74H0z" fill="#3a1b34"/></svg>`;

const SKIES: [string, number][] = [["partlycloudy_day", 19], ["clearsky_day", 21], ["clearsky_day", 22], ["cloudy", 20], ["lightrain", 18], ["partlycloudy_night", 16], ["clearsky_night", 15]];

const batteries: Battery[] = [
  { name: "", kind: "computer", level: 82, charging: true },
  { name: "", kind: "headphones", level: 64, charging: false },
  { name: "", kind: "mouse", level: 47, charging: false },
  { name: "", kind: "phone", level: 90, charging: false },
];

const playing: Playing = {
  source: "sample",
  icon: null,
  app: "",
  title: "Evening Light",
  artist: "little-box",
  album: "",
  playing: true,
  previous: true,
  next: true,
  toggle: true,
  seek: true,
  shuffle: null,
  repeat: null,
  position: 84_000,
  duration: 227_000,
};

function answer(command: string, args: Record<string, unknown> = {}): unknown {
  switch (command) {
    case "computer_batteries":
      return batteries;
    case "usage_today":
      return {
        total: 15_900,
        apps: ["Studio", "Browser", "Music", "Mail", "Notes"].map((name, at) => ({ path: name, name, seconds: [7200, 4500, 2400, 1200, 600][at] })),
      } satisfies Usage;
    case "timer_state":
      return { total: 600_000, kept: 215_000, since: null } satisfies TimerState;
    case "widgets_photo":
      return new TextEncoder().encode(COVER).buffer;
    case "computer_load":
      return { processor: 18, memory: 54, disk: 71 };
    case "computer_wifi":
      return { on: true, name: "little-box" } satisfies Wifi;
    case "media_now":
      return { ...playing };
    case "media_picture":
      return args.cover ? new TextEncoder().encode(COVER).buffer : new ArrayBuffer(0);
    case "widgets_weather": {
      const start = new Date().setHours(14, 0, 0, 0);
      const hours = SKIES.map(([symbol, temperature], at) => ({ at: new Date(start + at * 3_600_000).toISOString(), temperature, symbol }));
      return { hours, high: 22, low: 13 } satisfies Weather;
    }
  }
  return null;
}

/** A day not far away, whenever it is looked at. */
export function sampleCountdown(name: string): Countdown {
  const now = new Date();
  const day = new Date(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate() + 12));
  return { date: day.toISOString().slice(0, 10), name };
}

export const sample: Ask = async <T>(command: string, args?: Record<string, unknown>) => answer(command, args) as T;
