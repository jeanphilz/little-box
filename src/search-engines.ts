// Web search engines offered by the launcher. The addresses live in Rust
// (`lb_core::websearch`); here only what is shown.

export const CUSTOM = "custom";

export const ENGINES = [
  { id: "google", name: "Google", host: "google.com" },
  { id: "duckduckgo", name: "DuckDuckGo", host: "duckduckgo.com" },
  { id: "bing", name: "Bing", host: "bing.com" },
  { id: "brave", name: "Brave Search", host: "search.brave.com" },
  { id: "ecosia", name: "Ecosia", host: "ecosia.org" },
  { id: "startpage", name: "Startpage", host: "startpage.com" },
  { id: "qwant", name: "Qwant", host: "qwant.com" },
] as const;

/** Same rule as the Rust side: `http(s)`, and `{query}` after the host. */
export function validTemplate(template: string) {
  const match = /^https?:\/\/([^/?#\s]+)([/?#]\S*)$/i.exec(template.trim());
  return !!match && !match[1].includes("{query}") && match[2].includes("{query}");
}

export interface SearchChoice {
  searchEngine: string;
  searchUrl: string;
}

/** Engine to show for a launcher configuration; an unusable custom address
 * shows the default engine, as the Rust side searches with it. */
export function engineInfo({ searchEngine, searchUrl }: SearchChoice) {
  if (searchEngine === CUSTOM && validTemplate(searchUrl)) {
    const host = new URL(searchUrl.trim().replace("{query}", "")).hostname;
    return { id: CUSTOM, name: host, host };
  }
  return ENGINES.find((engine) => engine.id === searchEngine) ?? ENGINES[0];
}
