// Grid of the widgets: every tile takes whole cells, so that they always form a
// group. The sizes are those of `Kind::sizes` in
// src-tauri/crates/lb-core/src/widgets.rs.

export type Kind = "clock" | "date" | "weather" | "battery" | "month" | "music";
export type Size = "small" | "medium" | "large";
export interface Tile {
  kind: Kind;
  size: Size;
  /** Place on the desktop, once the tile has been moved. */
  x?: number;
  y?: number;
}

/** Sizes of each kind, the usual one first. */
export const SIZES: Record<Kind, Size[]> = {
  clock: ["small"],
  date: ["small"],
  weather: ["medium", "small"],
  battery: ["small", "medium"],
  month: ["small", "large"],
  music: ["medium", "small", "large"],
};
export const KINDS = Object.keys(SIZES) as Kind[];

const CELLS: Record<Size, [number, number]> = { small: [1, 1], medium: [2, 1], large: [2, 2] };
export const CELL = 158;
export const GAP = 16;
/** Room around the group: the shadows and the springs need it. */
export const EDGE = 26;

export const span = (cells: number) => cells * CELL + (cells - 1) * GAP;
export const room = (size: Size) => CELLS[size].map(span) as [number, number];

/** First free place of each tile, from the top, in this many columns. */
export function pack(tiles: Tile[], columns: number) {
  const taken = new Set<string>();
  let [wide, rows] = [0, 0];
  const spots = tiles.map(({ size }) => {
    const [across, down] = CELLS[size];
    for (let y = 0; ; y++) {
      for (let x = 0; x + across <= columns; x++) {
        const cells = Array.from({ length: across * down }, (_, at) => `${x + (at % across)},${y + Math.floor(at / across)}`);
        if (cells.some((cell) => taken.has(cell))) continue;
        for (const cell of cells) taken.add(cell);
        wide = Math.max(wide, x + across);
        rows = Math.max(rows, y + down);
        return { x, y };
      }
    }
  });
  return { spots, columns: wide, rows };
}

/** Two columns, or more when the screen is not tall enough. In pixels, from the
 * corner of the group. */
export function arrange(tiles: Tile[], width: number, height: number) {
  let columns = 2;
  let packed = pack(tiles, columns);
  while (span(packed.rows) + 2 * EDGE > height && span(columns + 2) + 2 * EDGE <= width) {
    columns += 2;
    packed = pack(tiles, columns);
  }
  const step = CELL + GAP;
  return {
    width: packed.columns ? span(packed.columns) : 0,
    height: packed.rows ? span(packed.rows) : 0,
    places: packed.spots.map(({ x, y }, index) => {
      const [w, h] = room(tiles[index].size);
      return { x: x * step, y: y * step, w, h };
    }),
  };
}

/** Size whose far corner is the nearest to the one that the hand holds. */
export function nearestSize(kind: Kind, width: number, height: number) {
  const away = (size: Size) => Math.hypot(room(size)[0] - width, room(size)[1] - height);
  return SIZES[kind].reduce((best, size) => (away(size) < away(best) ? size : best));
}
