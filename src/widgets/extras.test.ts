import { describe, expect, it } from "vitest";

import { cityOf, duration, lasting, nextStep, spent, timeIn } from "./extras";
import { MINUTE } from "./face";

describe("timer", () => {
  it("counts what was kept and what runs", () => {
    expect(spent({ total: 0, kept: 2000, since: null }, 9000)).toBe(2000);
    expect(spent({ total: 0, kept: 2000, since: 4000 }, 9000)).toBe(7000);
    // The hour of the computer went back.
    expect(spent({ total: 0, kept: 2000, since: 9000 }, 4000)).toBe(2000);
  });

  it("writes hours only when there are some", () => {
    expect(duration(65_000)).toBe("1:05");
    expect(duration(64_200, true)).toBe("1:05");
    expect(duration(3_723_000)).toBe("1:02:03");
  });

  it("goes from the stopwatch to two hours", () => {
    expect(nextStep(5 * MINUTE, 1)).toBe(10 * MINUTE);
    expect(nextStep(MINUTE, -1)).toBe(0);
    expect(nextStep(0, -1)).toBe(0);
    expect(nextStep(120 * MINUTE, 1)).toBe(120 * MINUTE);
  });
});

describe("world clock", () => {
  it("reads the hour and the day over there", () => {
    const at = new Date("2026-12-29T23:30:00Z");
    expect(timeIn("Asia/Tokyo", at)).toMatchObject({ hour: 8, minute: 30 });
    expect(timeIn("Asia/Tokyo", at)!.day - timeIn("America/New_York", at)!.day).toBe(1);
    expect(timeIn("Europe/London", new Date("2026-12-29T00:05:00Z"))?.hour).toBe(0);
    expect(timeIn("Nowhere/None", at)).toBeNull();
  });

  it("names the city", () => {
    expect(cityOf("America/New_York")).toBe("New York");
    expect(cityOf("America/Argentina/Buenos_Aires")).toBe("Buenos Aires");
  });
});

describe("screen time", () => {
  it("writes the hours when there are some", () => {
    expect(lasting(59 * 60)).toBe("59m");
    expect(lasting(2 * 3600)).toBe("2h");
    expect(lasting(2 * 3600 + 5 * 60)).toBe("2h 05");
  });
});
