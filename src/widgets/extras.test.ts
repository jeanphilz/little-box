import { describe, expect, it } from "vitest";

import {
  cityOf,
  countdown,
  daysLeft,
  duration,
  inDays,
  lasting,
  network,
  nextStep,
  spent,
  timeIn,
  type Wifi,
} from "./extras";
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

describe("countdown", () => {
  it("counts days of the calendar, not hours", () => {
    expect(daysLeft("2027-01-02", new Date(2027, 0, 1, 23, 59))).toBe(1);
    expect(daysLeft("2027-01-01", new Date(2027, 0, 1, 23, 59))).toBe(0);
    expect(daysLeft("2026-12-31", new Date(2027, 0, 1))).toBe(-1);
    // Across a change of hour.
    expect(daysLeft("2027-04-01", new Date(2027, 2, 1))).toBe(31);
    for (const wrong of ["", "2027-02-30", "2027-13-01", "tomorrow"])
      expect(daysLeft(wrong)).toBeNull();
  });

  it("puts the number apart, in the order of the language", () => {
    expect(inDays(12, "en")).toEqual({ before: "in", count: "12", after: "days", isWord: false });
    expect(inDays(-12, "en")).toEqual({
      before: "",
      count: "12",
      after: "days ago",
      isWord: false,
    });
    expect(inDays(1234, "en").count).toBe("1,234");
    expect(inDays(0, "fr")).toMatchObject({ count: "aujourd’hui", isWord: true });
    expect(inDays(1, "en")).toMatchObject({ count: "tomorrow", isWord: true });
  });

  it("asks for a date until there is one", () => {
    document.documentElement.lang = "en";
    const tile = document.createElement("div");
    const chosen = { date: "", name: "Trip" };
    const face = countdown(tile, () => chosen);
    face.draw("small");
    expect(tile.querySelector(".empty")).not.toBeNull();
    chosen.date = "2099-01-01";
    face.draw("small");
    expect(tile.querySelector("b")?.textContent).toBe("Trip");
  });
});

describe("network", () => {
  it("names the network, or says why there is none", async () => {
    const tile = document.createElement("div");
    let wifi: Wifi | null = { on: true, name: "Home" };
    const face = network(tile, async <T>() => wifi as T);
    await face.refresh();
    expect(tile.querySelector("strong")?.textContent).toBe("Home");
    wifi = { on: true, name: null };
    await face.refresh();
    expect(tile.querySelector(".is-off strong")?.textContent).toBe("Not connected");
    wifi = { on: false, name: null };
    await face.refresh();
    expect(tile.querySelector(".is-off strong")?.textContent).toBe("Off");
    wifi = null;
    await face.refresh();
    expect(tile.querySelector(".empty")).not.toBeNull();
  });
});
