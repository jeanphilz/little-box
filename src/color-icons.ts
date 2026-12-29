// Coloured icons, drawn for little-box. One drawing per subject on a 24 x 24
// grid, painted with three roles that color-icons.css gives a value to:
//   a  the main shape      b  the second shape      c  the details
// The same drawing therefore serves the three icon styles (duo, vivid, soft).

const SVG = "http://www.w3.org/2000/svg";

const a = 'fill="var(--ia)"';
const b = 'fill="var(--ib)"';
const c = 'fill="var(--ic)"';
/** Rounded stroke in one of the three roles. */
const line = (role: "a" | "b" | "c", width = 2) =>
  `fill="none" stroke="var(--i${role})" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"`;

const PAGE = `<path ${b} d="M7.5 2.5h6.2L19.5 8.3V18.5a3 3 0 0 1-3 3h-9a3 3 0 0 1-3-3v-13a3 3 0 0 1 3-3z"/><path ${a} d="M13.7 2.5l5.8 5.8h-3.8a2 2 0 0 1-2-2z"/>`;

export const COLOR_ICONS = {
  // Modules
  home: `<path ${b} d="M5 10.5 12 5l7 5.5V18a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 5 18z"/><path ${line("a", 2.6)} d="M3.3 11.3 12 4.2l8.7 7.1"/><path ${c} d="M10 20.5V16a2 2 0 0 1 4 0v4.5z"/>`,
  accents: `<path ${b} d="M6 2.5h12a3.5 3.5 0 0 1 3.5 3.5v9a3.5 3.5 0 0 1-3.5 3.5h-3.2L12 21.8l-2.8-3.3H6A3.5 3.5 0 0 1 2.5 15V6A3.5 3.5 0 0 1 6 2.5z"/><path ${line("a", 2.1)} d="M8.8 11.9h6.3a3.2 3.2 0 1 0-1.1 2.5"/><path ${line("a", 2.1)} d="M11.8 6.8 13.7 4.9"/>`,
  keytest: `<rect ${b} x="2" y="5" width="20" height="14" rx="3.5"/><g ${a}><rect x="4.7" y="7.7" width="3.2" height="3.2" rx="1"/><rect x="9" y="7.7" width="3.2" height="3.2" rx="1"/><rect x="4.7" y="13" width="7.5" height="3.2" rx="1"/></g><path ${line("c", 2.1)} d="m14.3 12.3 1.9 1.9 3.4-4.2"/>`,
  sounds: `<path ${a} d="M12.5 4.2v15.6a1 1 0 0 1-1.7.7L6.6 16.5H4A2 2 0 0 1 2 14.5v-5a2 2 0 0 1 2-2h2.6l4.2-4a1 1 0 0 1 1.7.7z"/><path ${line("b", 2.2)} d="M16 9a4.5 4.5 0 0 1 0 6M18.7 6a8.7 8.7 0 0 1 0 12"/>`,
  remap: `<rect ${b} x="2.5" y="2.5" width="10" height="10" rx="3"/><rect ${a} x="11.5" y="11.5" width="10" height="10" rx="3"/><path ${line("a", 2)} d="M15.5 5h1A2.5 2.5 0 0 1 19 7.5v1.2M17.2 7l1.8 1.9L20.8 7"/><path ${line("b", 2)} d="M8.5 19h-1A2.5 2.5 0 0 1 5 16.5v-1.2M3.2 17 5 15.1 6.8 17"/>`,
  keydisplay: `<rect ${b} x="2" y="2.5" width="20" height="15" rx="3.5"/><path ${line("b", 2.2)} d="M8.5 20.8h7"/><rect ${a} x="4.5" y="8.8" width="8.5" height="6" rx="1.7"/><rect ${a} x="14.3" y="8.8" width="5.2" height="6" rx="1.7"/><path ${line("c", 1.5)} d="M7 11.8h3.5"/>`,
  snippets: `<rect ${b} x="2.5" y="12" width="19" height="3.6" rx="1.8"/><rect ${b} x="2.5" y="17.6" width="12.5" height="3.6" rx="1.8"/><rect ${a} x="2.5" y="4.5" width="7.5" height="4.6" rx="2.3"/><path ${a} d="M17.6 1.8 11.7 7.3c-.4.4-.1 1 .4 1h2.7l-1 2.7c-.2.6.5 1 .9.6l5.7-5.6c.4-.4.1-1-.4-1h-2.6l1.1-2.6c.2-.6-.5-1-.9-.6z"/>`,
  clipboard: `<rect ${b} x="4" y="3.5" width="16" height="18" rx="3.5"/><rect ${a} x="8" y="1.8" width="8" height="5" rx="2"/><path ${line("a", 2)} d="M8 11.5h8M8 16h5"/>`,
  widgets: `<rect ${a} x="2.5" y="2.5" width="8.5" height="8.5" rx="2.8"/><rect ${b} x="13" y="2.5" width="8.5" height="8.5" rx="2.8"/><rect ${b} x="2.5" y="13" width="19" height="8.5" rx="2.8"/><circle ${a} cx="7" cy="17.25" r="2"/>`,
  launcher: `<g transform="rotate(42 12 12)"><path ${b} d="M7.2 11.2 4 14.7v4.6l4.3-2.5zM16.8 11.2l3.2 3.5v4.6l-4.3-2.5z"/><path ${a} d="M12 1.5c3.7 2.3 5.2 6 5.2 9.8 0 2.1-.4 4-1.1 5.5H7.9c-.7-1.5-1.1-3.4-1.1-5.5 0-3.8 1.5-7.5 5.2-9.8z"/><circle ${c} cx="12" cy="9.3" r="2.2"/><path ${b} d="M9.7 18.3h4.6L12 23z"/></g>`,
  disk: `<circle ${b} cx="11.3" cy="12.7" r="8.8"/><path ${a} d="M13.3 2.2a.9.9 0 0 1 1-.9 9 9 0 0 1 8.4 8.4.9.9 0 0 1-.9 1h-7a1.5 1.5 0 0 1-1.5-1.5z"/><path ${line("c", 2)} d="M11.3 12.7 5.6 17.4"/>`,
  memory: `<path ${line("b", 2.2)} d="M8.5 2.5v19M12 2.5v19M15.5 2.5v19M2.5 8.5h19M2.5 12h19M2.5 15.5h19"/><rect ${a} x="5" y="5" width="14" height="14" rx="3.5"/><rect ${c} x="9" y="9" width="6" height="6" rx="1.7"/>`,
  hotcoffee: `<path ${line("b", 2.2)} d="M16.5 11h1.3a3 3 0 0 1 0 6h-1.3M7.5 2.5c-1 1.2 1 2 0 3.5M12 2.5c-1 1.2 1 2 0 3.5"/><path ${a} d="M3.5 9.5A1.5 1.5 0 0 1 5 8h10.5A1.5 1.5 0 0 1 17 9.5V16a5.5 5.5 0 0 1-5.5 5.5H9A5.5 5.5 0 0 1 3.5 16z"/><path ${line("c", 1.8)} d="M7 12v3.5"/>`,
  colorpicker: `<path ${b} d="m13.2 7.2 3.6 3.6-8.6 8.6c-.5.5-1.1.8-1.8.9l-2.6.3a.8.8 0 0 1-.9-.9l.4-2.5c.1-.7.4-1.3.9-1.8z"/><path ${a} d="M14.6 4.1a3.7 3.7 0 0 1 5.3 5.3l-1.7 1.7.4.4a1.2 1.2 0 0 1-1.7 1.7l-6.1-6.1a1.2 1.2 0 0 1 1.7-1.7l.4.4z"/>`,
  general: `<g ${b}><rect x="9.9" y="1.5" width="4.2" height="21" rx="1.9"/><rect x="9.9" y="1.5" width="4.2" height="21" rx="1.9" transform="rotate(45 12 12)"/><rect x="9.9" y="1.5" width="4.2" height="21" rx="1.9" transform="rotate(90 12 12)"/><rect x="9.9" y="1.5" width="4.2" height="21" rx="1.9" transform="rotate(135 12 12)"/></g><circle ${a} cx="12" cy="12" r="7"/><circle ${c} cx="12" cy="12" r="2.8"/>`,

  // Launcher results and plugins
  app: `<rect ${a} x="3" y="3" width="8" height="8" rx="2.5"/><rect ${b} x="13" y="3" width="8" height="8" rx="2.5"/><rect ${b} x="3" y="13" width="8" height="8" rx="2.5"/><rect ${a} x="13" y="13" width="8" height="8" rx="2.5"/>`,
  folder: `<path ${b} d="M2.5 7A3 3 0 0 1 5.5 4h3.3a3 3 0 0 1 2.3 1.1L12.3 6.5h6.2a3 3 0 0 1 3 3V12h-19z"/><path ${a} d="M2.5 11A1.5 1.5 0 0 1 4 9.5h16a1.5 1.5 0 0 1 1.5 1.5v6.5a3 3 0 0 1-3 3h-13a3 3 0 0 1-3-3z"/>`,
  file: PAGE,
  text: `${PAGE}<path ${line("a", 1.8)} d="M8 12.5h8M8 16.5h5"/>`,
  code: `${PAGE}<path ${line("a", 1.8)} d="m9.7 12-2.2 2.3 2.2 2.3M14.3 12l2.2 2.3-2.2 2.3"/>`,
  image: `<rect ${b} x="2.5" y="3.5" width="19" height="17" rx="3.5"/><path ${a} d="m3 18 4.7-5.4a1.8 1.8 0 0 1 2.7 0l2.3 2.6 1.3-1.4a1.8 1.8 0 0 1 2.7 0L21 18a3.5 3.5 0 0 1-3 2.5H6A3.5 3.5 0 0 1 3 18z"/><circle ${c} cx="15.8" cy="8.6" r="2"/>`,
  volume: `<path ${a} d="M12.5 4.2v15.6a1 1 0 0 1-1.7.7L6.6 16.5H4A2 2 0 0 1 2 14.5v-5a2 2 0 0 1 2-2h2.6l4.2-4a1 1 0 0 1 1.7.7z"/><path ${line("b", 2.2)} d="M16 9a4.5 4.5 0 0 1 0 6M18.7 6a8.7 8.7 0 0 1 0 12"/>`,
  wifi: `<path ${line("b", 2.4)} d="M2.8 9.3a13.2 13.2 0 0 1 18.4 0M6.1 13a8.6 8.6 0 0 1 11.8 0"/><circle ${a} cx="12" cy="17.7" r="2.6"/>`,
  bluetooth: `<path ${line("b", 2.3)} d="M6.8 7.6 12 12m-5.2 4.4L12 12"/><path ${line("a", 2.3)} d="M12 12V3l5.2 4.6L12 12l5.2 4.4L12 21z"/>`,
  controls: `<rect ${b} x="2" y="3.5" width="20" height="7.5" rx="3.75"/><rect ${b} x="2" y="13" width="20" height="7.5" rx="3.75"/><circle ${a} cx="17.8" cy="7.2" r="2.7"/><circle ${a} cx="6.2" cy="16.8" r="2.7"/>`,
  music: `<path ${line("b", 2.5)} d="M9 17.5V5.8l10-2.3v11.5"/><circle ${a} cx="6.3" cy="17.7" r="3.5"/><circle ${a} cx="16.3" cy="15.2" r="3.5"/>`,
  video: `<rect ${b} x="2" y="5" width="20" height="14" rx="4"/><path ${a} d="M10 8.9v6.2a.9.9 0 0 0 1.4.7l4.7-3.1a.9.9 0 0 0 0-1.5l-4.7-3.1a.9.9 0 0 0-1.4.8z"/>`,
  archive: `<path ${b} d="M4 8h16v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3z"/><rect ${a} x="2.5" y="3" width="19" height="6" rx="2"/><path ${line("c", 2)} d="M10 13h4"/>`,
  calculator: `<rect ${b} x="4" y="2" width="16" height="20" rx="3.5"/><rect ${a} x="7" y="5" width="10" height="4.5" rx="1.5"/><g ${a}><circle cx="8.5" cy="13.5" r="1.3"/><circle cx="12" cy="13.5" r="1.3"/><circle cx="8.5" cy="17.7" r="1.3"/><circle cx="12" cy="17.7" r="1.3"/><rect x="14.2" y="12.2" width="2.6" height="6.8" rx="1.3"/></g>`,
  globe: `<circle ${b} cx="12" cy="12" r="9.5"/><path ${line("a", 1.9)} d="M2.7 12h18.6M12 2.7c5 5.2 5 13.4 0 18.6M12 2.7c-5 5.2-5 13.4 0 18.6"/>`,
  units: `<rect ${b} x="1.5" y="7.5" width="21" height="9" rx="2.5" transform="rotate(-45 12 12)"/><path ${line("a", 1.9)} d="m8 11 2 2M11 8l2.8 2.8M14 5l2 2M5 14l2.8 2.8"/>`,
  color: `<path ${b} d="M12 2.3a9.7 9.7 0 0 0 0 19.4c1.5 0 2.3-1 2.3-2.1 0-1.4-1.2-1.7-1.2-3 0-1.1.9-1.9 2.1-1.9h2.3c2.4 0 4.2-1.8 4.2-4.2 0-4.7-4.4-8.2-9.7-8.2z"/><g ${a}><circle cx="7.2" cy="11.5" r="1.7"/><circle cx="10.2" cy="7" r="1.7"/></g><circle ${c} cx="15.5" cy="7.5" r="1.7"/>`,
  time: `<circle ${b} cx="12" cy="12" r="9.7"/><path ${line("a", 2.3)} d="M12 6.5V12l3.7 2.3"/>`,
  system: `<path ${line("b", 2.8)} d="M7 5.8a8.2 8.2 0 1 0 10 0"/><path ${line("a", 2.8)} d="M12 2.5v8.5"/>`,
  emoji: `<circle ${b} cx="12" cy="12" r="9.7"/><path ${a} d="M7 13.5h10a.5.5 0 0 1 .5.6 5.6 5.6 0 0 1-11 0 .5.5 0 0 1 .5-.6z"/><circle ${a} cx="8.5" cy="9.2" r="1.5"/><circle ${a} cx="15.5" cy="9.2" r="1.5"/>`,
  tools: `<path ${line("a", 2.8)} d="M4 7V4.5h11V7M9.5 4.5v15M7 19.5h5"/><path ${line("b", 2.5)} d="M16.5 12H21M16.5 16H21M16.5 20H21"/>`,
  link: `<path ${line("b", 2.8)} d="M10 13.5a4.5 4.5 0 0 0 6.7.5l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.5 1.5"/><path ${line("a", 2.8)} d="M14 10.5a4.5 4.5 0 0 0-6.7-.5l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.5-1.5"/>`,
  trash: `<path ${b} d="M5 7.5h14l-1 11.3a3 3 0 0 1-3 2.7H9a3 3 0 0 1-3-2.7z"/><path ${line("a", 2.4)} d="M3.5 6.5h17M9 6V4.5A1.5 1.5 0 0 1 10.5 3h3A1.5 1.5 0 0 1 15 4.5V6"/><path ${line("c", 1.8)} d="M10 11.5v5.5M14 11.5v5.5"/>`,
  window: `<rect ${b} x="2" y="3.5" width="20" height="17" rx="3.5"/><path ${a} d="M5.5 3.5h13A3.5 3.5 0 0 1 22 7v1.5H2V7a3.5 3.5 0 0 1 3.5-3.5z"/><path ${line("a", 2)} d="M6.5 13h6"/>`,
} as const;

export type ColorIconName = keyof typeof COLOR_ICONS;

/** Symbols to add to the sprite of the page. */
export function colorSymbols() {
  return Object.entries(COLOR_ICONS)
    .map(([name, markup]) => `<symbol id="c-${name}" viewBox="0 0 24 24">${markup}</symbol>`)
    .join("");
}

/** A coloured icon of the sprite, as an element. */
export function colorIcon(name: ColorIconName, className = "color-icon") {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("class", className);
  svg.setAttribute("data-tone", name);
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS(SVG, "use");
  use.setAttribute("href", `#c-${name}`);
  svg.append(use);
  return svg;
}
