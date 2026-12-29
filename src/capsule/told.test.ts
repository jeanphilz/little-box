import { describe, expect, it } from "vitest";

import { cardOf, clock, interrupts, playing, safe, told, weight } from "./told";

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

  it("opens on what it was saying, else on the hour", () => {
    expect(cardOf("music")).toBe("music");
    expect(cardOf("download-0")).toBe("coming");
    expect(cardOf("charge")).toBe("home");
    expect(cardOf()).toBe("home");
  });

  it("lets the charger take the place of the song, never the other way", () => {
    expect(interrupts({ kind: "unplugged", level: 60 }, "music")).toBe(true);
    expect(interrupts({ kind: "unplugged", level: 60 }, "home")).toBe(true);
    expect(interrupts({ kind: "music" }, "home")).toBe(false);
    // The first card already shows its switches.
    expect(interrupts({ kind: "wifi", name: "Home" }, "home")).toBe(false);
    expect(interrupts({ kind: "wifi", name: "Home" }, "timer")).toBe(true);
  });

  it("names the application under who sings", () => {
    const song = playing({
      source: "a",
      app: "Spotify",
      title: "Song",
      artist: "Singer",
      playing: true,
    });
    expect([song.title, song.text, song.note]).toEqual(["Song", "Singer", "Spotify"]);
  });

  it("says a low battery with its level", () => {
    const low = told({ kind: "low", level: 12 });
    expect(low?.id).toBe("low");
    expect(low?.end).toContain("12%");
  });
});
