// Pure filtering helpers for the clipboard history popup.

import { fold } from "./launcher/match";

export interface ClipItem {
  id: number;
  text: string;
  files: string[];
  pinned: boolean;
  /** Milliseconds since 1970; 0 if unknown. */
  copiedAt: number;
  image: { width: number; height: number; size: number } | null;
}

/** Filters clipboard items by case- and accent-insensitive multi-word query. */
export function filterClips(items: ClipItem[], query: string, imageWord = "image"): ClipItem[] {
  const terms = fold(query).split(/\s+/).filter(Boolean);
  if (!terms.length) return items;
  return items.filter((item) => {
    if (item.image) {
      const { width, height } = item.image;
      const haystack = fold(`${width}x${height} ${width} × ${height} image ${imageWord}`);
      return terms.every((term) => haystack.includes(term));
    }
    if (item.files.length) {
      const haystack = fold(item.files.join("\n"));
      return terms.every((term) => haystack.includes(term));
    }
    return terms.every((term) => fold(item.text).includes(term));
  });
}
