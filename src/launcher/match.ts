// Comparison of names on the page side, for the plugins that need nothing from
// Rust. The scores follow the scale of `lb_core::search`.

const LETTERS: Record<string, string> = { œ: "oe", æ: "ae", ß: "ss", ø: "o", ł: "l", đ: "d", ı: "i" };

/** Lower case, without accents. */
export function fold(text: string) {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{Mn}/gu, "")
    .replace(/[œæßøłđı]/g, (letter) => LETTERS[letter]);
}

/** Every word of the query must start a word of the name or of the keywords.
 * `undefined` without a match; the name counts more than the keywords. */
export function match(query: string, name: string, keywords = "") {
  const terms = fold(query).split(/\s+/).filter(Boolean);
  const title = fold(name);
  const names = title.split(/[^\p{L}\p{N}]+/u);
  const others = fold(keywords).split(/[^\p{L}\p{N}]+/u);
  let total = 0;
  for (const term of terms) {
    if (title.startsWith(term)) total += 1000;
    else if (names.some((word) => word.startsWith(term))) total += 600;
    // The first keywords are the closest to the name.
    else if (others.includes(term)) total += 560 - Math.min(others.indexOf(term), 40);
    else if (term.length > 1 && others.some((word) => word.startsWith(term))) total += 400;
    else return undefined;
  }
  return total - Math.min(title.length, 200);
}
