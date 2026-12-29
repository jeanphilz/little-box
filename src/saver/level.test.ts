import { describe, expect, it } from "vitest";

import { follow, height } from "./level";

describe("the bars of the screen saver", () => {
  it("draw nothing in silence, and never leave their place", () => {
    expect(height(0)).toBe(0);
    expect(height(-1)).toBe(0);
    expect(height(3)).toBe(1);
  });

  it("rise faster than they fall", () => {
    const up = follow(0, 1);
    const down = 1 - follow(1, 0);
    expect(up).toBeGreaterThan(down * 2);
  });
});
