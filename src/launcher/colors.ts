// Colours: "#ff8800", "rgb(255, 136, 0)", "hsl(32 100% 50%)".

type Rgb = [number, number, number];

function fromHsl(h: number, s: number, l: number): Rgb {
  const chroma = s * Math.min(l, 1 - l);
  const channel = (n: number) => {
    const k = (n + h / 30) % 12;
    return Math.round(255 * (l - chroma * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [channel(0), channel(8), channel(4)];
}

function toHsl([red, green, blue]: Rgb): Rgb {
  const [r, g, b] = [red / 255, green / 255, blue / 255];
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return [0, 0, Math.round(l * 100)];
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [Math.round(h * 60) % 360, Math.round(s * 100), Math.round(l * 100)];
}

export function parseColor(query: string): Rgb | null {
  const text = query.trim().toLowerCase();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/.exec(text)?.[1];
  if (hex) {
    const full = hex.length === 3 ? [...hex].map((digit) => digit + digit).join("") : hex;
    return [0, 2, 4].map((at) => Number.parseInt(full.slice(at, at + 2), 16)) as Rgb;
  }
  const parts = /^(rgb|hsl)a?\(?\s*(\d{1,3})(?:deg)?[\s,]+(\d{1,3})%?[\s,]+(\d{1,3})%?\s*\)?$/.exec(text);
  if (!parts) return null;
  const [x, y, z] = parts.slice(2).map(Number);
  if (parts[1] === "rgb") return Math.max(x, y, z) <= 255 ? [x, y, z] : null;
  return x <= 360 && y <= 100 && z <= 100 ? fromHsl(x % 360, y / 100, z / 100) : null;
}

/** The three usual notations of a colour. */
export function colorTexts(color: Rgb) {
  const [h, s, l] = toHsl(color);
  return {
    hex: `#${color.map((value) => value.toString(16).padStart(2, "0")).join("")}`,
    rgb: `rgb(${color.join(", ")})`,
    hsl: `hsl(${h}, ${s}%, ${l}%)`,
  };
}
