//! Activation keys: a long key, given by the owner of little-box, opens what the
//! ready-made versions sell on one installation, once the owner has agreed.
//!
//! The service signs its agreement for this installation. The application only
//! has the public key, thus the agreement is checked without the network, and a
//! file changed by hand opens nothing. The contract is in `lib/activation.ts` of
//! the service.
//!
//! A purchase made outside the Microsoft Store goes the same way: the service
//! reserves a key, takes the payment in the browser, then agrees to that key.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{desktop, settings, status, widgets};

/// Public key of the service, 32 bytes in base64. Set by the release workflow;
/// without it, there is no page for the keys.
const SERVICE: Option<&str> = option_env!("LITTLE_BOX_ACTIVATION_KEY");
const PREFIX: &str = "LBX";
const LETTERS: usize = 40;
/// Between two questions about the same request: the service refuses more.
const PATIENCE: Duration = Duration::from_secs(30);

/// The agreement of the service was read and is for this installation.
static ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Nothing was asked.
    #[default]
    None,
    Pending,
    Active,
    Refused,
    Unknown,
    /// By another installation.
    Used,
    Revoked,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    /// Drawn at the first request, and tied to nothing of the computer.
    install: String,
    /// Kept while its request goes on, and to learn that it was taken back.
    key: String,
    state: State,
    license: String,
    /// The key is being bought, or was: nobody has to agree to it.
    checkout: bool,
    /// The page of its payment, to open it again.
    url: String,
}

pub struct ActivationState {
    path: PathBuf,
    inner: Mutex<Store>,
    /// One request at a time, and when the last one was made.
    asked: Mutex<Option<Instant>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything that is sold can be used here.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

fn service() -> Option<Vec<u8>> {
    let key = STANDARD.decode(SERVICE?.trim()).ok()?;
    (key.len() == 32).then_some(key)
}

/// The only letters of a key, however it was typed. `None` when it cannot be one.
fn letters(typed: &str) -> Option<String> {
    let typed: String = typed
        .chars()
        .filter(|letter| !letter.is_whitespace() && *letter != '-')
        .map(|letter| letter.to_ascii_uppercase())
        .collect();
    let letters: String = typed
        .strip_prefix(PREFIX)
        .unwrap_or(&typed)
        .chars()
        .map(|letter| match letter {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    let known = |letter: char| letter.is_ascii_alphanumeric() && letter != 'U';
    (letters.len() == LETTERS && letters.chars().all(known)).then_some(letters)
}

#[derive(Deserialize)]
struct License {
    v: u32,
    scope: String,
    install: String,
}

/// Signed by the service, for this installation.
fn is_license(license: &str, install: &str, service: &[u8]) -> bool {
    let read = || {
        let (payload, signature) = license.split_once('.')?;
        let payload = URL_SAFE_NO_PAD.decode(payload).ok()?;
        let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
        UnparsedPublicKey::new(&ED25519, service)
            .verify(&payload, &signature)
            .ok()?;
        serde_json::from_slice::<License>(&payload).ok()
    };
    !install.is_empty()
        && read().is_some_and(|license| {
            license.v == 1 && license.scope == "premium" && license.install == install
        })
}

#[derive(Deserialize)]
struct Answer {
    state: State,
    #[serde(default)]
    license: String,
}

/// What an answer of the service leaves. `false`: it is not believed.
fn apply(store: &mut Store, key: &str, answer: Answer, service: &[u8]) -> bool {
    let typed = store.key != key;
    match answer.state {
        State::None => return false,
        State::Active => {
            if !is_license(&answer.license, &store.install, service) {
                return false;
            }
            store.key = key.into();
            store.license = answer.license;
        }
        // Withdrawn, it can be given back: it is still asked about.
        State::Pending | State::Revoked => {
            store.key = key.into();
            store.license.clear();
        }
        _ => {
            store.key.clear();
            store.license.clear();
        }
    }
    // Another key than the one being bought.
    if typed {
        store.checkout = false;
        store.url.clear();
    }
    store.state = answer.state;
    true
}

fn save(path: &Path, store: &Store) {
    let temporary = path.with_extension("json.tmp");
    let Ok(bytes) = serde_json::to_vec_pretty(store) else {
        return;
    };
    let written =
        std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, path));
    if let Err(error) = written {
        eprintln!("activation: {error}");
    }
}

impl ActivationState {
    pub fn load(path: PathBuf) -> Self {
        let store: Store = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let valid =
            service().is_some_and(|service| is_license(&store.license, &store.install, &service));
        ACTIVE.store(valid, Ordering::Release);
        Self {
            path,
            inner: Mutex::new(store),
            asked: Mutex::new(None),
        }
    }
}

fn new_install() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "failed".to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn failed(error: reqwest::Error) -> String {
    // Without its address: nothing of the key is in it, and nothing has to be.
    eprintln!("activation: {}", error.without_url());
    "failed".to_string()
}

/// The error is a word that the page knows.
fn post(path: &str, body: &serde_json::Value) -> Result<reqwest::blocking::Response, String> {
    let response = status::client()
        .map_err(failed)?
        .post(format!("{}{path}", status::origin()))
        .json(body)
        .send()
        .map_err(failed)?;
    if response.status().as_u16() == 429 {
        return Err("wait".into());
    }
    response.error_for_status().map_err(failed)
}

/// One request about a key.
fn ask(app: &AppHandle, key: &str) -> Result<(), String> {
    let service = service().ok_or("failed")?;
    let state = app.state::<ActivationState>();
    let install = {
        let mut store = lock(&state.inner);
        if store.install.is_empty() {
            store.install = new_install()?;
            save(&state.path, &store);
        }
        store.install.clone()
    };
    let response = post(
        "/api/activation",
        &serde_json::json!({
            "key": key,
            "install": install,
            "os": status::os_name(),
            "version": env!("CARGO_PKG_VERSION"),
        }),
    )?;
    let answer: Answer = response.json().map_err(failed)?;
    let (changed, bought) = {
        let mut store = lock(&state.inner);
        let before = store.clone();
        if !apply(&mut store, key, answer, &service) {
            return Err("failed".into());
        }
        let changed = *store != before;
        if changed {
            save(&state.path, &store);
        }
        ACTIVE.store(store.state == State::Active, Ordering::Release);
        let bought =
            store.checkout && before.state != State::Active && store.state == State::Active;
        (changed, bought)
    };
    if bought {
        settings::change(app, |config| config.widgets.enabled = true);
    }
    if changed {
        widgets::configure(app);
        let _ = app.emit("status-changed", ());
    }
    Ok(())
}

/// Looks at the request that goes on, or at the agreement: it can be taken back.
/// Without an answer, everything stays as it was.
pub fn follow(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<ActivationState>();
    let mut asked = lock(&state.asked);
    let key = lock(&state.inner).key.clone();
    if key.is_empty() || !is_offered() || asked.is_some_and(|at| at.elapsed() < PATIENCE) {
        return Ok(());
    }
    *asked = Some(Instant::now());
    ask(app, &key)
}

/// This copy sells something, and can check an agreement. Never on Linux, where
/// everything is free.
fn is_offered() -> bool {
    cfg!(windows) && widgets::sells() && status::active() && service().is_some()
}

/// The price of a purchase that this copy can start outside the Store. Nothing
/// there, on Linux, or while the service does not take payments.
pub fn price_for_sale(app: &AppHandle) -> Option<String> {
    (is_offered() && !status::is_store_package())
        .then(|| app.state::<status::StatusState>().price())
        .flatten()
}

#[derive(Deserialize)]
struct Checkout {
    key: String,
    url: String,
}

/// Only a page of the service is opened.
fn is_page_of(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin)
        .is_some_and(|path| path.starts_with('/'))
        && !url
            .chars()
            .any(|letter| letter.is_whitespace() || letter.is_control())
}

/// The key that the service reserves waits for its payment.
fn reserve(store: &mut Store, checkout: Checkout, origin: &str) -> Option<()> {
    let key = letters(&checkout.key)?;
    if !is_page_of(&checkout.url, origin) {
        return None;
    }
    store.key = key;
    store.license.clear();
    store.state = State::Pending;
    store.checkout = true;
    store.url = checkout.url;
    Some(())
}

/// Opens the page of the payment, the same one while it is waited for: a second
/// key could be paid for on top of the first.
fn pay(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<ActivationState>();
    let mut asked = lock(&state.asked);
    let origin = status::origin();
    let (install, waiting) = {
        let mut store = lock(&state.inner);
        if store.install.is_empty() {
            store.install = new_install()?;
            save(&state.path, &store);
        }
        let waiting = (store.checkout && store.state == State::Pending)
            .then(|| store.url.clone())
            .filter(|url| is_page_of(url, &origin));
        (store.install.clone(), waiting)
    };
    let url = match waiting {
        Some(url) => url,
        None => {
            let response = post(
                "/api/checkout",
                &serde_json::json!({
                    "install": install,
                    "os": status::os_name(),
                    "version": env!("CARGO_PKG_VERSION"),
                }),
            )?;
            let checkout: Checkout = response.json().map_err(failed)?;
            let mut store = lock(&state.inner);
            reserve(&mut store, checkout, &origin).ok_or("failed")?;
            save(&state.path, &store);
            // Nobody has paid yet: the first question can wait.
            *asked = Some(Instant::now());
            store.url.clone()
        }
    };
    if !desktop::open_target(&url) {
        return Err("failed".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn activation_buy(app: AppHandle) -> Result<ActivationView, String> {
    if price_for_sale(&app).is_none() || is_active() {
        return Err("failed".into());
    }
    run(app, pay).await
}

#[derive(Serialize)]
pub struct ActivationView {
    offered: bool,
    state: State,
    /// The end of the key, enough to recognize it.
    end: String,
    /// The request is a purchase.
    checkout: bool,
}

#[tauri::command]
pub fn activation_view(app: AppHandle) -> ActivationView {
    let state = app.state::<ActivationState>();
    let store = lock(&state.inner);
    ActivationView {
        offered: is_offered(),
        // A file changed by hand says nothing.
        state: if store.state == State::Active && !is_active() {
            State::None
        } else {
            store.state
        },
        end: store.key.get(LETTERS - 5..).unwrap_or_default().to_string(),
        checkout: store.checkout,
    }
}

#[tauri::command]
pub async fn activation_send(app: AppHandle, key: String) -> Result<ActivationView, String> {
    let key = letters(&key).ok_or("format")?;
    if !is_offered() {
        return Err("failed".into());
    }
    run(app, move |app| {
        let state = app.state::<ActivationState>();
        let mut asked = lock(&state.asked);
        *asked = Some(Instant::now());
        ask(app, &key)
    })
    .await
}

#[tauri::command]
pub async fn activation_check(app: AppHandle) -> Result<ActivationView, String> {
    run(app, follow).await
}

/// Another key is going to be used: this request is left.
#[tauri::command]
pub fn activation_forget(app: AppHandle) -> ActivationView {
    {
        let state = app.state::<ActivationState>();
        let mut store = lock(&state.inner);
        if !is_active() {
            store.key.clear();
            store.license.clear();
            store.state = State::None;
            store.checkout = false;
            store.url.clear();
            save(&state.path, &store);
        }
    }
    activation_view(app)
}

async fn run(
    app: AppHandle,
    work: impl FnOnce(&AppHandle) -> Result<(), String> + Send + 'static,
) -> Result<ActivationView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        work(&app)?;
        Ok(activation_view(app))
    })
    .await
    .map_err(|_| "failed".to_string())?
}

#[cfg(test)]
mod tests {
    use ring::signature::{Ed25519KeyPair, KeyPair};

    use super::*;

    const INSTALL: &str = "0123456789abcdef0123456789abcdef";

    fn pair() -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap()
    }

    fn license(install: &str) -> String {
        let payload =
            format!(r#"{{"v":1,"scope":"premium","install":"{install}","issued":1798000000}}"#);
        let signature = pair().sign(payload.as_bytes());
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&payload),
            URL_SAFE_NO_PAD.encode(signature)
        )
    }

    fn answer(state: State, license: String) -> Answer {
        Answer { state, license }
    }

    #[test]
    fn a_key_is_the_same_however_it_is_typed() {
        let shown = "LBX-01ABC-10DEF-GHJKM-NPQRS-TVWXY-Z2345-67890-11100";
        let read = letters(shown).unwrap();
        assert_eq!(read, "01ABC10DEFGHJKMNPQRSTVWXYZ23456789011100");
        let typed = "lbx oiabc lodef ghjkm npqrs tvwxy z2345 6789o iiloo\n";
        assert_eq!(letters(typed).as_ref(), Some(&read));
        assert_eq!(letters(&read).as_ref(), Some(&read));
        assert_eq!(letters(&shown[..shown.len() - 1]), None);
        assert_eq!(letters(&shown.replace('Z', "U")), None);
        assert_eq!(letters(""), None);
    }

    #[test]
    fn only_the_agreement_for_this_installation_is_believed() {
        let service = pair().public_key().as_ref().to_vec();
        let good = license(INSTALL);
        assert!(is_license(&good, INSTALL, &service));
        // Of another installation, changed, signed by someone else, or missing.
        assert!(!is_license(&good, &INSTALL.replace("01", "11"), &service));
        let (_, signature) = good.split_once('.').unwrap();
        let other = license(&INSTALL.replace("01", "11"));
        let (payload, _) = other.split_once('.').unwrap();
        let mixed = format!("{payload}.{signature}");
        assert!(!is_license(&mixed, &INSTALL.replace("01", "11"), &service));
        assert!(!is_license(&good, INSTALL, &[1; 32]));
        assert!(!is_license("", INSTALL, &service));
        assert!(!is_license(&license(""), "", &service));
    }

    #[test]
    fn the_answers_of_the_service() {
        let service = pair().public_key().as_ref().to_vec();
        let mut store = Store {
            install: INSTALL.into(),
            ..Store::default()
        };
        assert!(apply(
            &mut store,
            "KEY",
            answer(State::Pending, String::new()),
            &service
        ));
        assert_eq!((store.state, store.key.as_str()), (State::Pending, "KEY"));
        // An agreement without its signature changes nothing.
        assert!(!apply(
            &mut store,
            "KEY",
            answer(State::Active, "x.y".into()),
            &service
        ));
        assert_eq!(store.state, State::Pending);
        assert!(apply(
            &mut store,
            "KEY",
            answer(State::Active, license(INSTALL)),
            &service
        ));
        assert_eq!(store.state, State::Active);
        // Taken back: closed, but the key is kept in case it is given again.
        assert!(apply(
            &mut store,
            "KEY",
            answer(State::Revoked, String::new()),
            &service
        ));
        assert!(store.key == "KEY" && store.license.is_empty());
        assert!(apply(
            &mut store,
            "KEY",
            answer(State::Active, license(INSTALL)),
            &service
        ));
        assert_eq!(store.state, State::Active);
        // Refused: nothing is left of it.
        assert!(apply(
            &mut store,
            "KEY",
            answer(State::Refused, String::new()),
            &service
        ));
        assert!(store.key.is_empty() && store.license.is_empty());
    }

    #[test]
    fn the_words_of_the_service() {
        for (word, state) in [
            ("pending", State::Pending),
            ("active", State::Active),
            ("refused", State::Refused),
            ("unknown", State::Unknown),
            ("used", State::Used),
            ("revoked", State::Revoked),
        ] {
            let answer: Answer = serde_json::from_str(&format!(r#"{{"state":"{word}"}}"#)).unwrap();
            assert_eq!(answer.state, state);
        }
    }

    fn checkout(url: &str) -> Checkout {
        // Named so that it is not taken for a secret.
        let shown = "LBX-01ABC-10DEF-GHJKM-NPQRS-TVWXY-Z2345-67890-11100";
        Checkout {
            key: shown.into(),
            url: url.into(),
        }
    }

    #[test]
    fn only_a_page_of_the_service_is_opened_for_a_payment() {
        let origin = "https://little-box.site";
        let mut store = Store::default();
        for url in [
            "https://little-box.site.example.org/pay",
            "https://little-box.site@example.org/pay",
            "http://little-box.site/pay",
            "file:///C:/Windows/notepad.exe",
            "https://little-box.site/pay now",
        ] {
            assert!(
                reserve(&mut store, checkout(url), origin).is_none(),
                "{url}"
            );
        }
        assert_eq!(store.state, State::None);
        let url = "https://little-box.site/pay/1";
        assert!(reserve(&mut store, checkout(url), origin).is_some());
        assert_eq!((store.state, store.checkout), (State::Pending, true));
        assert_eq!((store.key.len(), store.url.as_str()), (LETTERS, url));
    }

    #[test]
    fn a_purchase_is_followed_like_a_key() {
        let service = pair().public_key().as_ref().to_vec();
        let mut store = Store {
            install: INSTALL.into(),
            ..Store::default()
        };
        let origin = "https://little-box.site";
        reserve(&mut store, checkout("https://little-box.site/pay"), origin).unwrap();
        let key = store.key.clone();
        for state in [State::Pending, State::Active] {
            let agreement = if state == State::Active {
                license(INSTALL)
            } else {
                String::new()
            };
            assert!(apply(&mut store, &key, answer(state, agreement), &service));
            assert_eq!((store.state, store.checkout), (state, true));
        }
        // A payment that failed is still known to be a payment.
        assert!(apply(
            &mut store,
            &key,
            answer(State::Refused, String::new()),
            &service
        ));
        assert_eq!((store.state, store.checkout), (State::Refused, true));
        // A key typed afterwards is not.
        assert!(apply(
            &mut store,
            "KEY",
            answer(State::Pending, String::new()),
            &service
        ));
        assert!(!store.checkout && store.url.is_empty());
    }
}
