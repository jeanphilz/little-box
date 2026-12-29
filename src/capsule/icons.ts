// Icons of the capsule: what they draw follows what they tell (a level, a part
// of the time).

const line = (inside: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${inside}</svg>`;
const solid = (inside: string) => `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">${inside}</svg>`;

export const ICONS = {
  pause: solid('<rect x="6" y="5" width="4.2" height="14" rx="1.6"/><rect x="13.8" y="5" width="4.2" height="14" rx="1.6"/>'),
  play: solid('<path d="M8 5.2v13.6a1 1 0 0 0 1.5.9l10.6-6.8a1 1 0 0 0 0-1.7L9.5 4.4A1 1 0 0 0 8 5.2z"/>'),
  close: line('<path d="M6 6l12 12M18 6 6 18"/>'),
  device: line('<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="3" y="14" width="4.5" height="6.5" rx="2" fill="currentColor"/><rect x="16.5" y="14" width="4.5" height="6.5" rx="2" fill="currentColor"/>'),
  wifi: line('<path d="M3 9.5a13 13 0 0 1 18 0M6.3 13a8.4 8.4 0 0 1 11.4 0"/><circle cx="12" cy="17.5" r="1.7" fill="currentColor"/>'),
  offline: line('<path d="M3 9.5a13 13 0 0 1 6-3.3M13.5 5.9A13 13 0 0 1 21 9.5M6.3 13a8.4 8.4 0 0 1 4-2.2M4 4l16 16"/><circle cx="12" cy="17.5" r="1.7" fill="currentColor"/>'),
  shot: line('<path d="M4 8.5V6a2 2 0 0 1 2-2h2.5M15.5 4H18a2 2 0 0 1 2 2v2.5M20 15.5V18a2 2 0 0 1-2 2h-2.5M8.5 20H6a2 2 0 0 1-2-2v-2.5"/><path d="m8.5 12.2 2.4 2.4 4.6-5"/>'),
  done: line('<path d="m5 12.5 4.5 4.5L19 7.5" stroke-width="2.6"/>'),
  watch: line('<circle cx="12" cy="13.5" r="7.5"/><path d="M12 9.5v4l2.5 1.6M9.5 2.5h5"/>'),
  time: line('<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 1.8"/>'),
  down: line('<path d="M12 4v11m-4.5-4.5L12 15l4.5-4.5M5 19.5h14"/>'),
};

/** `level`: from 0 to 100. */
export const battery = (level: number, kind = "") =>
  line(
    `<rect x="2" y="7" width="17.5" height="10.5" rx="3"/><path d="M22 10.7v3"/><rect class="${kind}" x="4.2" y="9.2" width="${(0.131 * Math.min(100, Math.max(6, level))).toFixed(1)}" height="6.1" rx="1.3" fill="currentColor" stroke="none"/>`,
  );

/** `part`: from 0 to 1. */
export const ring = (part: number) =>
  `<svg viewBox="0 0 30 30" aria-hidden="true"><circle cx="15" cy="15" r="12" fill="none" stroke="rgb(255 255 255 / 16%)" stroke-width="3.4"/><circle data-ring cx="15" cy="15" r="12" pathLength="100" fill="none" stroke="currentColor" stroke-width="3.4" stroke-linecap="round" stroke-dasharray="${part * 100} 100" transform="rotate(-90 15 15)"/></svg>`;
