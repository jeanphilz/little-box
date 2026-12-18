# little-box design

Three looks share one set of tokens.

- **simple** (default): the soft, quiet look. Tokens, primitives and the accents live in
  `src/design-system.css`; the layout lives in `src/styles.css`.
- **sketch**: the hand-drawn look (thick outlines, hard shadows, uneven corners), also in
  `src/design-system.css`.
- **codex**: flat settings rows on a blue-grey base, modelled on the Codex app. It is
  `src/codex.css`, loaded after `styles.css`, and every rule is scoped to
  `data-style="codex"`.

`applyAppearance` (`src/state.ts`) sets `data-style` and `data-accent` on the root element
and the `dark` class. Accents are `ink`, `blue`, `green`, `red`, `violet`, `orange` and
`amber`; each is checked for contrast in light and dark (`design-system.css`).

## Codex look

The dark values were measured on screenshots of the Codex app for Windows. The light
values are derived from them (cool greys, same structure) and were not checked against the
original.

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
  neutral (light grey on dark, ink on light), not accent coloured. The Codex app itself
  uses amber; here it is one accent among the others (`#A16207` light, `#FBBF24` dark).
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
outside the settings window, so they cannot read the CSS. `Palette::new` in `popup.rs`
repeats the values of `design-system.css` for the simple look and of `codex.css` for the
Codex one, and both take the chosen accent (`GeneralConfig::accent_rgb`). Text on the
accent is white in light and `#101012` in dark, as `--on-accent`. The sketch look keeps its
ink-and-outline drawing. The clipboard and launcher windows load `codex.css` too.

When a token changes in CSS, change it in `popup.rs` as well.

## Checklist for a new screen

1. Cards, not boxes: reuse `.panel`; add a section header with an icon.
2. No hard-coded colour: use the tokens above.
3. Check light, dark, and each look.
4. Check at 80 % and 140 % interface scale and at 720 px wide.
5. Tab through it: the focus ring must be visible everywhere.
