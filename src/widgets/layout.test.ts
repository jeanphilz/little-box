import { describe, expect, it } from "vitest";

import { arrange, CELL, EDGE, GAP, nearestSize, pack, span, type Tile } from "./layout";
import { sky } from "./weather";

const tiles: Tile[] = [
  { kind: "clock", size: "small" },
  { kind: "music", size: "medium" },
  { kind: "date", size: "small" },
  { kind: "month", size: "large" },
];

describe("grid of the widgets", () => {
  it("fills the holes and never overlaps", () => {
    // The date goes back up next to the clock.
    expect(pack(tiles, 2)).toEqual({
      spots: [
        { x: 0, y: 0 },
        { x: 0, y: 1 },
        { x: 1, y: 0 },
        { x: 0, y: 2 },
      ],
      columns: 2,
      rows: 4,
    });
  });

  it("takes more columns on a low screen", () => {
    expect(arrange(tiles, 1440, 2000).width).toBe(span(2));
    const low = arrange(tiles, 1440, span(2) + 2 * EDGE);
    expect(low.width).toBe(span(6));
    expect(low.height).toBe(span(2));
    expect(low.places[1]).toEqual({ x: CELL + GAP, y: 0, w: span(2), h: CELL });
  });

  it("follows the corner that the hand holds, within the sizes of the tile", () => {
    expect(nearestSize("music", 300, 170)).toBe("medium");
    expect(nearestSize("music", 330, 300)).toBe("large");
    expect(nearestSize("month", 330, 160)).toBe("small");
    expect(nearestSize("clock", 900, 900)).toBe("small");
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
