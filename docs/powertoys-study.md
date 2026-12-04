# How PowerToys organizes its settings, compared with little-box

Surveyed on December 4, 2026: Microsoft documentation, source code of
`microsoft/PowerToys` (`main` branch) and the settings of an installed PowerToys
0.102.

## 1. The interface

| Topic | PowerToys | little-box |
|---|---|---|
| Navigation | Sidebar: Home, General, then collapsible groups (System Tools, Windowing & Layouts, Input/Output, File Management, Advanced) | Tile grid, then a flat icon rail |
| Home | Dashboard: all modules with their state, shortcut overview, shortcut conflicts, quick access | Six tiles, with no state or shortcut |
| Search | Field in the title bar (`Ctrl+F`) | None |
| Module page | Header, enable switch at the top, then groups of cards, some expandable; links to documentation | Title, description, panels |
| Recording a shortcut | Shared component, with conflict warning | Shared button (`hotkey.ts`), message if Windows refuses |

"General" pages: PowerToys puts there updates, startup and administrator mode,
language and theme, settings backup, diagnostics. little-box puts there language,
theme, appearance, startup and version.

## 2. Settings, module by module

### Accents (Quick Accent)

| PowerToys group | PowerToys settings | In little-box |
|---|---|---|
| Activation | Activation key: arrows, space, both (default), or holding the letter; duration; ignored in game mode | Holding only (200 to 1000 ms); full screen |
| Languages | Multiple-choice dialog, character guide | List ordered by priority |
| Toolbar | 9 positions, Unicode code and name, sorting by usage frequency, selection from the left | Near the cursor; size from 75 to 200% with preview |
| Behavior | Input delay (300 ms), excluded applications | Automatic closing, excluded applications |

### Remapping (Keyboard Manager)

| PowerToys | little-box |
|---|---|
| Key to key, shortcut or text | Key to key, shortcut or nothing |
| Shortcut to key, shortcut, text, application launch or address | No |
| Shortcut limited to one application | No |
| Warns when a key is no longer reachable ("orphaned key") | No |
| Shortcuts to enable the module and open the editor | Suspension through the icon menu |
| Shortcut: starts with a modifier, 4 keys at most (5 with chord) | 4 keys at most |

### Launcher (PowerToys Run and Command Palette)

| PowerToys Run | little-box |
|---|---|
| `Alt+Space`, ignored in full screen (option) | `Alt+Space` |
| Number of results, clear input on open, search delay | 8 results, fixed |
| Display screen: cursor, primary or active window | Cursor's screen |
| Extensions enabled one by one, with prefix: `=` calculation, `.` programs, `??` web, `>` commands, `%%` units, `$` Windows settings, `<` windows | Applications, files, calculation and web, no prefix |
| Order adjusted to past choices | Order by name match, no memory of choices |

Command Palette, its successor (`Win+Alt+Space`), splits its settings into "General",
"Personalization" and "Layout", with recent and pinned items.

### Clipboard (Advanced Paste)

PowerToys has no history of its own: Advanced Paste (`Win+Shift+V`) transforms the
pasted content (plain text, Markdown, JSON, file, text from an image, AI actions) and
can show the Windows history. little-box keeps its own history.

Worth knowing: text pasted from little-box's history loses its formatting, because only
plain text is kept.

### Keyboard test and sounds

PowerToys has no equivalent.

## 3. The logic

| Topic | PowerToys | little-box |
|---|---|---|
| Processes | A main program (`PowerToys.exe`) with the icon; settings in a separate process, linked by named pipes exchanging JSON | A single process; the settings window is created on demand |
| Module contract | A DLL with a common interface: `enable`, `disable`, `get_config`, `set_config`, `get_hotkeys`, `on_hotkey` | No common contract: `settings::update` calls each part directly |
| Configuration | General `settings.json` (including the enabled/disabled list), then one folder per module | One `config.json` with one section per module, values clamped to their bounds |
| Shortcuts | Managed centrally by the main program, with a single shared keyboard hook | A single shared hook; `RegisterHotKey` for the two windows |
| Disabled module | Its DLL is not loaded at startup | Hook removed if it serves no purpose; index built on first opening |

## 4. What we could borrow

Proposals 1 to 3 were applied on December 4, 2026, after this survey: the tables in
sections 1 to 3 describe little-box as it was before.

| Priority | Proposal | Effort |
|---|---|---|
| 1 | Home as a dashboard: state, switch and shortcut on each tile | Small |
| 2 | Same order on every page: activation, behavior, appearance, exclusions, try-out | Small |
| 3 | Two groups in the rail: Keyboard (accents, test, sounds, remapping) and Tools (clipboard, launcher) | Small |
| 4 | A common module contract (Rust trait and list on the interface side): adding a module touches fewer files | Medium |
| 5 | Central shortcut table with conflict detection, remapping included | Medium |
| 6 | Remapping: warning for a key that has become unreachable, suspension shortcut | Small |
| 7 | Launcher: number of results, prefixes, ignored in full screen, order by usage | Medium |
| 8 | Accents: choice of activation key and position | Medium |

Not to copy: the split into DLLs and several processes, telemetry, enterprise policies.
For six modules, that would cost memory and code with no benefit. A search within the
settings is not useful at this size.

## Sources and limitations

- <https://learn.microsoft.com/en-us/windows/powertoys/>: pages `general`,
  `quick-accent`, `keyboard-manager`, `run`, `command-palette`, `advanced-paste`.
- <https://github.com/microsoft/PowerToys>: `ShellPage.xaml`, `DashboardPage.xaml`,
  `GeneralPage.xaml`, the XAML pages of the modules above,
  `powertoy_module_interface.h`, `doc/devdocs/core/runner.md`.
- The PowerToys interface was not observed on screen: its structure is inferred from
  the code, and the French labels of the groups were not recorded.
