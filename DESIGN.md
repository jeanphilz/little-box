# little-box design

This file is the reference for how little-box looks and moves. The code follows it:
`src/design-system.css` holds the shared tokens, `src/styles.css` holds the "soft" look
(default) and the older "sketch" look, `src/popup.css` and `update.html` reuse the same
tokens, and `crates/lb-win/src/overlay.rs` draws the key display with the same palette.
When a value changes here, change it in those places too.

## Principles

1. **Quiet surfaces.** A near-white page, soft grey cards, no outline and no shadow. Depth
   comes from a small change of tone, never from a border.
2. **One loud colour.** Everything is neutral except the accent, a red that leans pink. It
   marks what is selected, on, or primary, and nothing else.
3. **Rounded, generous, small text.** Large radii, wide padding, modest type sizes.
4. **Icon first, label second.** A section starts with a thin line icon and a grey label.
5. **Calm motion.** Short fades and slight vertical slides. Nothing bounces, and nothing
   moves at all when the system asks for reduced motion.
6. **Light on resources.** CSS only, no image, no web font, no animation library. The
   window must stay cheap to open (see the memory target in the README).

## Colour

The accent is a red leaning pink. The gradient is for the primary button and the selected
menu entry's marker only; flat fills use the solid value.

| Token | Light | Dark | Use |
|---|---|---|---|
| `--lb-accent` | `#E8265E` | `#FF4F85` | switches on, primary buttons, focus, selected key |
| `--lb-accent-strong` | `#C8154C` | `#FF6F9B` | pressed state, accent text on tinted backgrounds |
| `--lb-accent-gradient` | `#F0384A → #EC4C8F`, 135° | `#FF5A5F → #FF5FA2`, 135° | primary button, menu marker |
| `--lb-accent-soft` | `#FDE9F0` | `#3A1A27` | selected menu entry, hovered row, soft badge |
| `--lb-on-accent` | `#FFFFFF` | `#1A0A10` | text on the accent |
| `--lb-bg-canvas` | `#FCFCFC` | `#141214` | page |
| `--lb-bg-surface` | `#F5F4F4` | `#1D1A1C` | cards and panels |
| `--lb-bg-rail` | `#F7F6F6` | `#110F10` | left menu |
| `--lb-bg-hover` | `#EDEBEC` | `#2A2629` | hovered rows and buttons |
| `--lb-ink-primary` | `#1F1418` | `#F4EEF0` | text |
| `--lb-ink-secondary` | `#7C6F74` | `#A3969C` | labels, hints, icons |
| `--lb-line` | `#E7E3E5` | `#2F2A2D` | 1 px separators and chip outlines |

Other accents (blue, green, violet, orange, amber, ink) stay available in the settings;
`rose` is the default. Status colours (disk families) are unchanged.

Contrast: `--lb-ink-primary` on `--lb-bg-surface` and `--lb-on-accent` on `--lb-accent`
both exceed 4.5:1; keep it that way when editing a value.

## Typography

System stack only: `Inter, "Segoe UI Variable", "Segoe UI", system-ui, sans-serif`.

| Role | Size | Weight |
|---|---|---|
| Page title | 1.6 rem | 700 |
| Section title | 0.95 rem | 600 |
| Body | 0.93 rem | 400 |
| Label, hint, meta | 0.8 rem | 500, `--lb-ink-secondary` |

Arabic is never letter-spaced. Numbers use tabular figures where they line up (volume,
sizes, counters).

## Shape and spacing

| Token | Value |
|---|---|
| `--lb-radius-card` | 20 px |
| `--lb-radius-field` | 12 px |
| `--lb-radius-pill` | 999 px |
| Card padding | 16 px 18 px |
| Gap between cards | 14 px |
| Row height | 40 px (touch target never below 32 px) |

No shadow by default. Floating things (popup, dialogs) get a single diffuse one:
`0 12px 32px rgb(31 20 24 / 14%)` (light) or `0 12px 32px rgb(0 0 0 / 45%)` (dark).

## Components

- **Card** (`.panel`, `.module`): surface colour, 20 px radius, no border. A collapsible
  card keeps its title visible.
- **Section header**: 18 px line icon, grey 600 label, optional round counter (`.count`,
  22 px, 1 px outline), optional grey link on the right.
- **Row**: icon or glyph on the left, label, value on the right in secondary ink; hover
  switches the background to `--lb-bg-hover`.
- **Chip** (`.chip`, `.badge`): pill, 1 px `--lb-line` outline, small icon, 0.8 rem text.
- **Button** (`.lb-btn`): pill, 1 px outline, surface fill. `.lb-btn-solid` uses the accent
  gradient and `--lb-on-accent`. Disabled drops to 50 % opacity.
- **Field** (`.lb-input`): 12 px radius, 1 px outline, accent outline on focus.
- **Switch**: 46 × 26 px pill, accent when on.
- **Menu entry** (`.nav-item`): 12 px radius; selected = `--lb-accent-soft` fill, accent
  text, and a 3 px gradient bar on the leading edge.
- **Keycap** (`.keycap`): pill-ish 8 px radius, 1 px outline; pressed = accent fill.
- **Focus**: 2 px solid accent outline, 2 px offset, on every interactive element.

## Motion

| What | Duration | Curve | Effect |
|---|---|---|---|
| Page change | 200 ms | `cubic-bezier(.2,.8,.2,1)` | fade in + 6 px rise |
| Cards on a page | 220 ms, 30 ms stagger (6 max) | same | fade in + 8 px rise |
| Hover, press | 120 ms | ease | background and colour only |
| Switch | 150 ms | ease | thumb slide |

`@media (prefers-reduced-motion: reduce)` removes the rise and the stagger.

## Looks

- **soft** (default): everything above.
- **codex**: flat settings rows on a blue-grey base, modelled on the Codex app (see below).
- **sketch**: the previous hand-drawn look (thick outlines, hard shadows, uneven corners),
  kept as an option and recoloured with the same accent. It reads the same tokens; only
  stroke, radius and shadow differ.

Existing settings files are moved to the soft look and the `rose` accent once
(configuration version 2); the choice can be changed again in Settings.

## Codex look

An option, not the default. It is `src/codex.css`, loaded after `styles.css`, and every
rule is scoped to `data-style="codex"`. The dark values were measured on screenshots of
the Codex app for Windows; the light values are derived from them (cool greys, same
structure) and were not checked against the original.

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

- **Accent**: `amber` (`#E5B551`) is the colour of the original; it only marks switches,
  focus and the beta badge. The primary button is neutral (light grey on dark, ink on
  light), not accent coloured.
- **Frame**: the menu is 264 px wide on the window colour; the content is a 16 px rounded
  panel with a 1 px line, one centred column of at most 800 px (1100 px for the home page
  and anything holding the keyboard).
- **Sections**: no card. A 16 px title, a hairline, then flat rows (`.line`) separated by
  hairlines, with the control on the right.
- **Controls**: 30 px high, 10 px radius, surface fill and 1 px line. The selected
  segmented button is the neutral pill. Switch: 32 × 20 px, dark thumb on the accent.
- **Menu**: 32 px entries, 10 px radius, no accent marker; the selected entry only takes
  the hover tone. Group labels are 14 px, tertiary ink, not uppercase.
- **Native drawings** (key display, accent popup) keep the soft shapes and take the Codex
  neutrals and the chosen accent; text on the accent is dark when the accent is light.
  The clipboard and launcher windows load `codex.css` too.

## Native drawings

The key display (`overlay.rs`) and the accent popup (`popup.rs`, `popup.css`) are drawn
outside the settings window. They use the same neutrals, the accent for the selected
item, a 14 px radius for keycaps and no hard shadow in the soft look.

## Checklist for a new screen

1. Cards, not boxes: reuse `.panel`; add a section header with an icon.
2. No hard-coded colour: use the tokens above.
3. Check light, dark and the sketch look.
4. Check at 80 % and 140 % interface scale and at 720 px wide.
5. Tab through it: the focus ring must be visible everywhere.
