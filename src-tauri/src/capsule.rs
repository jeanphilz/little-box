//! The capsule of activities: a small window in a corner of the screen, that only
//! exists while it has something to show. Everything is read on this computer.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use lb_core::capsule::{
    CapsuleConfig, Corner, Edge, News, Pull, Watch, is_against, is_partial, partial_name,
};
use lb_core::config::Config;
use lb_core::controls::Sound;
use lb_core::timer::Timer;
use lb_core::widgets::Area;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::settings::AppState;
use crate::{desktop, gate, playing, tiles, widgets};

pub const WINDOW: &str = "capsule";

/// Room for the open list, in pixels of the page.
const ROOM: (f64, f64) = (388.0, 600.0);
/// Between two looks at what changes at once, then at the rest.
const LOOK: Duration = Duration::from_secs(1);
const SLOWLY: u32 = 4;
/// The charger is looked at more often: it is answered at once.
const GLANCES: u32 = 5;
/// Later than this, the computer was asleep.
const LATE: Duration = Duration::from_secs(10);
/// While energy is saved, the window that has nothing to show is closed. Else it
/// waits: a new one takes more than half a second to come.
const REST: Duration = Duration::from_secs(45);

/// The capsule is wanted: the thread that watches goes on.
static WANTED: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);
static EDGING: AtomicBool = AtomicBool::new(false);
static OPENING: Mutex<()> = Mutex::new(());
/// An application is in full screen: Windows keeps its volume keys.
static FULL: AtomicBool = AtomicBool::new(false);
/// Opened by hand, above the windows even if its place is under them.
static LIFTED: AtomicBool = AtomicBool::new(false);
/// Says when the volume changes, while the capsule shows it.
static SOUND: Mutex<Option<desktop::SoundWatch>> = Mutex::new(None);
/// Last volume told: hundredths, and 1000 more when it is muted.
static HEARD: AtomicU32 = AtomicU32::new(u32::MAX);
/// Says when the brightness changes, while the capsule shows it.
#[cfg(windows)]
static LIGHT: Mutex<Option<desktop::BrightnessWatch>> = Mutex::new(None);
/// Reads the notifications, while the capsule tells them.
#[cfg(windows)]
static NOTICES: Mutex<Option<desktop::NoticeWatch>> = Mutex::new(None);
/// When the last one came: the tool that takes a screenshot tells it itself.
static NOTICED: Mutex<Option<Instant>> = Mutex::new(None);
const SAME: Duration = Duration::from_secs(4);
/// The page has asked for its first state: it hears what is told.
static READY: AtomicBool = AtomicBool::new(false);
/// Where the capsule is on its page: the rest lets the clicks through.
static HIT: Mutex<Option<Area>> = Mutex::new(None);
static HELD: Mutex<Held> = Mutex::new(Held {
    news: Vec::new(),
    downloads: Vec::new(),
    music: None,
    full: false,
    still: false,
    saving: false,
    resting: None,
    pull: None,
    sound: None,
    light: None,
});

struct Held {
    /// Not told yet.
    news: Vec<News>,
    downloads: Vec<Download>,
    music: Option<Song>,
    /// An application is in full screen: the capsule leaves.
    full: bool,
    /// An application covers the screen: nothing moves for long.
    still: bool,
    saving: bool,
    /// Since when the page shows nothing.
    resting: Option<Instant>,
    /// For a page that was not there yet.
    pull: Option<Pull>,
    sound: Option<Sound>,
    /// Brightness of the screen, in hundredths.
    light: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Download {
    /// Empty when the browser hides it.
    name: String,
    size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Song {
    source: String,
    app: String,
    icon: Option<String>,
    title: String,
    artist: String,
    playing: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn config(app: &AppHandle) -> CapsuleConfig {
    gate::effective(&app.state::<AppState>().config())
        .widgets
        .capsule
}

/// Follows the settings.
pub fn configure(app: &AppHandle) {
    let effective = gate::effective(&app.state::<AppState>().config()).widgets;
    let wanted = effective.enabled
        && effective.capsule.enabled
        && widgets::is_supported()
        && !widgets::is_sold(app, "widgets.capsule");
    WANTED.store(wanted, Ordering::Release);
    let app = app.clone();
    std::thread::spawn(move || {
        follow_sound(&app, wanted);
        #[cfg(windows)]
        {
            follow_light(&app, wanted);
            follow_notices(&app, wanted);
        }
        if !wanted {
            let _opening = lock(&OPENING);
            if let Some(window) = app.get_webview_window(WINDOW) {
                let _ = window.destroy();
            }
            return;
        }
        if !WATCHING.swap(true, Ordering::AcqRel) {
            let app = app.clone();
            std::thread::spawn(move || watch(&app));
        }
        if edge_works() && !EDGING.swap(true, Ordering::AcqRel) {
            let app = app.clone();
            std::thread::spawn(move || follow_edge(&app));
        }
        if let Some(window) = app.get_webview_window(WINDOW) {
            place(&app, &window);
        }
        changed(&app);
    });
}

/// Something to show, or to stop showing: the window is there for it.
fn changed(app: &AppHandle) {
    let stays = config(app).stays;
    let needed = {
        let held = lock(&HELD);
        !held.full
            && (stays
                || !held.news.is_empty()
                || !held.downloads.is_empty()
                || timing(app).is_some())
    };
    if app.get_webview_window(WINDOW).is_some() {
        let _ = app.emit_to(WINDOW, "capsule-changed", ());
    } else if needed {
        create(app);
    }
}

/// The page asks for the state once it is ready.
fn create(app: &AppHandle) {
    let _opening = lock(&OPENING);
    if WANTED.load(Ordering::Acquire)
        && app.get_webview_window(WINDOW).is_none()
        && let Err(error) = open(app)
    {
        eprintln!("Capsule: {error}");
    }
}

/// The volume of the computer: the capsule shows it, and takes its keys.
fn follow_sound(app: &AppHandle, wanted: bool) {
    let config = config(app);
    // Under the windows it could not be seen: Windows shows its own panel.
    let shows = wanted && config.front && config.tells("volume");
    let mut watch = lock(&SOUND);
    if watch.is_some() == shows {
        return;
    }
    if !shows {
        *watch = None;
        #[cfg(windows)]
        app.state::<AppState>().set_volume_keys(None);
        return;
    }
    HEARD.store(u32::MAX, Ordering::Release);
    let heard = app.clone();
    *watch = Some(desktop::SoundWatch::new(move |sound| {
        tell_sound(&heard, sound)
    }));
    #[cfg(windows)]
    {
        let (send, keys) = std::sync::mpsc::channel::<lb_core::controls::VolumeKey>();
        app.state::<AppState>()
            .set_volume_keys(Some(Box::new(move |key| {
                !FULL.load(Ordering::Acquire) && send.send(key).is_ok()
            })));
        let app = app.clone();
        // Ends with the listener.
        std::thread::spawn(move || {
            for key in keys {
                let sound = desktop::computer_sound(|now| {
                    lb_core::controls::change(now, key.command(), None)
                });
                if let Some(sound) = sound {
                    // Already at the end: it is shown all the same.
                    HEARD.store(u32::MAX, Ordering::Release);
                    tell_sound(&app, sound);
                }
            }
        });
    }
}

/// The notifications of the other applications. Over a full screen, and where
/// the capsule would be under the windows, Windows shows them itself.
#[cfg(windows)]
fn follow_notices(app: &AppHandle, wanted: bool) {
    use lb_win::NoticeEvent;
    let config = config(app);
    let shows = wanted && config.front && config.tells("notice");
    let mut watch = lock(&NOTICES);
    if watch.is_some() == shows {
        return;
    }
    *watch = None;
    if !shows {
        return;
    }
    let app = app.clone();
    let takes = || !FULL.load(Ordering::Acquire);
    *watch = desktop::NoticeWatch::new(takes, move |event| match event {
        NoticeEvent::Come(notice) => {
            *lock(&NOTICED) = Some(Instant::now());
            lock(&HELD).news.push(News::Notice(notice));
            changed(&app);
        }
        NoticeEvent::Gone(id) => {
            lock(&HELD)
                .news
                .retain(|news| !matches!(news, News::Notice(notice) if notice.id == id));
            let _ = app.emit_to(WINDOW, "capsule-notice-gone", id);
        }
    });
}

/// little-box closes: the notification that is there goes back to Windows.
pub fn release() {
    #[cfg(windows)]
    drop(lock(&NOTICES).take());
}

/// Answers a notification: one of its buttons, else it is opened, or put away.
#[tauri::command]
pub fn capsule_answer(id: u32, press: Option<usize>, open: bool) {
    #[cfg(windows)]
    if let Some(watch) = &*lock(&NOTICES) {
        use lb_win::Answer;
        watch.answer(
            id,
            match press {
                Some(at) => Answer::Press(at),
                None if open => Answer::Open,
                None => Answer::Close,
            },
        );
    }
    #[cfg(not(windows))]
    let _ = (id, press, open);
}

/// Opens the application that sent a notification that Windows took away since.
#[tauri::command]
pub async fn capsule_app_open(name: String) {
    #[cfg(windows)]
    let open = move || {
        if let Some(entry) = desktop::app_called(&name) {
            desktop::open_target(&entry);
        }
    };
    #[cfg(not(windows))]
    let open = move || drop(name);
    let _ = tauri::async_runtime::spawn_blocking(open).await;
}

/// Icon of the application that sent a notification, by the name it has there.
#[tauri::command]
pub async fn capsule_app_icon(name: String) -> tauri::ipc::Response {
    #[cfg(windows)]
    let read = move || {
        static KNOWN: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());
        if let Some((_, icon)) = lock(&KNOWN).iter().find(|(known, _)| *known == name) {
            return icon.clone();
        }
        let icon = desktop::app_called(&name)
            .and_then(|entry| desktop::application_icon(&entry))
            .unwrap_or_default();
        let mut known = lock(&KNOWN);
        known.truncate(30);
        known.insert(0, (name, icon.clone()));
        icon
    };
    #[cfg(not(windows))]
    let read = move || {
        drop(name);
        Vec::new()
    };
    let icon = tauri::async_runtime::spawn_blocking(read).await;
    tauri::ipc::Response::new(icon.unwrap_or_default())
}

fn tell_sound(app: &AppHandle, sound: Sound) {
    let now = (sound.level * 100.0).round() as u32 + if sound.muted { 1000 } else { 0 };
    if HEARD.swap(now, Ordering::AcqRel) == now || FULL.load(Ordering::Acquire) {
        return;
    }
    // Headphones have their own buttons, that Windows answers with its panel.
    #[cfg(windows)]
    desktop::hide_level_panel();
    if is_ready(app) {
        let _ = app.emit_to(WINDOW, "capsule-volume", sound);
    } else {
        lock(&HELD).sound = Some(sound);
        create(app);
    }
}

/// The brightness of the screen. Windows sets it.
#[cfg(windows)]
fn follow_light(app: &AppHandle, wanted: bool) {
    let config = config(app);
    let shows = wanted && config.front && config.tells("light");
    let mut watch = lock(&LIGHT);
    if watch.is_some() == shows {
        return;
    }
    // The one before leaves first: there is one at a time.
    *watch = None;
    if shows {
        let app = app.clone();
        *watch = desktop::BrightnessWatch::new(move |level| tell_light(&app, level));
    }
}

#[cfg(windows)]
fn tell_light(app: &AppHandle, level: u8) {
    if FULL.load(Ordering::Acquire) {
        return;
    }
    if is_ready(app) {
        let _ = app.emit_to(WINDOW, "capsule-light", level);
    } else {
        lock(&HELD).light = Some(level);
        create(app);
    }
}

/// Whether the pointer can be followed over the whole screen.
fn edge_works() -> bool {
    #[cfg(target_os = "linux")]
    return !desktop::is_wayland();
    #[cfg(windows)]
    true
}

/// The pointer held against the edge of the screen draws the capsule out.
fn follow_edge(app: &AppHandle) {
    let started = Instant::now();
    let mut edge = Edge::default();
    let mut place = None;
    let mut looked: Option<Instant> = None;
    while WANTED.load(Ordering::Acquire) {
        if looked.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            looked = Some(Instant::now());
            place = widgets::free_area(app).map(|(free, scale)| (config(app), free, scale));
        }
        let against = !FULL.load(Ordering::Acquire)
            && place.as_ref().is_some_and(|(config, free, scale)| {
                let (x, y, ..) = desktop::cursor_area();
                is_against(config, *free, *scale, (x, y))
            });
        let pressed = against && desktop::buttons_down();
        if let Some(pull) = edge.look(against, pressed, started.elapsed().as_millis() as u64) {
            draw_out(app, pull);
        }
        std::thread::sleep(Duration::from_millis(if edge.is_watched() {
            16
        } else {
            60
        }));
    }
    EDGING.store(false, Ordering::Release);
    if WANTED.load(Ordering::Acquire) {
        configure(app);
    }
}

fn draw_out(app: &AppHandle, pull: Pull) {
    if pull != Pull::Back
        && !LIFTED.swap(true, Ordering::AcqRel)
        && let Some(window) = app.get_webview_window(WINDOW)
    {
        self::place(app, &window);
    }
    if is_ready(app) {
        let _ = app.emit_to(WINDOW, "capsule-pull", pull);
        return;
    }
    // It finds it in its first answer, and only there: kept for later, the capsule
    // would open by itself at the next song.
    lock(&HELD).pull = Some(pull);
    if pull != Pull::Back {
        create(app);
    }
}

/// The page is there, and listens.
fn is_ready(app: &AppHandle) -> bool {
    READY.load(Ordering::Acquire) && app.get_webview_window(WINDOW).is_some()
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    READY.store(false, Ordering::Release);
    *lock(&HIT) = None;
    {
        let mut held = lock(&HELD);
        // The page has this long to come.
        held.resting = Some(Instant::now());
    }
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("capsule.html".into()))
        .title("little-box capsule")
        .decorations(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        .inner_size(ROOM.0, ROOM.1)
        // Shown by the page once it has something to draw.
        .visible(false)
        .build()?;
    place(app, &window);
    #[cfg(windows)]
    follow_pointer(window);
    Ok(())
}

/// In its place on the screen of the widgets, above or below the windows.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let config = config(app);
    let Some((free, scale)) = widgets::free_area(app) else {
        return;
    };
    let (left, top, width, height) = free;
    let size = PhysicalSize::new(
        ((ROOM.0 * scale) as u32).min(width),
        ((ROOM.1 * scale) as u32).min(height),
    );
    let right = left + (width - size.width) as i32;
    let bottom = top + (height - size.height) as i32;
    let bar = (config.bar() * scale) as i32;
    let middle = left + (width - size.width) as i32 / 2;
    let corner = match config.corner {
        Corner::TopLeft => (left, top + bar),
        Corner::TopCenter => (middle, top),
        Corner::TopRight => (right, top + bar),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
    };
    let _ = window.set_position(PhysicalPosition::new(corner.0, corner.1));
    let _ = window.set_size(size);
    if config.front || LIFTED.load(Ordering::Acquire) {
        let _ = window.set_always_on_bottom(false);
        let _ = window.set_always_on_top(true);
    } else {
        let _ = window.set_always_on_top(false);
        let _ = window.set_always_on_bottom(true);
    }
}

/// The window is larger than the capsule: beside it, clicks go through.
#[cfg(windows)]
fn follow_pointer(window: WebviewWindow) {
    std::thread::spawn(move || {
        let app = window.app_handle().clone();
        let Ok(handle) = window.hwnd().map(|handle| handle.0 as isize) else {
            return;
        };
        let mut last = (0, 0);
        let mut inside = false;
        let mut moved = Instant::now();
        // This one, and not another that was opened since: each has its own thread.
        while window.hwnd().is_ok_and(|now| now.0 as isize == handle)
            && app.get_webview_window(WINDOW).is_some()
        {
            let (x, y, ..) = desktop::cursor_area();
            if (x, y) != last {
                last = (x, y);
                moved = Instant::now();
            }
            // Not under the lock: the questions about the window are answered by
            // the thread that waits for it in `capsule_shown`.
            let hit = *lock(&HIT);
            let away = hit.map_or(f64::INFINITY, |rect| {
                let (Ok(corner), Ok(scale)) = (window.outer_position(), window.scale_factor())
                else {
                    return f64::INFINITY;
                };
                let at = [(x, corner.x), (y, corner.y)]
                    .map(|(pointer, corner)| f64::from(pointer - corner) / scale);
                lb_core::widgets::away(&[rect], at[0], at[1])
            });
            desktop::let_clicks_through(handle, away > 0.0);
            // The page is not told that the pointer left a window that lets it through.
            // With a button held down, something is being moved over it.
            if inside != (away <= 0.0) && (inside || !desktop::buttons_down()) {
                inside = !inside;
                let _ = app.emit_to(WINDOW, "capsule-pointer", inside);
            }
            let wait = if away.is_finite() {
                lb_core::widgets::pointer_wait(away, moved.elapsed().as_millis() as u64)
            } else {
                200
            };
            std::thread::sleep(Duration::from_millis(wait));
        }
    });
}

/// The timer, once it was started.
fn timing(app: &AppHandle) -> Option<Timer> {
    let timer = tiles::timer_state();
    let on = timer.since.is_some() || timer.kept > 0;
    (on && config(app).tells("timer")).then_some(timer)
}

fn watch(app: &AppHandle) {
    let mut seen = Watch::default();
    let mut downloads = app.path().download_dir().ok().map(Folder::new);
    let mut shots = app
        .path()
        .picture_dir()
        .ok()
        .map(|pictures| Folder::new(pictures.join("Screenshots")));
    let mut turn = 0u32;
    let mut before = SystemTime::now();
    let mut timer = None;
    // The last song told.
    let mut heard: Option<(String, String)> = None;
    while WANTED.load(Ordering::Acquire) {
        let now = SystemTime::now();
        if now
            .duration_since(before)
            .map_or(true, |gap| gap > LOOK + LATE)
        {
            seen.forget();
        }
        before = now;
        let config = config(app);
        let mut news = Vec::new();
        news.extend(
            seen.power(
                desktop::computer_battery().map(|battery| (battery.level, battery.charging)),
            ),
        );
        let full = desktop::is_fullscreen();
        FULL.store(full, Ordering::Release);
        let mut new = {
            let held = lock(&HELD);
            held.full != full
        };
        if turn.is_multiple_of(SLOWLY) && !full {
            let links = desktop::connected();
            let mut devices: Vec<(String, Option<u8>)> = desktop::batteries()
                .into_iter()
                .filter(|battery| !battery.name.is_empty())
                .map(|battery| (battery.name, Some(battery.level)))
                .collect();
            if let Some(name) = links.bluetooth
                && !devices.iter().any(|(known, _)| *known == name)
            {
                devices.push((name, None));
            }
            news.extend(seen.devices(devices));
            news.extend(seen.wifi(links.wifi));
            let saving = desktop::battery_saver();
            let mut held = lock(&HELD);
            new |= held.saving != saving;
            held.saving = saving;
        }
        if let Some(folder) = &mut shots {
            let told = lock(&NOTICED).is_some_and(|at| at.elapsed() < SAME);
            for name in folder.arrived() {
                if !told {
                    news.push(News::Shot { name });
                }
            }
        }
        let mut coming = Vec::new();
        if let Some(folder) = &mut downloads {
            for name in folder.arrived() {
                if folder.finished {
                    news.push(News::Downloaded { name });
                }
            }
            if config.tells("download") {
                coming = folder.coming();
            }
        }
        if turn.is_multiple_of(2) && !full {
            let song = if config.tells("music") {
                playing::now().map(|now| Song {
                    source: now.source,
                    app: now.app,
                    icon: now.icon,
                    title: now.title,
                    artist: now.artist,
                    playing: now.playing,
                })
            } else {
                None
            };
            let mut held = lock(&HELD);
            if held.music != song {
                // A player that stops for a moment, or does not answer once, has
                // nothing new to tell: another audio output is enough for that.
                if let Some(song) = song.as_ref().filter(|song| song.playing) {
                    let name = (song.title.clone(), song.artist.clone());
                    if heard.as_ref() != Some(&name) {
                        if turn > 1 {
                            news.push(News::Music);
                        }
                        heard = Some(name);
                    }
                }
                held.music = song;
                new = true;
            }
        }
        news.retain(|news| config.tells(news.activity()));
        let known = timing(app);
        new |= std::mem::replace(&mut timer, known) != known;
        let still = !full && widgets::covers(app);
        let rested = {
            let mut held = lock(&HELD);
            new |= !news.is_empty() || held.downloads != coming || held.still != still;
            held.full = full;
            held.still = still;
            held.downloads = coming;
            // Over a film or a game, only what cannot wait would be worth it: nothing is told.
            if !full {
                held.news.extend(news);
            }
            held.saving && held.resting.is_some_and(|since| since.elapsed() > REST)
        };
        let ready = lock(&HELD).saving || app.get_webview_window(WINDOW).is_some();
        if new {
            changed(app);
        } else if rested && let Some(window) = app.get_webview_window(WINDOW) {
            let _opening = lock(&OPENING);
            let _ = window.destroy();
            lock(&HELD).resting = None;
        } else if !ready && !full {
            create(app);
        }
        turn = turn.wrapping_add(1);
        let plugged = || desktop::computer_battery().map(|battery| battery.charging);
        let known = plugged();
        for _ in 0..GLANCES {
            std::thread::sleep(LOOK / GLANCES);
            if plugged() != known {
                break;
            }
        }
    }
    WATCHING.store(false, Ordering::Release);
    // Wanted again in the meantime.
    if WANTED.load(Ordering::Acquire) {
        configure(app);
    }
}

/// A folder where files arrive. It is only read again when it changes.
struct Folder {
    path: PathBuf,
    changed: Option<SystemTime>,
    known: Option<HashSet<String>>,
    partial: Vec<String>,
    /// An unfinished file has just gone: what arrived was downloaded.
    finished: bool,
}

impl Folder {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            changed: None,
            known: None,
            partial: Vec::new(),
            finished: false,
        }
    }

    /// Names of the files that were not there last time.
    fn arrived(&mut self) -> Vec<String> {
        let changed = std::fs::metadata(&self.path)
            .and_then(|data| data.modified())
            .ok();
        if changed == self.changed && self.known.is_some() {
            return Vec::new();
        }
        self.changed = changed;
        let names: HashSet<String> = std::fs::read_dir(&self.path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        let partial: Vec<String> = names
            .iter()
            .filter(|name| is_partial(name))
            .cloned()
            .collect();
        self.finished = self.partial.iter().any(|name| !partial.contains(name));
        self.partial = partial;
        let new = self.known.as_ref().map_or_else(Vec::new, |known| {
            names
                .difference(known)
                .filter(|name| !is_partial(name) && is_whole(&self.path.join(name)))
                .cloned()
                .collect()
        });
        self.known = Some(names);
        new
    }

    fn coming(&self) -> Vec<Download> {
        self.partial
            .iter()
            .map(|name| Download {
                name: partial_name(name).to_string(),
                size: std::fs::metadata(self.path.join(name)).map_or(0, |data| data.len()),
            })
            .collect()
    }
}

/// Browsers first keep the place with an empty file.
fn is_whole(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|data| data.is_file() && data.len() > 0)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsuleState {
    config: Config,
    language: &'static str,
    os: &'static str,
    /// Told once: they are not in the next answer.
    news: Vec<News>,
    /// Once too: what the edge of the screen, the volume and the brightness did before the page was there.
    pull: Option<Pull>,
    sound: Option<Sound>,
    light: Option<u8>,
    timer: Option<Timer>,
    /// The same, even when nothing is counted.
    clock: Timer,
    downloads: Vec<Download>,
    music: Option<Song>,
    hour24: bool,
    full: bool,
    still: bool,
    saving: bool,
}

#[tauri::command]
pub async fn capsule_state(app: AppHandle) -> CapsuleState {
    let hour24 = tauri::async_runtime::spawn_blocking(desktop::hour24)
        .await
        .unwrap_or(true);
    let config = app.state::<AppState>().config();
    let timer = timing(&app);
    READY.store(true, Ordering::Release);
    let mut held = lock(&HELD);
    CapsuleState {
        language: crate::i18n::language(&config),
        config,
        os: if cfg!(windows) { "windows" } else { "linux" },
        news: std::mem::take(&mut held.news),
        pull: held.pull.take(),
        sound: held.sound.take(),
        light: held.light.take(),
        timer,
        clock: tiles::timer_state(),
        downloads: held.downloads.clone(),
        music: held.music.clone(),
        hour24,
        full: held.full,
        still: held.still,
        saving: held.saving,
    }
}

/// Where the capsule is on its page; nothing once it has left. `lifted`: opened by
/// hand, it is above the windows even if its place is under them.
#[tauri::command]
pub fn capsule_shown(window: WebviewWindow, rect: Option<Area>, lifted: bool) {
    if window.label() != WINDOW {
        return;
    }
    *lock(&HIT) = rect;
    lock(&HELD).resting = rect.is_none().then(Instant::now);
    #[cfg(target_os = "linux")]
    widgets::shape(&window, rect.as_slice());
    let seen = window.is_visible().unwrap_or(false);
    if rect.is_some() && !seen {
        let _ = window.show();
    } else if rect.is_none() && seen {
        let _ = window.hide();
    }
    if LIFTED.swap(lifted, Ordering::AcqRel) != lifted {
        place(window.app_handle(), &window);
    }
}
