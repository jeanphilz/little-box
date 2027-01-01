# Changelog

The release workflow reads the section whose title is the tag, without the leading `v`.
Optional status fields sit in an HTML comment on the line after the title:

<!-- status force="false" min="0.0.0" message="" beta="false" -->

`force` asks official builds that are still behind this version to install it.
`min` does the same for every build older than that version. `message` is the
sentence shown above the lists. `beta` shows a badge on official builds of this
version. It can be changed later on the status service.

## Unreleased

### Features

- Widgets: the network shows whether Wi-Fi is on and the name of the network. A click opens the settings of the system (#99).
- Widgets: the countdown shows the days left until a date, with what it is for. Both stay on the computer (#99).

### Fixes

- Widgets (Windows): they are still behind any application in front, not only one that fills the screen. The second hand, the lines of the seconds and the controls of the music come back with the desktop (#93).
- Widgets: the lines around the digital clock are hidden while the widgets are still (#93).
- Widgets: the grid reaches the sides of the screen, and a tile can stand against them (#94).

## 1.2.2

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- Capsule (Windows): it shows the notifications of the other applications, with their buttons, in place of the banner of Windows. Do not disturb still holds. It can be turned off.
- Capsule (Windows): for a call, a green button to answer and a red one to decline, when the application offers them.
- Settings: small animated screens show how to pull the capsule out, for each of its places.
- Premium widgets: the version from the website can be paid for, once little-box.site takes payments. A key given earlier and a payment that is not finished are both still followed, and the window says that a key opens this computer.
- Purchases: the window names everything that is sold, follows the light theme, and shows where the payment is.

### Changes

- Capsule: the logo of the application that plays stands beside the song. A click on it shows that application.
- Capsule: a black that is deeper at the bottom, with the light coming from above.
- Capsule: the volume and the brightness only have their picture, their bar and their level.
- Screen saver: Enter and Space also leave it.

### Fixes

- Capsule: it comes out at once, even after a long rest.
- The capsule no longer becomes slower the longer music is played, and it uses much less of the processor.
- The capsule no longer opens by itself after it was pulled out, nor for a volume or a brightness that nobody changed.
- Capsule (Windows): the panel of Windows no longer shows the brightness a second time.
- Capsule: the position in the song can be moved with Apple Music.
- Capsule: a card that goes behind no longer flashes.
- Purchases (Windows): with the copy of the Microsoft Store already installed, the one of the website offers to switch to it, also when "Open" is chosen in the Store.
- Linux: nothing is ever locked or sold, however the program was built.

## 1.2.1

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- Capsule: hold the pointer against the edge of the screen to pull it out. It shows the time, Wi-Fi and Bluetooth, the timer, the stopwatch and the music with its lyrics, one thing at a time.
- Capsule: it can also stand at the top, in the middle.
- Capsule (Windows): it shows the volume when it changes, in place of the window of Windows, and the brightness of the screen.
- Capsule: a button opens a screen saver with the time and the music, or your photos. It can be turned off.
- Color picker: a small window shows the color that was picked, its codes and the last ones.
- Settings (Windows): an activation key opens the paid features on one computer. It can be turned off, then on again. The window of the purchase leads to it.
- Updates (Windows): a small window says once that a new version is there, and installs it.
- Purchases (Windows): the copy of the website leads to the one of the Microsoft Store. Once that one is installed, it removes itself and the settings stay.

### Changes

- Launcher: Wi-Fi, Bluetooth, the volume and the player moved to the capsule. The words typed for them still work.
- Capsule: it takes the place of the small music player, which is removed.
- Capsule: black at every size, with the light of what it shows or the colors of the cover in its corner.
- Linux: the capsule is plain and black, without the colors of the cover, the lyrics or the screen saver.
- Settings: the explanations are behind a small icon, and the color picker is in Tools.
- Widgets and capsule: they are also still when Windows saves energy, not only on battery saver.

### Fixes

- The application could stop responding when the pointer moved over the capsule.
- Widgets: the same space everywhere, between them and along the edges of the screen.
- Widgets: screen time shows the icon of each application.
- Music: the capsule and the widget show it at the same time, and a short sound of an application no longer opens the player.
- Capsule: no sound when the charger is unplugged.

## 1.2.0

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- Capsule: a small shape that comes when something happens, then leaves: charger, low battery, Bluetooth device, Wi-Fi, screenshot, download, timer or music. It takes the corner you choose, above the windows or on the desktop.
- Widgets: timer and stopwatch, note, photos, system, world clock and screen time (#99). Screen time only counts while its widget is on the desktop, stays on the computer, and is erased with the widget.
- Widgets: a small music player above the windows, on one line.
- Widgets: each one has its own page of settings, and a right-click on the desktop takes it off (#92, #103).
- Color picker: copies any color of the screen, and keeps the last ones (#101).
- Launcher: it opens the clipboard history and the recycle bin, and can empty the bin (#81, #89).
- Launcher (Windows): it can open with the Windows key alone.
- Clipboard: a search bar to filter the history, in a wider window (#89).
- A new getting started.

### Changes

- Widgets: the grid uses the whole screen, and its columns line up (#94).
- Launcher: Wi-Fi, Bluetooth and volume are easier to reach, and an application found twice is shown once (#78, #96, #97).

### Fixes

- Widgets: they come back to their place after sleep, and no longer vanish under the pointer (#100).
- Widgets: nothing moves behind a full-screen application or on battery saver (#93).
- Launcher: show an empty-state message when searching open windows (`<`) finds no matches (#86).
- Launcher: show consistent plugin icons with prefix key badges in the `?` plugin list (#87).
- Settings: format keyboard shortcuts consistently across Home cards and module settings pages (#88).

## 1.1.1

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- Widgets: a digital clock, with 12 or 24 hours as the system shows them. Lines all around it light up as the seconds go by.
- Widgets: they can stand on any screen. The settings show the screens and the one in use; while the chosen one is unplugged, the widgets wait on another (#71).
- Widgets on Linux: X11, and GNOME or KDE on Wayland through XWayland after a restart of little-box. They follow the first day of the week, the temperatures, the hours and the batteries of the system, and a click opens its applications. Hyprland and Sway arrange the windows themselves: the widgets cannot stay there (#80).
- Widgets: the lyrics in the music widget, in medium and in large, with the same agreement as in the launcher: the line sung now and the next one, out of focus. The title, the artist and the controls come with the pointer. They leave during a full screen and while the battery saver is on (#80).

### Changes

- Widgets: they stand on a grid and never cover an icon of the desktop. Without room, a widget waits and the settings say which one; it comes as soon as icons are removed or hidden. When "Align icons to grid" is off in Windows, the widgets are placed freely (#69, #82).
- Widgets: they pause behind a full screen. The clocks go on, one minute after the other (#70).
- Widgets: far less work while nothing moves, for the pointer, the clock and the tiles (#80).
- Widgets: none is chosen in advance. The list of the settings is where they are picked (#72).
- Updates: little-box asks for a new version at startup, when the computer wakes up, when its settings are opened, and every six hours in between.

### Fixes

- Widgets (Windows): a click on the date or the calendar no longer opens another application (#80).
- Lyrics: found more often, when the player adds the album or other words to the name of the artist.

## 1.1.0

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- Widgets on the desktop (Windows): clock, date, calendar, weather, batteries and music. They can be dragged anywhere on the screen and resized; a click opens the application of the computer. The weather asks for a city first. They use about 200 MB of memory while they are shown. The ready-made versions can sell some of them; compiled from the source, they are all free.
- Animations with a light bounce everywhere: windows, lists, menus, switches, accents and visible keys, when they appear and when they leave. One option turns them off, in the general settings.
- Launcher: the music player takes the colours of the cover. In large, the cover melts into its own blur.
- Launcher: shuffle, repeat and the volume of the player. Type "pause" or "next" to control the music from the search bar.
- Launcher: the position in the song can be dragged back and forth, or moved with the wheel.
- Launcher: Wi-Fi, Bluetooth and the volume of the computer, on the home screen and from the search bar: "wifi", "bluetooth", "volume 40". The battery is shown next to them.
- Launcher: opens as a bar alone, or with everything at once: two pictures to choose from in its settings.
- Launcher: the bar says what has just changed ("Wi-Fi, On"), then goes back to what it showed.
- Launcher: a button clears the search, another one goes back from the large cover or from all the applications.
- Launcher: lyrics that follow the song. Off by default: the title and the artist are sent to lrclib.net to find them.

### Changes

- Launcher: lock, sleep, sign out, restart and shut down are behind one button.
- Menu: the launcher, the accents, the clipboard, the text expander and the widgets come first, then the keyboard.
- Icons: two tones by default.
- Launcher: kept ready by default, to open at once. It uses more memory at rest; the option is in the launcher settings.
- Settings: far fewer explanations, and shorter ones.

## 1.0.3

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- A package for the Microsoft Store, signed by Microsoft

## 1.0.2

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- Text expander (Windows): a new choice, "Offer it", shows the text in a small bubble next to the cursor instead of replacing the word by itself. Tab, Enter or a click writes it; Esc or typing on leaves the word as it is.
- Launcher: a click on the cover of what is playing (Spotify, Apple Music, browsers…) shows it in large, alone with the title, the position and the buttons. The name of the application opens it.
- Home: a "What's new" button after an update, gone once it has been read. The getting started tour has left Home for "About little-box" in the settings.
- Launcher: the selected file, folder, application or window has a button that shows it in its folder, like `Shift+Enter`. For an application of the Start menu, the program itself is shown instead of its shortcut (#61).
- Launcher (Windows): files are found on every internal drive, not only in the personal folders. The settings list the drives with a switch each, personal folders moved to another drive are followed, the room is shared between the drives, and an empty search points to this setting (#63).

### Fixes

- Updates, terms of use and downloads now use `https://little-box.site`, the new address of the service.
- Accents (Windows): holding a letter works in the search of the Start menu. Windows draws this menu above every other window, so the accents follow one another in the text while the key is held, or with the left and right arrows; releasing the key keeps the one shown (#62).
- Disk space (Windows): more system files are protected from deletion: what Windows marks as system at the root of a drive or of a user profile, Windows installations on other drives, `NTUSER.DAT` and its logs, the profiles of other users and the data of Windows in `AppData`. A protected item shows a lock and the reason (#64).
- After an update started by hand, little-box opens its window again instead of staying next to the clock.
- The Disk space module keeps its result in about a third of the memory, and frees it when another place is chosen instead of waiting for the window to close.
- Accents (Linux): return valid BCP-47 language tags from Linux keyboard layout discovery, safely fall back in the custom-keys layout picker so `Intl.DisplayNames` never throws `RangeError`, report layout loading errors accurately, and clear page-scoped errors when navigating away.
- Accents (Linux): accept Linux XKB keyboard layout IDs alongside Windows hex HKLs in config sanitization and match layout rules case-insensitively so per-layout custom characters are preserved and applied.
- Keyboard: responsive keycap typography and a compact return glyph on vertical Numpad Enter prevent label clipping at the default 1060x720 window size and in narrow containers across Remapping, Keyboard test, and Accents.
- Terms of use: separated the scrollable terms body from a dedicated non-overlapping action footer bar in light and dark themes.
- Linux: migrate legacy Windows `.exe` default `excludedApps` entries from pre-1.0.0 configs on load (renaming password managers to Linux names and dropping Windows-only shell hosts `searchhost.exe` and `startmenuexperiencehost.exe`) and persist the migrated config cleanly.
- Release status: increase changelog note line limit to 600 bytes with UTF-8 word-boundary clipping so release notes are never truncated mid-word, and mark `1.0.0` as `beta="false"`.
- Linux/Hyprland: support Hyprland 0.57+ Lua dispatch syntax (`hyprctl eval` / `hl.dispatch`) alongside legacy hyprlang dispatch for popup positioning, resizing, focusing, and closing windows, and disable compositor titlebar decorations on frameless Launcher and Clipboard popups.
- Text expander (Linux): serialize keystroke injection with atomic X11 XTest (and single-call `wtype` on Wayland) so continuous typing no longer interleaves with or erases surrounding text, and reconcile modifier state against live X11/evdev state so missed modifier releases after shortcuts never lock out expansion.
- CLI (Linux): handle `--help`/`-h` and `--version`/`-V` before Tauri startup and single-instance forwarding so they immediately print output and exit `0`, honor `--show` on initial launch, and enforce single-instance locking with Unix domain socket argument forwarding on Linux sessions without D-Bus.
- Linux: add `librsvg2-common` dependency, `Recommends` for runtime helpers (`xdotool`, `wtype`, `wl-clipboard`, `xclip`), and updated keyboard/text-expander description to `.deb` packaging metadata; avoid `gtk_window_set_titlebar()` warnings on Wayland Settings and Update windows.
- Linux: resolve Launcher app icons using the configured GTK icon theme, `index.theme` inheritance (`Adwaita`, `AdwaitaLegacy`, `hicolor`), non-`apps` freedesktop contexts (`places`, `devices`, `legacy`, `scalable`, `symbolic`), and system fallback directories when `XDG_DATA_DIRS` is empty.
- Settings: pause inactive/hidden module demo timers and CSS animations immediately with CSS containment to reduce WebKit CPU/repaint overhead, and clarify Windows vs Linux memory footprint in docs.
- Linux/Memory: hid the unsupported-Wayland warning banner on Hyprland and Sway where window closing and foreground detection work.
- Linux/Popup: added a subtle 1px edge border on non-glass Launcher and Clipboard windows so light popups stay legible over white windows on non-composited X11.
- Launcher: web search rows now show "Enter search" in the footer, heart emoji rows keep "heart" in their titles, and abbreviations show expanded placeholder previews in results.
- UI/i18n: fixed French colon spacing (" : ") appearing in English UI labels and error messages while preserving French typography.
- Linux/Session: sign-out now terminates only the active session (`XDG_SESSION_ID`) instead of all sessions of `$USER`, and session commands report actual command exit status.
- Linux/Media: MPRIS now retries connecting to the session D-Bus if unavailable on first call, and refreshes cached `.desktop` entries with a bounded TTL.

## 1.0.1

<!-- status force="false" min="0.0.0" message="" beta="false" -->

### Features

- A welcome on first launch, filling the window before the application shows, and again from the home page: the logo, then the modules under it; pointing at one fades the logo into a short demo of it (#46).
- The Memory list shows the icon of each application (#47).
- Rounder corners for the launcher on Windows.
- A Refresh button and a right-click Refresh on the Disk space page read the drives again and stay on the shown folder (#45).
- A required update now pauses the whole app until it is installed: shortcuts, keyboard features, windows and the icon menu, except "Quit". Settings are left as they are.
- little-box asks for required updates every few minutes instead of once a day.
- The update window offers the download page when installing fails, and the Microsoft Store for a Store copy.

### Fixes

- Right-click Refresh, `F5` and `Ctrl+R` no longer reload the whole app (#45).
- On Windows, the launcher and the clipboard history no longer open without the keyboard over the quick settings, the notification centre or the Start menu: the panel is closed first (#48).

## 1.0.0

<!-- status force="false" min="0.0.0" message="" beta="false" -->

The numbering starts again at 1.0.0: this version comes after 1.4.0.

### Features

- Each module page shows a small animated demonstration in place of a long text; the details are under "Good to know".
- Text expander: an abbreviation typed in any program becomes a sentence, an address or a link, with dates, the time, the clipboard and the position of the cursor. Everything is set in the window, with a preview and a try-out area; no configuration file. A small animated scene shows how it works.
- Launcher: 15 plugins that can be switched off one by one (applications and files, open windows, calculator, units, clipboard history, abbreviations, emoji, commands, little-box modules, Windows settings, quick links, date and time, colours, text tools, web). A sign typed first searches only one of them; `?` lists them.
- Launcher: the search tolerates a typing mistake in an application name and puts first what is opened often. The bar has a small bounce when it opens, unfolds and folds, never while typing; it can be turned off.
- Launcher: moving the mouse opens a home screen with the power buttons, the usual folders and applications. "Applications" shows all of them by group. The folders can be hidden. Typing goes back to the search.
- Launcher: the music or the video being played shows on the home screen, with its picture, its position and its controls. The name of the program opens it. It can be turned off.
- Launcher (Windows): when Everything by voidtools is running, the files of the whole computer are found too. It can be turned off.
- Clipboard: rows take one line and can be enlarged; the row under the pointer shows when it was copied, and the window can be moved.
- Accent popup (Windows): a small bounce when it opens, unless the animation effects of Windows are off.
- The logo is on the home page too. The menu has no shadow and no accent bar any more.
- Coloured icons drawn for little-box, in three styles to choose from in the settings.
- The settings and update windows have their own title bar in place of the one of the system.
- Options are open on every page; a section can still be folded.

### Fixes

- Accents: a development build no longer opens a second popup while the installed little-box is running.
- Launcher: applications can be found before the file index is complete.
- Launcher: applications of the Microsoft Store without a shortcut (Paint, Calculator...) are found too.

## 1.4.0

<!-- status force="false" min="0.0.0" message="" beta="true" -->

### Features

- Launcher: the web search engine can be chosen (Google, DuckDuckGo, Bing, Brave, Ecosia, Startpage, Qwant, or any address with `{query}`), and its logo is shown on the search row.
- Launcher: applications show their own icon; folders, files and calculations have icons too.
- New logo, app icon and favicons.
- A consistent set of icons in the menu, the home page, the launcher and the clipboard, in place of letters and emoji.
- Linux: keyboard engine and keyboard modules (accents, remapping, key display, keyboard test, layouts).
- Linux global shortcuts: added `org.freedesktop.portal.GlobalShortcuts` support on Wayland, XInput2 raw-key fallback for system-grabbed shortcuts on X11, and extended X11 keycode coverage for media, browser, power, and F13-F24 keys.
- Linux/Wayland clipboard: native event-driven Wayland clipboard monitoring and writing (`wl-paste --watch` / `wl-copy`) with pure-Wayland startup (no XWayland required), Wayland (`wtype`/`ydotool`) and X11 CLI auto-paste, broader password-manager exclusion hints, and BMP/JPEG/WebP image format detection.
- Linux Memory module: reversible Efficiency mode (`SCHED_BATCH` + idle I/O priority), Wayland window discovery, closing, and foreground detection (Hyprland and Sway), best-effort `process_madvise` RAM trimming on pause, and `.deb` uninstall recovery.

### Fixes

- Keyboard test: keys already tested are now clearly different from keys never pressed (solid fill and a check mark), in every colour theme.
- Launcher and clipboard windows no longer have a frame or boxed rows; the selected row has a tint and an accent bar.
- Linux: Hot Coffee now verifies `systemd-inhibit` startup (reaping failed processes), falls back to XDG Portal and ScreenSaver D-Bus inhibit interfaces, and surfaces activation errors instead of leaving the switch falsely enabled.
- Linux: use Linux-appropriate UI copy (Trash, elevated privileges, Super+L) and default excluded app names, and publish `.deb` updater artifacts alongside AppImage.
- Linux: deterministic `.desktop` display-name matching, `.desktop` ID normalization, `--resume-paused` XDG config lookup, and Linux service sanitization.
- Linux/Wayland: Clipboard and Launcher popups now float, size, position near the cursor / upper third of the active monitor, and receive keyboard focus on Hyprland and Sway.
- Docker: the Linux build image keeps an executable `pnpm` binary.

## 0.3.0

<!-- status force="false" min="0.0.0" message="" beta="true" -->

### Features

- A softer, quieter design: hairline borders, rounded corners, flat settings rows on a blue-grey base, system fonts, in light and dark. It is the only look: the style choice (Simple, Sketch) is gone.
- Colour themes: Absolutely, Ayu, Catppuccin and Everforest, each in light and dark, chosen in Settings. The first accent swatch takes the colour of the theme. The accent popup, the key display and the clipboard and launcher windows follow it.
- A new amber accent color.
- Each accent color is checked for contrast in light and dark, and selected states no longer rely on color alone (check marks, bars, rings).
- Support for increased contrast and Windows high contrast.
- Hot Coffee module: keeps the computer awake, and optionally the screen on, while it is switched on. It can be toggled from its page or from the tray menu.
- A Check for updates button in the settings.
- The Sounds module is hidden for now: its page is gone from the menu and no keystroke sound plays.

### Fixes

- The accent popup finds the text cursor in Chromium-based apps such as Notion. If it still cannot, it opens at the mouse pointer instead of the bottom of the window.
- The update window follows the system theme.
- Contrast: green and red accents, and the disk map's media, programs and documents colors, now reach 4.5:1 for their text.
- A single solid focus ring replaces the dashed one; screen readers read the accent color names in the chosen language.

## 0.2.7

<!-- status force="false" min="0.0.0" message="" beta="true" -->

### Features

- Official builds ask the status service about updates and can be required to install a critical one.
- After the terms are accepted, opening or switching on a module adds to an aggregate count. No name, keystroke, window title or clipboard is sent.
- The status service can show or hide a Beta badge on this version.

### Fixes

- None yet.
