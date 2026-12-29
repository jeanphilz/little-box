import { describe, expect, it } from "vitest";

import {
  CELL,
  type Desk,
  EDGE,
  GAP,
  grid,
  KINDS,
  nearestSize,
  type Place,
  seconds,
  settle,
  SIZES,
  span,
  type Tile,
} from "./layout";
import { sky } from "./weather";

const tiles: Tile[] = [
  { kind: "clock", size: "small" },
  { kind: "music", size: "medium" },
  { kind: "date", size: "small" },
  { kind: "month", size: "large" },
];

const STEP = CELL + GAP;
const desk = (more: Partial<Desk> = {}): Desk => ({
  width: 1920,
  height: 1040,
  side: "right",
  ...more,
});

/** Whole cells, on the screen, without two tiles on the same ones. */
function tidy(places: (Place | null)[], on: Desk) {
  const { left, top } = grid(on);
  const seen = places.filter((place) => place !== null);
  for (const { x, y, w, h } of seen) {
    expect((x - left) % STEP).toBe(0);
    expect((y - top) % STEP).toBe(0);
    expect(x).toBeGreaterThanOrEqual(0);
    expect(y).toBeGreaterThanOrEqual(0);
    expect(x + w).toBeLessThanOrEqual(on.width);
    expect(y + h).toBeLessThanOrEqual(on.height);
  }
  for (const [at, a] of seen.entries()) {
    for (const b of seen.slice(at + 1)) {
      expect(a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h).toBe(false);
    }
  }
  return seen;
}

describe("grid of the widgets", () => {
  it("fills two columns from the chosen side, holes included", () => {
    for (const side of ["left", "right"] as const) {
      const on = desk({ side });
      const { left, columns } = grid(on);
      const first = side === "left" ? left : left + (columns - 2) * STEP;
      const places = settle(tiles, on);
      tidy(places, on);
      // The date goes back up next to the clock.
      expect(
        places.map((place) => {
          if (!place) throw new Error("expected placed tile");
          return [(place.x - first) / STEP, (place.y - EDGE) / STEP];
        }),
      ).toEqual([
        [0, 0],
        [0, 1],
        [1, 0],
        [0, 2],
      ]);
    }
  });

  it("takes more columns on a low screen", () => {
    const on = desk({ side: "left", height: span(2) + 2 * EDGE });
    const seen = tidy(settle(tiles, on), on);
    expect(seen).toHaveLength(4);
    expect(Math.max(...seen.map(({ x, w }) => x + w))).toBe(EDGE + span(4));
  });

  it("drops a tile on the nearest cells", () => {
    const on = desk({ side: "left" });
    const [place] = settle(
      [{ kind: "clock", size: "small", x: EDGE + 2 * STEP + 60, y: EDGE + STEP - 70 }],
      on,
      "clock",
    );
    expect(place).toMatchObject({ x: EDGE + 2 * STEP, y: EDGE + STEP });
  });

  it("goes next to the tile that has the place, which does not move", () => {
    const on = desk({ side: "left" });
    const there = { x: EDGE + STEP, y: EDGE + STEP };
    const [dropped, other] = settle(
      [
        { kind: "clock", size: "small", x: there.x + 5, y: there.y + 5 },
        { kind: "music", size: "large", ...there },
      ],
      on,
      "clock",
    );
    expect(other).toMatchObject(there);
    tidy([dropped, other], on);
    if (!dropped) throw new Error("expected dropped tile");
    expect(Math.hypot(dropped.x - there.x, dropped.y - there.y)).toBe(STEP);
  });

  it("stays whole near the sides and after another resolution", () => {
    const far: Tile[] = [
      { kind: "month", size: "large", x: 5000, y: 5000 },
      { kind: "music", size: "medium", x: -300, y: 900 },
      { kind: "clock", size: "small", x: 1700, y: 850 },
    ];
    for (const [width, height] of [
      [1920, 1040],
      [1280, 680],
      [2560, 1400],
      [853, 440],
    ]) {
      const on = desk({ width, height });
      expect(tidy(settle(far, on), on)).toHaveLength(3);
    }
  });

  it("becomes smaller, or waits, when there is no room left", () => {
    const on = desk({ width: span(2) + 2 * EDGE, height: span(2) + 2 * EDGE });
    const places = settle(
      [
        { kind: "clock", size: "small", x: EDGE, y: EDGE },
        { kind: "month", size: "large", x: EDGE, y: EDGE },
        { kind: "music", size: "large", x: EDGE, y: EDGE },
        { kind: "date", size: "small" },
      ],
      on,
    );
    tidy(places, on);
    expect(places.map((place) => place?.size)).toEqual(["small", "small", "medium", undefined]);
  });

  it("leaves the icons of the desktop alone", () => {
    const icons: Desk["icons"] = Array.from({ length: 9 }, (_, at) => [0, at * 100, 76, 100]);
    const on = desk({ side: "left", icons });
    const all = KINDS.map((kind): Tile => ({ kind, size: SIZES[kind][0], x: 0, y: 0 }));
    for (const { x } of tidy(settle(all, on), on)) expect(x).toBeGreaterThanOrEqual(76);
  });

  it("shows no tile on a desktop full of icons, and all of them once the icons are hidden", () => {
    const cells = (columns: number[]): Desk["icons"] =>
      columns.flatMap((column) =>
        Array.from({ length: 10 }, (_, row): [number, number, number, number] => [
          column * 76,
          row * 104,
          76,
          104,
        ]),
      );
    const every = Array.from({ length: 26 }, (_, column) => column);
    const icons = cells(every);
    expect(settle(tiles, desk({ icons }))).toEqual([null, null, null, null]);
    expect(settle(tiles, desk()).every(Boolean)).toBe(true);
    // Five free columns: only what fits there.
    const some = cells(every.filter((column) => column < 8 || column > 12));
    const places = settle(tiles, desk({ icons: some })).filter((place) => place !== null);
    expect(places.length).toBeGreaterThan(0);
    for (const { x, w } of places) {
      expect(x).toBeGreaterThanOrEqual(8 * 76);
      expect(x + w).toBeLessThanOrEqual(13 * 76);
    }
  });

  it("finds the room between the icons that no whole cell has", () => {
    // Three free cells of the icons, astride two columns of the widgets.
    const row = (column: number, line: number): [number, number, number, number] => [
      column * 76,
      line * 104,
      76,
      104,
    ];
    const icons = Array.from({ length: 26 * 10 }, (_, at) =>
      row(at % 26, Math.floor(at / 26)),
    ).filter(([x, y]) => !(x >= 4 * 76 && x < 7 * 76 && y >= 104 && y < 3 * 104));
    const [place] = settle([{ kind: "clock", size: "small" }], desk({ icons }));
    expect(place).toMatchObject({ x: 4 * 76, y: 104 });
  });

  it("goes back to its place when the icons are hidden again", () => {
    const wish: Tile = { kind: "clock", size: "small", x: EDGE, y: EDGE };
    const on = desk({ side: "left", icons: [[0, 0, 76, 104]] });
    expect(settle([wish], on)[0]).not.toMatchObject({ x: EDGE, y: EDGE });
    expect(settle([wish], { ...on, icons: [] })[0]).toMatchObject({ x: EDGE, y: EDGE });
  });

  it("leaves a tile exactly where it was dropped without a grid", () => {
    const icons: Desk["icons"] = [[300, 200, 76, 104]];
    const on = desk({ free: true, icons });
    const [clock, music, date] = settle(
      [
        { kind: "clock", size: "small", x: 311, y: 207 },
        { kind: "music", size: "large", x: 5000, y: -20 },
        { kind: "date", size: "small" },
      ],
      on,
      "clock",
    );
    expect(clock).toMatchObject({ x: 311, y: 207, size: "small" });
    expect(music).toMatchObject({ x: 1920 - span(2), y: 0, size: "large" });
    // Never moved: it is still arranged for the user.
    expect(date).not.toBeNull();
  });

  it("follows the corner that the hand holds, within the sizes of the tile", () => {
    expect(nearestSize("music", 300, 170)).toBe("medium");
    expect(nearestSize("music", 330, 300)).toBe("large");
    expect(nearestSize("month", 330, 160)).toBe("small");
    expect(nearestSize("clock", 900, 900)).toBe("small");
  });
});

describe("seconds around the digital clock", () => {
  it("are regular, on the outline, and turn like the hands", () => {
    for (const [width, height] of [
      [136, 136],
      [310, 136],
    ]) {
      const lines = seconds(width, height, 30);
      expect(lines).toHaveLength(60);
      expect(lines[0]).toMatchObject({ x: width / 2, y: 0, angle: 0 });
      expect(lines[15].x).toBeCloseTo(width);
      expect(lines[15].y).toBeCloseTo(height / 2);
      expect(lines[30].x).toBeCloseTo(width / 2);
      expect(lines[30].y).toBeCloseTo(height);
      expect(lines[45].x).toBeCloseTo(0);
      const steps = lines.map(({ x, y }, at) =>
        Math.hypot(x - lines[(at + 1) % 60].x, y - lines[(at + 1) % 60].y),
      );
      const step = (2 * (width + height - 120) + 60 * Math.PI) / 60;
      // Straight across a corner is a little shorter than along it.
      for (const length of steps) expect(length).toBeGreaterThan(step * 0.97);
      for (const length of steps) expect(length).toBeLessThan(step + 0.001);
      for (const [at, { angle }] of lines.entries())
        if (at) expect(angle).toBeGreaterThanOrEqual(lines[at - 1].angle - (angle ? 0 : 360));
    }
  });
});

describe("weather", () => {
  it("reads the names of MET Norway", () => {
    expect(sky("clearsky_day")).toEqual({ kind: "clear", night: false });
    expect(sky("lightrainshowersandthunder_night")).toEqual({ kind: "thunder", night: true });
    expect(sky("heavysnow")).toEqual({ kind: "snow", night: false });
    expect(sky("partlycloudy_polartwilight")).toEqual({ kind: "partly", night: true });
  });
});
