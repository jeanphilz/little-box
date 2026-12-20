# little-box design

One look, the flat one, built on one set of tokens. The colour themes swap those tokens.

- **Base**: the soft, quiet tokens, primitives and accents live in `src/design-system.css`;
  the layout lives in `src/styles.css`.
- **Flat look** (`src/flat.css`): flat settings rows on a blue-grey base. Every rule is
  scoped to `data-style="flat"`, which the page and `applyAppearance` (`src/state.ts`) set.
  There is no style choice in the settings.
- **Colour themes** (`src/palettes.css`): `default` (the values below), `absolutely`, `ayu`,
  `catppuccin` and `everforest`, each in light and dark. A theme replaces the neutrals and
  the first accent swatch ("Theme colour"). `applyAppearance` sets `data-palette`.

`applyAppearance` also sets `data-accent` and the `dark` class. Accents are `ink` (the
theme colour), `blue`, `green`, `red`, `violet`, `orange` and `amber`; each is checked for
contrast in light and dark (`design-system.css`).

## Logo

The official mark is the overlap symbol: a large rounded-square ring with a smaller
solid rounded square on the bottom-right corner. Masters, lockups and usage live in
`assets/logo/`. The interface paints the lockup with `--lb-ink-primary` (ink on light,
`#C5C6C8` on dark). App icons use the paper mark `#F6F7F9` on the ink tile `#1A1C20`.

## Flat look

The dark values were measured on screenshots of a flat blue-grey settings app for Windows.
The light values are derived from them (cool greys, same structure).

| Token | Light | Dark | Use |
|---|---|---|---|
| `--lb-bg-rail` | `#F6F7F9` | `#0F131B` | window, left menu |
| `--lb-bg-canvas` | `#FFFFFF` | `#11141C` | inset content panel |
| `--lb-bg-surface` | `#F3F4F6` | `#161A21` | buttons, fields, home cards |
| `--lb-bg-hover` | `#ECEEF1` | `#1B1F24` | hovered and selected menu entry |
| `--lb-line` | `#E6E8EC` | `#1B1E26` | hairlines between rows |
| `--lb-ink-primary` | `#1A1C20` | `#C5C6C8` | text |
| `--lb-ink-secondary` | `#6B7078` | `#84888B` | descriptions, icons |
| `--lb-ink-tertiary` | `#9AA0A8` | `#66686C` | menu group labels |
| `--lb-solid-bg` | `#1A1C20` | `#BFBEBA` | primary button (pill) |

The look also sets `--lb-shadow-hard` and `--lb-shadow-hover` to `none`: nothing casts a
shadow except menus and dialogs (`--lb-float`).

- **Accent**: it only marks switches, focus and the beta badge. The primary button is
  neutral (light grey on dark, ink on light), not accent coloured. Amber is one accent
  among the others (`#A16207` light, `#FBBF24` dark).
- **Frame**: the menu is 264 px wide on the window colour; the content is a 16 px rounded
  panel with a 1 px line, one centred column of at most 800 px (1100 px for the home page
  and anything holding the keyboard).
- **Sections**: no card. A 16 px title, a hairline, then flat rows (`.line`) separated by
  hairlines, with the control on the right.
- **Controls**: 30 px high, 10 px radius, surface fill and 1 px line. The selected
  segmented button is the neutral pill. Switch: 32 × 20 px, dark thumb on the accent.
- **Menu**: 32 px entries, 10 px radius, no accent marker; the selected entry only takes
  the hover tone. Group labels are 14 px, tertiary ink, not uppercase.

## Native drawings

The key display (`overlay.rs`) and the accent popup (`popup.rs`, `popup.css`) are drawn
outside the settings window, so they cannot read the CSS. `GeneralConfig::native_colors`
(`lb-core/src/config.rs`) repeats the values of `flat.css` and `palettes.css`, with the
chosen accent; a test checks that they match `palettes.css`. Text on the
accent is white in light and `#101012` in dark, as `--on-accent`. The clipboard and launcher
windows load `flat.css` and `palettes.css` too.

When a token changes in CSS, change it in `config.rs` as well.

## Checklist for a new screen

1. Cards, not boxes: reuse `.panel`; add a section header with an icon.
2. No hard-coded colour: use the tokens above.
3. Check light and dark, in the default theme and in each colour theme.
4. Check at 80 % and 140 % interface scale and at 720 px wide.
5. Tab through it: the focus ring must be visible everywhere.
