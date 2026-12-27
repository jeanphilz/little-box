//! Widgets of the desktop: one window over the work area, that stays under
//! all the others. The page draws them and places them. Empty parts of the
//! window let clicks through to the desktop.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lb_core::config::Config;
use lb_core::widgets::{self, Battery, Kind, Place, Tile, Weather};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use crate::settings::{self, AppState};
use crate::{desktop, gate, status};

pub const WINDOW: &str = "widgets";

/// The ready-made versions sell the widgets chosen in the administration;
/// whoever compiles little-box has them all. Set by the release workflow.
const SELLS: bool = match option_env!("LITTLE_BOX_SELLS_PREMIUM") {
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
static HITS: Mutex<Vec<[f64; 4]>> = Mutex::new(Vec::new());
static HOLDING: AtomicBool = AtomicBool::new(false);
static HITS_READY: AtomicBool = AtomicBool::new(false);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Those that have to be bought first.
fn locked(app: &AppHandle) -> Vec<Kind> {
    if OWNED.load(Ordering::Acquire) {
        Vec::new()
    } else {
        sold(app)
    }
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
    let app = app.clone();
    // Creating a window from an event handler can freeze Windows.
    std::thread::spawn(move || {
        let _opening = lock(&OPENING);
        let config = gate::effective(&app.state::<AppState>().config()).widgets;
        let wanted = cfg!(windows) && config.enabled && !usable(&app, config.tiles).is_empty();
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
        }
    });
}

fn open(app: &AppHandle) -> tauri::Result<()> {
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
            let moved = Box::new(move || {
                let _ = app.emit_to(WINDOW, "widgets-changed", ());
            });
            if !desktop::pin_to_desktop(handle.0 as isize, moved) {
                eprintln!("Widgets: not pinned to the desktop");
            }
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
    watch_pointer(window.app_handle().clone());
    Ok(())
}

/// Lets clicks reach the desktop, except on a tile or while one is held.
fn watch_pointer(app: AppHandle) {
    std::thread::spawn(move || {
        let mut ignoring = false;
        loop {
            std::thread::sleep(Duration::from_millis(16));
            let Some(window) = app.get_webview_window(WINDOW) else {
                break;
            };
            let over = pointer_on_tile(&window);
            if over == ignoring {
                let _ = window.set_ignore_cursor_events(!over);
                ignoring = !over;
            }
        }
    });
}

fn pointer_on_tile(window: &WebviewWindow) -> bool {
    if HOLDING.load(Ordering::Acquire) || !HITS_READY.load(Ordering::Acquire) {
        return true;
    }
    let Ok(scale) = window.scale_factor() else {
        return true;
    };
    let Ok(origin) = window.inner_position() else {
        return true;
    };
    let (cursor_x, cursor_y, ..) = desktop::cursor_area();
    let x = (f64::from(cursor_x) - f64::from(origin.x)) / scale;
    let y = (f64::from(cursor_y) - f64::from(origin.y)) / scale;
    lock(&HITS).iter().any(|[left, top, width, height]| {
        x >= *left && x < left + width && y >= *top && y < top + height
    })
}

/// Main screen without its taskbar: left, top, width and height in pixels, then
/// its scale.
fn area(window: &WebviewWindow) -> Option<(i32, i32, u32, u32, f64)> {
    let screen = window.primary_monitor().ok().flatten()?;
    let free = screen.work_area();
    Some((
        free.position.x,
        free.position.y,
        free.size.width,
        free.size.height,
        screen.scale_factor(),
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetsState {
    config: Config,
    language: &'static str,
    /// Room on the screen, in pixels of the page.
    width: f64,
    height: f64,
    /// First day of the week, from 1 (Monday) to 7.
    week_start: u32,
    fahrenheit: bool,
}

#[tauri::command]
pub fn widgets_state(window: WebviewWindow) -> WidgetsState {
    let mut config = window.state::<AppState>().config();
    config.widgets.tiles = usable(window.app_handle(), config.widgets.tiles);
    let (.., width, height, scale) = area(&window).unwrap_or((0, 0, 1280, 720, 1.0));
    WidgetsState {
        language: crate::i18n::language(&config),
        config,
        width: f64::from(width) / scale,
        height: f64::from(height) / scale,
        week_start: desktop::week_start(),
        fahrenheit: desktop::fahrenheit(),
    }
}

/// Covers the work area, so a tile can be dragged anywhere, and shows the window.
#[tauri::command]
pub fn widgets_place(window: WebviewWindow) {
    if window.label() != WINDOW {
        return;
    }
    let Some((left, top, room, tall, _)) = area(&window) else {
        return;
    };
    let _ = window.set_size(PhysicalSize::new(room, tall));
    let _ = window.set_position(PhysicalPosition::new(left, top));
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
    }
}

/// Where the tiles are on the page, so clicks beside them reach the desktop.
#[tauri::command]
pub fn widgets_hits(window: WebviewWindow, rects: Vec<[f64; 4]>) {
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
}

/// While a tile is held, the window keeps the pointer.
#[tauri::command]
pub fn widgets_hold(window: WebviewWindow, holding: bool) {
    if window.label() != WINDOW {
        return;
    }
    HOLDING.store(holding, Ordering::Release);
    if holding {
        let _ = window.set_ignore_cursor_events(false);
    }
}

/// Order and sizes chosen by hand. The page already shows them.
#[tauri::command]
pub async fn widgets_save(app: AppHandle, tiles: Vec<Tile>) {
    let locked = locked(&app);
    settings::change(&app, |config| {
        config.widgets.tiles = widgets::arranged(&config.widgets.tiles, tiles, &locked);
    });
}

/// Applications of Windows, the first one that is installed.
const CALENDARS: &[&str] = &[
    "microsoft.windowscommunicationsapps_",
    "Microsoft.OutlookForWindows_",
];
const CLOCKS: &[&str] = &["Microsoft.WindowsAlarms_"];
const WEATHERS: &[&str] = &["Microsoft.BingWeather_"];

/// Opens what the widget is about: the calendar, the clock, the weather or the
/// devices of the computer.
#[tauri::command]
pub async fn widgets_open(app: AppHandle, kind: Kind) -> bool {
    if kind == Kind::Weather && app.state::<AppState>().config().widgets.place.is_none() {
        settings::open_page(&app, "widgets");
        return true;
    }
    let (packages, page) = match kind {
        Kind::Clock => (CLOCKS, "ms-settings:dateandtime"),
        Kind::Date | Kind::Month => (CALENDARS, "ms-settings:dateandtime"),
        Kind::Weather => (WEATHERS, ""),
        Kind::Battery => (&[][..], "ms-settings:bluetooth"),
        Kind::Music => return false,
    };
    let open = move || {
        let known = if packages.is_empty() {
            Vec::new()
        } else {
            desktop::store_apps()
        };
        let found = packages.iter().find_map(|package| {
            known.iter().find_map(|(_, address)| {
                let id = address.rsplit('\\').next().unwrap_or_default();
                id.starts_with(package).then_some(address.as_str())
            })
        });
        let target = found.unwrap_or(page);
        !target.is_empty() && desktop::open_target(target)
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
    /// They were bought: said with thanks.
    owned: bool,
    /// As Windows writes it; nothing outside the Store, or when it cannot tell.
    price: Option<String>,
}

#[tauri::command]
pub async fn widgets_offer(app: AppHandle) -> Offer {
    let premium = sold(&app);
    let owned = OWNED.load(Ordering::Acquire);
    let price = if premium.is_empty() || owned || !status::is_store_package() {
        None
    } else {
        tauri::async_runtime::spawn_blocking(|| desktop::price(OFFER).ok().flatten())
            .await
            .unwrap_or_default()
    };
    Offer {
        owned: owned && !premium.is_empty(),
        premium,
        price,
    }
}

/// In the copy of the Store, its purchase window; elsewhere, the page of
/// little-box in the Store. Returns whether the widgets can be used.
#[tauri::command]
pub async fn widgets_buy(app: AppHandle, window: WebviewWindow) -> Result<bool, String> {
    if locked(&app).is_empty() {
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
