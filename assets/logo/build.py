"""Build the official little-box logo masters.

The approved mark is the overlap symbol: a large rounded-square ring with a
smaller solid rounded square sitting on the bottom-right corner.
"""
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "demo" / "logo-concepts"))
from build_concepts import FONT, Wordmark  # noqa: E402

OUT = Path(__file__).resolve().parent
INK = "#1A1C20"
INK_DARK = "#C5C6C8"
PAPER = "#F6F7F9"
WHITE = "#FFFFFF"
BLACK = "#000000"


def rrect(x: float, y: float, w: float, h: float, r: float) -> str:
    r = min(r, w / 2, h / 2)
    return (
        f"M {x + r:g} {y:g} H {x + w - r:g} "
        f"A {r:g} {r:g} 0 0 1 {x + w:g} {y + r:g} "
        f"V {y + h - r:g} "
        f"A {r:g} {r:g} 0 0 1 {x + w - r:g} {y + h:g} "
        f"H {x + r:g} "
        f"A {r:g} {r:g} 0 0 1 {x:g} {y + h - r:g} "
        f"V {y + r:g} "
        f"A {r:g} {r:g} 0 0 1 {x + r:g} {y:g} Z"
    )


def ring_paths(ox: float, oy: float, size: float, stroke: float, rx_out: float, rx_in: float) -> str:
    outer = rrect(ox, oy, size, size, rx_out)
    inner = rrect(ox + stroke, oy + stroke, size - 2 * stroke, size - 2 * stroke, rx_in)
    return f"{outer} {inner}"


def symbol_body(
    fill: str,
    *,
    ox: float,
    oy: float,
    size: float,
    stroke: float,
    rx_out: float,
    rx_in: float,
    lx: float,
    ly: float,
    lsize: float,
    lrx: float,
) -> str:
    ring = ring_paths(ox, oy, size, stroke, rx_out, rx_in)
    little = rrect(lx, ly, lsize, lsize, lrx)
    return (
        f'  <path fill="{fill}" fill-rule="evenodd" d="{ring}"/>\n'
        f'  <path fill="{fill}" d="{little}"/>\n'
    )


# Approved large mark (var-f-refined). Optical shift up-left; hole stays clear.
LARGE = dict(ox=16, oy=14, size=180, stroke=34, rx_out=36, rx_in=16, lx=154, ly=152, lsize=80, lrx=18)

# Small-size cut: thicker ring, larger hole, larger little box, same idea.
SMALL = dict(ox=12, oy=10, size=188, stroke=42, rx_out=32, rx_in=12, lx=150, ly=148, lsize=90, lrx=16)

# Reversed: slightly thinner so white-on-dark does not bloom heavier than the ink mark.
REVERSED = dict(ox=17, oy=15, size=178, stroke=31, rx_out=36, rx_in=17, lx=157, ly=155, lsize=76, lrx=17)


def svg_doc(view: str, title: str, body: str, width: float, height: float) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}" '
        f'width="{width:g}" height="{height:g}" role="img" aria-labelledby="title">\n'
        f'  <title id="title">{title}</title>\n'
        f"{body}"
        f"</svg>\n"
    )


def write(name: str, content: str) -> Path:
    path = OUT / name
    path.write_text(content, encoding="utf-8")
    return path


def symbol_svg(title: str, fill: str, geom: dict) -> str:
    return svg_doc("0 0 256 256", title, symbol_body(fill, **geom), 256, 256)


def wordmark_paths(fill: str, origin_x: float, baseline: float, size: float = 88) -> tuple[str, float]:
    wm = Wordmark(FONT, size, tracking=-0.018)
    word, width = wm.paths_at("little-box", origin_x, baseline)
    return word.replace(f'fill="{INK}"', f'fill="{fill}"'), width


def horizontal(fill: str, geom: dict, title: str) -> str:
    height = 256
    baseline = 164
    pad = 24
    scale = 176 / 256
    sym_x = 18
    sym_y = (height - 176) / 2
    text_x = sym_x + 176 + 26
    word, width = wordmark_paths(fill, text_x, baseline)
    total = text_x + width + pad
    body = (
        f'  <g id="symbol" transform="translate({sym_x:g} {sym_y:g}) scale({scale:.6f})">\n'
        f"{symbol_body(fill, **geom)}"
        f"  </g>\n"
        f'  <g id="wordmark">\n'
        f"{word}"
        f"  </g>\n"
    )
    return svg_doc(f"0 0 {total:.1f} {height}", title, body, total, height)


def stacked(fill: str, geom: dict, title: str) -> str:
    width = 320
    pad_top = 28
    scale = 168 / 256
    sym_w = 168
    # Optical: the little box adds mass at the bottom-right, so nudge the ring left.
    sym_x = (width - sym_w) / 2 - 4
    word_size = 72
    wm = Wordmark(FONT, word_size, tracking=-0.018)
    word_w = wm.measure("little-box")
    gap = 22
    baseline = pad_top + 168 + gap + wm.xheight + 8
    word, _ = wordmark_paths(fill, (width - word_w) / 2, baseline, size=word_size)
    height = baseline + 36
    body = (
        f'  <g id="symbol" transform="translate({sym_x:.2f} {pad_top:g}) scale({scale:.6f})">\n'
        f"{symbol_body(fill, **geom)}"
        f"  </g>\n"
        f'  <g id="wordmark">\n'
        f"{word}"
        f"  </g>\n"
    )
    return svg_doc(f"0 0 {width:g} {height:.1f}", title, body, width, height)


def wordmark_only(fill: str, title: str) -> str:
    height = 256
    baseline = 164
    pad = 24
    word, width = wordmark_paths(fill, pad, baseline)
    total = pad * 2 + width
    body = f'  <g id="wordmark">\n{word}  </g>\n'
    return svg_doc(f"0 0 {total:.1f} {height}", title, body, total, height)


def app_icon(fill_bg: str, fill_fg: str, geom: dict, title: str, radius: float = 0) -> str:
    scale = 0.70
    # Centre the mark bbox then nudge up-left: the little box adds mass at the corner.
    if geom is SMALL:
        bb_x, bb_y, bb_w, bb_h = 12, 10, 228, 228
    else:
        bb_x, bb_y, bb_w, bb_h = 16, 14, 218, 218
    s = 256 * scale / max(bb_w, bb_h)
    tx = (256 - bb_w * s) / 2 - bb_x * s - 2
    ty = (256 - bb_h * s) / 2 - bb_y * s - 4
    tile = f'  <rect width="256" height="256" rx="{radius:g}" fill="{fill_bg}"/>\n' if fill_bg else ""
    body = (
        f"{tile}"
        f'  <g transform="translate({tx:.2f} {ty:.2f}) scale({s:.6f})">\n'
        f"{symbol_body(fill_fg, **geom)}"
        f"  </g>\n"
    )
    return svg_doc("0 0 256 256", title, body, 256, 256)


def ui_lockup() -> str:
    """Horizontal lockup that inherits currentColor in the app chrome."""
    raw = horizontal("currentColor", LARGE, "little-box")
    return raw


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)

    write("little-box-symbol.svg", symbol_svg("little-box", INK, LARGE))
    write("little-box-symbol-black.svg", symbol_svg("little-box", BLACK, LARGE))
    write("little-box-symbol-white.svg", symbol_svg("little-box", WHITE, REVERSED))
    write("little-box-symbol-reversed.svg", symbol_svg("little-box", INK_DARK, REVERSED))
    write("little-box-symbol-small.svg", symbol_svg("little-box", INK, SMALL))
    write("little-box-symbol-small-white.svg", symbol_svg("little-box", WHITE, SMALL))
    write("little-box-symbol-ui.svg", symbol_svg("little-box", "currentColor", LARGE))

    write("little-box-horizontal.svg", horizontal(INK, LARGE, "little-box"))
    write("little-box-horizontal-black.svg", horizontal(BLACK, LARGE, "little-box"))
    write("little-box-horizontal-white.svg", horizontal(WHITE, REVERSED, "little-box"))
    write("little-box-horizontal-reversed.svg", horizontal(INK_DARK, REVERSED, "little-box"))
    write("little-box-horizontal-ui.svg", ui_lockup())

    write("little-box-stacked.svg", stacked(INK, LARGE, "little-box"))
    write("little-box-stacked-white.svg", stacked(WHITE, REVERSED, "little-box"))
    write("little-box-stacked-reversed.svg", stacked(INK_DARK, REVERSED, "little-box"))

    write("little-box-wordmark.svg", wordmark_only(INK, "little-box"))
    write("little-box-wordmark-white.svg", wordmark_only(WHITE, "little-box"))
    write("little-box-wordmark-reversed.svg", wordmark_only(INK_DARK, "little-box"))

    write("little-box-app-icon.svg", app_icon(INK, PAPER, LARGE, "little-box", radius=56))
    write("little-box-app-icon-square.svg", app_icon(INK, PAPER, LARGE, "little-box", radius=0))
    write("little-box-favicon.svg", app_icon(INK, PAPER, SMALL, "little-box", radius=48))

    print("wrote masters in", OUT)


if __name__ == "__main__":
    main()
