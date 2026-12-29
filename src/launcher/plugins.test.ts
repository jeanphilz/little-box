import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { translate } from "../i18n";
import type { Config } from "../state";
import { colorTexts, parseColor } from "./colors";
import { emoji } from "./emoji";
import { fold, match } from "./match";
import { type Context, parse, plugins, suggest, type Suggestion, together } from "./plugins";
import { password, useTool } from "./text-tools";
import { readTime, week } from "./time";
import { convert } from "./units";
import { HINTS } from "./view";

function context(disabledPlugins: string[] = [], os = "windows"): Context {
  const links = [{ keyword: "yt", name: "YouTube", url: "https://example.com/?q={query}" }];
  const enabled = { enabled: false };
  const config = {
    accents: enabled,
    remap: enabled,
    keyDisplay: enabled,
    snippets: enabled,
    clipboard: { enabled: true },
    hotCoffee: { enabled: true },
    widgets: {
      enabled: false,
      tiles: [],
      screen: "",
      place: null,
      note: "",
      photos: "",
      zones: [],
      capsule: {
        enabled: false,
        corner: "top-right",
        front: true,
        stays: false,
        sound: true,
        without: [],
      },
      player: { enabled: false, place: null },
    },
    launcher: { disabledPlugins, links },
  } as unknown as Config;
  return { config, language: "en", os };
}

const best = (query: string, about = context()) => {
  const { scope, text } = parse(query, about);
  return suggest(scope, text, about).sort((a, b) => b.score - a.score)[0];
};

describe("rows of the system", () => {
  it("finds the Recycle Bin, in every language", () => {
    for (const query of ["trash", "recycle bin", "corbeille", "papelera", "/recycle"]) {
      expect(best(query)?.action, query).toEqual({ do: "open", path: "shell:RecycleBinFolder" });
    }
    expect(best("trash", context([], "linux")).action).toEqual({ do: "open", path: "trash:///" });
  });

  it("leads to the clipboard history, unless it is off", () => {
    const leads = (about: Context) =>
      suggest(null, "presse papiers", about).some(
        ({ action }) => action.do === "fill" && action.text === ",",
      );
    expect(leads(context())).toBe(true);
    const off = context();
    off.config.clipboard.enabled = false;
    expect(leads(off)).toBe(false);
    expect(leads(context(["clipboard"]))).toBe(false);
  });

  const row = (
    key: string,
    group?: string,
    plugin: Suggestion["plugin"] = "files",
  ): Suggestion => ({
    key,
    group,
    plugin,
    icon: "app",
    title: key,
    detail: "Discord.exe",
    score: 0,
    action: { do: "none" },
  });
  const keys = (rows: Suggestion[]) => together(rows).map(({ key }) => key);

  it("shows the windows of a program with it, first", () => {
    const [first, second, third] = ["w1", "w2", "w3"].map((key) => row(key, "discord", "windows"));
    const app = row("discord", "discord");
    expect(keys([app, row("file"), first])).toEqual(["w1", "discord", "file"]);
    expect(keys([first, row("file"), second, app])).toEqual(["w1", "w2", "discord", "file"]);
    expect(keys([row("file"), first, app, second, third])).toEqual([
      "file",
      "w1",
      "windows:discord",
      "discord",
    ]);
    expect(together([first, second, third])[1].action).toEqual({ do: "fill", text: "<Discord" });
    expect(keys([app, row("file")])).toEqual(["discord", "file"]);
  });

  it("leaves room to the other results", () => {
    const many = Array.from({ length: 9 }, (_, index) => row(`w${index}`, `p${index}`, "windows"));
    expect(keys([...many, row("file")])).toEqual(["w0", "w1", "w2", "w3", "file"]);
  });
});

describe("matching", () => {
  it("ignores accents and case, and wants every word", () => {
    expect(fold("Éteindre l'Œuvre")).toBe("eteindre l'oeuvre");
    const fenScore = match("fen", "Autre fenêtre");
    expect(fenScore).toBeDefined();
    expect(match("eteindre", "Éteindre")).toBeGreaterThan(fenScore ?? -Infinity);
    expect(match("wifi", "Wi-Fi", "wifi")).toBeDefined();
    expect(match("shut now", "Shut down")).toBeUndefined();
  });
});

describe("units", () => {
  const value = (query: string) => convert(query).results[0]?.value;

  it("converts, whatever the language of the question", () => {
    expect(value("5 km in mi")).toBeCloseTo(3.106856, 5);
    expect(value("1,5 km en m")).toBeCloseTo(1500);
    expect(value("72 f to c")).toBeCloseTo(22.2222, 3);
    expect(value("-40 °C = °F")).toBeCloseTo(-40);
    expect(value("3 Go en Mo")).toBeCloseTo(3000);
    expect(value("10 in in cm")).toBeCloseTo(25.4);
    expect(value("1 000 m to km")).toBeCloseTo(1);
    expect(value("2 heures en minutes")).toBeCloseTo(120);
  });

  it("offers usual units without a target, and leaves the rest alone", () => {
    expect(convert("5 kg").results.map((result) => result.unit)).toEqual(["lb", "g", "oz"]);
    for (const query of ["5 kg to km", "7 zip", "5 + 3", "km", "2026 report"]) {
      expect(convert(query).results).toEqual([]);
    }
  });
});

describe("colours", () => {
  it("reads the three notations", () => {
    const parsed = parseColor("#f80");
    if (!parsed) throw new Error("expected #f80 to parse");
    expect(colorTexts(parsed)).toEqual({
      hex: "#ff8800",
      rgb: "rgb(255, 136, 0)",
      hsl: "hsl(32, 100%, 50%)",
    });
    expect(parseColor("rgb(255, 136, 0)")).toEqual([255, 136, 0]);
    expect(parseColor("hsl(120 100% 50%)")).toEqual([0, 255, 0]);
    expect(parseColor("#ff88")).toBeNull();
    expect(parseColor("rgb(300, 0, 0)")).toBeNull();
  });
});

describe("time", () => {
  const now = new Date(2026, 11, 25, 12);

  it("adds to a date and counts the days", () => {
    expect(readTime("today + 10 days", now)).toMatchObject({ kind: "day", days: 10 });
    expect(readTime("aujourd'hui + 1 semaine", now)).toMatchObject({ kind: "day", days: 7 });
    expect(readTime("2027-01-01", now)).toMatchObject({ kind: "day", days: 7 });
    expect(readTime("2027-02-31", now)).toBeNull();
    expect(week(new Date(2027, 0, 1))).toBe(53);
  });

  it("knows cities, and not every word that starts like a question", () => {
    expect(readTime("time tokyo", now)).toMatchObject({ kind: "city", zone: "Asia/Tokyo" });
    expect(readTime("heure à Londres", now)).toMatchObject({ kind: "city", zone: "Europe/London" });
    for (const query of ["times", "database", "timer app", "date file"])
      expect(readTime(query, now)).toBeNull();
  });
});

describe("text tools", () => {
  it("transforms the text", () => {
    expect(useTool("upper Hello you")?.text).toBe("HELLO YOU");
    expect(useTool("slug Été à Paris !")?.text).toBe("ete-a-paris");
    expect(useTool("base64 é")?.text).toBe("w6k=");
    expect(useTool("unbase64 w6k=")?.text).toBe("é");
    expect(useTool("unbase64 ***")).toBeNull();
    expect(useTool("uuid")?.text).toMatch(/^[0-9a-f-]{36}$/);
    expect(useTool("upper")).toBeNull();
  });

  it("makes passwords of the length asked", () => {
    expect(useTool("password 32")?.text).toHaveLength(32);
    expect(useTool("password 2")?.text).toHaveLength(8);
    expect(password(20)).not.toBe(password(20));
  });
});

describe("plugins", () => {
  beforeEach(() => translate("en"));

  it("limits the search with a sign", () => {
    expect(parse(":heart", context())).toEqual({ scope: "emoji", text: "heart" });
    expect(parse("?", context())).toEqual({ scope: "help", text: "" });
    expect(parse("notes", context())).toEqual({ scope: null, text: "notes" });
    expect(parse(":heart", context(["emoji"])).scope).toBeNull();
  });

  it("answers what is typed", () => {
    expect(best("yt cats")?.action).toEqual({ do: "link", keyword: "yt", query: "cats" });
    expect(best("yt")?.action).toEqual({ do: "fill", text: "yt " });
    expect(best("example.com/a")?.action).toEqual({
      do: "address",
      address: "https://example.com/a",
    });
    expect(best(":heart")?.action).toEqual({ do: "paste", text: "❤️" });
    expect(best("restart")?.action).toEqual({ do: "session", id: "restart", confirm: true });
    expect(best("bluetooth")?.action).toEqual({ do: "address", address: "ms-settings:bluetooth" });
  });

  it("puts the closest sign first, in every language", () => {
    for (const word of ["coeur", "corazon", "coracao"])
      expect(best(`:${word}`)?.action).toEqual({ do: "paste", text: "❤️" });
  });

  it("does not take a file name for an address", () => {
    for (const name of ["notes.txt", "main.rs", "report.pdf"]) {
      expect(suggest(null, name, context()).some(({ key }) => key === "address")).toBe(false);
    }
  });

  it("says nothing for a plugin that is off or missing on this system", () => {
    expect(best("yt cats", context(["links"]))).toBeUndefined();
    expect(best("bluetooth", context([], "linux"))).toBeUndefined();
    expect(plugins("linux").some(({ id }) => id === "system")).toBe(false);
  });

  it("offers to switch a module to its other state", () => {
    const titles = suggest("commands", "", context()).map(({ title }) => title);
    expect(titles).toContain("Switch off: Hot Coffee");
    expect(titles).toContain("Switch on: Text expander");
  });

  it("has a word for every sign, without duplicates", () => {
    const signs = emoji();
    expect(signs.every(({ name }) => name)).toBe(true);
    expect(new Set(signs.map(({ sign }) => sign)).size).toBe(signs.length);
  });

  it("keeps 'heart' in colored and broken heart emoji titles", () => {
    const rows = suggest("emoji", "heart", context());
    const titles = rows.map(({ title }) => title);
    expect(titles).toContain("heart");
    expect(titles).toContain("blue heart");
    expect(titles).toContain("green heart");
    expect(titles).toContain("yellow heart");
    expect(titles).toContain("purple heart");
    expect(titles).toContain("black heart");
    expect(titles).toContain("broken heart");
    const blue = rows.find(({ title }) => title === "blue heart");
    expect(blue?.detail).not.toContain("heart");
    expect(blue?.detail).not.toContain("blue");
  });

  it("uses search footer hint for web search actions", () => {
    expect(HINTS.web).toBe("launcher.keys.search");
    expect(HINTS.link).toBe("launcher.keys.search");
    expect(HINTS.session).toBe("launcher.keys.run");
  });

  it("uses consistent icons and separate prefix badges in help list", () => {
    const rows = suggest("help", "", context());
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) {
      expect(row.sign).toBeUndefined();
      expect(row.icon).toBeTruthy();
    }
    const byId = new Map(rows.map((row) => [row.plugin, row]));
    expect(byId.get("files")?.prefix).toBe("/");
    expect(byId.get("windows")?.prefix).toBe("<");
    expect(byId.get("calculator")?.prefix).toBe("=");
    expect(byId.get("units")?.prefix).toBeUndefined();
    expect(byId.get("clipboard")?.prefix).toBe(",");
    expect(byId.get("snippets")?.prefix).toBe(";");
    expect(byId.get("emoji")?.prefix).toBe(":");
    expect(byId.get("commands")?.prefix).toBe(">");
  });
});

describe("music", () => {
  const playing = () => {
    const about = context();
    about.config.launcher.media = true;
    return about;
  };

  it("controls what plays, from the keyboard", () => {
    expect(best("pause", playing())?.action).toEqual({ do: "music", command: "pause" });
    expect(best("next title", playing())?.action).toEqual({ do: "music", command: "next" });
    expect(best("suivant", playing())?.action).toEqual({ do: "music", command: "next" });
  });

  it("offers nothing when the launcher does not follow the music", () => {
    expect(best("suivant", context())?.plugin).not.toBe("media");
  });
});

describe("quick controls", () => {
  const radios = { wifi: true, bluetooth: null };

  it("offers the opposite of the present state", () => {
    expect(best("wifi", { ...context(), radios })?.action).toEqual({
      do: "radio",
      radio: "wifi",
      on: false,
    });
    expect(best("wi-fi", { ...context(), radios: { ...radios, wifi: false } })?.action).toEqual({
      do: "radio",
      radio: "wifi",
      on: true,
    });
  });

  it("comes before the files that have the same name", () => {
    // What a file opened often can reach (`score_file` in lb_core::search).
    const FILE = 1600;
    for (const typed of ["wif", "wifi", "wi-fi", "le wifi", "Wi-Fi", "activer le wifi"]) {
      const first = best(typed, { ...context(), radios });
      expect(first?.key, typed).toBe("radio:wifi");
      expect(first?.score, typed).toBeGreaterThan(FILE);
    }
    expect(best("volume", context())?.score).toBeGreaterThan(FILE);
  });

  it("does not offer a radio that the computer cannot switch", () => {
    expect(
      suggest(null, "bluetooth", { ...context(), radios }).some(
        ({ key }) => key === "radio:bluetooth",
      ),
    ).toBe(false);
    expect(suggest(null, "wifi", context()).some(({ key }) => key === "radio:wifi")).toBe(false);
  });

  it("sets the volume of the computer", () => {
    expect(best("volume 40", context())?.action).toEqual({
      do: "sound",
      command: "set",
      level: 40,
    });
    expect(best("vol 250 %", context())?.action).toEqual({
      do: "sound",
      command: "set",
      level: 100,
    });
    expect(best("volume up", context())?.action).toEqual({ do: "sound", command: "up" });
    expect(best("volume", context())?.action).toEqual({ do: "sound", command: "up" });
  });
});
