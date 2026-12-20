//! Clipboard, global shortcuts and desktop actions.
//!
//! One thread receives the X11 events (shortcuts, clipboard changes); another
//! one is the only one to read and write the clipboard.
//! On Wayland, the shortcuts are the system's: it runs
//! `little-box --clipboard` or `--launcher`.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lb_core::picture;
use lb_core::shortcut::{Combo, x_keycode};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xinput::{ConnectionExt as _, EventMask as XiEventMask, XIEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, Grab, GrabMode, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, ModMask, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use crate::portal_shortcuts::PortalShortcuts;
use crate::session::{detached, is_wayland, launch};
use crate::x11::Display;

/// Beyond this, a text is not kept.
const MAX_TEXT: usize = 200_000;
const MAX_FILES: usize = 500;
/// Marker set by password managers.
const SECRET: &str = "x-kde-passwordManagerHint";
const ANSWER_WAIT: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Clipboard = 0,
    Launcher = 1,
}

#[derive(Debug)]
pub enum DesktopEvent {
    /// New clipboard content: text, files or image.
    Copied {
        text: String,
        files: Vec<String>,
        picture: Option<Picture>,
    },
    /// Shortcut pressed, with the window that was active.
    Shortcut { shortcut: Shortcut, window: isize },
}

pub type DesktopListener = Box<dyn Fn(DesktopEvent) + Send>;

/// Copied image. Only PNG exists on Linux; `Dib` is the Windows one.
#[derive(Debug)]
pub enum Picture {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// What gets put on the clipboard.
#[derive(Debug, Clone, Copy)]
pub enum Content<'a> {
    Text(&'a str),
    Files(&'a [String]),
    /// `dib` is only used on Windows.
    Image {
        png: &'a [u8],
        dib: &'a [u8],
    },
}

enum Owned {
    Text(String),
    Files(Vec<String>),
    Image(Vec<u8>),
}

/// `None`: feature turned off.
#[derive(Debug, Clone, Default)]
pub struct DesktopSettings {
    pub clipboard: Option<Vec<u32>>,
    pub launcher: Option<Vec<u32>>,
    /// Also keep copied images.
    pub images: bool,
}

#[derive(Default)]
struct Wanted {
    watch: bool,
    images: bool,
    /// Grabbed shortcuts: shortcut, key code and modifiers.
    combos: Vec<(Shortcut, u8, u16)>,
    /// System-grabbed shortcuts monitored via XInput2 raw key events.
    raw_combos: Vec<(Shortcut, u8, u16)>,
    /// Shortcuts handled via XInput2 raw override fallback.
    overridden: Vec<Shortcut>,
}

enum Job {
    Changed,
    Copy(Owned, Sender<bool>),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Desktop {
    display: Arc<Display>,
    wanted: Arc<Mutex<Wanted>>,
    jobs: Sender<Job>,
    portal: Option<PortalShortcuts>,
    raw_input: bool,
}

impl Desktop {
    pub fn start(listener: DesktopListener) -> Result<Self, String> {
        let display = Arc::new(Display::open().ok_or("no X server")?);
        watch_clipboard(&display).ok_or("no XFixes extension")?;
        let raw_input = !is_wayland() && enable_raw_keyboard(&display).is_some();
        let wanted = Arc::new(Mutex::new(Wanted::default()));
        let listener = Arc::new(Mutex::new(listener));
        let portal = if is_wayland() {
            PortalShortcuts::start(listener.clone())
        } else {
            None
        };
        let (jobs, received) = channel();
        {
            let (wanted, listener) = (wanted.clone(), listener.clone());
            std::thread::Builder::new()
                .name("lb-clipboard".into())
                .spawn(move || clipboard_thread(&received, &wanted, &listener))
                .map_err(|error| error.to_string())?;
        }
        {
            let (display, wanted, jobs) = (display.clone(), wanted.clone(), jobs.clone());
            std::thread::Builder::new()
                .name("lb-desktop".into())
                .spawn(move || event_thread(&display, &wanted, &jobs, &listener))
                .map_err(|error| error.to_string())?;
        }
        Ok(Self {
            display,
            wanted,
            jobs,
            portal,
            raw_input,
        })
    }

    /// Shortcuts that were refused by X11 `grab_key` (e.g. taken by the WM)
    /// and are instead intercepted via XInput2 raw key events.
    pub fn overridden(&self) -> Vec<Shortcut> {
        lock(&self.wanted).overridden.clone()
    }

    /// Applies the settings and returns the shortcuts already taken elsewhere.
    pub fn configure(&self, settings: &DesktopSettings) -> Vec<Shortcut> {
        let mut wanted = lock(&self.wanted);
        wanted.watch = settings.clipboard.is_some();
        wanted.images = settings.images;
        wanted.combos.clear();
        wanted.raw_combos.clear();
        wanted.overridden.clear();
        // On Wayland, use the XDG GlobalShortcuts portal when available.
        if is_wayland() {
            drop(wanted);
            return match &self.portal {
                Some(portal) => portal.configure(settings),
                None => Vec::new(),
            };
        }
        let connection = &self.display.connection;
        let root = self.display.root;
        if let Ok(cookie) = connection.ungrab_key(Grab::ANY, root, ModMask::ANY) {
            let _ = cookie.check();
        }
        let mut refused = Vec::new();
        for (shortcut, ids) in [
            (Shortcut::Clipboard, &settings.clipboard),
            (Shortcut::Launcher, &settings.launcher),
        ] {
            let Some(ids) = ids else { continue };
            let parsed = Combo::parse(ids)
                .and_then(|combo| x_keycode(combo.key).map(|code| (combo, code, mask(&combo))));
            match parsed {
                Some((_, code, mask)) if self.grab(code, mask) => {
                    wanted.combos.push((shortcut, code, mask));
                }
                Some((combo, code, mask)) if self.raw_input && !combo.is_reserved() => {
                    wanted.raw_combos.push((shortcut, code, mask));
                    wanted.overridden.push(shortcut);
                }
                _ => refused.push(shortcut),
            }
        }
        refused
    }

    /// Grabs the key, with or without the locks (Caps Lock, Num Lock).
    fn grab(&self, code: u8, mask: u16) -> bool {
        let connection = &self.display.connection;
        let root = self.display.root;
        let locks = [0, u16::from(ModMask::LOCK), u16::from(ModMask::M2)];
        let variants = [locks[0], locks[1], locks[2], locks[1] | locks[2]];
        let done = variants.iter().all(|&extra| {
            connection
                .grab_key(
                    false,
                    root,
                    ModMask::from(mask | extra),
                    code,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .ok()
                .is_some_and(|cookie| cookie.check().is_ok())
        });
        if !done {
            for extra in variants {
                if let Ok(cookie) = connection.ungrab_key(code, root, ModMask::from(mask | extra)) {
                    let _ = cookie.check();
                }
            }
        }
        done
    }

    /// Puts a history item on the clipboard.
    pub fn copy(&self, content: Content<'_>) -> bool {
        let owned = match content {
            Content::Text(text) => Owned::Text(text.to_string()),
            Content::Files(files) => Owned::Files(files.to_vec()),
            Content::Image { png, .. } => Owned::Image(png.to_vec()),
        };
        let (done, answer) = channel();
        self.jobs.send(Job::Copy(owned, done)).is_ok()
            && answer.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
    }

    /// Irrelevant on Linux: shortcuts do not go through a window.
    pub fn window(&self) -> isize {
        0
    }
}

fn mask(combo: &Combo) -> u16 {
    let modifiers = combo.modifiers;
    [
        (modifiers.shift, ModMask::SHIFT),
        (modifiers.ctrl, ModMask::CONTROL),
        (modifiers.alt, ModMask::M1),
        (modifiers.win, ModMask::M4),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(0, |mask, (_, bit)| mask | u16::from(bit))
}

fn watch_clipboard(display: &Display) -> Option<()> {
    let connection = &display.connection;
    connection.xfixes_query_version(5, 0).ok()?.reply().ok()?;
    let clipboard = display.atom("CLIPBOARD")?;
    connection
        .xfixes_select_selection_input(
            display.root,
            clipboard,
            SelectionEventMask::SET_SELECTION_OWNER,
        )
        .ok()?
        .check()
        .ok()
}

fn enable_raw_keyboard(display: &Display) -> Option<()> {
    let connection = &display.connection;
    connection
        .xinput_xi_query_version(2, 0)
        .ok()?
        .reply()
        .ok()?;
    let mask = XiEventMask {
        deviceid: 1, // XIAllMasterDevices
        mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
    };
    connection
        .xinput_xi_select_events(display.root, &[mask])
        .ok()?
        .check()
        .ok()
}

fn event_thread(
    display: &Display,
    wanted: &Mutex<Wanted>,
    jobs: &Sender<Job>,
    listener: &Mutex<DesktopListener>,
) {
    // Time of the last release: auto-repeat sends a release and a press within
    // the same millisecond.
    let mut released = (0u8, 0u32);
    let mut raw_released = (0u8, 0u32);
    let relevant = ModMask::SHIFT | ModMask::CONTROL | ModMask::M1 | ModMask::M4;
    while let Ok(event) = display.connection.wait_for_event() {
        match event {
            Event::XfixesSelectionNotify(_) => {
                if lock(wanted).watch {
                    let _ = jobs.send(Job::Changed);
                }
            }
            Event::KeyRelease(key) => released = (key.detail, key.time),
            Event::KeyPress(key) => {
                if released == (key.detail, key.time) {
                    continue;
                }
                let held = u16::from(key.state) & u16::from(relevant);
                let found = lock(wanted)
                    .combos
                    .iter()
                    .find(|(_, code, mask)| *code == key.detail && *mask == held)
                    .map(|(shortcut, _, _)| *shortcut);
                if let Some(shortcut) = found {
                    let window = display.active_window() as isize;
                    (lock(listener))(DesktopEvent::Shortcut { shortcut, window });
                }
            }
            Event::XinputRawKeyRelease(raw) => {
                if let Ok(code) = u8::try_from(raw.detail) {
                    raw_released = (code, raw.time);
                }
            }
            Event::XinputRawKeyPress(raw) => {
                let Ok(code) = u8::try_from(raw.detail) else {
                    continue;
                };
                if raw_released == (code, raw.time) {
                    continue;
                }
                let has_candidate = lock(wanted)
                    .raw_combos
                    .iter()
                    .any(|(_, wanted_code, _)| *wanted_code == code);
                if !has_candidate {
                    continue;
                }
                let Some(pointer) = display
                    .connection
                    .query_pointer(display.root)
                    .ok()
                    .and_then(|c| c.reply().ok())
                else {
                    continue;
                };
                let held = u16::from(pointer.mask) & u16::from(relevant);
                let found = lock(wanted)
                    .raw_combos
                    .iter()
                    .find(|(_, wanted_code, wanted_mask)| {
                        *wanted_code == code && *wanted_mask == held
                    })
                    .map(|(shortcut, _, _)| *shortcut);
                if let Some(shortcut) = found {
                    let window = display.active_window() as isize;
                    (lock(listener))(DesktopEvent::Shortcut { shortcut, window });
                }
            }
            _ => {}
        }
    }
}

/// Formats offered by the clipboard owner.
fn targets(display: &Display) -> Option<Vec<String>> {
    let connection = &display.connection;
    let window = connection.generate_id().ok()?;
    connection
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            display.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .ok()?;
    let clipboard = display.atom("CLIPBOARD")?;
    let kind = display.atom("TARGETS")?;
    let property = display.atom("LITTLE_BOX_TARGETS")?;
    connection
        .convert_selection(window, clipboard, kind, property, CURRENT_TIME)
        .ok()?;
    connection.flush().ok()?;
    let deadline = Instant::now() + ANSWER_WAIT;
    let mut formats = None;
    while Instant::now() < deadline {
        match connection.poll_for_event().ok()? {
            Some(Event::SelectionNotify(answer)) if answer.requestor == window => {
                if answer.property != NONE {
                    let reply = connection
                        .get_property(true, window, property, AtomEnum::ANY, 0, 1024)
                        .ok()?
                        .reply()
                        .ok()?;
                    formats = reply
                        .value32()
                        .map(|atoms| atoms.filter_map(|atom| display.atom_name(atom)).collect());
                }
                break;
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    if let Ok(cookie) = connection.destroy_window(window) {
        let _ = cookie.check();
    }
    formats
}

/// Files first, otherwise text, otherwise an image.
fn read(
    clipboard: &mut arboard::Clipboard,
    display: &Display,
    images: bool,
) -> Option<DesktopEvent> {
    // Without the list of formats, a password cannot be recognized.
    let formats = targets(display)?;
    if formats.iter().any(|format| format == SECRET) {
        return None;
    }
    let offers = |name: &str| formats.iter().any(|format| format == name);
    if offers("text/uri-list")
        && let Ok(files) = clipboard.get().file_list()
        && !files.is_empty()
    {
        return Some(DesktopEvent::Copied {
            text: String::new(),
            files: files
                .iter()
                .take(MAX_FILES)
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            picture: None,
        });
    }
    let text = clipboard
        .get_text()
        .ok()
        .filter(|text| text.len() <= MAX_TEXT)
        .unwrap_or_default();
    let picture = if text.trim().is_empty() && images && offers("image/png") {
        clipboard.get_image().ok().and_then(|image| {
            let width = u32::try_from(image.width).ok()?;
            let height = u32::try_from(image.height).ok()?;
            picture::rgba_to_png(width, height, &image.bytes).map(|png| Picture::Png(png.data))
        })
    } else {
        None
    };
    (!text.is_empty() || picture.is_some()).then(|| DesktopEvent::Copied {
        text,
        files: Vec::new(),
        picture,
    })
}

fn write(clipboard: &mut arboard::Clipboard, content: Owned) -> bool {
    match content {
        Owned::Text(text) => clipboard.set_text(text).is_ok(),
        Owned::Files(files) => {
            let files: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
            clipboard.set().file_list(&files).is_ok()
        }
        Owned::Image(png) => picture::png_to_rgba(&png).is_some_and(|(width, height, rgba)| {
            let image = arboard::ImageData {
                width: width as usize,
                height: height as usize,
                bytes: Cow::Owned(rgba),
            };
            clipboard.set_image(image).is_ok()
        }),
    }
}

/// Keeps the same object all along: on X11, copied content only exists as long
/// as its owner is there to hand it over.
fn clipboard_thread(
    jobs: &Receiver<Job>,
    wanted: &Mutex<Wanted>,
    listener: &Mutex<DesktopListener>,
) {
    let (Ok(mut clipboard), Some(display)) = (arboard::Clipboard::new(), Display::open()) else {
        return;
    };
    let mut pending = None;
    loop {
        let Some(job) = pending.take().or_else(|| jobs.recv().ok()) else {
            return;
        };
        match job {
            Job::Copy(content, done) => {
                let _ = done.send(write(&mut clipboard, content));
            }
            Job::Changed => {
                // Some programs change owner several times in a row: wait for
                // things to settle.
                loop {
                    match jobs.recv_timeout(Duration::from_millis(80)) {
                        Ok(Job::Changed) => {}
                        Ok(other) => {
                            pending = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                // Watching may have been turned off while waiting.
                let (watch, images) = {
                    let wanted = lock(wanted);
                    (wanted.watch, wanted.images)
                };
                if watch && let Some(event) = read(&mut clipboard, &display, images) {
                    (lock(listener))(event);
                }
            }
        }
    }
}

/// Asks for the keyboard for our window with this title, once it is shown.
/// No effect on a Wayland window, invisible from here.
pub fn activate_window(title: &str) {
    let title = title.to_string();
    std::thread::spawn(move || {
        let Some(display) = Display::open() else {
            return;
        };
        let ours = std::process::id();
        // Time for the window manager to know about it.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(30));
            let found = display.windows().into_iter().find(|&window| {
                display.window_pid(window) == ours && display.title(window) == title
            });
            if let Some(window) = found {
                if display.active_window() == window {
                    return;
                }
                // "2": request from a tool, which the window manager grants.
                display.ask(window, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
            }
        }
    });
}

/// Goes back to `window` and sends Ctrl+V to it. On Wayland, only copying is
/// possible: pasting is left to the user.
pub fn paste_into(window: isize) {
    let Ok(window) = u32::try_from(window) else {
        return;
    };
    if window == 0 || is_wayland() {
        return;
    }
    std::thread::spawn(move || {
        // Time for our window to disappear.
        std::thread::sleep(Duration::from_millis(150));
        let Some(display) = Display::open() else {
            return;
        };
        display.ask(window, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
        std::thread::sleep(Duration::from_millis(80));
        // Send nothing if going back failed: the text would land elsewhere.
        if display.active_window() != window {
            return;
        }
        let (Some(control), Some(v)) = (display.keycode_of(0xFFE3), display.keycode_of(0x76))
        else {
            return;
        };
        let connection = &display.connection;
        for (kind, key) in [
            (KEY_PRESS_EVENT, control),
            (KEY_PRESS_EVENT, v),
            (KEY_RELEASE_EVENT, v),
            (KEY_RELEASE_EVENT, control),
        ] {
            let _ = connection.xtest_fake_input(kind, key, CURRENT_TIME, NONE, 0, 0, 0);
        }
        let _ = connection.get_input_focus().map(|cookie| cookie.reply());
    });
}

/// Pointer position and work area of its screen: (x, y, left, top, right,
/// bottom), in physical pixels.
pub fn cursor_area() -> (i32, i32, i32, i32, i32, i32) {
    let fallback = (0, 0, 0, 0, 1920, 1080);
    let Some(display) = Display::open() else {
        return fallback;
    };
    let connection = &display.connection;
    let Some(pointer) = connection
        .query_pointer(display.root)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return fallback;
    };
    let (x, y) = (i32::from(pointer.root_x), i32::from(pointer.root_y));
    let monitors = connection
        .randr_get_monitors(display.root, true)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.monitors)
        .unwrap_or_default();
    let rectangle = |m: &x11rb::protocol::randr::MonitorInfo| {
        let (left, top) = (i32::from(m.x), i32::from(m.y));
        (
            left,
            top,
            left + i32::from(m.width),
            top + i32::from(m.height),
        )
    };
    let Some((mut left, mut top, mut right, mut bottom)) = monitors
        .iter()
        .map(rectangle)
        .find(|&(left, top, right, bottom)| x >= left && x < right && y >= top && y < bottom)
        .or_else(|| monitors.first().map(rectangle))
    else {
        return fallback;
    };
    // Without the desktop panels (common to all screens).
    if let [wx, wy, width, height, ..] = display.values(display.root, "_NET_WORKAREA")[..] {
        let (wx, wy) = (wx as i32, wy as i32);
        let (l, t) = (left.max(wx), top.max(wy));
        let (r, b) = (right.min(wx + width as i32), bottom.min(wy + height as i32));
        if l < r && t < b {
            (left, top, right, bottom) = (l, t, r, b);
        }
    }
    (x, y, left, top, right, bottom)
}

/// Systemd unit name accepted for an application.
fn unit_name(id: &str) -> String {
    let escaped: String = id
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' => (byte as char).to_string(),
            other => format!("\\x{other:02x}"),
        })
        .collect();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() % 1_000_000_000)
        .unwrap_or(0);
    format!("app-littlebox-{escaped}-{now}")
}

/// Opens an application, a file, a folder or a web address.
pub fn open_target(target: &str) -> bool {
    let path = Path::new(target);
    match path
        .file_stem()
        .filter(|_| path.extension().is_some_and(|e| e == "desktop"))
    {
        Some(id) => {
            let unit = unit_name(&id.to_string_lossy());
            launch(detached("gio", &["launch", target], Some(&unit)))
        }
        None => launch(detached("xdg-open", &[target], None)),
    }
}

/// `file://` URI of a path, every tricky character encoded.
fn file_uri(path: &str) -> String {
    let encoded: String = path
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect();
    format!("file://{encoded}")
}

/// Shows a file in the file manager.
pub fn reveal(path: &str) -> bool {
    let shown = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("['{}']", file_uri(path)))
        .arg("''")
        .output()
        .is_ok_and(|output| output.status.success());
    // Otherwise, at least its folder.
    shown
        || Path::new(path)
            .parent()
            .is_some_and(|folder| launch(detached("xdg-open", &[folder], None)))
}

/// Character of an X11 key symbol.
fn symbol_char(symbol: u32) -> Option<char> {
    match symbol {
        0x20..=0x7E | 0xA0..=0xFF => char::from_u32(symbol),
        0x0100_0000..=0x0110_FFFF => char::from_u32(symbol - 0x0100_0000),
        // Dead keys.
        0xFE50 => Some('`'),
        0xFE51 => Some('´'),
        0xFE52 => Some('^'),
        0xFE53 => Some('~'),
        0xFE57 => Some('¨'),
        _ => None,
    }
}

/// Characters printed on the keys, according to the active layout.
pub fn key_chars(ids: &[u32]) -> Vec<(u32, char)> {
    let Some(display) = Display::open() else {
        return Vec::new();
    };
    let keys = display.keys();
    ids.iter()
        .filter_map(|&id| {
            let code = x_keycode(id)?;
            let symbols = &keys.iter().find(|(known, _)| *known == code)?.1;
            Some((id, symbol_char(*symbols.first()?)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_names_stay_safe() {
        assert_eq!(file_uri("/a b/é'.txt"), "file:///a%20b/%C3%A9%27.txt");
        let unit = unit_name("org.gnome.a-b");
        assert!(
            unit.starts_with(r"app-littlebox-org.gnome.a\x2db-"),
            "{unit}"
        );
        assert_eq!(
            lb_core::memory::unit_app(&format!("{unit}.scope")).as_deref(),
            Some("org.gnome.a-b")
        );
    }
}
