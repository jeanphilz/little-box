//! Update announcements and aggregate feature counts.
//!
//! Release builds talk to the status service over HTTPS. The application holds
//! no secret: a modified copy can drop these calls. Development builds stay
//! silent so a test never touches the installed settings or the service, unless
//! `LITTLE_BOX_STATUS_URL` points them at a test server.
//!
//! A required update suspends the application (see `gate`) until it is
//! installed or the service withdraws it.
//!
//! The host must stay the same as the updater endpoint in `tauri.conf.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lb_core::config::Config;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_updater::UpdaterExt;

use crate::{desktop, engine, gate, i18n, settings};

pub const WINDOW: &str = "update";
/// Public origin of the status service. No secret is derived from it.
pub const ORIGIN: &str = "https://little-box.site";

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Between two questions about the version: an order to update reaches everyone
/// within this time, even a computer that is never turned off. It is also asked
/// at startup, when the computer wakes up and when the settings are opened.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failure, or while an update is required: until it is withdrawn,
/// little-box cannot be used. Also the least time between two openings of the
/// settings that ask.
const RETRY_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Between two looks at the time that has passed.
const LOOK_INTERVAL: Duration = Duration::from_secs(30);
/// Longer than expected between two looks: the computer was asleep.
const ASLEEP: Duration = Duration::from_secs(60);
/// Between two fetches of the terms, and two attempts to send what is waiting.
const EXTRAS_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Usage counts are sent once a day at most.
const USAGE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Where the installers are, when the application cannot install one itself.
const DOWNLOAD_PAGE: &str = "https://little-box.site/versions";
const STORE_UPDATES: &str = "ms-windows-store://downloadsandupdates";
const MAX_COUNT: u32 = 1000;

const FEATURES: &[&str] = &[
    "accents",
    "keytest",
    "sounds",
    "remap",
    "keydisplay",
    "clipboard",
    "launcher",
    "disk",
    "memory",
];

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Store {
    #[serde(default)]
    accepted_terms: Option<u32>,
    #[serde(default)]
    declined_terms: Option<u32>,
    #[serde(default)]
    pending: BTreeMap<String, u32>,
    #[serde(default)]
    last_sent_unix: u64,
    #[serde(default)]
    force: bool,
    #[serde(default)]
    min_version: String,
    #[serde(default)]
    latest: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    features: Vec<String>,
    #[serde(default)]
    fixes: Vec<String>,
    #[serde(default)]
    terms_version: u32,
    #[serde(default)]
    terms_fr: String,
    #[serde(default)]
    terms_en: String,
    /// The last attempt failed after a required update was already known.
    #[serde(default)]
    offline_while_required: bool,
    /// The one-time install report was accepted by the service.
    #[serde(default)]
    install_sent: bool,
    /// The installed version is marked beta by the status service.
    #[serde(default)]
    beta: bool,
    /// Version of the last run; empty before 1.0.2.
    #[serde(default)]
    ran: String,
    /// Version whose news were not looked at yet.
    #[serde(default)]
    unseen: String,
    /// The user asked for an update: the window comes back after it.
    #[serde(default)]
    reopen: bool,
    /// What the ready-made versions sell, as the service said last.
    #[serde(default)]
    premium: Vec<String>,
    /// The price that the service asks outside the Store; empty while it does
    /// not take payments.
    #[serde(default)]
    price: String,
    /// Modules turned off for everyone, as the service said last.
    #[serde(default)]
    hidden: Vec<String>,
    /// Modules put together under "Others", as the service said last.
    #[serde(default)]
    other: Vec<String>,
    /// The version that its small window has announced.
    #[serde(default)]
    announced: String,
    /// The copy of the website has just left for the one of the Store. True: it
    /// started with the session.
    #[serde(default)]
    moved: Option<bool>,
}

/// Compares this run with the last one. Returns whether the window has to come
/// back: the update that has just been installed was asked for from it.
fn arrived(store: &mut Store, first_run: bool) -> bool {
    let asked = std::mem::take(&mut store.reopen);
    if store.ran == VERSION {
        // Installing was given up.
        return false;
    }
    let before = std::mem::replace(&mut store.ran, VERSION.into());
    if first_run {
        return false;
    }
    store.unseen = VERSION.into();
    // The versions before 1.0.2 kept no trace of the request.
    asked || before.is_empty()
}

/// The news of the running version are known and were not looked at.
fn has_news(store: &Store) -> bool {
    store.unseen == VERSION
        && store.latest == VERSION
        && !(store.features.is_empty() && store.fixes.is_empty())
}

pub struct StatusState {
    path: PathBuf,
    inner: Mutex<Store>,
    reopen: bool,
}

fn lock(mutex: &Mutex<Store>) -> MutexGuard<'_, Store> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl StatusState {
    pub fn load(path: PathBuf, first_run: bool) -> Self {
        let mut store: Store = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let before = store.clone();
        // The Store updates by itself: nobody waits for the window.
        let mut reopen = active() && arrived(&mut store, first_run) && !is_store_package();
        if is_store_package()
            && let Some(startup) = store.moved.take()
        {
            // Whoever comes from the other copy came to buy.
            reopen = true;
            if startup {
                std::thread::spawn(|| engine::set_package_startup(true));
            }
        }
        if active() && store != before {
            save(&path, &store);
        }
        Self {
            path,
            inner: Mutex::new(store),
            reopen,
        }
    }

    /// This run follows an update asked for by the user.
    pub fn reopens(&self) -> bool {
        self.reopen
    }

    /// What has to be bought, by its name in the administration. Nothing until
    /// the service has answered once.
    pub fn premium(&self) -> Vec<String> {
        if active() {
            lock(&self.inner).premium.clone()
        } else {
            Vec::new()
        }
    }

    /// What the service asks for outside the Store. Nothing while it does not
    /// take payments.
    pub fn price(&self) -> Option<String> {
        let price = active().then(|| lock(&self.inner).price.clone())?;
        (!price.is_empty()).then_some(price)
    }

    /// Modules turned off from the administration, known from the last answer.
    pub fn hidden(&self) -> Vec<String> {
        if active() {
            lock(&self.inner).hidden.clone()
        } else {
            Vec::new()
        }
    }

    /// An update is required: known before the service is asked again.
    pub fn blocks(&self) -> bool {
        active() && blocks(&lock(&self.inner))
    }
}

fn save(path: &Path, store: &Store) {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let temporary = path.with_extension("json.tmp");
    let Ok(bytes) = serde_json::to_vec_pretty(store) else {
        return;
    };
    if std::fs::write(&temporary, bytes).is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub fn os_name() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

/// Website installer, or the Microsoft Store package. Linux is always the site.
fn channel() -> &'static str {
    if is_store_package() { "store" } else { "site" }
}

pub fn is_store_package() -> bool {
    engine::is_packaged()
}

/// `current` is older than `other`. Unreadable versions never block.
pub fn version_below(current: &str, other: &str) -> bool {
    fn parts(value: &str) -> Option<[u64; 3]> {
        let mut nums = [0; 3];
        let mut tokens = value.split('.');
        for slot in &mut nums {
            let token = tokens.next()?;
            if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            *slot = token.parse().ok()?;
        }
        if tokens.next().is_some() {
            return None;
        }
        Some(nums)
    }
    match (parts(current), parts(other)) {
        (Some(current), Some(other)) => current < other,
        _ => false,
    }
}

fn blocks(store: &Store) -> bool {
    must_update(store, is_store_package())
}

/// The Store offers a version days after the site, once Microsoft has checked
/// it: its copies would stay suspended with nothing to install.
fn must_update(store: &Store, from_store: bool) -> bool {
    let behind_latest = version_below(VERSION, &store.latest);
    !from_store && (version_below(VERSION, &store.min_version) || (store.force && behind_latest))
}

/// Development builds only: the test server given by the environment.
fn test_server() -> Option<String> {
    cfg!(debug_assertions)
        .then(|| std::env::var("LITTLE_BOX_STATUS_URL").ok())
        .flatten()
}

pub fn origin() -> String {
    test_server().unwrap_or_else(|| ORIGIN.into())
}

pub fn active() -> bool {
    !cfg!(debug_assertions) || test_server().is_some()
}

/// Shortened by the environment in development builds, for tests.
fn check_interval() -> Duration {
    cfg!(debug_assertions)
        .then(|| std::env::var("LITTLE_BOX_STATUS_SECONDS").ok())
        .flatten()
        .and_then(|seconds| seconds.parse().ok())
        .map_or(CHECK_INTERVAL, Duration::from_secs)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusView {
    pub active: bool,
    pub language: String,
    pub needs_decision: bool,
    pub terms_version: u32,
    pub terms_text: String,
    pub update_available: bool,
    pub required: bool,
    pub offline_required: bool,
    /// This copy is updated by the Microsoft Store.
    pub store: bool,
    pub latest: String,
    pub message: String,
    pub features: Vec<String>,
    pub fixes: Vec<String>,
    pub beta: bool,
    /// The news of this version are still to be read.
    pub news: bool,
}

fn view_of(app: &AppHandle, store: &Store) -> StatusView {
    let config = app.state::<settings::AppState>().config();
    let language = i18n::language(&config).to_string();
    let blocked = active() && blocks(store);
    StatusView {
        active: active(),
        language: language.clone(),
        needs_decision: active()
            && store.terms_version > 0
            && store.accepted_terms != Some(store.terms_version)
            && store.declined_terms != Some(store.terms_version),
        terms_version: store.terms_version,
        terms_text: if language == "fr" {
            store.terms_fr.clone()
        } else {
            store.terms_en.clone()
        },
        // The Store installs its versions by itself.
        update_available: has_update(store),
        required: blocked,
        offline_required: blocked && store.offline_while_required,
        store: is_store_package(),
        latest: store.latest.clone(),
        message: store.message.clone(),
        features: store.features.clone(),
        fixes: store.fixes.clone(),
        beta: active() && store.beta,
        news: active() && has_news(store),
    }
}

/// Closes the required-update window only while an update is still required.
pub fn is_required(app: &AppHandle) -> bool {
    active() && blocks(&lock(&app.state::<StatusState>().inner))
}

#[tauri::command]
pub fn status_view(app: AppHandle) -> StatusView {
    view_of(&app, &lock(&app.state::<StatusState>().inner))
}

/// How the administration arranges the modules.
#[derive(Serialize)]
pub struct ModulesView {
    hidden: Vec<String>,
    other: Vec<String>,
}

#[tauri::command]
pub fn modules_view(app: AppHandle) -> ModulesView {
    let state = app.state::<StatusState>();
    let store = lock(&state.inner);
    let known = |list: &Vec<String>| if active() { list.clone() } else { Vec::new() };
    ModulesView {
        hidden: known(&store.hidden),
        other: known(&store.other),
    }
}

/// The news were opened: they are not announced again.
#[tauri::command]
pub fn news_seen(app: AppHandle) {
    let state = app.state::<StatusState>();
    let mut store = lock(&state.inner);
    if !store.unseen.is_empty() {
        store.unseen.clear();
        save(&state.path, &store);
    }
}

#[tauri::command]
pub fn accept_terms(app: AppHandle, version: u32) -> StatusView {
    let state = app.state::<StatusState>();
    {
        let mut store = lock(&state.inner);
        if active() && store.terms_version == version && version > 0 {
            store.accepted_terms = Some(version);
            store.declined_terms = None;
            save(&state.path, &store);
        }
    }
    let app_for_send = app.clone();
    std::thread::spawn(move || flush(&app_for_send));
    status_view(app)
}

#[tauri::command]
pub fn decline_terms(app: AppHandle, version: u32) -> StatusView {
    let state = app.state::<StatusState>();
    let mut store = lock(&state.inner);
    if active() && store.terms_version == version && version > 0 {
        store.declined_terms = Some(version);
        save(&state.path, &store);
    }
    view_of(&app, &store)
}

#[tauri::command]
pub fn record_feature(app: AppHandle, feature: String) {
    if !active() || !FEATURES.contains(&feature.as_str()) {
        return;
    }
    let state = app.state::<StatusState>();
    let mut store = lock(&state.inner);
    let count = store.pending.entry(feature).or_insert(0);
    if *count < MAX_COUNT {
        *count += 1;
    }
    save(&state.path, &store);
}

/// Counts a module once when its switch goes from off to on.
pub fn note_enabled(app: &AppHandle, before: &Config, after: &Config) {
    let flags = [
        ("accents", before.accents.enabled, after.accents.enabled),
        ("remap", before.remap.enabled, after.remap.enabled),
        ("sounds", before.sound.enabled, after.sound.enabled),
        (
            "keydisplay",
            before.key_display.enabled,
            after.key_display.enabled,
        ),
        (
            "clipboard",
            before.clipboard.enabled,
            after.clipboard.enabled,
        ),
        ("launcher", before.launcher.enabled, after.launcher.enabled),
    ];
    for (feature, was, now_on) in flags {
        if !was && now_on {
            record_feature(app.clone(), feature.to_string());
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteStatus {
    version: Option<String>,
    #[serde(default)]
    min_version: String,
    #[serde(default)]
    force: bool,
    #[serde(default)]
    message: String,
    #[serde(default)]
    features: Vec<String>,
    #[serde(default)]
    fixes: Vec<String>,
    #[serde(default)]
    beta: bool,
    #[serde(default)]
    premium: Vec<String>,
    #[serde(default)]
    price: String,
    #[serde(default)]
    hidden: Vec<String>,
    #[serde(default)]
    other: Vec<String>,
}

#[derive(Deserialize)]
struct RemoteTerms {
    version: u32,
    fr: String,
    en: String,
}

pub fn client() -> Result<reqwest::blocking::Client, reqwest::Error> {
    // Same provider as the updater, so the process does not pull a second TLS stack.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // The updater installs this same provider. It is deprecated because it
        // has no post-quantum algorithms; little-box stays on it to avoid a
        // second TLS implementation.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let _ = provider.install_default();
    }
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("little-box/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// Names of modules or products that the service sent: as many as there can be.
fn names(sent: Vec<String>) -> Vec<String> {
    sent.into_iter()
        .filter(|name| name.len() <= 40)
        .take(40)
        .collect()
}

const MAX_NOTE_LINE_BYTES: usize = 600;
const ELLIPSIS: &str = "…";

fn clip(value: String, max: usize) -> String {
    if value.len() <= max {
        return value;
    }
    let ellipsis_len = ELLIPSIS.len();
    if max < ellipsis_len {
        let mut end = max;
        while !value.is_char_boundary(end) {
            end -= 1;
        }
        return value[..end].to_string();
    }

    let mut end = max - ellipsis_len;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &value[..end];
    let at_word_boundary = value[end..].chars().next().is_some_and(char::is_whitespace);
    let cut = if at_word_boundary {
        prefix.trim_end()
    } else if let Some(ws) = prefix.rfind(char::is_whitespace) {
        let before = prefix[..ws].trim_end();
        if before.is_empty() {
            prefix.trim_end()
        } else {
            before
        }
    } else {
        prefix
    };

    let mut out = String::with_capacity(cut.len() + ellipsis_len);
    out.push_str(cut);
    out.push_str(ELLIPSIS);
    out
}

fn clip_lines(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .take(40)
        .map(|line| clip(line, MAX_NOTE_LINE_BYTES))
        .collect()
}

fn http_client() -> Option<reqwest::blocking::Client> {
    match client() {
        Ok(client) => Some(client),
        Err(error) => {
            eprintln!("status client: {error}");
            None
        }
    }
}

/// When the service was last asked, in seconds, and whether it answered.
static ASKED: AtomicU64 = AtomicU64::new(0);
static ANSWERED: AtomicBool = AtomicBool::new(false);

/// `every` has passed since `last`. A time that went backwards counts too: it
/// would otherwise put off the next question for as long.
fn is_due(last: u64, now: u64, every: Duration) -> bool {
    now < last || now - last >= every.as_secs()
}

/// One exchange with the service; `extras` adds the terms and what is waiting
/// to be sent. Failures leave the previous decision in place.
fn tick(app: &AppHandle, extras: bool) {
    ASKED.store(now(), Ordering::Release);
    let Some(client) = http_client() else {
        return;
    };
    let origin = origin();
    let status = client
        .get(format!("{origin}/api/status?v={VERSION}&os={}", os_name()))
        .send()
        .and_then(|response| response.error_for_status()?.json::<RemoteStatus>());
    let terms = extras.then(|| {
        client
            .get(format!("{origin}/api/terms"))
            .send()
            .and_then(|response| response.error_for_status()?.json::<RemoteTerms>())
    });

    let (required, changed, sold, hidden) = {
        let state = app.state::<StatusState>();
        let mut store = lock(&state.inner);
        let before = store.clone();
        ANSWERED.store(status.is_ok(), Ordering::Release);
        match status {
            Ok(remote) => {
                store.latest = remote
                    .version
                    .filter(|version| version_parts_ok(version))
                    .unwrap_or_default();
                store.min_version = if version_parts_ok(&remote.min_version) {
                    remote.min_version
                } else {
                    String::new()
                };
                store.force = remote.force;
                store.message = clip(remote.message, 2000);
                store.features = clip_lines(remote.features);
                store.fixes = clip_lines(remote.fixes);
                store.beta = remote.beta;
                store.premium = names(remote.premium);
                // Shown on a button: a longer one would not be a price.
                store.price = Some(remote.price)
                    .filter(|price| price.len() <= 24)
                    .unwrap_or_default();
                store.hidden = names(remote.hidden);
                store.other = names(remote.other);
                store.offline_while_required = false;
            }
            Err(error) => {
                eprintln!("status: {error}");
                store.offline_while_required = blocks(&store);
            }
        }
        if let Some(Ok(remote)) = terms {
            store.terms_version = remote.version;
            store.terms_fr = clip(remote.fr, 8000);
            store.terms_en = clip(remote.en, 8000);
        }
        let changed = *store != before;
        if changed {
            save(&state.path, &store);
        }
        (
            blocks(&store),
            changed,
            store.premium != before.premium,
            store.hidden.clone(),
        )
    };
    gate::hide(app, hidden);
    gate::apply(app, active() && required);
    if sold {
        crate::widgets::configure(app);
    }
    // Only news: the pages redraw, and a dismissed notice comes back.
    if changed {
        let _ = app.emit("status-changed", ());
    }
    // Not an error to show: whoever opens the page of the keys sees it.
    let _ = crate::activation::follow(app);
    if extras {
        flush(app);
    }
}

fn version_parts_ok(value: &str) -> bool {
    version_below("0.0.0", value) || value == "0.0.0"
}

/// Checks at startup, on waking up, then every six hours, without loading a
/// window. The time of the clock is what counts: some timers stop while the
/// computer sleeps.
pub fn start(app: &AppHandle) {
    if !active() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let every = check_interval();
        let look = every.min(LOOK_INTERVAL);
        let mut extras_at = None;
        let mut looked = now();
        // The settings may have been opened already, and have asked less.
        let mut first = true;
        loop {
            let woke = is_due(looked, now(), look + ASLEEP);
            looked = now();
            let blocked = app.state::<StatusState>().blocks();
            let wait = if blocked || !ANSWERED.load(Ordering::Acquire) {
                every.min(RETRY_INTERVAL)
            } else {
                every
            };
            if first || woke || is_due(ASKED.load(Ordering::Acquire), now(), wait) {
                if woke {
                    // The network comes back after the computer.
                    std::thread::sleep(look);
                    looked = now();
                }
                let extras = extras_at.is_none_or(|at| is_due(at, now(), EXTRAS_INTERVAL));
                first = false;
                tick(&app, extras);
                if extras && ANSWERED.load(Ordering::Acquire) {
                    extras_at = Some(now());
                }
            }
            announce(&app);
            std::thread::sleep(look);
        }
    });
}

/// Something newer can be installed over this copy, without being required.
fn has_update(store: &Store) -> bool {
    active() && !is_store_package() && !blocks(store) && version_below(VERSION, &store.latest)
}

/// Says once that a new version is there, in a small window: the banner is only
/// seen in the settings. Never over a film or a game. The Store updates its own copies.
fn announce(app: &AppHandle) {
    if !cfg!(windows) {
        return;
    }
    {
        let state = app.state::<StatusState>();
        let mut store = lock(&state.inner);
        if !has_update(&store) || store.announced == store.latest || desktop::is_fullscreen() {
            return;
        }
        store.announced = store.latest.clone();
        save(&state.path, &store);
    }
    open(app);
}

/// Read by the copy of the Store at its first start: see `moving`.
pub fn note_move(app: &AppHandle, startup: bool) {
    let state = app.state::<StatusState>();
    let mut store = lock(&state.inner);
    store.moved = Some(startup);
    save(&state.path, &store);
}

/// The settings are opened: whoever looks at them sees a new version at once.
pub fn refresh(app: &AppHandle) {
    if !active() || !is_due(ASKED.load(Ordering::Acquire), now(), RETRY_INTERVAL) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || tick(&app, false));
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UsageBody<'a> {
    terms_version: u32,
    app_version: &'a str,
    os: &'a str,
    features: &'a BTreeMap<String, u32>,
}

fn restore(store: &mut Store, features: BTreeMap<String, u32>, sent_at: u64) {
    store.last_sent_unix = sent_at;
    for (feature, sent) in features {
        let count = store.pending.entry(feature).or_insert(0);
        *count = count.saturating_add(sent).min(MAX_COUNT);
    }
}

fn flush(app: &AppHandle) {
    let Some(client) = http_client() else {
        return;
    };
    report_install(app, &client);
    send_usage(app, &client);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallBody<'a> {
    terms_version: u32,
    os: &'a str,
    channel: &'a str,
}

fn report_install(app: &AppHandle, client: &reqwest::blocking::Client) {
    static IN_FLIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if IN_FLIGHT.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let version = {
        let state = app.state::<StatusState>();
        let store = lock(&state.inner);
        let accepted = store.accepted_terms == Some(store.terms_version) && store.terms_version > 0;
        if !accepted || store.install_sent {
            IN_FLIGHT.store(false, std::sync::atomic::Ordering::Release);
            return;
        }
        store.terms_version
    };
    let response = client
        .post(format!("{}/api/install", origin()))
        .json(&InstallBody {
            terms_version: version,
            os: os_name(),
            channel: channel(),
        })
        .send();
    let state = app.state::<StatusState>();
    let mut store = lock(&state.inner);
    match response {
        Ok(response) if response.status().is_success() => store.install_sent = true,
        Ok(response) if response.status().as_u16() == 409 => store.accepted_terms = None,
        Ok(response) => eprintln!("install: {}", response.status()),
        Err(error) => eprintln!("install: {error}"),
    }
    save(&state.path, &store);
    drop(store);
    IN_FLIGHT.store(false, std::sync::atomic::Ordering::Release);
    let _ = app.emit("status-changed", ());
}

fn send_usage(app: &AppHandle, client: &reqwest::blocking::Client) {
    let (version, features, sent_at) = {
        let state = app.state::<StatusState>();
        let mut store = lock(&state.inner);
        let due = now().saturating_sub(store.last_sent_unix) >= USAGE_INTERVAL.as_secs();
        let accepted = store.accepted_terms == Some(store.terms_version) && store.terms_version > 0;
        if !due || !accepted || store.pending.is_empty() {
            return;
        }
        let features = std::mem::take(&mut store.pending);
        let sent_at = store.last_sent_unix;
        store.last_sent_unix = now();
        save(&state.path, &store);
        (store.terms_version, features, sent_at)
    };
    let response = client
        .post(format!("{}/api/usage", origin()))
        .json(&UsageBody {
            terms_version: version,
            app_version: VERSION,
            os: os_name(),
            features: &features,
        })
        .send();
    let state = app.state::<StatusState>();
    let mut store = lock(&state.inner);
    let mut changed = false;
    match response {
        Ok(response) if response.status().is_success() => {}
        Ok(response) if response.status().as_u16() == 409 => {
            store.accepted_terms = None;
            restore(&mut store, features, sent_at);
            changed = true;
        }
        Ok(response) => {
            eprintln!("usage: {}", response.status());
            restore(&mut store, features, sent_at);
            changed = true;
        }
        Err(error) => {
            eprintln!("usage: {error}");
            restore(&mut store, features, sent_at);
            changed = true;
        }
    }
    if changed {
        save(&state.path, &store);
        drop(store);
        let _ = app.emit("status-changed", ());
    }
}

pub fn open(app: &AppHandle) {
    if !active() {
        return;
    }
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let config = app.state::<settings::AppState>().config();
        let built = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("update.html".into()))
            .title(i18n::strings(&config).update)
            .inner_size(460.0, 560.0)
            .min_inner_size(360.0, 420.0)
            .resizable(false)
            .always_on_top(true)
            .focused(false)
            .decorations(false)
            .shadow(true)
            // Build hidden first so tao sets the Wayland CSD titlebar before
            // GTK realizes the window (avoids gtk_window_set_titlebar warning).
            .visible(false)
            .center()
            .build();
        match built {
            // Withdrawn while the window was being created.
            Ok(window)
                if !is_required(&app) && !has_update(&lock(&app.state::<StatusState>().inner)) =>
            {
                let _ = window.destroy();
            }
            Ok(window) => {
                let _ = window.show();
                // An announcement does not take the keyboard.
                if is_required(&app) {
                    let _ = window.set_focus();
                }
            }
            Err(error) => eprintln!("Update window: {error}"),
        }
    });
}

#[tauri::command]
pub async fn retry_status(app: AppHandle) -> StatusView {
    if active() {
        let background = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || tick(&background, true)).await;
    }
    status_view(app)
}

/// Result of the "Check for updates" button.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    /// `upToDate`, `available`, `dev`, `store` or `error`.
    pub state: &'static str,
    /// The version that can be installed (`available`), else the running one.
    pub version: String,
}

fn checked(state: &'static str, version: &str) -> UpdateCheck {
    UpdateCheck {
        state,
        version: version.into(),
    }
}

/// Asks the updater itself, so the answer is the one `install_update` will act
/// on, and refreshes the announcement (banner, required update) on the way.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> UpdateCheck {
    if !active() {
        return checked("dev", VERSION);
    }
    if is_store_package() {
        // The Store updates its own packages.
        return checked("store", VERSION);
    }
    let background = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || tick(&background, true)).await;
    let Ok(updater) = updater(&app) else {
        return checked("error", VERSION);
    };
    match updater.check().await {
        Ok(Some(update)) => checked("available", &update.version),
        Ok(None) => checked("upToDate", VERSION),
        Err(error) => {
            eprintln!("update check: {error}");
            checked("error", VERSION)
        }
    }
}

/// The updater, with a limit so that a stalled download ends in an error.
fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, String> {
    let mut builder = app.updater_builder().timeout(Duration::from_secs(10 * 60));
    if let Some(server) = test_server() {
        let address = format!("{server}/api/update/{{{{target}}}}/{{{{arch}}}}/{VERSION}");
        let address = tauri::Url::parse(&address).map_err(|error| error.to_string())?;
        builder = builder
            .endpoints(vec![address])
            .map_err(|error| error.to_string())?;
    }
    builder.build().map_err(|error| error.to_string())
}

/// The installers on the web, for when installing from here fails.
#[tauri::command]
pub fn open_download() {
    desktop::open_target(DOWNLOAD_PAGE);
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if !active() {
        return Err("development build".into());
    }
    // A Store package is replaced by the Store, not by our updater.
    if is_store_package() {
        return desktop::open_target(STORE_UPDATES)
            .then_some(())
            .ok_or_else(|| "store".to_string());
    }
    let update = updater(&app)?
        .check()
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "no update".to_string())?;
    let package = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|error| error.to_string())?;
    // Written before: on Windows, the installer ends this process.
    let remember = |asked: bool| {
        let state = app.state::<StatusState>();
        let mut store = lock(&state.inner);
        store.reopen = asked;
        save(&state.path, &store);
    };
    remember(true);
    if let Err(error) = update.install(package) {
        remember(false);
        return Err(error.to_string());
    }
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_brings_the_window_back_and_announces_its_news() {
        let old = |reopen| Store {
            ran: "0.0.1".into(),
            latest: VERSION.into(),
            features: vec!["New".into()],
            reopen,
            ..Default::default()
        };
        let mut store = old(true);
        assert!(arrived(&mut store, false) && has_news(&store));
        // Only once.
        assert!(!arrived(&mut store, false) && has_news(&store));
        store.unseen.clear();
        assert!(!arrived(&mut store, false) && !has_news(&store));

        // Updated without us: the news, not the window.
        let mut store = old(false);
        assert!(!arrived(&mut store, false) && has_news(&store));
        // From a version that kept no trace.
        let mut store = Store {
            ran: String::new(),
            ..old(false)
        };
        assert!(arrived(&mut store, false));
        // A new installation has no news.
        let mut store = Store::default();
        assert!(!arrived(&mut store, true) && store.unseen.is_empty());
        // The lists of a later version are not the news of this one.
        let mut store = old(true);
        arrived(&mut store, false);
        store.latest = "999.0.0".into();
        assert!(!has_news(&store));
    }

    #[test]
    fn the_time_of_the_clock_decides_when_to_ask() {
        let every = Duration::from_secs(7200);
        assert!(!is_due(10_000, 17_199, every));
        assert!(is_due(10_000, 17_200, every));
        // Never asked.
        assert!(is_due(0, 1_800_000_000, every));
        // The time was put back.
        assert!(is_due(10_000, 9_999, every));
    }

    #[test]
    fn versions_order() {
        assert!(version_below("0.2.6", "0.2.7"));
        assert!(version_below("0.9.9", "0.10.0"));
        assert!(!version_below("0.2.6", "0.2.6"));
        assert!(!version_below("0.2.7", "0.2.6"));
        assert!(!version_below("0.2.6", "0.2"));
        assert!(!version_below("nope", "0.2.7"));
    }

    #[test]
    fn a_forced_release_blocks_only_older_builds() {
        let mut store = Store {
            force: true,
            latest: "0.2.7".into(),
            min_version: "0.0.0".into(),
            ..Store::default()
        };
        assert!(version_below("0.2.6", &store.latest) && store.force);
        store.latest = VERSION.into();
        assert!(!blocks(&store));
    }

    #[test]
    fn a_store_copy_never_waits_for_a_version_it_cannot_install() {
        let store = Store {
            force: true,
            latest: "999.0.0".into(),
            min_version: "999.0.0".into(),
            ..Store::default()
        };
        assert!(must_update(&store, false));
        assert!(!must_update(&store, true));
    }

    #[test]
    fn linux_installs_come_from_the_site() {
        if cfg!(not(windows)) {
            assert_eq!(channel(), "site");
        }
    }

    #[test]
    fn endpoint_uses_the_same_origin() {
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains(ORIGIN));
    }

    #[test]
    fn clip_preserves_short_strings_and_cuts_at_word_boundaries_utf8_safely() {
        assert_eq!(clip("hello world".into(), 50), "hello world");
        assert_eq!(clip("hello world".into(), 11), "hello world");

        // Exact word boundary right before whitespace keeps the full word.
        let exact = clip("hello world again".into(), 14);
        assert_eq!(exact, "hello world…");
        assert!(exact.len() <= 14);

        // Mid-word cut backs up to the previous word boundary instead of splitting a word.
        let mid = clip("hello wonderful world".into(), 14);
        assert_eq!(mid, "hello…");
        assert!(mid.len() <= 14);

        // Single unbroken word falls back cleanly within the byte budget.
        let single = clip("supercalifragilistic".into(), 10);
        assert_eq!(single, "superca…");
        assert!(single.len() <= 10);

        // Multi-byte UTF-8 characters (French, Arabic, emoji) never split mid-codepoint or mid-word.
        let utf8 = clip("café crème brûlée".into(), 14);
        assert_eq!(utf8, "café…");
        assert!(utf8.len() <= 14);

        let arabic = clip("مرحبا بالعالم الجميل".into(), 20);
        assert!(arabic.ends_with('…'));
        assert!(arabic.len() <= 20);
        assert!(!arabic.trim_end_matches('…').ends_with(' '));

        // Tiny limits never panic and always respect max bytes.
        for max in 0..=4 {
            let clipped = clip("ééé world".into(), max);
            assert!(clipped.len() <= max);
        }
    }

    fn changelog_section<'a>(changelog: &'a str, version: &str) -> Option<Vec<&'a str>> {
        let heading = format!("## {version}");
        let mut lines = changelog.lines();
        lines.find(|line| line.trim() == heading)?;
        Some(lines.take_while(|line| !line.starts_with("## ")).collect())
    }

    fn assert_changelog_1_0_0_metadata_and_notes(changelog: &str) {
        let section =
            changelog_section(changelog, "1.0.0").expect("CHANGELOG.md should contain ## 1.0.0");

        assert!(
            section.iter().any(|line| line.contains(r#"beta="false""#)),
            "1.0.0 status metadata must set beta=\"false\""
        );
        assert!(
            !section.iter().any(|line| line.contains(r#"beta="true""#)),
            "1.0.0 status metadata must not be marked beta=\"true\""
        );

        let bullets: Vec<String> = section
            .iter()
            .filter_map(|line| line.strip_prefix("- ").map(str::trim))
            .filter(|line| !line.is_empty())
            .map(ToString::to_string)
            .collect();
        assert!(!bullets.is_empty());

        let clipped = clip_lines(bullets.clone());
        assert_eq!(clipped, bullets);
        assert!(
            clipped
                .iter()
                .any(|line| line.starts_with("Launcher: 15 plugins")
                    && line.ends_with("`?` lists them.")),
            "1.0.0 Launcher plugins feature note must not be truncated"
        );
    }

    #[test]
    fn changelog_1_0_0_is_not_beta_and_feature_notes_are_not_truncated() {
        let changelog = include_str!("../../CHANGELOG.md");
        assert_changelog_1_0_0_metadata_and_notes(changelog);

        let lf = changelog.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        assert_eq!(
            changelog_section(&lf, "1.0.0"),
            changelog_section(&crlf, "1.0.0")
        );
        assert_changelog_1_0_0_metadata_and_notes(&lf);
        assert_changelog_1_0_0_metadata_and_notes(&crlf);
    }
}
