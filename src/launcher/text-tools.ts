// Small text tools: "uuid", "password 24", "upper hello", "base64 hello".

import { fold } from "./match";

/** No look-alikes (0/O, 1/l/I). */
const SIGNS = "abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!#$%&*+-=?@_";

export function password(length: number) {
  // Bytes over the last full round are drawn again, so that no sign is favoured.
  const fair = 256 - (256 % SIGNS.length);
  let text = "";
  while (text.length < length) {
    for (const byte of crypto.getRandomValues(new Uint8Array(length * 2))) {
      if (byte < fair && text.length < length) text += SIGNS[byte % SIGNS.length];
    }
  }
  return text;
}

const bytes = (text: string) => new TextEncoder().encode(text);

function decode(text: string) {
  const raw = Uint8Array.from(atob(text.trim()), (char) => char.charCodeAt(0));
  return new TextDecoder("utf-8", { fatal: true }).decode(raw);
}

const slug = (text: string) =>
  fold(text)
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .replace(/^-|-$/g, "");

export type ToolName = "uuid" | "password" | "upper" | "lower" | "slug" | "base64" | "decode" | "url" | "unurl";

const TOOLS: { id: ToolName; words: string[]; run: (text: string) => string }[] = [
  { id: "upper", words: ["upper", "uppercase", "majuscules", "majuscule", "mayusculas", "maiusculas"], run: (text) => text.toUpperCase() },
  { id: "lower", words: ["lower", "lowercase", "minuscules", "minuscule", "minusculas"], run: (text) => text.toLowerCase() },
  { id: "slug", words: ["slug"], run: slug },
  { id: "base64", words: ["base64"], run: (text) => btoa(String.fromCharCode(...bytes(text))) },
  { id: "decode", words: ["unbase64", "debase64"], run: decode },
  { id: "url", words: ["urlencode"], run: encodeURIComponent },
  { id: "unurl", words: ["urldecode"], run: decodeURIComponent },
];

export interface ToolAnswer {
  tool: ToolName;
  text: string;
}

export function useTool(query: string): ToolAnswer | null {
  const [, first = "", rest = ""] = /^\s*(\S+)\s*([\s\S]*)$/.exec(query) ?? [];
  const word = fold(first);
  if (["uuid", "guid"].includes(word) && !rest) return { tool: "uuid", text: crypto.randomUUID() };
  if (["password", "mdp", "motdepasse", "contrasena", "senha"].includes(word) && /^\d{0,3}$/.test(rest)) {
    const length = Math.min(128, Math.max(8, Number(rest) || 20));
    return { tool: "password", text: password(length) };
  }
  const tool = rest && TOOLS.find(({ words }) => words.includes(word));
  if (!tool) return null;
  try {
    return { tool: tool.id, text: tool.run(rest) };
  } catch {
    // Not base64, or not an encoded address.
    return null;
  }
}
