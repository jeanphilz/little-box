// Icons of the capsule: what they draw follows what they tell (a level, a part
// of the time).

const line = (inside: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${inside}</svg>`;
const solid = (inside: string) => `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">${inside}</svg>`;

export const ICONS = {
  pause: solid('<rect x="6" y="5" width="4.2" height="14" rx="1.6"/><rect x="13.8" y="5" width="4.2" height="14" rx="1.6"/>'),
  play: solid('<path d="M8 5.2v13.6a1 1 0 0 0 1.5.9l10.6-6.8a1 1 0 0 0 0-1.7L9.5 4.4A1 1 0 0 0 8 5.2z"/>'),
  previous: solid('<rect x="5" y="5" width="2.6" height="14" rx="1.3"/><path d="M19 5.6v12.8a1 1 0 0 1-1.6.8L9.2 12.8a1 1 0 0 1 0-1.6l8.2-6.4a1 1 0 0 1 1.6.8z"/>'),
  next: solid('<rect x="16.4" y="5" width="2.6" height="14" rx="1.3"/><path d="M5 5.6v12.8a1 1 0 0 0 1.6.8l8.2-6.4a1 1 0 0 0 0-1.6L6.6 4.8A1 1 0 0 0 5 5.6z"/>'),
  lyrics: line('<g transform="translate(-0.9 1.9)"><path d="m11 7.601-5.994 8.19a1 1 0 0 0 .1 1.298l.817.818a1 1 0 0 0 1.314.087L15.09 12"/><circle cx="16" cy="7" r="5"/></g>'),
  music: line('<path d="M9 17.5V6l10-2v11.5"/><circle cx="6.6" cy="17.5" r="2.4" fill="currentColor"/><circle cx="16.6" cy="15.5" r="2.4" fill="currentColor"/>'),
  back: line('<path d="M14.5 5.5 8 12l6.5 6.5"/>'),
  saver: line('<rect x="3" y="4" width="18" height="13" rx="2.6"/><path d="M8.5 20.5h7M14.6 11.6a3.3 3.3 0 0 1-4.2-4.2 3.3 3.3 0 1 0 4.2 4.2z"/>'),
  less: line('<path d="M6 12h12"/>'),
  more: line('<path d="M6 12h12M12 6v12"/>'),
  bluetooth: line('<path d="m7 7.5 10 9-5 4.5V3l5 4.5-10 9"/>'),
  volume: line('<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z" fill="currentColor"/><path d="M15.5 9a4.2 4.2 0 0 1 0 6M18.2 6.3a8 8 0 0 1 0 11.4"/>'),
  light: line('<circle cx="12" cy="12" r="4" fill="currentColor"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M18.4 5.6 17 7M7 17l-1.4 1.4"/>'),
  muted: line('<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z" fill="currentColor"/><path d="m16 9.5 5 5m0-5-5 5"/>'),
  // The same handset, picked up, then put down.
  answer: solid('<path d="M6.6 3.2c.7-.3 1.5 0 1.9.6l1.7 2.9c.4.6.3 1.4-.2 1.9L8.700 9.900c.9 2.300 2.900 4.300 5.300 5.300l1.300-1.300c.5-.5 1.300-.6 1.900-.2l2.900 1.700c.7.4.9 1.200.6 1.900l-.8 2c-.3.800-1.100 1.300-2 1.200C10.300 19.700 4.200 13.600 3.500 6.100c-.1-.9.4-1.700 1.200-2z"/>'),
  decline: solid('<path d="M12 8.6c3.700 0 7.100 1.200 9.700 3.300.6.5.8 1.300.5 2l-.9 2.300c-.3.700-1 1.100-1.700 1l-3.200-.5c-.7-.1-1.300-.7-1.400-1.400l-.3-1.900c-1.700-.5-3.700-.5-5.400 0L9 15.300c-.1.7-.7 1.300-1.400 1.400l-3.200.5c-.7.1-1.400-.3-1.700-1l-.9-2.300c-.3-.7-.1-1.500.5-2C4.900 9.800 8.300 8.600 12 8.600z"/>'),
  video: solid('<rect x="2.5" y="6" width="13" height="12" rx="3"/><path d="M17 10.300l3.200-2.300a.8.8 0 0 1 1.300.7v6.600a.8.8 0 0 1-1.300.7L17 13.700z"/>'),
  bell: line('<path d="M6 16.500V11a6 6 0 0 1 12 0v5.500l1.500 1.500h-15zM10 21h4"/>'),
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
