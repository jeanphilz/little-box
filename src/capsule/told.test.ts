import { describe, expect, it } from "vitest";

import { clock, safe, told, weight } from "./told";

describe("what the capsule tells", () => {
  it("writes the time left without needless hours", () => {
    expect(clock(245_000)).toBe("4:05");
    expect(clock(3_727_000)).toBe("1:02:07");
  });

  it("writes sizes in the unit that suits them", () => {
    expect(weight(12_400_000)).toBe("12.4 MB");
    expect(weight(350_000)).toBe("350 kB");
  });

  it("never lets a name become markup", () => {
    expect(safe('<img src="x">')).toBe("&#60;img src=&#34;x&#34;&#62;");
  });

  it("says a low battery with its level", () => {
    const low = told({ kind: "low", level: 12 });
    expect(low?.id).toBe("low");
    expect(low?.end).toContain("12%");
  });
});
