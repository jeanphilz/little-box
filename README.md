<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/little-box-horizontal-reversed.svg">
  <img src="assets/logo/little-box-horizontal.svg" alt="little-box" height="96">
</picture>

**Fewer clicks, more speed.**

A launcher, your accents, your ready-made texts and your memory under control.<br>
Widgets on your desktop, too. One free, open-source app.

[![Latest version](https://img.shields.io/github/v/release/jeanphilz/little-box?label=version&color=1A1C20)](https://github.com/jeanphilz/little-box/releases/latest)
[![License](https://img.shields.io/github/license/jeanphilz/little-box?color=1A1C20)](LICENSE)

[**Microsoft Store**](https://apps.microsoft.com/detail/9MV7L3HQMCFV) · [Download](https://github.com/jeanphilz/little-box/releases/latest) · [Website](https://little-box.site) · [What's new](CHANGELOG.md)

</div>

![Widgets on the desktop: music, digital clock, weather, clock, date, batteries and calendar](docs/store/en-1-widgets.png)

## What it does

<table>
  <tr>
    <td width="50%"><img src="docs/store/en-3-launcher.png" alt="The launcher: what is playing, Wi-Fi, Bluetooth, volume, folders and applications"><br><b>Launcher</b>: everything from the keyboard, with <code>Alt+Space</code>.</td>
    <td width="50%"><img src="docs/store/en-2-lyrics.png" alt="The music widget shows the line being sung, then the controls under the pointer"><br><b>Lyrics</b>: one line at a time, in the music widget.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/store/en-4-accents.png" alt="Hold a letter to get its accents"><br><b>Accents</b>: hold a letter, pick its variant.</td>
    <td width="50%"><img src="docs/store/en-5-snippets.png" alt="An abbreviation becomes a whole text"><br><b>Text expander</b>: <code>;mail</code> becomes your address.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/store/en-6-memory.png" alt="Applications sorted by the memory they use"><br><b>Memory</b>: see what uses it, pause or close it.</td>
    <td width="50%"><b>And also</b><br>Clipboard history, remapping, key display, keyboard test, disk space and Hot Coffee: switch on only what you need.</td>
  </tr>
</table>

And also:

- **Widgets**: clocks, date, calendar, weather, batteries and music. They stand on a grid, never cover your icons,
  and pause behind a full screen.
- **Launcher**: applications, files, open windows, sums, units, emoji and the web.
- **Capsule**: a small shape at the edge of the screen, for what is going on: music, timer, charger, Wi-Fi and Bluetooth.
- **Clipboard**: text, images and files you copied, with `Alt+Shift+V`.
- **Remapping**: give a key another role, or none.
- **Key display**: show the keys you press, for demos and tutorials.
- **Keyboard test**: check that every key responds.
- **Disk space**: see what fills a drive.
- **Hot Coffee**: keep the computer awake.

In English, French, Spanish, Portuguese and Arabic, light or dark.

## Install

| System | File |
|---|---|
| Windows 11 | [**Microsoft Store**](https://apps.microsoft.com/detail/9MV7L3HQMCFV): signed by Microsoft, updated by the Store |
| Windows 11, without the Store | [`x64-setup.exe`](https://github.com/jeanphilz/little-box/releases/latest) (no administrator rights needed) |
| Linux (preview) | [`.deb` or `.AppImage`](https://github.com/jeanphilz/little-box/releases/latest), Ubuntu 22.04 and later: [testers' guide](docs/linux-testing.md) |

The `.exe` is not signed yet, so SmartScreen may warn:
[why, and what is planned](docs/code-signing.md).

## Light and private

- **You choose what runs.** Every module can be switched off. The launcher is kept ready, to open at once: an option
  in its settings frees that memory. The widgets use about 200 MB while they are shown.
- **What you type stays on your computer.** Usage counts are sent only if you accept:
  [terms and privacy](https://little-box.site/conditions). Lyrics and weather ask their own services, once you
  turn them on: [what is sent](docs/code-signing.md#privacy).

## Contribute

Built with [Tauri](https://tauri.app), Rust and TypeScript.

```powershell
pnpm install
```

```powershell
pnpm tauri dev
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the prerequisites, the tests and the map of the code.
Ideas and bugs go to the [issues](https://github.com/jeanphilz/little-box/issues).
Reviews of the Spanish, Portuguese and Arabic texts are welcome.

## License

[MIT](LICENSE)
