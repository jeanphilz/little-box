<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/little-box-horizontal-reversed.svg">
  <img src="assets/logo/little-box-horizontal.svg" alt="little-box" height="96">
</picture>

**Fewer clicks, more speed.**

A launcher, your accents, your ready-made texts and your memory under control.<br>
One free, open-source app, under 10 MB at rest on Windows.

[![Latest version](https://img.shields.io/github/v/release/jeanphilz/little-box?label=version&color=1A1C20)](https://github.com/jeanphilz/little-box/releases/latest)
[![License](https://img.shields.io/github/license/jeanphilz/little-box?color=1A1C20)](LICENSE)

[**Download**](https://github.com/jeanphilz/little-box/releases/latest) · [Website](https://little-box.site) · [Guide](docs/guide.md) · [What's new](CHANGELOG.md)

</div>

![The launcher: what is playing, folders and applications on the left, a search on the right](docs/images/launcher.png)

## What it does

<table>
  <tr>
    <td width="50%"><img src="docs/store/en-2-accents.png" alt="Hold a letter to get its accents"><br><b>Accents</b>: hold a letter, pick its variant.</td>
    <td width="50%"><img src="docs/store/en-3-snippets.png" alt="An abbreviation becomes a whole text"><br><b>Text expander</b>: <code>;mail</code> becomes your address.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/memory.png" alt="Applications sorted by the memory they use"><br><b>Memory</b>: see what uses it, pause or close it.</td>
    <td width="50%"><img src="docs/store/en-5-home.png" alt="The home page and its modules"><br><b>Ten tools</b>: switch on only what you need.</td>
  </tr>
</table>

And also:

- **Launcher**: applications, files, open windows, sums, units, emoji and the web, with `Alt+Space`.
- **Clipboard**: text, images and files you copied, with `Alt+Shift+V`.
- **Remapping**: give a key another role, or none.
- **Key display**: show the keys you press, for demos and tutorials.
- **Keyboard test**: check that every key responds.
- **Disk space**: see what fills a drive.
- **Hot Coffee**: keep the computer awake.

In English, French, Spanish, Portuguese and Arabic, light or dark. The
[guide](docs/guide.md) covers every module and its settings.

## Install

| System | File |
|---|---|
| Windows 11 | [`x64-setup.exe`](https://github.com/jeanphilz/little-box/releases/latest) (no administrator rights needed) |
| Linux (preview) | [`.deb` or `.AppImage`](https://github.com/jeanphilz/little-box/releases/latest), Ubuntu 22.04 and later: [testers' guide](docs/linux-testing.md) |

The Windows installer is not signed yet, so SmartScreen may warn:
[why, and what is planned](docs/code-signing.md).

## Light and private

- **Nothing loads until you need it.** Under 10 MB of private memory at rest on Windows, about
  30 MB once the launcher has built its index. [Details](docs/guide.md#memory-used).
- **What you type stays on your computer.** Usage counts are sent only if you accept:
  [what is sent](docs/guide.md#updates-and-usage-counts).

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
