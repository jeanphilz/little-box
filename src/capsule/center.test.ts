import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { nextMinutes } from "./center";

describe("the duration of the timer", () => {
  it("goes by larger steps as it grows, and comes back by the same ones", () => {
    const up = [1];
    while (up[up.length - 1] < 90) up.push(nextMinutes(up[up.length - 1], 1));
    expect(up).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 75, 90,
    ]);
    const down = [90];
    while (down[down.length - 1] > 1) down.push(nextMinutes(down[down.length - 1], -1));
    expect(down.reverse()).toEqual(up);
  });

  it("stays between a minute and a day", () => {
    expect(nextMinutes(1, -1)).toBe(1);
    expect(nextMinutes(24 * 60, 1)).toBe(24 * 60);
    expect(nextMinutes(13, 1)).toBe(15);
    expect(nextMinutes(13, -1)).toBe(10);
  });
});
