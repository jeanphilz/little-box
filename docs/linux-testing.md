# little-box on Linux: testers' guide

First Linux version. It was compiled and its features tried in a container, **never on
a real desktop**: your feedback is the first.

Target: Ubuntu 22.04 and later, and its relatives (Linux Mint, Pop!_OS…), 64-bit
processor (x86-64).

## What it contains

Clipboard, launcher, disk space and memory. **No keyboard modules yet** (accents,
test, sounds, remapping).

## Install

Debian package (recommended):

```sh
sudo apt install ./little-box_0.1.0_amd64.deb
```

Or the AppImage, without installing (requires `libfuse2`, or `libfuse2t64` on Ubuntu
24.04):

```sh
sudo apt install libfuse2
chmod +x little-box_0.1.0_amd64.AppImage
./little-box_0.1.0_amd64.AppImage
```

Start it from a terminal while testing: error messages show up there.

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
| Shortcuts | taken by little-box | to be created in the system settings |
| Pasting from history | automatic | `Ctrl+V` by hand |
| Clipboard history | complete | some copies may be missing |
| Closing an application (Memory) | yes | no |
| Memory profile from the icon | yes | no, from the window |

Under Wayland, create the shortcuts in **Settings → Keyboard → View and Customize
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

**Launcher**

- [ ] The shortcut opens the bar and it takes keyboard focus.
- [ ] Applications, your files, a calculation and web search respond.
- [ ] An application opened by the launcher stays open after quitting little-box.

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
