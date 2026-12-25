import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { check } from "./snippets";

describe("abbreviations", () => {
  it("refuses what could not work", () => {
    expect(check("", [], true)?.problem).toBe("empty");
    expect(check("a b", [], true)?.problem).toBe("spaces");
    expect(check("x".repeat(33), [], true)?.problem).toBe("long");
    expect(check(";sig", [";sig"], true)?.problem).toBe("taken");
  });

  it("sees the ones that hide each other, only when they fire at once", () => {
    expect(check(";sign", [";sig"], true)).toEqual({ problem: "hidden", other: ";sig" });
    expect(check(";s", [";sig"], true)).toEqual({ problem: "hidden", other: ";sig" });
    expect(check(";sign", [";sig"], false)).toBeNull();
  });

  it("warns about a short one without a sign", () => {
    expect(check("ab", [], true)?.problem).toBe("short");
    expect(check(";a", [], true)).toBeNull();
  });
});
