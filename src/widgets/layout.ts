// Grid of the widgets: the whole screen is cut into cells, and a tile never
// covers another one nor an icon of the desktop. Without room it is not shown.
// Whoever took the icons of the desktop off their grid places the tiles freely
// too. The sizes are those of `Kind::sizes` in src-tauri/crates/lb-core/src/widgets.rs.

export type Kind = "clock" | "digital" | "date" | "weather" | "battery" | "month" | "music";
export type Size = "small" | "medium" | "large";
export interface Tile {
  kind: Kind;
  size: Size;
  /** Place wished for on the desktop, once the tile has been moved: it goes to
   * the nearest free cells. */
  x?: number;
  y?: number;
}

/** Sizes of each kind, the usual one first. */
export const SIZES: Record<Kind, Size[]> = {
  clock: ["small"],
  digital: ["small", "medium"],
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
/** Room left along the sides of the screen. */
export const EDGE = 26;
const STEP = CELL + GAP;

export const span = (cells: number) => cells * CELL + (cells - 1) * GAP;
export const room = (size: Size) => CELLS[size].map(span) as [number, number];

/** What the tiles share, in pixels of the page. */
export interface Desk {
  width: number;
  height: number;
  /** The grid starts from there, and so do the tiles that were never moved. */
  side: "left" | "right";
  /** Icons of the desktop: left, top, width and height of the cell of each. */
  icons?: [number, number, number, number][];
  /** No grid: a tile stays exactly where it was dropped. */
  free?: boolean;
}

/** Where a tile stands. */
export interface Place {
  size: Size;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Whole cells of the screen, and where the first one is. */
export function grid({ width, height, side }: Desk) {
  const cells = (length: number) => Math.max(1, Math.floor((length - 2 * EDGE + GAP) / STEP));
  const [columns, rows] = [cells(width), cells(height)];
  return { columns, rows, left: side === "left" ? EDGE : Math.max(EDGE, width - EDGE - span(columns)), top: EDGE };
}

/** Smallest cell that the icons can have: their grid is walked step by step. */
const FINEST = 40;

/** The places of the tiles; `null` for the one that has no room, because of the
 * others or of the icons. `last`: the tile that the hand has just moved, the
 * others were there before. */
export function settle(tiles: Tile[], desk: Desk, last?: Kind): (Place | null)[] {
  const { columns, rows, left, top } = grid(desk);
  const icons = desk.icons ?? [];
  const places: (Place | null)[] = tiles.map(() => null);

  function isFree(x: number, y: number, w: number, h: number) {
    const near = (other: Place | null) =>
      other && x < other.x + other.w + GAP && x + w + GAP > other.x && y < other.y + other.h + GAP && y + h + GAP > other.y;
    return (
      !places.some(near) && !icons.some(([left, top, width, height]) => x < left + width && x + w > left && y < top + height && y + h > top)
    );
  }

  /** Whole cells for this size: the nearest to the wish, else the first ones
   * from the side, two columns after two columns. */
  function onGrid({ x, y }: Tile, size: Size) {
    const [across, down] = CELLS[size];
    const [w, h] = room(size);
    let best: { x: number; y: number; far: number } | null = null;
    for (let row = 0; row + down <= rows; row++) {
      for (let column = 0; column + across <= columns; column++) {
        const spot = { x: left + column * STEP, y: top + row * STEP };
        if (!isFree(spot.x, spot.y, w, h)) continue;
        let far: number;
        if (x === undefined || y === undefined) {
          const from = desk.side === "left" ? column : columns - column - across;
          const pair = Math.floor((from + across - 1) / 2);
          const within = desk.side === "left" ? from % 2 : 1 - (from % 2);
          far = pair * 1000 + (across > 1 && from % 2 ? 500 : 0) + row * 2 + within;
        } else far = Math.hypot(spot.x - x, spot.y - y);
        if (!best || far < best.far) best = { ...spot, far };
      }
    }
    return best;
  }

  /** Room left between the icons, that no whole cell has: from cell to cell of
   * their own grid. */
  function betweenIcons({ x, y }: Tile, size: Size) {
    if (!icons.length) return null;
    const [firstLeft, firstTop, width, height] = icons[0];
    const [across, down] = [Math.max(FINEST, width), Math.max(FINEST, height)];
    const [w, h] = room(size);
    const wish = { x: x ?? (desk.side === "left" ? 0 : desk.width), y: y ?? 0 };
    let best: { x: number; y: number; far: number } | null = null;
    for (let cy = firstTop - Math.floor(firstTop / down) * down; cy + h <= desk.height; cy += down) {
      for (let cx = firstLeft - Math.floor(firstLeft / across) * across; cx + w <= desk.width; cx += across) {
        const far = Math.hypot(cx - wish.x, cy - wish.y);
        if ((!best || far < best.far) && isFree(cx, cy, w, h)) best = { x: cx, y: cy, far };
      }
    }
    return best;
  }

  const area = (size: Size) => room(size)[0] * room(size)[1];
  const turn = ({ kind, x }: Tile) => (kind === last ? 2 : x === undefined ? 1 : 0);
  const order = tiles.map((_, index) => index).sort((a, b) => turn(tiles[a]) - turn(tiles[b]) || a - b);
  for (const index of order) {
    const tile = tiles[index];
    if (desk.free && tile.x !== undefined && tile.y !== undefined) {
      const [w, h] = room(tile.size);
      const within = (at: number, most: number) => Math.min(Math.max(at, 0), Math.max(most, 0));
      places[index] = { size: tile.size, x: within(tile.x, desk.width - w), y: within(tile.y, desk.height - h), w, h };
      continue;
    }
    const smaller = SIZES[tile.kind].filter((size) => area(size) < area(tile.size)).sort((a, b) => area(b) - area(a));
    for (const size of [tile.size, ...smaller]) {
      const spot = onGrid(tile, size) ?? betweenIcons(tile, size);
      if (!spot) continue;
      const [w, h] = room(size);
      places[index] = { size, x: spot.x, y: spot.y, w, h };
      break;
    }
  }
  return places;
}

/** The 60 seconds along a rounded rectangle, from the middle of its top and
 * clockwise: where each line is, and its angle in degrees. */
export function seconds(width: number, height: number, radius: number) {
  const [across, down] = [width - 2 * radius, height - 2 * radius];
  const bend = (Math.PI / 2) * radius;
  /** Each side, then the corner that ends it. */
  const sides = [across / 2, down, across, down, across / 2];
  const whole = 2 * (across + down) + 4 * bend;
  const starts = [
    [width / 2, 0],
    [width, radius],
    [width - radius, height],
    [0, height - radius],
    [radius, 0],
  ];
  return Array.from({ length: 60 }, (_, second) => {
    let left = (second / 60) * whole;
    for (let side = 0; ; side++) {
      const turn = (side * Math.PI) / 2;
      const [dx, dy] = [Math.round(Math.cos(turn)), Math.round(Math.sin(turn))];
      const [x, y] = starts[side];
      if (left <= sides[side] || side === 4) return { x: x + dx * left, y: y + dy * left, angle: (side % 4) * 90 };
      left -= sides[side];
      if (left < bend) {
        const far = left / radius;
        // The centre of the corner is on the inner side of its end.
        const [cx, cy] = [x + dx * sides[side] - dy * radius, y + dy * sides[side] + dx * radius];
        return { x: cx + Math.sin(turn + far) * radius, y: cy - Math.cos(turn + far) * radius, angle: (((turn + far) * 180) / Math.PI) % 360 };
      }
      left -= bend;
    }
  });
}

/** Size whose far corner is the nearest to the one that the hand holds. */
export function nearestSize(kind: Kind, width: number, height: number) {
  const away = (size: Size) => Math.hypot(room(size)[0] - width, room(size)[1] - height);
  return SIZES[kind].reduce((best, size) => (away(size) < away(best) ? size : best));
}
