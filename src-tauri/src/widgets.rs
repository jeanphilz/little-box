//! Widgets of the desktop: one window over the work area, that stays under
//! all the others. The page draws them and places them. Empty parts of the
//! window let clicks through to the desktop.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use lb_core::config::Config;
use lb_core::widgets::{self, Area, Battery, Icons, Kind, Place, Tile, Weather};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::settings::{self, AppState};
use crate::{desktop, gate, status};

pub const WINDOW: &str = "widgets";

/// The ready-made versions sell the widgets chosen in the administration;
/// whoever compiles little-box has them all. Set by the release workflow.
/// Never on Linux, where everything is free.
const SELLS: bool = cfg!(windows)
    && match option_env!("LITTLE_BOX_SELLS_PREMIUM") {
        Some(value) => !value.is_empty(),
        None => false,
    };
/// Product identifier of the add-on in Partner Center: one purchase for all.
const OFFER: &str = "widgets";
/// little-box in the Microsoft Store.
const STORE_PAGE: &str = "ms-windows-store://pdp/?productid=9MV7L3HQMCFV";

/// Bought, as Windows said last.
static OWNED: AtomicBool = AtomicBool::new(false);
/// Held while the window is looked for then created.
static OPENING: Mutex<()> = Mutex::new(());
/// Tile rectangles in pixels of the page, so the rest of the window can ignore the pointer.
static HITS: Mutex<Vec<Area>> = Mutex::new(Vec::new());
static HOLDING: AtomicBool = AtomicBool::new(false);
static HITS_READY: AtomicBool = AtomicBool::new(false);
/// An application fills the screen: nothing moves behind it.
static PAUSED: AtomicBool = AtomicBool::new(false);
/// An application is in front, whatever its size: nothing moves by itself.
static BEHIND: AtomicBool = AtomicBool::new(false);
/// The battery saver is on: nothing moves by itself.
static SAVING: AtomicBool = AtomicBool::new(false);
/// Middle of the window, in pixels of the desktop: tells its screen.
static MIDDLE: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// Icons of the desktop, on all the screens, as they were last read.
static ICONS: Mutex<Icons> = Mutex::new(Icons {
    places: Vec::new(),
    free: false,
});
/// Chosen widgets that the desktop has no room for.
static MISSING: Mutex<Vec<Kind>> = Mutex::new(Vec::new());
/// Corner of the window in pixels of the desktop, and its scale. `None` until
/// the page places it.
#[cfg(windows)]
static CORNER: Mutex<Option<(f64, f64, f64)>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Bought, or opened by an activation key.
fn owned() -> bool {
    OWNED.load(Ordering::Acquire) || crate::activation::is_active()
}

/// This copy sells what the administration chooses.
pub fn sells() -> bool {
    SELLS
}

/// The widgets that the ready-made versions sell, bought or not.
fn sold(app: &AppHandle) -> Vec<Kind> {
    if !SELLS {
        return Vec::new();
    }
    let premium = app.state::<status::StatusState>().premium();
    Kind::ALL
        .into_iter()
        .filter(|kind| premium.iter().any(|name| name == kind.product()))
        .collect()
}

/// Something of the collection that is not a tile, and has to be bought first.
pub fn is_sold(app: &AppHandle, product: &str) -> bool {
    SELLS
        && !owned()
        && app
            .state::<status::StatusState>()
            .premium()
            .iter()
            .any(|name| name == product)
}

/// A window can choose its place on this desktop.
pub fn is_supported() -> bool {
    support() == Support::Ready
}

/// Without the taskbar, the screen of the widgets, in pixels of the desktop, and its scale.
pub fn free_area(app: &AppHandle) -> Option<((i32, i32, u32, u32), f64)> {
    screen(app).map(|screen| (screen.free, screen.scale))
}

/// A maximized application is in front, on this screen.
pub fn covers(app: &AppHandle) -> bool {
    free_area(app).is_some_and(|((left, top, width, height), _)| {
        desktop::is_maximized_at(left + width as i32 / 2, top + height as i32 / 2)
    })
}

/// Those that have to be bought first.
fn locked(app: &AppHandle) -> Vec<Kind> {
    if owned() { Vec::new() } else { sold(app) }
}

/// At least one widget can be used.
pub fn allowed(app: &AppHandle) -> bool {
    locked(app).len() < Kind::ALL.len()
}

/// The tiles to show: a locked one waits in the settings.
fn usable(app: &AppHandle, mut tiles: Vec<Tile>) -> Vec<Tile> {
    let locked = locked(app);
    tiles.retain(|tile| !locked.contains(&tile.kind));
    tiles
}

/// Whether the widgets can stay on this desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Ready,
    /// Only once little-box is started again, through XWayland.
    #[cfg_attr(windows, allow(dead_code))]
    Restart,
    #[cfg_attr(windows, allow(dead_code))]
    None,
}

#[cfg(windows)]
fn support() -> Support {
    Support::Ready
}

/// A Wayland window cannot choose its place, nor stay below the others: the
/// widgets need X11, or XWayland. Compositors that tile the windows (Hyprland,
/// Sway) would make room for them like for any application.
#[cfg(target_os = "linux")]
fn support() -> Support {
    if !desktop::is_wayland() {
        return Support::Ready;
    }
    if desktop::places_popups() || std::env::var_os("DISPLAY").is_none() {
        return Support::None;
    }
    // Chosen by `choose_backend`, by the AppImage or by the user.
    let forced = std::env::var("GDK_BACKEND").is_ok_and(|backend| backend.starts_with("x11"));
    if forced || THROUGH_X11.load(Ordering::Acquire) {
        Support::Ready
    } else {
        Support::Restart
    }
}

#[cfg(target_os = "linux")]
static THROUGH_X11: AtomicBool = AtomicBool::new(false);

/// Before the first window: with widgets on a Wayland desktop, little-box goes
/// through XWayland. Not said in the environment, which the launched
/// applications inherit.
#[cfg(target_os = "linux")]
pub fn choose_backend(folder: Option<std::path::PathBuf>) {
    if support() != Support::Restart {
        return;
    }
    let Some(folder) = folder else { return };
    let config = crate::config_store::load(&folder.join("config.json")).widgets;
    let some = !config.tiles.is_empty() || config.capsule.enabled;
    if config.enabled && some {
        gtk::gdk::set_allowed_backends("x11");
        THROUGH_X11.store(true, Ordering::Release);
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if SELLS && status::is_store_package() {
            match desktop::owns(OFFER) {
                Ok(owned) => OWNED.store(owned, Ordering::Release),
                Err(error) => eprintln!("Store: {error}"),
            }
        }
        configure(&app);
    });
}

/// Shows, updates or closes the window, as the settings say.
pub fn configure(app: &AppHandle) {
    crate::capsule::configure(app);
    let app = app.clone();
    // Creating a window from an event handler can freeze Windows.
    std::thread::spawn(move || {
        let _opening = lock(&OPENING);
        let config = gate::effective(&app.state::<AppState>().config()).widgets;
        let wanted = support() == Support::Ready
            && config.enabled
            && !usable(&app, config.tiles.clone()).is_empty();
        let counts = |tile: &Tile| tile.kind == Kind::Usage;
        if let Some(folder) = app.state::<AppState>().folder() {
            let chosen = usable(&app, config.tiles).iter().any(counts);
            crate::usage::count(folder, wanted && chosen);
        }
        match app.get_webview_window(WINDOW) {
            Some(window) if !wanted => {
                let _ = window.destroy();
            }
            Some(window) => {
                let _ = window.emit_to(WINDOW, "widgets-changed", ());
            }
            None if wanted => {
                if let Err(error) = open(&app) {
                    eprintln!("Widgets: {error}");
                }
            }
            None => {}
        }
        if app.get_webview_window(WINDOW).is_none() {
            HITS_READY.store(false, Ordering::Release);
            HOLDING.store(false, Ordering::Release);
            lock(&HITS).clear();
            lock(&MISSING).clear();
            #[cfg(windows)]
            {
                *lock(&CORNER) = None;
            }
        }
    });
}

/// The screens, the taskbar or the icons are not what they were.
fn desktop_changed(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        *lock(&ICONS) = desktop::desktop_icons();
        let _ = app.emit_to(WINDOW, "widgets-changed", ());
        let _ = app.emit_to(settings::WINDOW, "screens-changed", ());
    });
}

/// After sleep, the screens and the icons can take a while to be back at their
/// place: they are read again after each of these waits.
const SETTLING: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_secs(3),
    Duration::from_secs(7),
];
/// Two signs can tell the same wake-up.
static WAKING: AtomicBool = AtomicBool::new(false);

/// The computer slept, or its screen was off.
fn awake(app: &AppHandle) {
    if WAKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        #[cfg(windows)]
        redraw(&app);
        let _ = app.emit_to(WINDOW, "widgets-woke", ());
        for wait in SETTLING {
            std::thread::sleep(wait);
            desktop_changed(&app);
        }
        WAKING.store(false, Ordering::Release);
    });
}

/// The graphics card forgets what it drew while the computer sleeps, and the page
/// only draws what changes: hidden then shown, it draws everything again.
#[cfg(windows)]
fn redraw(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else {
        return;
    };
    let page: &tauri::Webview = window.as_ref();
    let _ = page.hide();
    let _ = page.show();
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    *lock(&ICONS) = desktop::desktop_icons();
    PAUSED.store(desktop::is_fullscreen(), Ordering::Release);
    BEHIND.store(desktop::is_app_in_front(), Ordering::Release);
    SAVING.store(desktop::battery_saver(), Ordering::Release);
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("widgets.html".into()))
        .title("little-box widgets")
        .decorations(false)
        .skip_taskbar(true)
        .always_on_bottom(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        .inner_size(1.0, 1.0)
        // Shown by the page once it is drawn.
        .visible(false)
        .build()?;
    #[cfg(windows)]
    {
        let pinned = window.clone();
        window.run_on_main_thread(move || {
            let Ok(handle) = pinned.hwnd() else { return };
            let app = pinned.app_handle().clone();
            let listener = Box::new(move |event| match event {
                desktop::PinnedEvent::Moved => desktop_changed(&app),
                desktop::PinnedEvent::Woke => awake(&app),
            });
            if !desktop::pin_to_desktop(handle.0 as isize, listener) {
                eprintln!("Widgets: not pinned to the desktop");
            }
        })?;
    }
    #[cfg(target_os = "linux")]
    {
        let below = window.clone();
        window.run_on_main_thread(move || {
            use gtk::prelude::GtkWindowExt;
            let Ok(window) = below.gtk_window() else {
                return;
            };
            // On every workspace, and left alone by the window managers that
            // tile the others.
            window.set_type_hint(gtk::gdk::WindowTypeHint::Utility);
            window.set_skip_pager_hint(true);
            window.stick();
        })?;
    }
    let app = app.clone();
    window.on_window_event(move |event| {
        // The desktop owns the window: it goes when Explorer restarts. Once the
        // new desktop is there, it is opened again, if it is still wanted.
        if matches!(event, WindowEvent::Destroyed) {
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                let _opening = lock(&OPENING);
                if app.get_webview_window(WINDOW).is_none() {
                    configure(&app);
                }
            });
        }
    });
    #[cfg(windows)]
    watch_pointer(window.app_handle().clone());
    watch_desktop(window.app_handle().clone());
    Ok(())
}

/// Lets clicks reach the desktop, except on a tile or while one is held. The
/// nearer the pointer, the more often it is looked at.
#[cfg(windows)]
fn watch_pointer(app: AppHandle) {
    std::thread::spawn(move || {
        let Some(handle) = app
            .get_webview_window(WINDOW)
            .and_then(|window| window.hwnd().ok())
            .map(|handle| handle.0 as isize)
        else {
            return;
        };
        let mut last = (0, 0);
        let mut moved = Instant::now();
        loop {
            if app.get_webview_window(WINDOW).is_none() {
                break;
            }
            let (x, y, ..) = desktop::cursor_area();
            if (x, y) != last {
                last = (x, y);
                moved = Instant::now();
            }
            let away = away_from_tiles(x, y);
            desktop::let_clicks_through(handle, away > 0.0);
            let wait = if PAUSED.load(Ordering::Acquire) {
                250
            } else {
                widgets::pointer_wait(away, moved.elapsed().as_millis() as u64)
            };
            std::thread::sleep(Duration::from_millis(wait));
        }
    });
}

/// Distance to the nearest tile, in pixels of the page.
#[cfg(windows)]
fn away_from_tiles(x: i32, y: i32) -> f64 {
    if HOLDING.load(Ordering::Acquire) || !HITS_READY.load(Ordering::Acquire) {
        return 0.0;
    }
    let Some((left, top, scale)) = *lock(&CORNER) else {
        return 0.0;
    };
    let (x, y) = ((f64::from(x) - left) / scale, (f64::from(y) - top) / scale);
    widgets::away(&lock(&HITS), x, y)
}

/// The window only exists for the pointer where a tile is: GTK is told once,
/// nothing has to follow the pointer.
#[cfg(target_os = "linux")]
pub fn shape(window: &WebviewWindow, hits: &[Area]) {
    use gtk::cairo::{RectangleInt, Region};
    use gtk::prelude::WidgetExt;
    let (shaped, hits) = (window.clone(), hits.to_vec());
    let all = window.label() == WINDOW && HOLDING.load(Ordering::Acquire);
    let _ = window.run_on_main_thread(move || {
        let Ok(window) = shaped.gtk_window() else {
            return;
        };
        if all {
            window.input_shape_combine_region(None);
            return;
        }
        let rects: Vec<RectangleInt> = hits
            .iter()
            .map(|[left, top, width, height]| {
                RectangleInt::new(
                    left.floor() as i32,
                    top.floor() as i32,
                    width.ceil() as i32,
                    height.ceil() as i32,
                )
            })
            .collect();
        window.input_shape_combine_region(Some(&Region::create_rectangles(&rects)));
    });
}

/// Between two looks at the application in front.
const LOOK: Duration = Duration::from_secs(1);
/// Between two readings of the icons of the desktop. Explorer answers at once;
/// on Linux, two programs have to be started.
const ICONS_EVERY: Duration = Duration::from_secs(if cfg!(windows) { 15 } else { 120 });
/// Between two looks at the screens, where nothing tells that they changed.
#[cfg(target_os = "linux")]
const SCREENS_EVERY: Duration = Duration::from_secs(5);
/// Later than this, the computer was asleep, or its time was changed.
const LATE: Duration = Duration::from_secs(10);

/// Tells the page when an application comes in front or fills the screen and when it leaves,
/// when the computer wakes up and when the icons of the desktop move.
fn watch_desktop(app: AppHandle) {
    std::thread::spawn(move || {
        let mut read = Instant::now();
        let mut mark = desktop::desktop_icons_mark();
        #[cfg(target_os = "linux")]
        let (mut looked, mut known) = (Instant::now(), screens(&app));
        let mut before = SystemTime::now();
        loop {
            std::thread::sleep(LOOK);
            if app.get_webview_window(WINDOW).is_none() {
                break;
            }
            let full = desktop::is_fullscreen();
            let hidden = full || is_covered();
            if PAUSED.swap(hidden, Ordering::AcqRel) != hidden {
                let _ = app.emit_to(WINDOW, "widgets-paused", hidden);
            }
            let behind = desktop::is_app_in_front();
            if BEHIND.swap(behind, Ordering::AcqRel) != behind {
                let _ = app.emit_to(WINDOW, "widgets-behind", behind);
            }
            let now = SystemTime::now();
            // Backwards, the time was changed.
            if now
                .duration_since(before)
                .is_ok_and(|gap| gap < LOOK + LATE)
            {
                before = now;
            } else {
                before = now;
                awake(&app);
            }
            if full {
                continue;
            }
            #[cfg(windows)]
            look_at_battery(&app);
            #[cfg(target_os = "linux")]
            if looked.elapsed() >= SCREENS_EVERY {
                looked = Instant::now();
                look_at_battery(&app);
                let now = screens(&app);
                if now != known {
                    known = now;
                    desktop_changed(&app);
                }
            }
            // Shown, hidden, added or removed: at once. Moved: a little later.
            let new_mark = desktop::desktop_icons_mark();
            if std::mem::replace(&mut mark, new_mark) != new_mark || read.elapsed() >= ICONS_EVERY {
                let icons = desktop::desktop_icons();
                read = Instant::now();
                let changed = std::mem::replace(&mut *lock(&ICONS), icons.clone()) != icons;
                if changed {
                    let _ = app.emit_to(WINDOW, "widgets-changed", ());
                }
            }
        }
    });
}

/// A maximized application is in front, on the screen of the widgets.
fn is_covered() -> bool {
    (*lock(&MIDDLE)).is_some_and(|(x, y)| desktop::is_maximized_at(x, y))
}

fn look_at_battery(app: &AppHandle) {
    let saving = desktop::battery_saver();
    if SAVING.swap(saving, Ordering::AcqRel) != saving {
        let _ = app.emit_to(WINDOW, "widgets-saving", saving);
    }
}

/// A screen that the widgets can be on, in pixels of the desktop.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Screen {
    name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    main: bool,
    /// The widgets are there.
    used: bool,
    /// Without its taskbar: left, top, width and height.
    #[serde(skip)]
    free: (i32, i32, u32, u32),
    #[serde(skip)]
    scale: f64,
}

/// All the screens. The widgets are on the chosen one; on the main one while it
/// is not connected.
fn screens(app: &AppHandle) -> Vec<Screen> {
    let monitors = app.available_monitors().unwrap_or_default();
    let place = |monitor: &Monitor| (*monitor.position(), *monitor.size());
    let main = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|main| place(&main));
    let names = widgets::distinct(
        monitors
            .iter()
            .map(|monitor| monitor.name().cloned().unwrap_or_default())
            .collect(),
    );
    let mut screens: Vec<Screen> = monitors
        .iter()
        .zip(names)
        .map(|(monitor, name)| {
            let free = monitor.work_area();
            Screen {
                name,
                x: monitor.position().x,
                y: monitor.position().y,
                width: monitor.size().width,
                height: monitor.size().height,
                main: Some(place(monitor)) == main,
                used: false,
                free: (
                    free.position.x,
                    free.position.y,
                    free.size.width,
                    free.size.height,
                ),
                scale: monitor.scale_factor(),
            }
        })
        .collect();
    // Wayland has no main screen.
    if !screens.iter().any(|screen| screen.main)
        && let Some(first) = screens.first_mut()
    {
        first.main = true;
    }
    let chosen = app.state::<AppState>().config().widgets.screen;
    let used = screens
        .iter()
        .position(|screen| !chosen.is_empty() && screen.name == chosen)
        .or_else(|| screens.iter().position(|screen| screen.main));
    if let Some(used) = used {
        screens[used].used = true;
    }
    screens
}

/// The screen of the widgets.
fn screen(app: &AppHandle) -> Option<Screen> {
    screens(app).into_iter().find(|screen| screen.used)
}

#[derive(Serialize)]
pub struct Screens {
    screens: Vec<Screen>,
    support: Support,
    missing: Vec<Kind>,
}

/// For the settings.
#[tauri::command]
pub async fn widgets_screens(app: AppHandle) -> Screens {
    Screens {
        screens: screens(&app),
        support: support(),
        missing: lock(&MISSING).clone(),
    }
}

/// The page found no room for these ones: the settings say so.
#[tauri::command]
pub fn widgets_missing(window: WebviewWindow, missing: Vec<Kind>) {
    if window.label() != WINDOW {
        return;
    }
    *lock(&MISSING) = missing;
    let _ = window.emit_to(settings::WINDOW, "screens-changed", ());
}

/// Only offered where it changes something (see `Support::Restart`).
#[tauri::command]
pub fn widgets_restart(app: AppHandle) {
    if support() == Support::Restart {
        app.restart();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetsState {
    config: Config,
    language: &'static str,
    os: &'static str,
    /// Room on the screen, in pixels of the page.
    width: f64,
    height: f64,
    /// Icons of the desktop on this screen, in pixels of the page.
    icons: Vec<Area>,
    /// They are not on a grid: neither are the widgets.
    free: bool,
    /// First day of the week, from 1 (Monday) to 7.
    week_start: u32,
    fahrenheit: bool,
    /// Hours from 0 to 23, rather than twice 12.
    hour24: bool,
    paused: bool,
    behind: bool,
    saving: bool,
}

/// Nothing while no screen is there, as when the computer wakes up.
#[tauri::command]
pub async fn widgets_state(app: AppHandle) -> Option<WidgetsState> {
    let screen = screen(&app)?;
    let mut config = app.state::<AppState>().config();
    config.widgets.tiles = usable(&app, config.widgets.tiles);
    let ((left, top, width, height), scale) = (screen.free, screen.scale);
    let [left, top] = [left, top].map(f64::from);
    let [width, height] = [width, height].map(f64::from);
    let known = lock(&ICONS).clone();
    let icons = if cfg!(windows) {
        widgets::icons_on(&known.places, [left, top, width, height], scale)
    } else {
        // Already in pixels of the page.
        let area = [left, top, width, height].map(|side| side / scale);
        widgets::icons_on(&known.places, area, 1.0)
    };
    // On Linux, other programs are asked.
    let habits = || {
        (
            desktop::week_start(),
            desktop::fahrenheit(),
            desktop::hour24(),
        )
    };
    let (week_start, fahrenheit, hour24) = tauri::async_runtime::spawn_blocking(habits)
        .await
        .unwrap_or((1, false, true));
    Some(WidgetsState {
        language: crate::i18n::language(&config),
        config,
        os: if cfg!(windows) { "windows" } else { "linux" },
        width: width / scale,
        height: height / scale,
        icons,
        free: known.free,
        week_start,
        fahrenheit,
        hour24,
        paused: PAUSED.load(Ordering::Acquire),
        behind: BEHIND.load(Ordering::Acquire),
        saving: SAVING.load(Ordering::Acquire),
    })
}

/// Covers the work area, so a tile can be dragged anywhere, and shows the
/// window. It is only moved when it is somewhere else.
#[tauri::command]
pub fn widgets_place(window: WebviewWindow) {
    if window.label() != WINDOW {
        return;
    }
    let Some(screen) = screen(window.app_handle()) else {
        return;
    };
    let (left, top, width, height) = screen.free;
    let (corner, room) = (
        PhysicalPosition::new(left, top),
        PhysicalSize::new(width, height),
    );
    // First the place: a screen of another scale changes the size.
    if window.outer_position().ok() != Some(corner) {
        let _ = window.set_position(corner);
    }
    if window.inner_size().ok() != Some(room) {
        let _ = window.set_size(room);
    }
    #[cfg(windows)]
    {
        *lock(&CORNER) = Some((f64::from(left), f64::from(top), screen.scale));
    }
    *lock(&MIDDLE) = Some((left + width as i32 / 2, top + height as i32 / 2));
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
    }
}

/// Where the tiles are on the page, so clicks beside them reach the desktop.
#[tauri::command]
pub fn widgets_hits(window: WebviewWindow, rects: Vec<Area>) {
    if window.label() != WINDOW {
        return;
    }
    *lock(&HITS) = rects
        .into_iter()
        .filter(|[left, top, width, height]| {
            left.is_finite() && top.is_finite() && width.is_finite() && height.is_finite()
        })
        .collect();
    HITS_READY.store(true, Ordering::Release);
    #[cfg(target_os = "linux")]
    shape(&window, &lock(&HITS));
}

/// While a tile is held, the window keeps the pointer.
#[tauri::command]
pub fn widgets_hold(window: WebviewWindow, holding: bool) {
    if window.label() != WINDOW {
        return;
    }
    HOLDING.store(holding, Ordering::Release);
    #[cfg(target_os = "linux")]
    shape(&window, &lock(&HITS));
}

/// Order and sizes chosen by hand. The page already shows them.
#[tauri::command]
pub async fn widgets_save(app: AppHandle, tiles: Vec<Tile>) {
    let locked = locked(&app);
    settings::change(&app, |config| {
        config.widgets.tiles = widgets::arranged(&config.widgets.tiles, tiles, &locked);
    });
}

/// What opens for a widget: applications, the first one that is installed, then
/// an address when there is none. Windows has no calendar of its own.
#[cfg(windows)]
fn opens(kind: Kind) -> (&'static [&'static str], &'static str) {
    match kind {
        Kind::Clock | Kind::Digital | Kind::World => {
            (&["Microsoft.WindowsAlarms_"], "ms-settings:dateandtime")
        }
        Kind::Weather => (&["Microsoft.BingWeather_"], ""),
        Kind::Battery => (&[], "ms-settings:bluetooth"),
        Kind::Network => (&[], "ms-settings:network-wifi"),
        Kind::Date
        | Kind::Month
        | Kind::Music
        | Kind::Timer
        | Kind::Notes
        | Kind::Photos
        | Kind::System
        | Kind::Usage
        | Kind::Countdown => (&[], ""),
    }
}

/// Address of an application of the Store that is installed.
#[cfg(windows)]
fn installed(packages: &[&str]) -> Option<String> {
    if packages.is_empty() {
        return None;
    }
    let known = desktop::store_apps();
    packages.iter().find_map(|package| {
        known.iter().find_map(|(_, address)| {
            let id = address.rsplit('\\').next().unwrap_or_default();
            id.starts_with(package).then(|| address.clone())
        })
    })
}

/// Names of `.desktop` files, in lowercase: GNOME, KDE, then the settings.
#[cfg(target_os = "linux")]
fn opens(kind: Kind) -> (&'static [&'static str], &'static str) {
    let names: &[&str] = match kind {
        Kind::Clock | Kind::Digital | Kind::World => &[
            "org.gnome.clocks",
            "org.kde.kclock",
            "gnome-datetime-panel",
            "gnome-system-panel",
            "kcm_clock",
        ],
        Kind::Date | Kind::Month => &[
            "org.gnome.calendar",
            "org.kde.merkuro.calendar",
            "org.kde.korganizer",
        ],
        Kind::Weather => &["org.gnome.weather", "org.kde.kweather"],
        Kind::Battery => &[
            "gnome-bluetooth-panel",
            "gnome-power-panel",
            "kcm_bluetooth",
            "org.gnome.settings",
        ],
        Kind::Network => &[
            "gnome-wifi-panel",
            "gnome-network-panel",
            "kcm_networkmanagement",
            "org.gnome.settings",
        ],
        Kind::Music
        | Kind::Timer
        | Kind::Notes
        | Kind::Photos
        | Kind::System
        | Kind::Usage
        | Kind::Countdown => &[],
    };
    (names, "")
}

/// The `.desktop` file of an application that is installed.
#[cfg(target_os = "linux")]
pub fn installed(names: &[&str]) -> Option<String> {
    let known = desktop::applications();
    names.iter().find_map(|name| {
        let found = known.iter().find(|application| application.id == *name)?;
        Some(found.path.clone())
    })
}

/// Opens what the widget is about: the calendar, the clock, the weather or the
/// devices of the computer.
#[tauri::command]
pub async fn widgets_open(app: AppHandle, kind: Kind) -> bool {
    let config = app.state::<AppState>().config().widgets;
    // little-box has a page for these.
    let page = match kind {
        Kind::Weather if config.place.is_none() => "widgets",
        Kind::Notes => "widgetsnote",
        Kind::Countdown => "widgetscountdown",
        Kind::Photos if config.photos.is_empty() => "widgetsphotos",
        Kind::System => "memory",
        _ => "",
    };
    if !page.is_empty() {
        settings::open_page(&app, page);
        return true;
    }
    let (applications, page) = opens(kind);
    if applications.is_empty() && page.is_empty() {
        return false;
    }
    let open = move || {
        let target = installed(applications).unwrap_or_else(|| page.into());
        !target.is_empty() && desktop::open_target(&target)
    };
    tauri::async_runtime::spawn_blocking(open)
        .await
        .unwrap_or(false)
}

/// This computer first, then the connected devices that tell their battery.
#[tauri::command]
pub async fn computer_batteries() -> Vec<Battery> {
    tauri::async_runtime::spawn_blocking(desktop::batteries)
        .await
        .unwrap_or_default()
}

/// The services ask for the address of the program.
fn ask(address: &str) -> Result<String, String> {
    let read = || {
        status::client()?
            .get(address)
            .header(
                reqwest::header::USER_AGENT,
                concat!(
                    "little-box/",
                    env!("CARGO_PKG_VERSION"),
                    " (https://little-box.site)"
                ),
            )
            .send()?
            .error_for_status()?
            .text()
    };
    read().map_err(|error| error.without_url().to_string())
}

struct Forecast {
    place: Place,
    asked: Instant,
    answer: Option<String>,
}

static FORECAST: Mutex<Option<Forecast>> = Mutex::new(None);
/// The forecast is renewed about every hour.
const FRESH: Duration = Duration::from_secs(40 * 60);
/// Without an answer, the service is left alone for a while.
const AGAIN: Duration = Duration::from_secs(5 * 60);

/// Weather of the city chosen in the settings, from MET Norway. `now`: hour of
/// universal time, "2026-12-27T13". Without a city, nothing leaves the computer.
#[tauri::command]
pub async fn widgets_weather(app: AppHandle, now: String) -> Option<Weather> {
    let place = gate::effective(&app.state::<AppState>().config())
        .widgets
        .place?;
    let read = move || {
        let mut known = lock(&FORECAST);
        let last = known.take().filter(|last| last.place == place);
        let wait = match &last {
            Some(last) if last.answer.is_some() => FRESH,
            _ => AGAIN,
        };
        let forecast = match last {
            Some(last) if last.asked.elapsed() < wait => last,
            last => {
                let answer = ask(&widgets::weather_address(&place))
                    .inspect_err(|error| eprintln!("Weather: {error}"))
                    .ok();
                Forecast {
                    asked: Instant::now(),
                    // The previous hours are still good to know.
                    answer: answer.or(last.and_then(|last| last.answer)),
                    place,
                }
            }
        };
        let weather = forecast
            .answer
            .as_deref()
            .and_then(|answer| widgets::parse_weather(answer, &now));
        *known = Some(forecast);
        weather
    };
    tauri::async_runtime::spawn_blocking(read)
        .await
        .ok()
        .flatten()
}

/// Cities with this name, when the user asks for them in the settings. From
/// OpenStreetMap, which wants one question a second at most.
#[tauri::command]
pub async fn widgets_cities(app: AppHandle, name: String) -> Result<Vec<Place>, String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let name: String = name.trim().chars().take(100).collect();
    if name.is_empty() {
        return Ok(Vec::new());
    }
    let language = crate::i18n::language(&app.state::<AppState>().config());
    let read = move || {
        let mut last = lock(&LAST);
        if let Some(last) = *last {
            std::thread::sleep(Duration::from_secs(1).saturating_sub(last.elapsed()));
        }
        let address = format!(
            "https://nominatim.openstreetmap.org/search?format=jsonv2&featureType=city&limit=5&accept-language={language}&q={}",
            lb_core::websearch::encode(&name)
        );
        let answer = ask(&address);
        *last = Some(Instant::now());
        Ok(widgets::parse_places(&answer?))
    };
    tauri::async_runtime::spawn_blocking(read)
        .await
        .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
pub struct Offer {
    /// The widgets that are sold, bought or not.
    premium: Vec<Kind>,
    /// The capsule is too.
    capsule: bool,
    /// They were bought: said with thanks.
    owned: bool,
    /// As Windows writes it in the Store, as the service says it elsewhere;
    /// nothing when neither can tell.
    price: Option<String>,
    /// This copy comes from the Store, which sells by itself.
    store: bool,
    /// Outside the Store, the service takes the payment.
    checkout: bool,
    /// The copy of the Store is also on this computer.
    installed: bool,
}

#[tauri::command]
pub async fn widgets_offer(app: AppHandle) -> Offer {
    let premium = sold(&app);
    let owned = owned();
    let capsule = SELLS
        && app
            .state::<status::StatusState>()
            .premium()
            .iter()
            .any(|name| name == "widgets.capsule");
    let some = !premium.is_empty() || capsule;
    let store = status::is_store_package();
    let for_sale = crate::activation::price_for_sale(&app);
    let checkout = for_sale.is_some();
    let price = if !some || owned {
        None
    } else if store {
        tauri::async_runtime::spawn_blocking(|| desktop::price(OFFER).ok().flatten())
            .await
            .unwrap_or_default()
    } else {
        for_sale
    };
    Offer {
        owned: owned && some,
        premium,
        capsule,
        price,
        store,
        checkout,
        installed: some && crate::moving::is_installed(),
    }
}

/// In the copy of the Store, its purchase window; elsewhere, the page of
/// little-box in the Store, while the service does not take the payment (see
/// `activation_buy`). Returns whether the widgets can be used.
#[tauri::command]
pub async fn widgets_buy(app: AppHandle, window: WebviewWindow) -> Result<bool, String> {
    if locked(&app).is_empty() && !is_sold(&app, "widgets.capsule") {
        return Ok(true);
    }
    if !status::is_store_package() {
        desktop::open_target(STORE_PAGE);
        return Ok(false);
    }
    #[cfg(windows)]
    let owner = window.hwnd().map_err(|error| error.to_string())?.0 as isize;
    #[cfg(not(windows))]
    let owner = {
        let _ = window;
        0
    };
    let bought = tauri::async_runtime::spawn_blocking(move || desktop::buy(OFFER, owner))
        .await
        .map_err(|error| error.to_string())??;
    if bought {
        OWNED.store(true, Ordering::Release);
        settings::change(&app, |config| config.widgets.enabled = true);
    }
    Ok(bought)
}
