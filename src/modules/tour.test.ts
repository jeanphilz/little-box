import { describe, expect, it } from "vitest";

import { tourPages } from "./tour";

const names = (os: "windows" | "linux", keyboardEngine: boolean, hidden: string[] = []) =>
  tourPages({ os, keyboardEngine, wayland: false, command: "little-box" }, (name) =>
    hidden.includes(name),
  ).flatMap(({ modules }) => modules.map(({ name }) => name));

describe("tourPages", () => {
  it("shows every feature on Windows, on three pages", () => {
    expect(names("windows", false)).toContain("accents");
    expect(names("windows", false)).toHaveLength(14);
    expect(
      tourPages({ os: "windows", keyboardEngine: false, wayland: false, command: "" }),
    ).toHaveLength(3);
  });

  it("leaves out the keyboard features of a Linux without the engine", () => {
    expect(names("linux", false)).toEqual([
      "launcher",
      "clipboard",
      "colorpicker",
      "widgets",
      "capsule",
      "player",
      "hotcoffee",
      "disk",
      "memory",
    ]);
    expect(names("linux", true)).toHaveLength(14);
  });

  it("leaves out what the service hides", () => {
    expect(names("windows", false, ["disk", "memory", "keydisplay", "keytest"])).toHaveLength(10);
    expect(names("windows", false, ["widgets"])).not.toContain("capsule");
  });
});
