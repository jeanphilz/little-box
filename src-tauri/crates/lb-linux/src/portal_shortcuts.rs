//! Wayland global shortcuts via `org.freedesktop.portal.GlobalShortcuts`.
//!
//! Creates a portal session on the session D-Bus, binds the configured
//! shortcuts with their `preferred_trigger`, and listens
//! for `Activated` signals on a background thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use lb_core::shortcut::{Combo, xdg_trigger};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::desktop::{DesktopEvent, DesktopListener, DesktopSettings, Shortcut};

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
const SESSION_IFACE: &str = "org.freedesktop.portal.Session";

static TOKEN_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_token(prefix: &str) -> String {
    let pid = std::process::id();
    let seq = TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("little_box_{prefix}_{pid}_{seq}")
}

/// Checks whether `org.freedesktop.portal.GlobalShortcuts` is exposed on the
/// current session D-Bus.
pub fn available() -> bool {
    let Ok(connection) = Connection::session() else {
        return false;
    };
    portal_version(&connection).is_some_and(|version| version >= 1)
}

fn portal_version(connection: &Connection) -> Option<u32> {
    let reply = connection
        .call_method(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(PORTAL_IFACE, "version"),
        )
        .ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    u32::try_from(value).ok()
}

fn shortcut_id(shortcut: Shortcut) -> &'static str {
    match shortcut {
        Shortcut::Clipboard => "clipboard",
        Shortcut::Launcher => "launcher",
        Shortcut::Color => "color",
    }
}

fn shortcut_from_id(id: &str) -> Option<Shortcut> {
    match id {
        "clipboard" => Some(Shortcut::Clipboard),
        "launcher" => Some(Shortcut::Launcher),
        "color" => Some(Shortcut::Color),
        _ => None,
    }
}

fn shortcut_description(shortcut: Shortcut) -> &'static str {
    match shortcut {
        Shortcut::Clipboard => "Open Clipboard history",
        Shortcut::Launcher => "Open Launcher",
        Shortcut::Color => "Pick a colour",
    }
}

pub struct PortalShortcuts {
    connection: Connection,
    session_handle: OwnedObjectPath,
    bound: Mutex<Option<Vec<(String, String)>>>,
}

impl PortalShortcuts {
    /// Connects to the XDG GlobalShortcuts portal, creates a session, and
    /// starts a listener thread for `Activated` signals. Returns `None` if the
    /// portal is unavailable or rejects session creation.
    pub fn start(listener: Arc<Mutex<DesktopListener>>) -> Option<Self> {
        let connection = Connection::session().ok()?;
        if portal_version(&connection).is_none_or(|v| v < 1) {
            return None;
        }
        let session_handle = create_session(&connection)?;

        // Dedicated connection for blocking signal iteration so BindShortcuts
        // calls never contend with the signal listener.
        let signal_conn = Connection::session().ok()?;
        let expected_session = session_handle.clone();
        let _ = std::thread::Builder::new()
            .name("lb-portal-shortcuts".into())
            .spawn(move || listen_activated(signal_conn, expected_session, listener));

        Some(Self {
            connection,
            session_handle,
            bound: Mutex::new(None),
        })
    }

    /// Binds enabled shortcuts with the portal. Returns any shortcut whose key
    /// combination could not be represented as an XDG trigger.
    pub fn configure(&self, settings: &DesktopSettings) -> Vec<Shortcut> {
        let mut refused = Vec::new();
        let mut signature: Vec<(String, String)> = Vec::new();
        let mut entries: Vec<(String, HashMap<&str, Value<'_>>)> = Vec::new();

        for (shortcut, ids) in [
            (Shortcut::Clipboard, &settings.clipboard),
            (Shortcut::Launcher, &settings.launcher),
            (Shortcut::Color, &settings.color),
        ] {
            let Some(ids) = ids else { continue };
            let Some(trigger) = Combo::parse(ids).and_then(|combo| xdg_trigger(&combo)) else {
                refused.push(shortcut);
                continue;
            };
            let id = shortcut_id(shortcut).to_string();
            signature.push((id.clone(), trigger.clone()));
            let mut props: HashMap<&str, Value<'_>> = HashMap::new();
            props.insert("description", Value::from(shortcut_description(shortcut)));
            props.insert("preferred_trigger", Value::from(trigger));
            entries.push((id, props));
        }

        {
            let mut last = self.bound.lock().unwrap_or_else(PoisonError::into_inner);
            if last.as_ref() == Some(&signature) {
                return refused;
            }
            *last = Some(signature);
        }

        if entries.is_empty() {
            return refused;
        }

        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("handle_token", Value::from(next_token("bind")));
        let _ = self.connection.call_method(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            Some(PORTAL_IFACE),
            "BindShortcuts",
            &(&self.session_handle, entries, "", options),
        );

        refused
    }
}

impl Drop for PortalShortcuts {
    fn drop(&mut self) {
        let _ = self.connection.call_method(
            Some(PORTAL_BUS),
            self.session_handle.as_str(),
            Some(SESSION_IFACE),
            "Close",
            &(),
        );
    }
}

fn create_session(connection: &Connection) -> Option<OwnedObjectPath> {
    let handle_token = next_token("req");
    let session_token = next_token("sess");
    let unique = connection.unique_name()?.as_str();
    let sender_segment = unique.trim_start_matches(':').replace('.', "_");
    let expected_request_path =
        format!("/org/freedesktop/portal/desktop/request/{sender_segment}/{handle_token}");

    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST_IFACE)
        .ok()?
        .member("Response")
        .ok()?
        .path(expected_request_path.as_str())
        .ok()?
        .build();
    let mut iterator = MessageIterator::for_match_rule(rule, connection, Some(8)).ok()?;

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(handle_token));
    options.insert("session_handle_token", Value::from(session_token));

    connection
        .call_method(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            Some(PORTAL_IFACE),
            "CreateSession",
            &(options,),
        )
        .ok()?;

    let message = iterator.next()?.ok()?;
    let (response, results): (u32, HashMap<String, OwnedValue>) =
        message.body().deserialize().ok()?;
    if response != 0 {
        return None;
    }
    let raw = results.get("session_handle")?;
    let path_str = String::try_from(raw.try_clone().ok()?).ok()?;
    OwnedObjectPath::try_from(path_str).ok()
}

fn listen_activated(
    connection: Connection,
    session_handle: OwnedObjectPath,
    listener: Arc<Mutex<DesktopListener>>,
) {
    let Ok(rule) = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(PORTAL_IFACE)
        .and_then(|b| b.member("Activated"))
        .and_then(|b| b.path(PORTAL_PATH))
        .map(|b| b.build())
    else {
        return;
    };
    let Ok(iterator) = MessageIterator::for_match_rule(rule, &connection, Some(32)) else {
        return;
    };
    for item in iterator {
        let Ok(message) = item else { break };
        let Ok((handle, id, _timestamp, _options)): Result<
            (OwnedObjectPath, String, u64, HashMap<String, OwnedValue>),
            _,
        > = message.body().deserialize() else {
            continue;
        };
        if handle != session_handle {
            continue;
        }
        if let Some(shortcut) = shortcut_from_id(&id) {
            let guard = listener.lock().unwrap_or_else(PoisonError::into_inner);
            (guard)(DesktopEvent::Shortcut {
                shortcut,
                window: 0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_ids_roundtrip() {
        assert_eq!(
            shortcut_from_id(shortcut_id(Shortcut::Clipboard)),
            Some(Shortcut::Clipboard)
        );
        assert_eq!(
            shortcut_from_id(shortcut_id(Shortcut::Launcher)),
            Some(Shortcut::Launcher)
        );
        assert_eq!(shortcut_from_id("other"), None);
    }

    #[test]
    fn tokens_are_valid_dbus_path_segments() {
        let a = next_token("req");
        let b = next_token("req");
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }
}
