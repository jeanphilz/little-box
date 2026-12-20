import { describe, expect, it } from "vitest";

import { fileIcon } from "./icons";
import { engineInfo, validTemplate } from "./search-engines";

describe("search engines", () => {
  it("accepts only an http(s) address with {query} after the host", () => {
    expect(validTemplate("https://example.com/search?q={query}")).toBe(true);
    expect(validTemplate("  http://example.com/?q={query}&x=1 ")).toBe(true);
    for (const bad of [
      "",
      "example.com/?q={query}",
      "ftp://example.com/?q={query}",
      "https://example.com/",
      "https://{query}.example.com/",
      "https://example.com{query}",
      "https://exa mple.com/?q={query}",
    ]) {
      expect(validTemplate(bad), bad).toBe(false);
    }
  });

  it("shows the chosen engine, the default for an unusable choice", () => {
    expect(engineInfo({ searchEngine: "duckduckgo", searchUrl: "" }).name).toBe("DuckDuckGo");
    expect(engineInfo({ searchEngine: "nope", searchUrl: "" }).id).toBe("google");
    expect(engineInfo({ searchEngine: "custom", searchUrl: "nonsense" }).id).toBe("google");
    const custom = engineInfo({
      searchEngine: "custom",
      searchUrl: "https://search.example.org/?q={query}",
    });
    expect(custom).toEqual({
      id: "custom",
      name: "search.example.org",
      host: "search.example.org",
    });
  });
});

describe("file icons", () => {
  it("follow the extension", () => {
    expect(fileIcon("photo.PNG")).toBe("image");
    expect(fileIcon("song.mp3")).toBe("music");
    expect(fileIcon("a.tar.gz")).toBe("archive");
    expect(fileIcon("main.rs")).toBe("code");
    expect(fileIcon("notes.md")).toBe("text");
    expect(fileIcon("README")).toBe("file");
  });
});
