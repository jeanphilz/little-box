import { describe, expect, it } from "vitest";

import { tourModules } from "./tour";

const names = (os: "windows" | "linux", keyboardEngine: boolean) =>
  tourModules({ os, keyboardEngine, wayland: false, command: "little-box" }).map(
    (module) => module.name,
  );

describe("tourModules", () => {
  it("shows every feature on Windows", () => {
    expect(names("windows", false)).toContain("accents");
    expect(names("windows", false)).toHaveLength(10);
  });

  it("leaves out the keyboard features of a Linux without the engine", () => {
    expect(names("linux", false)).toEqual(["launcher", "clipboard", "disk", "memory", "hotcoffee"]);
    expect(names("linux", true)).toHaveLength(10);
  });
});
