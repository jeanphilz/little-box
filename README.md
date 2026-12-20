# little-box

**Version 1.4.0.201226** · [MIT](LICENSE) License · Windows 11 · Linux (first version, to be tested)

A lightweight, open-source toolbox, meant to replace the useful parts of PowerToys
without their resource use.

<img width="2880" height="1800" alt="image" src="https://github.com/user-attachments/assets/9ef06933-5814-41bd-ae72-cb82c8a95ad6" />


## Why

At rest, little-box fits in **less than 10 MB of private memory**, with no noticeable
processor activity: no window or WebView is loaded until you open one. The first
time the launcher opens, it builds an index that stays in memory (about 30 MB
in total on the test machine).

## The window

A menu on the left sorts the modules into three families: "Keyboard", "Tools" and
"System". The home page shows each one's purpose and main setting, with a switch for
those that can be turned off; the version is displayed at the top of the menu. On each page, options are folded under precise
headings.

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
sharing. Off by default; Windows only. The icon menu switches it on and off.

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

## "Clipboard" module

`Alt+Shift+V` opens the history near the pointer (the shortcut can be changed).

| Action | Effect |
|---|---|
| `↑` `↓` then `Enter`, or a click | Pastes the item into the previous window |
| `Ctrl+P` or 📌 | Pins or unpins |
| `Del` or ✕ | Removes |
| "Clear all" | Empties the history, except pinned items |
| `Esc` | Closes |

Text, images and files are kept (images: 10 MB each at most, 100 MB in total, can be
turned off). History stays in memory; only pinned items are written to disk. Content
that password managers mark as excluded is ignored.

## "Launcher" module

`Alt+Space` (`Ctrl+Alt+Space` on Linux) opens a compact bar, with a shortcut you can
change, which unfolds with the results: applications, files and folders, calculator,
Google search.

| Action | Effect |
|---|---|
| `Enter` | Opens, or copies the result of a calculation |
| `Shift+Enter` | Shows the file in its folder |
| `Esc` | Closes |

At startup, it stays minimized in the hidden icons; uncheck the option to have a
compact bar show up. The search covers names, in Desktop, Documents, Downloads,
Pictures, Music and Videos, or in the folders you specify. It does not cover the whole
disk the way Everything does.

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
package or an AppImage. Clipboard, launcher, disk space and memory; **no keyboard
modules yet**. Under Wayland, several features are reduced and the window says so. See
the [testers' guide](docs/linux-testing.md).

## Known limitations

- Letters that have variants no longer repeat when held down.
- No effect in windows running as administrator (a Windows restriction).
- Turn off PowerToys "Quick Accent" to avoid duplicates.
- Microsoft Store applications without a Start menu shortcut do not appear in the
  launcher.
- The installer is not signed yet: Windows may warn at launch.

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

Development builds have their own settings (`com.little-box.app.dev`).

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

Official release builds ask `https://little-box-api.vercel.app` whether a newer
signed build exists, and what it contains. A critical update can be marked
required: the application then asks to install it and keeps asking if the
service cannot be reached after that. Development builds do not call the service.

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

Windows installer in the application's style and a signed release, keyboard modules on
Linux, taskbar improvements. See also [docs/module-plan.md](docs/module-plan.md).
