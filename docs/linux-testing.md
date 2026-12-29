# little-box on Linux: testers' guide

First Linux version. It was compiled and its features tried in a container, **never on
a real desktop**: your feedback is the first.

Target: Ubuntu 22.04 and later, and its relatives (Linux Mint, Pop!_OS…), 64-bit
processor (x86-64).

## What it contains

Clipboard, launcher, text expander, widgets, disk space, memory, and the keyboard modules (accents,
test, remapping, key display).

The keyboard modules and the text expander read the keys in one of two ways:

- `/dev/input`, on X11 and Wayland, if your account may read it (often the `input` group).
  Any program of that account can then read every key: only do it if you accept that.
- otherwise X11 (XInput2), which on Wayland only sees programs running through XWayland.

Typing back needs `xdotool` on X11 and `wtype` on Wayland. GNOME does not accept `wtype`.

## Install

Debian package (recommended):

```sh
sudo apt install ./little-box_1.0.0_amd64.deb
```

Or the AppImage, without installing (requires `libfuse2`, or `libfuse2t64` on Ubuntu
24.04):

```sh
sudo apt install libfuse2
chmod +x little-box_1.0.0_amd64.AppImage
./little-box_1.0.0_amd64.AppImage
```

Start it from a terminal while testing: error messages show up there.

The `.deb` package depends on `librsvg2-common` (for GTK/Adwaita SVG icons) and
recommends `xdotool`, `wtype`, `wl-clipboard`, and `xclip` for auto-pasting, text
expansion, and Wayland clipboard access.

Note on memory usage: since v1.1.0, **Keep the launcher ready** (`launcher.keep_ready`) is enabled
by default and pre-warms a hidden WebKitGTK launcher window at startup.

- **Launcher kept ready (default):** the full process tree (`little-box` + `WebKitWebProcess` +
  `WebKitNetworkProcess`) uses roughly 250-300 MB combined RSS at rest (measured ~302 MB combined on
  an Ubuntu 24.04 X11 debug build: ~127 MB main process, ~132 MB `WebKitWebProcess`, ~43 MB
  `WebKitNetworkProcess`). Release builds are typically somewhat lower.
- **Keep the launcher ready off** (in Launcher settings): before any window opens, GTK +
  AppIndicator use roughly 50-60 MB RSS for the main `little-box` process alone. WebKitGTK child
  processes are only spawned while Settings or a popup is open.

## Shortcuts

| Window | Default shortcut |
|---|---|
| Clipboard | `Alt+Shift+V` |
| Launcher | `Ctrl+Alt+Space` (`Alt+Space` is used by the system) |

They can be changed on each module's page. A ⚠ marks a shortcut that is already taken.

## Wayland or X11?

```sh
echo $XDG_SESSION_TYPE
```

Ubuntu most often opens a `wayland` session. little-box does fewer things there:

| | X11 | Wayland |
|---|---|---|
| Shortcuts | taken by little-box | through the desktop portal, or created in the system settings |
| Pasting from history | automatic | automatic with `wtype` or `ydotool`, otherwise `Ctrl+V` by hand |
| Clipboard history | complete | complete with `wl-clipboard`, otherwise some copies may be missing |
| Text expander | yes | with `wtype`, not on GNOME |
| Open windows in the launcher | yes | no |
| Closing an application (Memory) | yes | Hyprland and Sway only |
| Widgets | yes | through XWayland, after a restart of little-box; not on Hyprland and Sway |

Under Wayland, if the shortcuts do nothing, create them in **Settings → Keyboard → View and Customize
Shortcuts → Custom Shortcuts**, with the commands shown on the "Clipboard" and
"Launcher" pages:

```sh
little-box --clipboard
little-box --launcher
```

(with the AppImage, use the full path of the file).

The login screen often lets you choose an "Ubuntu on Xorg" session to compare.

## The icon

little-box lives in the notification area. Ubuntu shows it out of the box; other GNOME
desktops require the "AppIndicator" extension. Without an icon, launch little-box
again: this reopens its window.

## Things to check

Tick what works, note what does not.

**General**

- [ ] The window opens, text is readable, light and dark theme.
- [ ] The icon appears; its menu opens the settings and quits.
- [ ] "Start with the computer" works after logging in again.

**Clipboard**

- [ ] Copied text, image (screenshot) and files appear.
- [ ] Choosing an item pastes it again (or copies it, under Wayland).
- [ ] Files copied again paste correctly in the file manager.
- [ ] A password copied from KeePassXC does **not** appear.
- [ ] The window moves when its title is dragged.

**Launcher**

- [ ] The shortcut opens the bar and it takes keyboard focus.
- [ ] Applications, your files, a calculation and web search respond.
- [ ] An application opened by the launcher stays open after quitting little-box.
- [ ] Moving the mouse opens the home screen (under Wayland, `↓` does it if the mouse does not).
- [ ] A video in a browser, then a music player, show in the bar above the power buttons; pause,
      next, the position and the name of the program work.
- [ ] "Applications" shows them by group; `Esc` goes back.

- [ ] `<` followed by a word lists the open windows (X11), and `Enter` brings one forward.
- [ ] `:heart` pastes the sign; `yt cats` opens the search; `?` lists the plugins.

**Text expander**

- [ ] Add an abbreviation, switch the module on, type it in the try-out area, then in
      another program: only the text remains, accents included.
- [ ] A text of several lines, and one with `{cursor}`.
- [ ] Nothing happens in KeePassXC.

**Widgets**

- [ ] They appear on the desktop, stay below the other windows and on every workspace.
- [ ] Clicks beside them reach the desktop; a tile can be dragged, and resized by its corner.
- [ ] They do not cover the icons of the desktop (known on GNOME and Cinnamon only).
- [ ] The battery, the first day of the week, the hours and the temperatures are those of the system.
- [ ] A click opens Clocks, Calendar, Weather or the Bluetooth settings when they are installed.
- [ ] On Wayland, "Restart" on their page makes them appear.
- [ ] With two screens, the "Screen" choice moves them; unplugging that screen brings them back.

**Disk space**

- [ ] The scan of your home folder finishes, with sizes consistent with the "Disk
      Usage Analyzer" tool.
- [ ] "Show in the file manager" opens the right folder.
- [ ] "Move to Recycle Bin": the file is in the trash and can be restored. Try with an
      unimportant file.

**Memory**

Save your work before these tests.

- [ ] The list shows your applications, with readable names, and nothing belonging to
      the desktop itself.
- [ ] Pause then Resume on an unimportant application.
- [ ] Quitting little-box sets paused applications running again.
- [ ] Same thing if you kill little-box (`pkill -x little-box`).
- [ ] (X11) "Close" closes the application cleanly.
- [ ] Stopping a service asks for your password; refusing it changes nothing.

## Reporting a problem

Open an issue on the project's repository, or tell the person who sent you the package.
Include the distribution and its version, `wayland` or `x11`, what you did, what
happened, and the terminal messages.

## Uninstall

```sh
sudo apt remove little-box
```

Settings remain in `~/.config/com.little-box.app/`; delete that folder to start from
scratch.
