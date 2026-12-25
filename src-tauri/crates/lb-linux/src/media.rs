//! Media being played, through MPRIS: the interface of the players and of the
//! browsers on the session D-Bus.

use std::collections::HashMap;
use std::sync::OnceLock;

use lb_core::media::{Command, Playing};
use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PATH: &str = "/org/mpris/MediaPlayer2";
const MAX_COVER: u64 = 8 * 1024 * 1024;

type Properties = HashMap<String, OwnedValue>;

fn bus() -> Option<&'static Connection> {
    static BUS: OnceLock<Option<Connection>> = OnceLock::new();
    BUS.get_or_init(|| Connection::session().ok()).as_ref()
}

fn properties(player: &str, interface: &str) -> Option<Properties> {
    bus()?
        .call_method(
            Some(player),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(interface,),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()
}

/// Takes a property out, if it has this type.
fn take<T: TryFrom<OwnedValue>>(from: &mut Properties, name: &str) -> Option<T> {
    T::try_from(from.remove(name)?).ok()
}

/// Microseconds, signed or not according to the player.
fn micros(from: &mut Properties, name: &str) -> u64 {
    let Some(value) = from.remove(name) else {
        return 0;
    };
    if let Ok(value) = u64::try_from(&value) {
        return value;
    }
    i64::try_from(&value).map_or(0, |value| value.max(0) as u64)
}

fn metadata(player: &mut Properties) -> Properties {
    take(player, "Metadata").unwrap_or_default()
}

fn players() -> Vec<String> {
    let names = || -> Option<Vec<String>> {
        bus()?
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "ListNames",
                &(),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()
    };
    let mut names = names().unwrap_or_default();
    names.retain(|name| name.starts_with(PREFIX));
    names
}

/// What plays, else what is paused. `last`: player shown until now, so that a
/// pause does not switch to another one.
pub fn now_playing(last: Option<&str>) -> Option<Playing> {
    let mut paused = None;
    for source in players() {
        let Some(mut player) = properties(&source, PLAYER) else {
            continue;
        };
        let status: String = take(&mut player, "PlaybackStatus").unwrap_or_default();
        match status.as_str() {
            "Playing" => return Some(describe(source, player, true)),
            "Paused" if paused.is_none() || last == Some(source.as_str()) => {
                paused = Some((source, player))
            }
            _ => {}
        }
    }
    let (source, player) = paused?;
    Some(describe(source, player, false))
}

fn describe(source: String, mut player: Properties, playing: bool) -> Playing {
    let mut about = metadata(&mut player);
    let mut root = properties(&source, ROOT).unwrap_or_default();
    let entry: String = take(&mut root, "DesktopEntry").unwrap_or_default();
    let short = source[PREFIX.len()..].split('.').next();
    let short = short.unwrap_or_default().to_string();
    let duration = micros(&mut about, "mpris:length") / 1000;
    let artists: Vec<String> = take(&mut about, "xesam:artist").unwrap_or_default();
    let flag = |player: &mut Properties, name| take::<bool>(player, name).unwrap_or(false);
    Playing {
        icon: desktop_file(if entry.is_empty() { &short } else { &entry }),
        app: take(&mut root, "Identity").unwrap_or(short),
        title: take(&mut about, "xesam:title").unwrap_or_default(),
        artist: artists.join(", "),
        playing,
        previous: flag(&mut player, "CanGoPrevious"),
        next: flag(&mut player, "CanGoNext"),
        toggle: flag(&mut player, "CanPause") || flag(&mut player, "CanPlay"),
        seek: duration > 0 && flag(&mut player, "CanSeek"),
        // Read now, thus already where the playback is.
        position: (micros(&mut player, "Position") / 1000).min(duration),
        duration,
        source,
    }
}

/// `.desktop` file of this application. Kept: the page asks every second.
fn desktop_file(id: &str) -> Option<String> {
    static FILES: OnceLock<HashMap<String, String>> = OnceLock::new();
    let files = FILES.get_or_init(|| {
        crate::applications()
            .into_iter()
            .map(|application| (application.id, application.path))
            .collect()
    });
    files.get(&id.to_lowercase()).cloned()
}

/// Picture of what this player plays. Only a file of this computer: nothing is
/// downloaded.
pub fn media_cover(source: &str) -> Option<Vec<u8>> {
    let mut about = metadata(&mut properties(allowed(source)?, PLAYER)?);
    let address: String = take(&mut about, "mpris:artUrl")?;
    let path = crate::desktop::parse_uri_list(&address).pop()?;
    let about = std::fs::metadata(&path).ok()?;
    if !about.is_file() || about.len() > MAX_COVER {
        return None;
    }
    std::fs::read(path).ok()
}

/// The page only talks to players.
fn allowed(source: &str) -> Option<&str> {
    source.starts_with(PREFIX).then_some(source)
}

pub fn media_command(source: &str, command: Command) -> bool {
    let method = match command {
        Command::Previous => "Previous",
        Command::Toggle => "PlayPause",
        Command::Next => "Next",
    };
    let send = || {
        bus()?
            .call_method(Some(allowed(source)?), PATH, Some(PLAYER), method, &())
            .ok()
    };
    send().is_some()
}

/// Asks the player to show its window. Not all of them can.
pub fn media_raise(source: &str) -> bool {
    let raise = || {
        let source = allowed(source)?;
        take::<bool>(&mut properties(source, ROOT)?, "CanRaise").filter(|can| *can)?;
        bus()?
            .call_method(Some(source), PATH, Some(ROOT), "Raise", &())
            .ok()
    };
    raise().is_some()
}

/// `position`: milliseconds from the start.
pub fn media_seek(source: &str, position: u64) -> bool {
    let send = || {
        let source = allowed(source)?;
        let mut about = metadata(&mut properties(source, PLAYER)?);
        let track = about.remove("mpris:trackid")?;
        // Some players give a text in place of a path.
        let track = OwnedObjectPath::try_from(track.try_clone().ok()?)
            .ok()
            .or_else(|| {
                let text = String::try_from(track).ok()?;
                ObjectPath::try_from(text).ok().map(Into::into)
            })?;
        let micros = i64::try_from(position).ok()?.saturating_mul(1000);
        bus()?
            .call_method(
                Some(source),
                PATH,
                Some(PLAYER),
                "SetPosition",
                &(track, micros),
            )
            .ok()
    };
    send().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_players_are_called() {
        assert!(allowed("org.mpris.MediaPlayer2.vlc").is_some());
        assert!(allowed("org.freedesktop.login1").is_none());
    }
}
