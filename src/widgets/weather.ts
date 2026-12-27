// Skies of the weather tile, drawn for little-box, from the names that MET
// Norway gives them.

import type { Key } from "../i18n";

const KINDS = ["thunder", "snow", "sleet", "rain", "fog", "partly", "fair", "clear", "cloudy"] as const;
export type Sky = (typeof KINDS)[number];

/** "lightrainshowers_day", "partlycloudy_night"… The worst comes first. */
export function sky(symbol: string): { kind: Sky; night: boolean } {
  return {
    kind: KINDS.find((kind) => symbol.includes(kind)) ?? "cloudy",
    night: /_(night|polartwilight)$/.test(symbol),
  };
}

export const skyName = (kind: Sky) => `sky.${kind}` as Key;

const SUN = "#ffd34d";
const MOON = "#ffe9a8";
const sun = (x: number, y: number, size: number) => {
  const rays = Array.from({ length: 8 }, (_, at) => {
    const angle = (at * Math.PI) / 4;
    const point = (far: number) => `${(x + Math.cos(angle) * far).toFixed(1)} ${(y + Math.sin(angle) * far).toFixed(1)}`;
    return `M${point(size + 2.4)}L${point(size + 4.6)}`;
  }).join("");
  return `<circle cx="${x}" cy="${y}" r="${size}" fill="${SUN}"/><path stroke="${SUN}" stroke-width="2" stroke-linecap="round" d="${rays}"/>`;
};
const moon = (x: number, y: number, scale: number) =>
  `<path fill="${MOON}" transform="translate(${x} ${y}) scale(${scale})" d="M8 2.5A8.5 8.5 0 0 1-2.5-8 8.5 8.500 0 1 0 8 2.500z"/>`;
const cloud = (y = 0, fill = "#fff") =>
  `<path fill="${fill}" transform="translate(0 ${y})" d="M7 19a4.500 4.500 0 0 1-.4-9A6 6 0 0 1 18 11.200 4 4 0 0 1 17.500 19z"/>`;
const drops = (color: string, dots = false) =>
  `<path stroke="${color}" stroke-width="${dots ? 2.4 : 2}" stroke-linecap="round" d="${[8, 12, 16].map((x) => (dots ? `M${x} ${x === 12 ? 21.6 : 19.6}h.01` : `M${x} 18.500l-1.200 3`)).join("")}"/>`;

const DRAWINGS: Record<Sky, (night: boolean) => string> = {
  clear: (night) => (night ? moon(12, 12, 1) : sun(12, 12, 5)),
  fair: (night) => (night ? moon(11, 10, 0.85) : sun(11, 10, 4.6)) + `<g transform="translate(9 9.500) scale(.6)">${cloud()}</g>`,
  partly: (night) => (night ? moon(16, 8, 0.6) : sun(16, 8, 3.6)) + cloud(),
  cloudy: () => `<g transform="translate(6.500 -1) scale(.72)">${cloud(0, "#c3cfde")}</g>` + cloud(1),
  fog: () => cloud(-4) + `<path stroke="#dfe6ef" stroke-width="2" stroke-linecap="round" d="M5 18.500h14M8 22h9"/>`,
  rain: () => cloud(-3.5) + drops("#9fd2ff"),
  sleet: () => cloud(-3.5) + `<path stroke="#9fd2ff" stroke-width="2" stroke-linecap="round" d="M8 18.500l-1.200 3M16 18.500l-1.200 3"/><path stroke="#fff" stroke-width="2.400" stroke-linecap="round" d="M12 20.500h.01"/>`,
  snow: () => cloud(-3.5) + drops("#fff", true),
  thunder: () => cloud(-3.5, "#dbe2ec") + `<path fill="${SUN}" d="M12.800 13.500 8.800 19h2.700l-1 4.200 4.500-6h-2.800z"/>`,
};

export function drawSky(symbol: string) {
  const { kind, night } = sky(symbol);
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${DRAWINGS[kind](night)}</svg>`;
}
