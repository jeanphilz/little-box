# little-box logo

Official mark: a large rounded-square ring with a smaller solid rounded square
sitting on the bottom-right corner. The primary lockup is the horizontal one
(symbol + outlined wordmark).

Rebuild the SVG masters with `python assets/logo/build.py` (needs
`C:\Windows\Fonts\seguisb.ttf` and fontTools).

## Files

| File | Use |
|---|---|
| `little-box-horizontal.svg` | Primary lockup, light backgrounds |
| `little-box-horizontal-white.svg` | Primary lockup on dark backgrounds |
| `little-box-horizontal-reversed.svg` | Lockup in dark-theme ink `#C5C6C8` |
| `little-box-stacked.svg` | Square formats |
| `little-box-symbol.svg` | Symbol only |
| `little-box-symbol-small.svg` | Symbol at 16–24 px |
| `little-box-wordmark.svg` | Wordmark only |
| `little-box-app-icon.svg` | App icon tile |
| `little-box-*-ui.svg` | `currentColor` versions for the interface |

Black, white and reversed copies sit next to each master.

## Clear space

Keep a clear zone of **1 × the little square** on every side. The zone scales
with the logo.

## Minimum size

| Version | Screen | Print |
|---|---|---|
| Horizontal | 120 px wide | 28 mm wide |
| Stacked | 96 px wide | 22 mm wide |
| Symbol | 24 px | 6 mm |
| Symbol, small cut | 16 px | — |

Below 24 px, use `little-box-symbol-small.svg`.

## Colour

| Name | HEX | RGB | CMYK (approx.) | Use |
|---|---|---|---|---|
| Ink | `#1A1C20` | 26 28 32 | 18 13 0 87 | Logo on light backgrounds |
| Ink, dark UI | `#C5C6C8` | 197 198 200 | 2 1 0 22 | Logo on the dark rail `#0F131B` |
| Paper | `#F6F7F9` | 246 247 249 | 1 1 0 2 | Mark on the ink app-icon tile |
| White | `#FFFFFF` | 255 255 255 | 0 0 0 0 | Reversed logo |
| Dark rail | `#0F131B` | 15 19 27 | 44 30 0 89 | Dark UI background |

These values are the flat-look tokens in `src/flat.css`. The logo stays
one colour. Do not paint it with the accent swatches.

Approved pairs: ink on white or `#F6F7F9` · white or `#C5C6C8` on `#0F131B` or
`#1A1C20` · paper mark on the ink app-icon tile.

## Don'ts

Do not stretch, rotate, recolour outside this palette, add shadows or outlines,
rearrange the lockup, or recreate the wordmark by typing it. The hyphen is a
small rounded square; the dots on the i's are squares.

The wordmark is outlined from Segoe UI Semibold. The font file is not part of
the logo kit.
