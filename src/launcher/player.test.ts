import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { clock } from "../playing";
import { slide, spring, step } from "../motion";
import { BRIGHTEST, luminance, soften, tone } from "./art";
import { lineAt } from "./lyrics";

const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

describe("the background taken from the cover", () => {
  it("is never too bright for the text on it", () => {
    const levels = [0, 40, 90, 140, 200, 255];
    const data = new Uint8ClampedArray(
      levels.flatMap((red) =>
        levels.flatMap((green) => levels.flatMap((blue) => [red, green, blue, 255])),
      ),
    );
    tone(data);
    for (let at = 0; at < data.length; at += 4) {
      const colour = [data[at], data[at + 1], data[at + 2]] as const;
      const soft = colour.map((part) => part * 0.12 + 255 * 0.88) as [number, number, number];
      expect(luminance(...colour)).toBeLessThanOrEqual(BRIGHTEST);
      expect(contrast(1, luminance(...colour))).toBeGreaterThan(4.5);
      expect(contrast(luminance(...soft), luminance(...colour))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("keeps a plain colour plain, and spreads a spot", () => {
    const plain = new Uint8ClampedArray(8 * 8 * 4).fill(120);
    soften(plain, 8, 8, 2);
    expect(new Set(plain)).toEqual(new Set([120]));
    const spot = new Uint8ClampedArray(9 * 9 * 4);
    spot[(4 * 9 + 4) * 4] = 255;
    soften(spot, 9, 9, 1);
    expect(spot[(4 * 9 + 4) * 4]).toBeLessThan(60);
    expect(spot[(4 * 9 + 5) * 4]).toBeGreaterThan(0);
  });
});

describe("lyrics", () => {
  const lines = [1000, 4000, 4000, 9000].map((at) => ({ at, text: "la" }));

  it("finds the line sung now", () => {
    expect(lineAt(lines, 0)).toBe(-1);
    expect(lineAt(lines, 1000)).toBe(0);
    expect(lineAt(lines, 8999)).toBe(2);
    expect(lineAt(lines, 99_999)).toBe(3);
    expect(lineAt([], 10)).toBe(-1);
  });
});

it("writes a position", () => {
  expect([clock(0), clock(187_000), clock(3_727_000)]).toEqual(["0:00", "3:07", "1:02:07"]);
});

describe("spring", () => {
  beforeEach(() => {
    window.matchMedia = vi.fn().mockReturnValue({ matches: false });
    document.documentElement.dataset.motion = "on";
  });

  it("goes a little too far, then settles", () => {
    let [value, speed, most] = [0, 0, 0];
    for (let frame = 0; frame < 90; frame++) {
      [value, speed] = step(value, speed, 100, 1 / 60);
      most = Math.max(most, value);
    }
    expect(most).toBeGreaterThan(101);
    expect(most).toBeLessThan(105);
    expect(value).toBeCloseTo(100, 1);
  });

  it("does not move when the animations are off", () => {
    document.documentElement.dataset.motion = "off";
    const seen: number[] = [];
    const rest = vi.fn();
    spring((value) => seen.push(value), rest).to(50);
    expect(seen).toEqual([50]);
    expect(rest).toHaveBeenCalledOnce();
    const node = document.createElement("p");
    node.animate = vi.fn();
    slide([[1, node]])([[1, node]]);
    expect(node.animate).not.toHaveBeenCalled();
  });
});
