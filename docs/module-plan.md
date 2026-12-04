# little-box: plan for the next modules

Written on December 4, 2026. This is a historical planning note: the disk space and
memory modules and the Linux build came later and are not covered here.

**Status:** steps 1 to 6 are implemented on the `feat/clavier` branch. Differences
from the plan:

- the ten sounds are synthesized by the code, and the user can import their own;
- suspending remapping goes through the icon menu, with no emergency shortcut;
- the clipboard has no search or age limit (images are now kept);
- the launcher has its own index (Start menu and personal or chosen folders);
- the two floating windows use the WebView, destroyed on close.

Added on top: customizable appearance and a resizable settings window. Step 7 remains
to be done.

To try on a keyboard (not tested: the screen was locked): capture of copies, pasting
from history, real shortcuts, recording a shortcut, listening to the sounds,
`cargo run -p lb-win --example selftest` after the sound rewrite.

Points marked **[to be verified]** have not been tested.

## Order

1. Shared keyboard foundation
2. Keyboard test
3. Mechanical sounds
4. Key remapping
5. Clipboard history
6. Launcher
7. Taskbar

Steps 1 to 4 make up the "Keyboard" priority. The order of steps 5 to 7 is still to be
confirmed.

## 1. Shared keyboard foundation

Today, `crates/lb-win/src/hook.rs` only serves accents: the hook is removed when they
are disabled or when the active application is excluded. We need a single hook that
dispatches each keystroke in this order:

1. remapping (may transform the key);
2. keyboard test (observes, only when its page is active);
3. sounds (observes);
4. accents (may swallow the key).

The hook stays installed as long as at least one module needs it. Each module keeps
its own exclusions.

Watch out: the hook ignores keystrokes marked `inject::MAGIC`. A remapped key must
carry a different mark, otherwise accents would not see it.

## 2. Keyboard test

### The three states of a key

| State | When | Proposed rendering (monochrome) |
|---|---|---|
| Initial | Never pressed | Paper background, thin outline |
| Pressed | While held down | Ink background, inverted text, key pushed in |
| Tested | Released at least once | Gray background, ink outline |

A "Reset" button puts everything back to the initial state. A counter shows the number
of keys tested out of the total.

### History

List of the latest strokes, newest on top: key name, scancode, hold duration, time.
Limit: 200 entries, kept in memory only. **The history is never written to disk**,
because it may contain a password.

### Recognizing every key

- Strokes come from the native hook, not from the web page: the page does not receive
  `Windows`, `Print Screen` or `Alt+Tab`.
- A key is identified by its scancode and its "extended" flag, which distinguishes
  left from right as well as the numeric keypad.
- Labels follow the active layout (the current keyboard is US QWERTY).
- Proposed drawings: 100%, 80%, laptop; ANSI and ISO shapes.
- During the test, `Windows` and `Alt+Tab` are blocked so as not to leave the page.
  Blocking stops as soon as the window loses the foreground.
- A key absent from the drawing is shown in an "Other keys" area.

Impossible to detect: `Fn` (handled by the keyboard itself) and the `Ctrl+Alt+Del`
sequence (reserved by Windows).

## 3. Mechanical sounds

- Ten sounds to choose from, with preview before applying. The chosen sound applies to
  all typing, in every application.
- Settings: enable, volume, sound on key release, excluded applications.
- No sound repetition while a key stays held down.
- Low-latency native playback (WASAPI or XAudio2), without WebView. The audio stream
  stops after a few seconds of silence so as to consume nothing at rest.

Origin of the ten sounds (to be chosen before the step):

| Option | For | Against |
|---|---|---|
| CC0-licensed recordings | Realistic | Files to find and check one by one |
| Synthesis by code | No file or license | Less realistic |

As the project is open source under MIT, no sound without a clear license.

## 4. Key remapping

- A list of rules: source key → another key, shortcut, or disabled.
- A rule is entered by pressing the wanted key.
- A global switch and an emergency shortcut that suspends all rules.
- Rules that would make it impossible to click "disable" are refused.
- No effect in windows running as administrator or on the `Ctrl+Alt+Del` screen.

## 5. Clipboard history

- Copied text, images and files.
- A shortcut that opens the list near the cursor; search, pinning, removal.
- Listening through `AddClipboardFormatListener`, without periodic polling.
- Content that password managers mark as excluded is not recorded.
- Local storage, size and age limits, "Clear all" button.

## 6. Launcher

- A single field opened by a shortcut (for example `Alt+Space`).
- Calculator: the result shows while typing.
- Google search: opens the default browser.
- Applications and files.

Everything's instant search relies on reading the NTFS table, which requires
administrator rights. Choice to make before the step:

| Option | For | Against |
|---|---|---|
| Query Everything if installed | Very fast, little code | Depends on other software |
| Own index, chosen folders | No rights or dependency | Not the whole disk |
| Administrator service reading NTFS | Comparable to Everything | Much heavier to write and install |

## 7. Taskbar

Request: rethink the group of three icons (Wi-Fi, volume and, by our reading, battery)
and the notification area.

Windows 11 does not allow modifying these panels through an official interface. Tools
that do so inject code into `explorer.exe`: fragile at every update and often flagged
by antivirus software.

**Proposal:** a little-box panel, opened by a shortcut or by its icon, without
touching `explorer.exe`.

```
┌──────────────────────────────┐
│ 22:14        Fri, December 4 │
├──────────────────────────────┤
│ Wi-Fi     Home         ▂▄▆   │
│ Volume    ──────●────  64%   │
│  └ per application      ▸    │
│ Battery   ████████░░   82%   │
│           about 3 h 10       │
├──────────────────────────────┤
│ Notifications     [clear]    │
│  Mail · 2 new                │
│  Calendar · meeting at 9 am  │
└──────────────────────────────┘
```

- Native window, created on open and destroyed on close.
- Per-application volume and audio output in one click.
- Reading other applications' notifications may require an MSIX package
  **[to be verified]**. Without it, the panel is limited to time, Wi-Fi, volume and
  battery.

## Shared constraints

- At rest, stay close to current consumption (about 7 MB private).
- A disabled module consumes nothing.
- Each module: one tile, one section in the configuration, its translations (French,
  English, Spanish, Portuguese, Arabic) and its tests.
