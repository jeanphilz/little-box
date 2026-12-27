# little-box

**Version 1.0.0.251226** · [MIT](LICENSE) License · Windows 11 · Linux (first version, to be tested)

A lightweight, open-source toolbox, meant to replace the useful parts of PowerToys
without their resource use.

<img width="2880" height="1800" alt="image" src="https://github.com/user-attachments/assets/9ef06933-5814-41bd-ae72-cb82c8a95ad6" />


## Why

At rest on Windows, little-box fits in **less than 10 MB of private memory**, with no
noticeable processor activity: no window or WebView is loaded until you open one. Two
options trade memory for speed or looks: the launcher kept ready, on by default (about
140 MB), and the widgets of the desktop, off by default (about 200 MB). The
first time the launcher opens, it builds an index that stays in memory (about 30 MB in
total on the Windows test machine, about 15 MB more when a large second drive fills it).
The one module that takes much more is "Disk space",
as long as it holds a scan result. On Linux, GTK and WebKitGTK have a higher baseline
RSS (around 50 to 60 MB at rest before opening a window, and higher while a WebKitGTK
window is open).

## The window

A menu on the left sorts the modules into three families: "Keyboard", "Tools" and
"System". The home page shows each one's purpose and main setting, with a switch for
those that can be turned off; the version is displayed at the top of the menu. On each page, options are shown under precise
headings that can be folded. The window has its own title bar, and its icons come in
three styles.

## "Accents" module

Hold a letter: a popup offers its variants near the cursor.

| Action | Effect |
|---|---|
| `1` to `9` (top row or numeric keypad) | Replaces the letter |
| `←` `→` then `Enter`, or a click | Replaces the letter |
| `Esc` | Closes the popup |
| `Shift` or `Caps Lock` | Offers capitals |

Settings:

- hold time before opening (200 to 1000 ms);
- automatic closing after 1 to 30 seconds (off by default);
- popup size (75 to 200%), with live preview;
- languages and their order of priority: French, extended Latin (like macOS),
  Spanish, German, Portuguese, Italian, Polish, Czech, Romanian, Turkish,
  Nordic languages;
- **extra characters on hold** (for example `@ # < >`) on the key of your choice, for
  one Windows keyboard layout or for all of them;
- programs where accents are off (picked from the open programs or with "Browse…"),
  turned off in full screen.

In the search of the Start menu, Windows hides every other window: the accents follow
one another in the text while the key is held (or with `←` and `→`), and releasing it
keeps the one shown.

## "Keyboard test" module

The keyboard is drawn on screen (ANSI or ISO, with or without a numeric keypad) and
each key has three states: never pressed, pressed, already tested. A history keeps the
last 200 strokes with their duration, in memory only.

During the test, keys are intercepted: `Win`, `Tab` or `Print Screen` do nothing while
the window is in the foreground. Use the mouse to leave the page. `Fn` and
`Ctrl+Alt+Del` cannot be detected.

## "Sounds" module

> Hidden for now: the page is commented out and no sound plays.

Ten mechanical keyboard sounds played on every keystroke, with volume, sound on key
release and silent programs. The sounds are computed by the code: no audio file is
distributed. Off by default.

You can also import your own audio file: pick the start and end on the waveform (two
seconds at most), listen, then apply.

## "Remapping" module

A key can send another key, a shortcut (four keys at most), or nothing. A drawn
keyboard shows the remapped keys and their destination; a click picks the key. The
icon menu can suspend all rules. No effect in windows running as administrator.

## "Key display" module

The keys you press are drawn on the screen as keycaps, for demos, tutorials and screen
sharing. Off by default. The icon menu switches it on and off.

- **Everything I type**: typed characters follow one another; the keys of a shortcut are
  joined by a `+`, drawn without a keycap behind it.
- **Only my combinations**: nothing appears but the keys and combinations you record
  (for example `Ctrl+C`, `F5` or `Win` alone). Left and right modifiers are the same.
- Six positions on the screen, size from 75 to 200%, 1 to 10 seconds on screen, and
  programs where nothing is shown.

The mouse goes through the display. No effect in windows running as administrator.

**Anyone watching can read what is shown, passwords included.** Password managers are
excluded from the start, but little-box cannot tell a password field in a browser or any
other program: switch the module off from the icon menu before typing a secret. Nothing
is written to disk.

## "Text expander" module

An abbreviation typed in any program becomes a text: `;mail` turns into your address,
`;sig` into a signature of several lines. Off by default.

- Abbreviations are added in the window, with a preview and a try-out area. No file to edit.
- A text can hold today's date (`{date}`), a date in a few days (`{date+7}`), the time
  (`{time}`), the clipboard (`{clipboard}`) and the place of the cursor (`{cursor}`).
- On Windows, it can also be offered only: a small bubble next to the cursor shows the text,
  `Tab`, `Enter` or a click writes it, `Esc` or typing on leaves the word as it is.
- Otherwise it is replaced at once, or after a space or punctuation. Typing the abbreviation with a
  capital gives a text with a capital.
- Password managers are excluded from the start; other programs can be added.

What you type is compared in memory, then forgotten: nothing is written or sent. **The texts
themselves are saved unencrypted in the settings file: keep passwords out of them.** No
effect in windows running as administrator.

On Linux the abbreviation shows up before it is erased, and `Tab` or `Enter` do not
trigger the replacement.

## "Clipboard" module

`Alt+Shift+V` opens the history near the pointer (the shortcut can be changed).

| Action | Effect |
|---|---|
| `↑` `↓` then `Enter`, or a click | Pastes the item into the previous window |
| `→` and `←`, or the chevron | Enlarges or reduces a long item |
| `Ctrl+P` or the pin | Pins or unpins |
| `Del` or the cross | Removes |
| Dragging the title | Moves the window |
| "Clear all" | Empties the history, except pinned items |
| `Esc` | Closes |

The selected row, or the one under the pointer, shows when it was copied.

Text, images and files are kept (images: 10 MB each at most, 100 MB in total, can be
turned off). History stays in memory; only pinned items are written to disk. Content
that password managers mark as excluded is ignored.

## "Launcher" module

`Alt+Space` (`Ctrl+Alt+Space` on Linux) opens a compact bar, with a shortcut you can
change, which unfolds with the results.

| Action | Effect |
|---|---|
| `Enter` | Opens, or copies the result of a calculation |
| `Shift+Enter` | The other action: shows the file, or the program of an application or of a window, in its folder (also the folder button of the row); pastes the result |
| `Ctrl+1` to `Ctrl+9` | Picks a result by its place |
| Moving the mouse, or `↓` on an empty bar | The home screen |
| `Esc` | Closes |

The home screen has the power buttons, the usual folders and the applications you open
often. "Applications" shows all of them by group, guessed from their names on Windows and
taken from their categories on Linux. Typing goes back to the search.
The folders can be hidden in the settings.

While music or a video plays, in a browser or a player, a bar shows its picture (or the icon
of the program), its title and its position, with previous, pause and next. A click on the
name of the program opens it. The bar can be turned off. On Linux, it reads the players
through MPRIS, and only shows pictures that are on the computer: nothing is downloaded.

A click on the picture shows it in large: it melts into its own blur, with shuffle, repeat,
10 seconds back and forward, the volume of the program, and the lyrics. `Space` plays or pauses,
`Esc` goes back. What a player does not offer is hidden.

**The lyrics are off until you ask for them.** They come from [LRCLIB](https://lrclib.net), a
free service: little-box then sends it the title and the artist of what you play, each time
the lyrics are shown. When they are timed, the line being sung is lit, and a click on a line
goes there. They are not saved, and belong to their authors.

Its plugins can be switched off one by one. A sign typed first searches only there:

| Sign | Plugin | Example |
|---|---|---|
| `/` | Applications, files and folders | `/report` |
| `<` | Open windows (Windows, X11) | `<mail` |
| `=` | Calculator | `(12 + 8) * 3` |
| `,` | Clipboard history | `,invoice` |
| `;` | Abbreviations of the text expander | `;sig` |
| `:` | Emoji and symbols | `:heart` |
| `>` | Commands, modules, Windows settings | `>restart` |
| | Music being played | `pause`, `next`, `volume 40` |
| | Units | `5 km in mi` |
| | Quick links | `yt cats` |
| | Date and time | `today + 10 days`, `time tokyo` |
| | Colours | `#ff8800` |
| | Text tools | `uuid`, `slug My title` |
| `?` | The list of plugins | |

Restarting, shutting down, signing out and emptying the bin ask for a second `Enter` or click. What
you open is counted on this computer only, to put it first; the counts can be erased or
turned off.

At startup, it stays minimized in the hidden icons; uncheck the option to have a
compact bar show up. The search covers names, in Desktop, Documents, Downloads,
Pictures, Music and Videos, or in the folders you specify. On Windows, it also covers
the other internal drives, except the folders of Windows and of the programs; the settings
have a switch for each drive, external and network ones included. Up to 150,000 files are
kept, shared between the drives. When [Everything](https://www.voidtools.com/) by voidtools is running, the files of the whole
computer are added under these results. After `/`, its own syntax works too
(`/ext:pdf invoice`).

## "Disk space" module

In the spirit of WinDirStat: scan of a drive, your home folder or a chosen folder,
with progress and cancellation. Contents sorted by size, proportional map, file types
and largest files. You can show an item in File Explorer or **move it to the Recycle
Bin** after confirmation; drive roots and system folders are refused.

Sizes are the space taken on disk, not the length of the files: a virtual machine
image announced at 512 GB counts for the few gigabytes it really uses, compressed files
count for their compressed size, and a file with several names (hard links) is counted
once. Links are not followed and cloud files that have not been downloaded count for
nothing.
Without administrator rights, protected folders are missing and a large drive takes a
few minutes.

The result stays in memory (about 240 MB for a drive of 4.4 million files) until you
scan another place or close the window.

## "Memory" module

Applications sorted by memory used, with their processes: **Pause**, **Resume**,
**Efficiency** (lowered priority, on Windows) and **Close** (cleanly, never by force).
A **low-end PC profile** pauses the chosen applications and stops the chosen services,
with one button or from the icon menu.

Pausing frees the processor and lets Windows take back part of the memory; only
closing frees all of it.

- Never touched: system, File Explorer, audio, antivirus, foreground application,
  little-box and keyboard tools (PowerToys, AutoHotkey).
- Paused applications resume when little-box closes, even if it crashes.
- Offered services on Windows, and no others: search indexing, SysMain, diagnostics,
  printing, Xbox, offline maps. They are stopped without changing their startup setting,
  with administrator approval; a reboot restores everything. Linux offers search
  indexing, error reports and printing only.

## Shortcuts

little-box takes precedence over Windows: `Win+V`, `Win+S`… can be assigned to it.
`Win+L` and `Ctrl+Alt+Del` remain with Windows.

## Application settings

Button at the bottom of the menu.

- Interface language: the device's, or French, English, Spanish, Portuguese, Arabic
  (right to left).
- Theme: automatic, light or dark.
- Appearance: colour theme (default, Absolutely, Ayu, Catppuccin or Everforest, each in light and dark), accent color (every accent checked for WCAG AA contrast in light and dark), interface size (80 to 140%).
- On launch: show the window, or stay in the hidden icons (default; the first launch
  always shows the window).
- When closing the window: stay in the hidden icons (default) or quit.
- Start with the computer.
- Windows settings: turn off text suggestions while typing and the `Win+V` history.
  The previous value is noted and put back if you uncheck or uninstall.

Settings open from the notification area icon and are saved in
`%APPDATA%\com.little-box.app\config.json` on Windows or
`~/.config/com.little-box.app/config.json` on Linux.

## Linux

First version, for testers: Ubuntu 22.04 and later (and close relatives), as a `.deb`
package or an AppImage. All the modules are there, but **none has been tried on a real
desktop yet**. Under Wayland, several features are reduced and the window says so. See
the [testers' guide](docs/linux-testing.md).

## Known limitations

- Letters that have variants no longer repeat when held down.
- No effect in windows running as administrator (a Windows restriction).
- Turn off PowerToys "Quick Accent" to avoid duplicates.
- The installer is not signed yet: Windows may warn at launch. See the
  [code signing policy](docs/code-signing.md) and the [Microsoft Store](docs/microsoft-store.md).

## Installing from source

Prerequisites: [Rust](https://rustup.rs), [Node.js](https://nodejs.org),
[pnpm](https://pnpm.io) and the
[Microsoft C++ build tools](https://tauri.app/start/prerequisites/).

```powershell
pnpm install
```

```powershell
pnpm tauri dev
```

Development builds have their own settings (`com.little-box.app.dev`). They leave the
accents to the installed little-box while it runs: quit it to try them.

Windows installer (per user, no administrator rights), produced in
`src-tauri/target/release/bundle/nsis`:

```powershell
pnpm tauri build
```

Automatic startup records the path of the running executable: turn it on from the
installed version, not from `pnpm tauri dev`.

Linux is built with Docker, from `docker/linux.Dockerfile` (Ubuntu 22.04):

```powershell
docker build -f docker/linux.Dockerfile -t little-box-linux docker
```

```powershell
docker run --rm -v "${PWD}:/src:ro" little-box-linux sh /src/docker/linux.sh sh -c "pnpm build && cd src-tauri && cargo test --workspace"
```

## Updates and usage counts

Official release builds ask `https://little-box.site` whether a newer
signed build exists, and what it contains, at startup and then every few
minutes. A critical update can be marked required: the application is then
paused, with only the update window and "Quit" left, until the update is
installed or the order is withdrawn. It stays paused if the service cannot be
reached after that. Development builds do not call the service, unless
`LITTLE_BOX_STATUS_URL` points them at a test server.

The same service can receive how often each module is opened or switched on,
and nothing else. The first time the settings open, and again when the terms
change, the application shows those terms. Refusing leaves every module working
and sends nothing. A modified copy of this repository can remove both calls;
the signing key that official builds trust is not in this repository.

## Contributing

| Folder | Contents |
|---|---|
| `src-tauri/crates/lb-core` | Accents, remapping, key display, sounds, history, calculation, search, disk, memory and configuration (no system dependency) |
| `src-tauri/crates/lb-win` | Windows: keyboard hook, injection, XAudio2 audio, clipboard, shortcuts, Direct2D windows, Recycle Bin, processes, services |
| `src-tauri/crates/lb-linux` | Linux: clipboard, X11 shortcuts, applications, trash, processes, services |
| `src-tauri/src` | Tauri application: icon, settings, floating windows, file index, translated menu |
| `src`, `index.html`, `popup.html` | Settings and floating windows (TypeScript without a framework) |
| `src/design-system.css` | Design system: monochrome "paper and ink" |

Tests, from `src-tauri`:

```powershell
cargo test --workspace
```

End-to-end test on Windows: it takes the foreground for about thirty seconds, so do not
touch the keyboard or mouse during that time.

```powershell
cargo run -p lb-win --example selftest
```

End-to-end test on Linux, on a virtual X server:

```powershell
docker run --rm -v "${PWD}:/src:ro" little-box-linux sh /src/docker/linux.sh sh docker/x11-tests.sh
```

**Adding an interface language**: a dictionary in `src/i18n.ts`, the menu texts in
`src-tauri/src/i18n.rs`, the code in `SUPPORTED`
(`crates/lb-core/src/locale.rs`) and an option in `index.html`. The Spanish,
Portuguese and Arabic translations would benefit from a review by native speakers.

**Adding an accent language**: an entry in
`crates/lb-core/src/accents/tables.rs`.

**Adding a module**: a menu entry and a section in `index.html`, a file in
`src/modules`, its card in `src/modules/dashboard.ts`, a section in the
configuration.

## Roadmap

Windows installer in the application's style and a signed release, trials on real Linux
desktops, taskbar improvements. See also [docs/module-plan.md](docs/module-plan.md).
