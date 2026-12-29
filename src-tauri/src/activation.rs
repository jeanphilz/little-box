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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
    /// Others that still wait: one was typed or bought since. Each can open everything.
    aside: Vec<Request>,
}

/// A key that still waits, while another one is in its place.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Request {
    key: String,
    checkout: bool,
    url: String,
}

impl Store {
    /// Leaves the place to another key, without losing the one that waits there.
    fn set_aside(&mut self) {
        let request = Request {
            key: std::mem::take(&mut self.key),
            checkout: std::mem::take(&mut self.checkout),
            url: std::mem::take(&mut self.url),
        };
        // Refused or unknown, there is nothing left to wait for.
        if !request.key.is_empty() {
            self.aside.push(request);
        }
        self.license.clear();
        self.state = State::None;
    }

    /// Puts this key in the place of the present one, with what is known of it.
    fn bring(&mut self, key: &str) {
        if self.key == key {
            return;
        }
        self.set_aside();
        let known = self.aside.iter().position(|request| request.key == key);
        let request = known.map(|at| self.aside.remove(at)).unwrap_or_default();
        self.key = key.into();
        self.checkout = request.checkout;
        self.url = request.url;
    }
}

pub struct ActivationState {
    path: PathBuf,
    inner: Mutex<Store>,
    /// One request at a time, and when the last one was made.
    asked: Mutex<Option<Instant>>,
    /// The next one of those that were set aside to be asked about.
    turn: AtomicUsize,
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
    let agreed = || is_license(&answer.license, &store.install, service);
    if answer.state == State::None || (answer.state == State::Active && !agreed()) {
        return false;
    }
    // Another one waited there: it is not lost.
    store.bring(key);
    match answer.state {
        State::Active => store.license = answer.license,
        // Withdrawn, it can be given back: it is still asked about.
        State::Pending | State::Revoked => store.license.clear(),
        _ => {
            store.key.clear();
            store.license.clear();
        }
    }
    store.state = answer.state;
    true
}

/// The same for a key that was set aside: it only takes the place of the present one
/// once it opens something.
fn apply_aside(store: &mut Store, key: &str, answer: Answer, service: &[u8]) -> bool {
    match answer.state {
        State::Active => return apply(store, key, answer, service),
        State::None => return false,
        State::Pending | State::Revoked => {}
        State::Refused | State::Unknown | State::Used => {
            store.aside.retain(|request| request.key != key);
        }
    }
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
            turn: AtomicUsize::new(0),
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

/// How an answer changes what is kept.
type Apply = fn(&mut Store, &str, Answer, &[u8]) -> bool;

/// One request about a key.
fn ask(app: &AppHandle, key: &str, apply: Apply) -> Result<(), String> {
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
    let (key, nothing) = {
        let store = lock(&state.inner);
        let nothing = store.key.is_empty() && store.aside.is_empty();
        (store.key.clone(), nothing)
    };
    if nothing || !is_offered() || asked.is_some_and(|at| at.elapsed() < PATIENCE) {
        return Ok(());
    }
    *asked = Some(Instant::now());
    let present = if key.is_empty() {
        Ok(())
    } else {
        ask(app, &key, apply)
    };
    // Everything is open: the others have nothing to add.
    if is_active() {
        return present;
    }
    // One of them each time, that the service is not asked too often.
    let aside = {
        let store = lock(&state.inner);
        let turn = state.turn.fetch_add(1, Ordering::Relaxed) % store.aside.len().max(1);
        store.aside.get(turn).map(|request| request.key.clone())
    };
    if let Some(key) = aside {
        ask(app, &key, apply_aside)?;
    }
    present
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
    // A key that waits for an agreement still waits.
    store.bring(&key);
    store.license.clear();
    store.state = State::Pending;
    store.checkout = true;
    store.url = checkout.url;
    Some(())
}

/// The page of the purchase that is not paid yet, which takes its place back.
fn unpaid(store: &mut Store, origin: &str) -> Option<String> {
    if !(store.checkout && store.state == State::Pending) {
        let is_unpaid = |request: &&Request| request.checkout && is_page_of(&request.url, origin);
        let key = store.aside.iter().find(is_unpaid)?.key.clone();
        store.bring(&key);
        store.state = State::Pending;
    }
    Some(store.url.clone()).filter(|url| is_page_of(url, origin))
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
        }
        let waiting = unpaid(&mut store, &origin);
        save(&state.path, &store);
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
    /// Another one that still waits.
    aside: Option<AsideView>,
}

#[derive(Serialize)]
struct AsideView {
    end: String,
    checkout: bool,
}

fn end_of(key: &str) -> String {
    key.get(LETTERS - 5..).unwrap_or_default().to_string()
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
        end: end_of(&store.key),
        checkout: store.checkout,
        // A payment first: it is the one that must not be forgotten.
        aside: store
            .aside
            .iter()
            .max_by_key(|request| request.checkout)
            .map(|request| AsideView {
                end: end_of(&request.key),
                checkout: request.checkout,
            }),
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
        ask(app, &key, apply)
    })
    .await
}

#[tauri::command]
pub async fn activation_check(app: AppHandle) -> Result<ActivationView, String> {
    run(app, follow).await
}

/// Another key is going to be used: this request is left. A purchase is still
/// followed, as it may be paid in the browser.
#[tauri::command]
pub fn activation_forget(app: AppHandle) -> ActivationView {
    {
        let state = app.state::<ActivationState>();
        let mut store = lock(&state.inner);
        if !is_active() {
            if !store.checkout {
                store.key.clear();
            }
            store.set_aside();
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

    #[test]
    fn neither_a_key_nor_a_payment_is_lost_for_another() {
        let service = pair().public_key().as_ref().to_vec();
        let origin = "https://little-box.site";
        let url = "https://little-box.site/pay";
        let word = |state| answer(state, String::new());
        let mut store = Store {
            install: INSTALL.into(),
            ..Store::default()
        };
        // A key was given, then its owner buys: both are waited for.
        assert!(apply(&mut store, "GIFT", word(State::Pending), &service));
        reserve(&mut store, checkout(url), origin).unwrap();
        let bought = store.key.clone();
        assert!(store.checkout && store.aside.len() == 1);
        assert!(apply_aside(
            &mut store,
            "GIFT",
            word(State::Pending),
            &service
        ));
        assert_eq!((store.key == bought, store.aside.len()), (true, 1));

        // Another key is wanted: the payment goes on, and is not made twice.
        store.set_aside();
        assert_eq!((store.state, store.aside.len()), (State::None, 2));
        assert!(apply(&mut store, "TYPO", word(State::Unknown), &service));
        assert_eq!((store.state, store.aside.len()), (State::Unknown, 2));
        assert_eq!(unpaid(&mut store, origin).as_deref(), Some(url));
        assert!(store.key == bought && store.checkout && store.aside.len() == 1);

        // The one that was given is agreed to, with its signature only.
        assert!(!apply_aside(
            &mut store,
            "GIFT",
            word(State::Active),
            &service
        ));
        let agreed = answer(State::Active, license(INSTALL));
        assert!(apply_aside(&mut store, "GIFT", agreed, &service));
        assert_eq!((store.state, store.key.as_str()), (State::Active, "GIFT"));
        assert!(!store.checkout && store.aside[0].key == bought);

        // The key of the receipt, typed by hand, is still the purchase.
        assert!(apply(&mut store, &bought, word(State::Pending), &service));
        assert!(store.checkout && store.url == url);

        // A payment that failed is not waited for any more.
        store.set_aside();
        assert!(apply_aside(
            &mut store,
            &bought,
            word(State::Refused),
            &service
        ));
        assert!(store.aside.iter().all(|request| request.key != bought));
        assert_eq!(unpaid(&mut store, origin), None);
        assert_eq!(store.state, State::None);
    }

    #[test]
    fn a_file_of_the_last_version_is_read() {
        let old = r#"{"install":"a","key":"K","state":"pending","license":""}"#;
        let store: Store = serde_json::from_str(old).unwrap();
        assert!(store.state == State::Pending && store.aside.is_empty());
    }
}
