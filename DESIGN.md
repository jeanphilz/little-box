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
The settings window shows it at the top of the menu and on the home page (`index.html`); when the
menu is narrow, only the symbol is left.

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
- **Frame**: a title bar of our own (`src/titlebar.ts`, `titlebar.css`) with the window
  buttons, on the window colour; the menu is 252 px wide, with the logo at its top; the
  content is a rounded panel of at most 1160 px, without a line.
- **Page header**: a card tinted with the tones of the module (`--h1`, `--h2`, from
  `data-tone`), its 46 px icon, its title and its switch.
- **Sections**: open cards on the surface colour, 18 px radius, that can be folded. Never
  closed by default. Inside, rows (`.line`) separated by hairlines, control on the right.
  What sits on a card takes the canvas colour.
- **Controls**: 30 px high, 10 px radius, surface fill and 1 px line. The selected
  segmented button is the neutral pill. Switch: 32 × 20 px, dark thumb on the accent.
- **Menu**: 36 px entries, 10 px radius; the selected entry takes a flat neutral tint, without a
  bar or a shadow.
  Group labels are 14 px, tertiary ink, not uppercase.

## Icons

Coloured icons are drawn in `src/color-icons.ts`, on a 24 × 24 grid, with three roles
(`a`, `b`, `c`) that `src/color-icons.css` colours from the tone of the subject. Three
styles share the drawings: `vivid` (white on a coloured tile), `duo` (two colours, no
tile) and `soft` (two colours on a pale tile). `applyAppearance` sets `data-icons`. They
stand for subjects: modules, plugins, kinds of file. Actions (close, remove, copy) keep the
one-colour line icons of `src/icons.ts`.

## Launcher

`src/launcher/`. No glow or turning shape: it must not look like an assistant that is
thinking, and the logo never shows on the screen of the user.

The bar has four states: compact, home (media being played, power, folders, applications), all applications by
group, and results. What was on screen fades in place; rows that stay slide to their new place.

What is played takes its colours from its cover: `art.ts` continues it around itself, blurs it
in a very small image once per cover, and darkens it so that white text keeps a contrast of
4.5:1. No live `backdrop-filter` or `filter`: the picture is only stretched. In large, the
sharp cover melts into this background, with the controls and the lyrics on it.

## Motion

`src/motion.css` for what appears, is pressed or unfolds, `src/motion.ts` for what follows the
hand (heights, selections, rows that change place). One light spring everywhere, 2.6 % too
far, and a bouncier one for what is small. What leaves is quick: 150 ms, without a bounce.

- Nothing waits for an animation: typing works from the first frame, and a spring that changes
  its target keeps its speed.
- Windows also leave with a movement: the page gets `popup-leave`, the window hides `LEAVING`
  later (`tools.rs`), and the keyboard goes back to the previous window at once.
- The native windows (accents, visible keys) do the same in Rust.
- "Bouncing animations" in the general settings, or the reduced motion setting of the system,
  turns all of it off.

## Demonstrations

The page of each module shows a small scene next to one sentence, rather than several
paragraphs (`src/modules/demos.ts`); the details are folded under "Good to know". It is drawn in the page, not a GIF: it follows
the language and the theme, stops when it is not visible and stays still with reduced motion.

## Native drawings

The key display (`overlay.rs`) and the accent popup (`popup.rs`, `popup.css`) are drawn
outside the settings window, so they cannot read the CSS. `GeneralConfig::native_colors`
(`lb-core/src/config.rs`) repeats the values of `flat.css` and `palettes.css`, with the
chosen accent; a test checks that they match `palettes.css`. Text on the
accent is white in light and `#101012` in dark, as `--on-accent`. The clipboard and launcher
windows load `flat.css` and `palettes.css` too.

When a token changes in CSS, change it in `config.rs` as well.

## Checklist for a new screen

1. Reuse `.view-header` with a `data-tone`, then `.panel` sections, left open.
2. No hard-coded colour: use the tokens above.
3. Check light and dark, in the default theme and in each colour theme.
4. Check at 80 % and 140 % interface scale and at 720 px wide.
5. Tab through it: the focus ring must be visible everywhere.
