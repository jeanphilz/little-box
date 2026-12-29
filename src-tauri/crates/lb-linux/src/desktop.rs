//! Clipboard, global shortcuts and desktop actions.
//!
//! One thread receives the X11 events (shortcuts, clipboard changes); another
//! one is the only one to read and write the clipboard.
//! On Wayland, the shortcuts are the system's: it runs
//! `little-box --clipboard` or `--launcher`.

use std::borrow::Cow;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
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

use crate::hyprland;
use crate::portal_shortcuts::PortalShortcuts;
use crate::session::{detached, is_wayland, launch};
use crate::x11::Display;

/// Beyond this, a text is not kept.
const MAX_TEXT: usize = 200_000;
const MAX_FILES: usize = 500;
/// Markers set by password managers across KDE, Freedesktop, and Windows-compat apps.
const SECRET_FORMATS: &[&str] = &[
    "x-kde-passwordmanagerhint",
    "application/x-kde-passwordmanagerhint",
    "x-freedesktop-passwordmanagerhint",
    "application/x-password",
    "excludeclipboardcontentfrommonitorprocessing",
    "canincludeinclipboardhistory",
];
const ANSWER_WAIT: Duration = Duration::from_millis(500);

fn is_secret_format(format: &str) -> bool {
    let lower = format.trim().to_ascii_lowercase();
    SECRET_FORMATS.contains(&lower.as_str())
}

fn offered_image_mime(formats: &[String]) -> Option<&str> {
    const SUPPORTED: &[&str] = &[
        "image/png",
        "image/bmp",
        "image/x-bmp",
        "image/jpeg",
        "image/webp",
    ];
    SUPPORTED.iter().copied().find(|&wanted| {
        formats
            .iter()
            .any(|f| f.trim().eq_ignore_ascii_case(wanted))
    })
}

fn decode_percent(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn parse_uri_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let rest = line.strip_prefix("file://")?;
            let path = rest.strip_prefix("localhost").unwrap_or(rest);
            path.starts_with('/').then(|| decode_percent(path))
        })
        .take(MAX_FILES)
        .collect()
}

fn bmp_to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    // Standard BMP file header is 14 bytes starting with "BM", followed by the DIB.
    if bytes.len() > 14 && &bytes[..2] == b"BM" {
        picture::dib_to_png(&bytes[14..]).map(|png| png.data)
    } else {
        picture::dib_to_png(bytes).map(|png| png.data)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Clipboard = 0,
    Launcher = 1,
    Color = 2,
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
    pub color: Option<Vec<u32>>,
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
    WaylandChanged,
    Copy(Owned, Sender<bool>),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Desktop {
    display: Option<Arc<Display>>,
    wanted: Arc<Mutex<Wanted>>,
    jobs: Sender<Job>,
    portal: Option<PortalShortcuts>,
    raw_input: bool,
    wayland_watcher: Mutex<Option<Child>>,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(mut child) = lock(&self.wayland_watcher).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Desktop {
    pub fn start(listener: DesktopListener) -> Result<Self, String> {
        let display = Display::open().map(Arc::new);
        let x11_ok = if let Some(ref d) = display {
            watch_clipboard(d).is_some()
        } else {
            false
        };
        if !is_wayland() && !x11_ok {
            return Err(if display.is_none() {
                "no X server".into()
            } else {
                "no XFixes extension".into()
            });
        }
        let raw_input = !is_wayland()
            && display
                .as_ref()
                .is_some_and(|display| enable_raw_keyboard(display).is_some());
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
        if let Some(ref d) = display
            && x11_ok
        {
            let (display, wanted, jobs) = (d.clone(), wanted.clone(), jobs.clone());
            let listener = listener.clone();
            std::thread::Builder::new()
                .name("lb-desktop".into())
                .spawn(move || event_thread(&display, &wanted, &jobs, &listener))
                .map_err(|error| error.to_string())?;
        }
        let wayland_watcher = if is_wayland() {
            start_wayland_watcher(jobs.clone())
        } else {
            None
        };
        Ok(Self {
            display,
            wanted,
            jobs,
            portal,
            raw_input,
            wayland_watcher: Mutex::new(wayland_watcher),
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
        let Some(ref display) = self.display else {
            return Vec::new();
        };
        let connection = &display.connection;
        let root = display.root;
        if let Ok(cookie) = connection.ungrab_key(Grab::ANY, root, ModMask::ANY) {
            let _ = cookie.check();
        }
        let mut refused = Vec::new();
        for (shortcut, ids) in [
            (Shortcut::Clipboard, &settings.clipboard),
            (Shortcut::Launcher, &settings.launcher),
            (Shortcut::Color, &settings.color),
        ] {
            let Some(ids) = ids else { continue };
            let parsed = Combo::parse(ids)
                .and_then(|combo| x_keycode(combo.key).map(|code| (combo, code, mask(&combo))));
            match parsed {
                Some((_, code, mask)) if self.grab(display, code, mask) => {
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
    fn grab(&self, display: &Display, code: u8, mask: u16) -> bool {
        let connection = &display.connection;
        let root = display.root;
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

/// Event-driven Wayland clipboard watcher using `wl-paste --watch`
/// (`ext-data-control-v1` / `zwlr_data_control_manager_v1`).
fn start_wayland_watcher(jobs: Sender<Job>) -> Option<Child> {
    let mut child = Command::new("wl-paste")
        .args(["--watch", "sh", "-c", "printf '\\n'"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let _ = std::thread::Builder::new()
        .name("lb-wl-clipboard".into())
        .spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                if line.is_err() || jobs.send(Job::WaylandChanged).is_err() {
                    break;
                }
            }
        });
    Some(child)
}

fn wl_paste_bytes(mime: Option<&str>) -> Option<Vec<u8>> {
    let mut cmd = Command::new("wl-paste");
    cmd.arg("--no-newline");
    if let Some(mime) = mime {
        cmd.args(["--type", mime]);
    }
    let output = cmd.output().ok()?;
    output.status.success().then_some(output.stdout)
}

fn read_wayland(images: bool) -> Option<DesktopEvent> {
    let output = Command::new("wl-paste").arg("--list-types").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let formats: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if formats.is_empty() || formats.iter().any(|f| is_secret_format(f)) {
        return None;
    }
    let offers = |name: &str| formats.iter().any(|f| f.eq_ignore_ascii_case(name));
    if offers("text/uri-list")
        && let Some(raw) = wl_paste_bytes(Some("text/uri-list"))
    {
        let files = parse_uri_list(&String::from_utf8_lossy(&raw));
        if !files.is_empty() {
            return Some(DesktopEvent::Copied {
                text: String::new(),
                files,
                picture: None,
            });
        }
    }
    let text_mime = [
        "text/plain;charset=utf-8",
        "text/plain",
        "UTF8_STRING",
        "STRING",
    ]
    .into_iter()
    .find(|mime| offers(mime));
    let text = text_mime
        .and_then(|mime| wl_paste_bytes(Some(mime)))
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .filter(|t| t.len() <= MAX_TEXT)
        .unwrap_or_default();
    let picture = if text.trim().is_empty()
        && images
        && let Some(mime) = offered_image_mime(&formats)
        && let Some(raw) = wl_paste_bytes(Some(mime))
    {
        if mime.eq_ignore_ascii_case("image/png") {
            (raw.len() <= picture::MAX_PNG).then_some(Picture::Png(raw))
        } else if mime.eq_ignore_ascii_case("image/bmp") || mime.eq_ignore_ascii_case("image/x-bmp")
        {
            bmp_to_png(&raw).map(Picture::Png)
        } else {
            None
        }
    } else {
        None
    };
    (!text.is_empty() || picture.is_some()).then(|| DesktopEvent::Copied {
        text,
        files: Vec::new(),
        picture,
    })
}

fn write_wayland(content: &Owned) -> bool {
    let mut cmd = Command::new("wl-copy");
    let payload: Vec<u8> = match content {
        Owned::Text(text) => text.as_bytes().to_vec(),
        Owned::Files(files) => {
            cmd.args(["--type", "text/uri-list"]);
            files
                .iter()
                .map(|path| format!("{}\r\n", file_uri(path)))
                .collect::<String>()
                .into_bytes()
        }
        Owned::Image(png) => {
            cmd.args(["--type", "image/png"]);
            png.clone()
        }
    };
    let Ok(mut child) = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(&payload).is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    }
    child.wait().is_ok_and(|status| status.success())
}

/// Files first, otherwise text, otherwise an image.
fn read(
    clipboard: &mut arboard::Clipboard,
    display: &Display,
    images: bool,
) -> Option<DesktopEvent> {
    // Without the list of formats, a password cannot be recognized.
    let formats = targets(display)?;
    if formats.iter().any(|format| is_secret_format(format)) {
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
    let picture = if text.trim().is_empty() && images && offered_image_mime(&formats).is_some() {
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
    let mut clipboard = arboard::Clipboard::new().ok();
    let display = Display::open();
    if clipboard.is_none() && !is_wayland() {
        return;
    }
    let mut pending = None;
    loop {
        let Some(job) = pending.take().or_else(|| jobs.recv().ok()) else {
            return;
        };
        match job {
            Job::Copy(content, done) => {
                let ok = if is_wayland() && write_wayland(&content) {
                    true
                } else if let Some(ref mut cb) = clipboard {
                    write(cb, content)
                } else {
                    false
                };
                let _ = done.send(ok);
            }
            Job::WaylandChanged => {
                loop {
                    match jobs.recv_timeout(Duration::from_millis(80)) {
                        Ok(Job::WaylandChanged) => {}
                        Ok(other) => {
                            pending = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let (watch, images) = {
                    let wanted = lock(wanted);
                    (wanted.watch, wanted.images)
                };
                if watch && let Some(event) = read_wayland(images) {
                    (lock(listener))(event);
                }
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
                if watch
                    && let (Some(cb), Some(disp)) = (clipboard.as_mut(), display.as_ref())
                    && let Some(event) = read(cb, disp, images)
                {
                    (lock(listener))(event);
                }
            }
        }
    }
}

fn has_sway() -> bool {
    std::env::var_os("SWAYSOCK").is_some_and(|v| !v.is_empty())
}

fn run_json(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn find_hyprland_client(json: &str, pid: u32, title: &str) -> Option<(String, Option<(i32, i32)>)> {
    let serde_json::Value::Array(clients) = serde_json::from_str::<serde_json::Value>(json).ok()?
    else {
        return None;
    };
    clients.into_iter().find_map(|client| {
        let client_pid = u32::try_from(client.get("pid")?.as_i64()?).ok()?;
        let client_title = client.get("title")?.as_str()?;
        let address = client.get("address")?.as_str()?;
        if client_pid != pid || client_title != title || !hyprland::valid_address(address) {
            return None;
        }
        let anchor = client
            .get("at")
            .and_then(serde_json::Value::as_array)
            .and_then(|at| {
                let x = i32::try_from(at.first()?.as_i64()?).ok()?;
                let y = i32::try_from(at.get(1)?.as_i64()?).ok()?;
                Some((x, y))
            });
        Some((address.to_string(), anchor))
    })
}

fn find_hyprland_client_address(json: &str, pid: u32, title: &str) -> Option<String> {
    find_hyprland_client(json, pid, title).map(|(address, _)| address)
}

fn escape_sway_regex(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '\\' | '"'
                | '.'
                | '+'
                | '*'
                | '?'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '^'
                | '$'
                | '|'
        ) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn sway_popup_command(pid: u32, title: &str, x: i32, y: i32, width: u32, height: u32) -> String {
    let escaped = escape_sway_regex(title);
    format!(
        "[pid={pid} title=\"^{escaped}$\"] floating enable, border none, resize set {width} {height}, move position {x} {y}, focus"
    )
}

fn sway_resize_command(pid: u32, title: &str, width: u32, height: u32) -> String {
    let escaped = escape_sway_regex(title);
    format!("[pid={pid} title=\"^{escaped}$\"] resize set {width} {height}")
}

fn parse_hyprland_cursor_area(
    cursor_json: &str,
    monitors_json: &str,
) -> Option<(i32, i32, i32, i32, i32, i32)> {
    let cursor: serde_json::Value = serde_json::from_str(cursor_json).ok()?;
    let x = i32::try_from(cursor.get("x")?.as_i64()?).ok()?;
    let y = i32::try_from(cursor.get("y")?.as_i64()?).ok()?;
    let serde_json::Value::Array(monitors) =
        serde_json::from_str::<serde_json::Value>(monitors_json).ok()?
    else {
        return None;
    };

    let parse_monitor = |m: &serde_json::Value| -> Option<(i32, i32, i32, i32, bool)> {
        let mx = i32::try_from(m.get("x")?.as_i64()?).ok()?;
        let my = i32::try_from(m.get("y")?.as_i64()?).ok()?;
        let raw_w = m.get("width")?.as_f64()?;
        let raw_h = m.get("height")?.as_f64()?;
        let transform = m
            .get("transform")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        let (raw_w, raw_h) = if transform % 2 == 1 {
            (raw_h, raw_w)
        } else {
            (raw_w, raw_h)
        };
        let scale = m
            .get("scale")
            .and_then(serde_json::Value::as_f64)
            .filter(|&s| s > 0.0)
            .unwrap_or(1.0);
        let logical_w = (raw_w / scale).round() as i32;
        let logical_h = (raw_h / scale).round() as i32;
        let reserved = m
            .get("reserved")
            .and_then(serde_json::Value::as_array)
            .map(|r| {
                let get = |idx: usize| {
                    r.get(idx)
                        .and_then(serde_json::Value::as_i64)
                        .and_then(|v| i32::try_from(v).ok())
                        .unwrap_or(0)
                };
                (get(0), get(1), get(2), get(3))
            })
            .unwrap_or((0, 0, 0, 0));
        let left = mx + reserved.0;
        let top = my + reserved.1;
        let right = mx + logical_w - reserved.2;
        let bottom = my + logical_h - reserved.3;
        let focused = m
            .get("focused")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        (right > left && bottom > top).then_some((left, top, right, bottom, focused))
    };

    let parsed: Vec<(i32, i32, i32, i32, bool)> =
        monitors.iter().filter_map(parse_monitor).collect();
    let (left, top, right, bottom, _) = parsed
        .iter()
        .copied()
        .find(|&(l, t, r, b, _)| x >= l && x < r && y >= t && y < b)
        .or_else(|| {
            parsed
                .iter()
                .copied()
                .find(|&(_, _, _, _, focused)| focused)
        })
        .or_else(|| parsed.first().copied())?;
    Some((x, y, left, top, right, bottom))
}

fn parse_sway_cursor_area(outputs_json: &str) -> Option<(i32, i32, i32, i32, i32, i32)> {
    let serde_json::Value::Array(outputs) =
        serde_json::from_str::<serde_json::Value>(outputs_json).ok()?
    else {
        return None;
    };
    let chosen = outputs
        .iter()
        .find(|o| o.get("focused").and_then(serde_json::Value::as_bool) == Some(true))
        .or_else(|| outputs.first())?;
    let rect = chosen.get("rect")?;
    let left = i32::try_from(rect.get("x")?.as_i64()?).ok()?;
    let top = i32::try_from(rect.get("y")?.as_i64()?).ok()?;
    let width = i32::try_from(rect.get("width")?.as_i64()?).ok()?;
    let height = i32::try_from(rect.get("height")?.as_i64()?).ok()?;
    if width <= 0 || height <= 0 {
        return None;
    }
    let right = left + width;
    let bottom = top + height;
    // Sway does not expose global pointer coordinates via IPC; center on the focused output.
    Some((left + width / 2, top + height / 2, left, top, right, bottom))
}

enum PopupOp {
    Configure {
        title: String,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    Resize {
        title: String,
        width: u32,
        height: u32,
    },
}

fn run_swaymsg(cmd: &str) -> bool {
    match Command::new("swaymsg").arg(cmd).output() {
        Ok(output) if output.status.success() => true,
        Ok(output) => {
            let err = String::from_utf8_lossy(&output.stderr);
            let detail = err.trim();
            if !detail.is_empty() {
                eprintln!("Sway IPC failed ({cmd}): {detail}");
            }
            false
        }
        Err(err) => {
            eprintln!("Sway IPC failed to spawn swaymsg: {err}");
            false
        }
    }
}

fn apply_wayland_popup_configure(title: &str, x: i32, y: i32, width: u32, height: u32) {
    let ours = std::process::id();
    if hyprland::is_active() {
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(30));
            if let Some(json) = hyprland::run_json(&["-j", "clients"])
                && let Some(address) = find_hyprland_client_address(&json, ours, title)
            {
                let _ = hyprland::configure_popup(&address, x, y, width, height);
                return;
            }
        }
        eprintln!("Hyprland popup configure timed out waiting for '{title}'");
        return;
    }
    if has_sway() {
        let cmd = sway_popup_command(ours, title, x, y, width, height);
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(30));
            if run_swaymsg(&cmd) {
                return;
            }
        }
    }
}

fn apply_wayland_popup_resize(title: &str, width: u32, height: u32) {
    let ours = std::process::id();
    if hyprland::is_active() {
        if let Some(json) = hyprland::run_json(&["-j", "clients"])
            && let Some((address, anchor)) = find_hyprland_client(&json, ours, title)
        {
            let _ = hyprland::resize_popup(&address, width, height, anchor);
        }
        return;
    }
    if has_sway() {
        let cmd = sway_resize_command(ours, title, width, height);
        let _ = run_swaymsg(&cmd);
    }
}

fn wayland_popup_sender() -> &'static Sender<PopupOp> {
    static SENDER: OnceLock<Sender<PopupOp>> = OnceLock::new();
    SENDER.get_or_init(|| {
        let (tx, rx) = channel::<PopupOp>();
        let _ = std::thread::Builder::new()
            .name("lb-wayland-popup".into())
            .spawn(move || {
                let mut pending = None;
                loop {
                    let Some(op) = pending.take().or_else(|| rx.recv().ok()) else {
                        return;
                    };
                    match op {
                        PopupOp::Configure {
                            title,
                            x,
                            y,
                            width,
                            height,
                        } => apply_wayland_popup_configure(&title, x, y, width, height),
                        PopupOp::Resize {
                            title,
                            mut width,
                            mut height,
                        } => {
                            // Coalesce rapid resize requests for the same popup
                            // so typing never builds a stale IPC backlog.
                            while let Ok(next) = rx.try_recv() {
                                match next {
                                    PopupOp::Resize {
                                        title: next_title,
                                        width: next_w,
                                        height: next_h,
                                    } if next_title == title => {
                                        width = next_w;
                                        height = next_h;
                                    }
                                    other => {
                                        pending = Some(other);
                                        break;
                                    }
                                }
                            }
                            apply_wayland_popup_resize(&title, width, height);
                        }
                    }
                }
            });
        tx
    })
}

/// Floats, removes WM decorations, sizes, positions, and focuses a popup window
/// on Wayland compositors that expose window management IPC (Hyprland and Sway).
pub fn configure_wayland_popup(title: &str, x: i32, y: i32, width: u32, height: u32) {
    if !is_wayland() {
        activate_window(title);
        return;
    }
    if !hyprland::is_active() && !has_sway() {
        return;
    }
    let _ = wayland_popup_sender().send(PopupOp::Configure {
        title: title.to_string(),
        x,
        y,
        width,
        height,
    });
}

/// Our windows are placed by the compositor itself (Hyprland, Sway): they tile
/// what they are not told about, and know no window that stays on the desktop.
pub fn places_popups() -> bool {
    is_wayland() && (hyprland::is_active() || has_sway())
}

/// Resizes a floating popup window via Wayland compositor IPC (Hyprland and
/// Sway), since compositors may ignore client-side `xdg_toplevel` size updates.
pub fn resize_wayland_popup(title: &str, width: u32, height: u32) {
    if !is_wayland() || (!hyprland::is_active() && !has_sway()) {
        return;
    }
    let _ = wayland_popup_sender().send(PopupOp::Resize {
        title: title.to_string(),
        width,
        height,
    });
}

/// Asks for the keyboard for our window with this title, once it is shown.
pub fn activate_window(title: &str) {
    let title = title.to_string();
    std::thread::spawn(move || {
        let ours = std::process::id();
        if is_wayland() {
            if hyprland::is_active() {
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(30));
                    if let Some(json) = hyprland::run_json(&["-j", "clients"])
                        && let Some(address) = find_hyprland_client_address(&json, ours, &title)
                    {
                        let _ = hyprland::focus_window(&address);
                        return;
                    }
                }
                return;
            }
            if has_sway() {
                let escaped = escape_sway_regex(&title);
                let cmd = format!("[pid={ours} title=\"^{escaped}$\"] focus");
                for _ in 0..10 {
                    std::thread::sleep(Duration::from_millis(30));
                    if run_swaymsg(&cmd) {
                        return;
                    }
                }
                return;
            }
        }
        let Some(display) = Display::open() else {
            return;
        };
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

/// A window that the launcher can bring back.
#[derive(Debug, Clone)]
pub struct OpenWindow {
    pub id: isize,
    pub title: String,
    /// Always empty: only Windows gives the program, for its icon.
    pub path: String,
}

/// Open X11 windows, from top to bottom. Empty on Wayland, where programs
/// cannot see each other.
pub fn open_windows() -> Vec<OpenWindow> {
    if is_wayland() {
        return Vec::new();
    }
    let Some(display) = Display::open() else {
        return Vec::new();
    };
    display
        .windows()
        .into_iter()
        .rev()
        .map(|window| OpenWindow {
            id: window as isize,
            title: display.title(window),
            path: String::new(),
        })
        .filter(|window| {
            !window.title.is_empty()
                && !["little-box launcher", "little-box clipboard"].contains(&window.title.as_str())
        })
        .collect()
}

pub fn focus_window(id: isize) -> bool {
    let (Ok(window), Some(display)) = (u32::try_from(id), Display::open()) else {
        return false;
    };
    display.ask(window, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0])
}

/// Currently focused X11 window ID, or 0 on Wayland / when unavailable.
pub fn active_window() -> isize {
    if is_wayland() {
        return 0;
    }
    Display::open().map_or(0, |display| display.active_window() as isize)
}

/// Goes back to `window` and sends Ctrl+V to it. On Wayland, sends Ctrl+V to
/// the newly focused window after the popup closes via `wtype` or `ydotool`
/// when available.
pub fn paste_into(window: isize) {
    if is_wayland() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(150));
            let sent = Command::new("wtype")
                .args(["-M", "ctrl", "-k", "v", "-m", "ctrl"])
                .status()
                .is_ok_and(|s| s.success());
            if !sent {
                let _ = Command::new("ydotool")
                    .args(["key", "29:1", "47:1", "47:0", "29:0"])
                    .status();
            }
        });
        return;
    }
    let Ok(window) = u32::try_from(window) else {
        return;
    };
    if window == 0 {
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

/// A button of the mouse is held down: something is being dragged or drawn.
pub fn buttons_down() -> bool {
    Display::open().is_some_and(|display| {
        display
            .connection
            .query_pointer(display.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            // Bits 8 to 10: the three buttons.
            .is_some_and(|pointer| u16::from(pointer.mask) & 0x700 != 0)
    })
}

/// Pointer position and work area of its screen: (x, y, left, top, right,
/// bottom), in physical pixels (or compositor logical coordinates on Wayland).
pub fn cursor_area() -> (i32, i32, i32, i32, i32, i32) {
    if is_wayland() {
        if hyprland::is_active()
            && let (Some(cursor), Some(monitors)) = (
                hyprland::run_json(&["-j", "cursorpos"]),
                hyprland::run_json(&["-j", "monitors"]),
            )
            && let Some(area) = parse_hyprland_cursor_area(&cursor, &monitors)
        {
            return area;
        }
        if has_sway()
            && let Some(outputs) = run_json("swaymsg", &["-t", "get_outputs"])
            && let Some(area) = parse_sway_cursor_area(&outputs)
        {
            return area;
        }
    }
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

/// Characters of every key: plain, Shift, AltGr, AltGr + Shift. Dead keys are
/// left out.
pub fn key_levels() -> Vec<(u32, [Option<char>; 4])> {
    let Some(display) = Display::open() else {
        return Vec::new();
    };
    let keys = display.keys();
    (1..=0x58)
        .filter_map(|id| {
            let code = x_keycode(id)?;
            let symbols = &keys.iter().find(|(known, _)| *known == code)?.1;
            let level = |at: usize| {
                symbols
                    .get(at)
                    .filter(|symbol| !(0xFE50..=0xFE93).contains(*symbol))
                    .and_then(|&symbol| symbol_char(symbol))
            };
            // Columns 2 and 3 belong to a second layout.
            Some((id, [level(0), level(1), level(4), level(5)]))
        })
        .filter(|(_, levels)| levels.iter().any(Option::is_some))
        .collect()
}

/// Text on the clipboard, for the `{clipboard}` of a snippet.
pub fn clipboard_text() -> Option<String> {
    if is_wayland()
        && let Some(bytes) = wl_paste_bytes(None)
    {
        return String::from_utf8(bytes).ok();
    }
    arboard::Clipboard::new().ok()?.get_text().ok()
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

    #[test]
    fn hyprland_cursor_area_applies_scale_transform_and_reserved_insets() {
        let cursor = r#"{"x": 400, "y": 300}"#;
        let monitors = r#"[
            {"x": 0, "y": 0, "width": 2560, "height": 1440, "scale": 2.0, "reserved": [0, 32, 0, 0], "focused": true}
        ]"#;
        assert_eq!(
            parse_hyprland_cursor_area(cursor, monitors),
            Some((400, 300, 0, 32, 1280, 720))
        );

        let rotated = r#"[
            {"x": 0, "y": 0, "width": 2560, "height": 1440, "scale": 2.0, "transform": 1, "reserved": [0, 0, 0, 0], "focused": true}
        ]"#;
        assert_eq!(
            parse_hyprland_cursor_area(cursor, rotated),
            Some((400, 300, 0, 0, 720, 1280))
        );
    }

    #[test]
    fn secret_formats_and_image_mimes_are_recognized() {
        assert!(is_secret_format("x-kde-passwordManagerHint"));
        assert!(is_secret_format("application/x-kde-passwordManagerHint"));
        assert!(is_secret_format("x-freedesktop-passwordManagerHint"));
        assert!(is_secret_format("application/x-password"));
        assert!(is_secret_format(
            "ExcludeClipboardContentFromMonitorProcessing"
        ));
        assert!(is_secret_format("CanIncludeInClipboardHistory"));
        assert!(!is_secret_format("text/plain"));

        let formats = vec!["text/html".into(), "image/bmp".into()];
        assert_eq!(offered_image_mime(&formats), Some("image/bmp"));
        let png_and_bmp = vec!["image/bmp".into(), "image/png".into()];
        assert_eq!(offered_image_mime(&png_and_bmp), Some("image/png"));
        assert_eq!(offered_image_mime(&["text/plain".into()]), None);
    }

    #[test]
    fn uri_list_decodes_local_files_and_skips_comments() {
        let list = "# comment\r\nfile:///home/user/My%20File.txt\r\nhttps://example.com\r\nfile://localhost/tmp/a%2Bb.png\r\n";
        assert_eq!(
            parse_uri_list(list),
            vec!["/home/user/My File.txt", "/tmp/a+b.png"]
        );
    }

    #[test]
    fn sway_cursor_area_picks_focused_output() {
        let outputs = r#"[
            {"focused": false, "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
            {"focused": true, "rect": {"x": 1920, "y": 0, "width": 2560, "height": 1440}}
        ]"#;
        assert_eq!(
            parse_sway_cursor_area(outputs),
            Some((3200, 720, 1920, 0, 4480, 1440))
        );
    }

    #[test]
    fn hyprland_client_lookup_validates_address_and_reads_anchor() {
        let clients = r#"[
            {"pid": 99, "title": "little-box clipboard", "address": "0x55ab12", "at": [2176, 213]},
            {"pid": 99, "title": "bad", "address": "0x12; rm -rf /"}
        ]"#;
        assert_eq!(
            find_hyprland_client(clients, 99, "little-box clipboard"),
            Some(("0x55ab12".into(), Some((2176, 213))))
        );
        assert_eq!(
            find_hyprland_client_address(clients, 99, "little-box clipboard").as_deref(),
            Some("0x55ab12")
        );
        assert_eq!(find_hyprland_client_address(clients, 99, "bad"), None);
    }

    #[test]
    fn sway_popup_commands_escape_title_regex() {
        let cmd = sway_popup_command(42, "little-box clipboard", 10, 20, 380, 480);
        assert_eq!(
            cmd,
            "[pid=42 title=\"^little-box clipboard$\"] floating enable, border none, resize set 380 480, move position 10 20, focus"
        );
        let resize = sway_resize_command(42, "little-box launcher", 640, 240);
        assert_eq!(
            resize,
            "[pid=42 title=\"^little-box launcher$\"] resize set 640 240"
        );
    }

    #[test]
    fn bmp_header_is_converted_to_png() {
        let rgba = [255u8, 0, 0, 255];
        let png = picture::rgba_to_png(1, 1, &rgba).unwrap();
        let dib = picture::png_to_dib(&png.data).unwrap();
        let mut bmp = Vec::with_capacity(14 + dib.len());
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
        bmp.extend_from_slice(&[0u8; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&dib);
        let converted = bmp_to_png(&bmp).expect("valid BMP must convert to PNG");
        assert!(converted.starts_with(b"\x89PNG"));
    }
}
