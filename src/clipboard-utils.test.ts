import { describe, expect, it } from "vitest";

import { type ClipItem, filterClips } from "./clipboard-utils";

const ITEMS: ClipItem[] = [
  {
    id: 1,
    text: "Hello from E2E test",
    files: [],
    pinned: false,
    copiedAt: 1,
    image: null,
  },
  {
    id: 2,
    text: "Café résumé éàü",
    files: [],
    pinned: true,
    copiedAt: 2,
    image: null,
  },
  {
    id: 3,
    text: "",
    files: ["/home/user/Documents/notes.txt"],
    pinned: false,
    copiedAt: 3,
    image: null,
  },
  {
    id: 4,
    text: "",
    files: [],
    pinned: false,
    copiedAt: 4,
    image: { width: 1280, height: 720, size: 4096 },
  },
];

describe("filterClips", () => {
  it("returns all items when query is empty or whitespace", () => {
    expect(filterClips(ITEMS, "")).toEqual(ITEMS);
    expect(filterClips(ITEMS, "   ")).toEqual(ITEMS);
  });

  it("matches text items case- and accent-insensitively across multiple words", () => {
    expect(filterClips(ITEMS, "hello test").map((item) => item.id)).toEqual([1]);
    expect(filterClips(ITEMS, "eau").map((item) => item.id)).toEqual([2]);
    expect(filterClips(ITEMS, "cafe resume").map((item) => item.id)).toEqual([2]);
  });

  it("matches file paths and image metadata", () => {
    expect(filterClips(ITEMS, "notes.txt").map((item) => item.id)).toEqual([3]);
    expect(filterClips(ITEMS, "1280x720").map((item) => item.id)).toEqual([4]);
    expect(filterClips(ITEMS, "screenshot", "screenshot").map((item) => item.id)).toEqual([4]);
  });

  it("returns empty array when nothing matches", () => {
    expect(filterClips(ITEMS, "nonexistent-needle")).toEqual([]);
  });
});
