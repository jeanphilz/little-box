//! Presse-papiers, raccourcis globaux et actions sur le bureau.
//!
//! Un thread reçoit les événements X11 (raccourcis, changement de
//! presse-papiers) ; un autre est le seul à lire et écrire le presse-papiers.
//! Sous Wayland, les raccourcis sont ceux du système : il lance
//! `little-box --clipboard` ou `--launcher`.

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
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, Grab, GrabMode, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, ModMask, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use crate::session::{detached, is_wayland, launch};
use crate::x11::Display;

/// Au-delà, un texte n'est pas conservé.
const MAX_TEXT: usize = 200_000;
const MAX_FILES: usize = 500;
/// Marque posée par les gestionnaires de mots de passe.
const SECRET: &str = "x-kde-passwordManagerHint";
const ANSWER_WAIT: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Clipboard = 0,
    Launcher = 1,
}

#[derive(Debug)]
pub enum DesktopEvent {
    /// Nouveau contenu dans le presse-papiers : texte, fichiers ou image.
    Copied {
        text: String,
        files: Vec<String>,
        picture: Option<Picture>,
    },
    /// Raccourci pressé, avec la fenêtre qui était active.
    Shortcut { shortcut: Shortcut, window: isize },
}

pub type DesktopListener = Box<dyn Fn(DesktopEvent) + Send>;

/// Image copiée. Seul le PNG existe sous Linux ; `Dib` est celui de Windows.
#[derive(Debug)]
pub enum Picture {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// Ce qu'on place dans le presse-papiers.
#[derive(Debug, Clone, Copy)]
pub enum Content<'a> {
    Text(&'a str),
    Files(&'a [String]),
    /// `dib` ne sert que sous Windows.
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

/// `None` : fonction désactivée.
#[derive(Debug, Clone, Default)]
pub struct DesktopSettings {
    pub clipboard: Option<Vec<u32>>,
    pub launcher: Option<Vec<u32>>,
    /// Conserver aussi les images copiées.
    pub images: bool,
}

#[derive(Default)]
struct Wanted {
    watch: bool,
    images: bool,
    /// Raccourci, code de touche et modificateurs.
    combos: Vec<(Shortcut, u8, u16)>,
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
}

impl Desktop {
    pub fn start(listener: DesktopListener) -> Result<Self, String> {
        let display = Arc::new(Display::open().ok_or("no X server")?);
        watch_clipboard(&display).ok_or("no XFixes extension")?;
        let wanted = Arc::new(Mutex::new(Wanted::default()));
        let listener = Arc::new(Mutex::new(listener));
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
        })
    }

    /// Applique les réglages et renvoie les raccourcis déjà pris ailleurs.
    pub fn configure(&self, settings: &DesktopSettings) -> Vec<Shortcut> {
        let mut wanted = lock(&self.wanted);
        wanted.watch = settings.clipboard.is_some();
        wanted.images = settings.images;
        wanted.combos.clear();
        // Sous Wayland, une réservation X11 ne verrait presque rien.
        if is_wayland() {
            return Vec::new();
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
            let combo = Combo::parse(ids)
                .and_then(|combo| x_keycode(combo.key).map(|code| (code, mask(&combo))));
            match combo {
                Some((code, mask)) if self.grab(code, mask) => {
                    wanted.combos.push((shortcut, code, mask));
                }
                _ => refused.push(shortcut),
            }
        }
        refused
    }

    /// Réserve la touche, avec ou sans les verrouillages (majuscules, chiffres).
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

    /// Place un élément de l'historique dans le presse-papiers.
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

    /// Sans objet sous Linux : les raccourcis ne passent pas par une fenêtre.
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

fn event_thread(
    display: &Display,
    wanted: &Mutex<Wanted>,
    jobs: &Sender<Job>,
    listener: &Mutex<DesktopListener>,
) {
    // Heure du dernier relâchement : une répétition automatique envoie un
    // relâchement et un appui à la même milliseconde.
    let mut released = (0u8, 0u32);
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
                let relevant = ModMask::SHIFT | ModMask::CONTROL | ModMask::M1 | ModMask::M4;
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
            _ => {}
        }
    }
}

/// Formats proposés par le propriétaire du presse-papiers.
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

/// Des fichiers d'abord, sinon du texte, sinon une image.
fn read(
    clipboard: &mut arboard::Clipboard,
    display: &Display,
    images: bool,
) -> Option<DesktopEvent> {
    // Sans la liste des formats, on ne peut pas reconnaître un mot de passe.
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

/// Garde le même objet tout du long : sous X11, le contenu copié n'existe que
/// tant que son propriétaire est là pour le donner.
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
                // Certains programmes changent de propriétaire plusieurs fois
                // de suite : on attend que cela se calme.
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
                // La surveillance a pu être coupée pendant l'attente.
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

/// Demande le clavier pour notre fenêtre portant ce titre, une fois affichée.
/// Sans effet sur une fenêtre Wayland, invisible d'ici.
pub fn activate_window(title: &str) {
    let title = title.to_string();
    std::thread::spawn(move || {
        let Some(display) = Display::open() else {
            return;
        };
        let ours = std::process::id();
        // Le temps que le gestionnaire de fenêtres la connaisse.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(30));
            let found = display.windows().into_iter().find(|&window| {
                display.window_pid(window) == ours && display.title(window) == title
            });
            if let Some(window) = found {
                if display.active_window() == window {
                    return;
                }
                // « 2 » : demande venue d'un outil, que le gestionnaire accorde.
                display.ask(window, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
            }
        }
    });
}

/// Revient à `window` et y envoie Ctrl+V. Sous Wayland, seule la copie est
/// possible : le collage reste à faire par l'utilisateur.
pub fn paste_into(window: isize) {
    let Ok(window) = u32::try_from(window) else {
        return;
    };
    if window == 0 || is_wayland() {
        return;
    }
    std::thread::spawn(move || {
        // Le temps que notre fenêtre disparaisse.
        std::thread::sleep(Duration::from_millis(150));
        let Some(display) = Display::open() else {
            return;
        };
        display.ask(window, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
        std::thread::sleep(Duration::from_millis(80));
        // Ne rien envoyer si le retour a échoué : le texte irait ailleurs.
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

/// Position du pointeur et zone de travail de son écran : (x, y, gauche, haut,
/// droite, bas), en pixels réels.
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
    // Sans les barres du bureau (commune à tous les écrans).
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

/// Nom d'unité systemd accepté pour une application.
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

/// Ouvre une application, un fichier, un dossier ou une adresse web.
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

/// Adresse `file://` d'un chemin, tout caractère délicat encodé.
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

/// Montre un fichier dans le gestionnaire de fichiers.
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
    // Sinon, au moins son dossier.
    shown
        || Path::new(path)
            .parent()
            .is_some_and(|folder| launch(detached("xdg-open", &[folder], None)))
}

/// Caractère d'un symbole de touche X11.
fn symbol_char(symbol: u32) -> Option<char> {
    match symbol {
        0x20..=0x7E | 0xA0..=0xFF => char::from_u32(symbol),
        0x0100_0000..=0x0110_FFFF => char::from_u32(symbol - 0x0100_0000),
        // Touches mortes.
        0xFE50 => Some('`'),
        0xFE51 => Some('´'),
        0xFE52 => Some('^'),
        0xFE53 => Some('~'),
        0xFE57 => Some('¨'),
        _ => None,
    }
}

/// Caractères gravés sur les touches, selon la disposition active.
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
