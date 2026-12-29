// Pure filtering helpers for the clipboard history popup.

import { match } from "./launcher/match";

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
  const trimmed = query.trim();
  if (!trimmed) return items;
  return items.filter((item) => {
    if (item.image) {
      const { width, height } = item.image;
      const haystack = `${width}x${height} ${width} × ${height} image ${imageWord}`;
      return match(trimmed, haystack) !== undefined;
    }
    if (item.files.length) {
      return item.files.some((path) => match(trimmed, path) !== undefined);
    }
    return match(trimmed, item.text) !== undefined;
  });
}
