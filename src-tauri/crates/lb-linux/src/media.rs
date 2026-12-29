//! Media being played, through MPRIS: the interface of the players and of the
//! browsers on the session D-Bus.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use lb_core::media::{Command, Playing, Repeat, is_sound};
use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PATH: &str = "/org/mpris/MediaPlayer2";
const MAX_COVER: u64 = 8 * 1024 * 1024;
const DESKTOP_CACHE_TTL: Duration = Duration::from_secs(60);
const DESKTOP_MISS_COOLDOWN: Duration = Duration::from_secs(5);

type Properties = HashMap<String, OwnedValue>;

static BUS: Mutex<Option<Connection>> = Mutex::new(None);

fn bus_with<T: Clone>(slot: &Mutex<Option<T>>, connect: impl FnOnce() -> Option<T>) -> Option<T> {
    let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(connection) = guard.as_ref() {
        return Some(connection.clone());
    }
    let connection = connect()?;
    *guard = Some(connection.clone());
    Some(connection)
}

fn reset_bus() {
    *BUS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn bus() -> Option<Connection> {
    bus_with(&BUS, || Connection::session().ok())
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
        let connection = bus()?;
        let reply = connection
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "ListNames",
                &(),
            )
            .inspect_err(|_| reset_bus())
            .ok()?;
        reply.body().deserialize().ok()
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
        let wanted = paused.is_none() || last == Some(source.as_str());
        let playing = status == "Playing";
        if !playing && (status != "Paused" || !wanted) {
            continue;
        }
        let found = describe(source, player, playing);
        if is_sound(found.duration) {
            continue;
        }
        if playing {
            return Some(found);
        }
        paused = Some(found);
    }
    paused
}

fn describe(source: String, mut player: Properties, playing: bool) -> Playing {
    let mut about = metadata(&mut player);
    let mut root = properties(&source, ROOT).unwrap_or_default();
    let entry: String = take(&mut root, "DesktopEntry").unwrap_or_default();
    let short = source[PREFIX.len()..].split('.').next();
    let short = short.unwrap_or_default().to_string();
    let duration = micros(&mut about, "mpris:length") / 1000;
    let artists: Vec<String> = take(&mut about, "xesam:artist").unwrap_or_default();
    let shuffle = take::<bool>(&mut player, "Shuffle");
    let repeat = take::<String>(&mut player, "LoopStatus").map(|status| repeat_of(&status));
    let flag = |player: &mut Properties, name| take::<bool>(player, name).unwrap_or(false);
    Playing {
        icon: desktop_file(if entry.is_empty() { &short } else { &entry }),
        app: take(&mut root, "Identity").unwrap_or(short),
        title: take(&mut about, "xesam:title").unwrap_or_default(),
        artist: artists.join(", "),
        album: take(&mut about, "xesam:album").unwrap_or_default(),
        shuffle,
        repeat,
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

struct DesktopFileCache {
    files: HashMap<String, String>,
    loaded_at: Instant,
}

impl DesktopFileCache {
    fn lookup(
        slot: &mut Option<Self>,
        id: &str,
        now: Instant,
        load: impl FnOnce() -> HashMap<String, String>,
    ) -> Option<String> {
        let key = id.to_lowercase();
        let expired = slot.as_ref().is_none_or(|cache| {
            now.saturating_duration_since(cache.loaded_at) >= DESKTOP_CACHE_TTL
        });
        if !expired
            && let Some(cache) = slot.as_ref()
            && let Some(path) = cache.files.get(&key)
        {
            return Some(path.clone());
        }
        let can_refresh = expired
            || slot.as_ref().is_none_or(|cache| {
                now.saturating_duration_since(cache.loaded_at) >= DESKTOP_MISS_COOLDOWN
            });
        if can_refresh {
            *slot = Some(Self {
                files: load(),
                loaded_at: now,
            });
        }
        slot.as_ref()?.files.get(&key).cloned()
    }
}

/// `.desktop` file of this application. Cached with a bounded TTL so polling
/// stays cheap while newly installed players are picked up without a restart.
fn desktop_file(id: &str) -> Option<String> {
    static FILES: Mutex<Option<DesktopFileCache>> = Mutex::new(None);
    let mut guard = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    DesktopFileCache::lookup(&mut guard, id, Instant::now(), || {
        crate::applications()
            .into_iter()
            .map(|application| (application.id, application.path))
            .collect()
    })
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

fn repeat_of(status: &str) -> Repeat {
    match status {
        "Track" => Repeat::One,
        "Playlist" => Repeat::All,
        _ => Repeat::Off,
    }
}

fn change(source: &str, name: &str, value: Value<'_>) -> Option<()> {
    bus()?
        .call_method(
            Some(allowed(source)?),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Set",
            &(PLAYER, name, value),
        )
        .ok()
        .map(drop)
}

/// `source`: the player, or `None` for the one that plays.
pub fn media_command(source: Option<&str>, command: Command) -> bool {
    let current;
    let source = match source {
        Some(source) => source,
        None => {
            let Some(playing) = now_playing(None) else {
                return false;
            };
            current = playing.source;
            &current
        }
    };
    let method = match command {
        Command::Previous => "Previous",
        Command::Toggle => "PlayPause",
        Command::Play => "Play",
        Command::Pause => "Pause",
        Command::Next => "Next",
        Command::Shuffle | Command::Repeat => {
            let send = || {
                let mut player = properties(allowed(source)?, PLAYER)?;
                if command == Command::Shuffle {
                    let on = take::<bool>(&mut player, "Shuffle")?;
                    return change(source, "Shuffle", Value::from(!on));
                }
                let status: String = take(&mut player, "LoopStatus")?;
                let next = match repeat_of(&status).next() {
                    Repeat::Off => "None",
                    Repeat::All => "Playlist",
                    Repeat::One => "Track",
                };
                change(source, "LoopStatus", Value::from(next))
            };
            return send().is_some();
        }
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

/// Volume of this player, from 0 to 1, after having changed it to `level`.
pub fn media_volume(source: &str, _app: &str, level: Option<f32>) -> Option<f32> {
    if let Some(level) = level {
        let level = level.clamp(0.0, 1.0);
        change(source, "Volume", Value::from(f64::from(level)))?;
        return Some(level);
    }
    let mut player = properties(allowed(source)?, PLAYER)?;
    take::<f64>(&mut player, "Volume").map(|volume| volume.clamp(0.0, 1.0) as f32)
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

    #[test]
    fn bus_retries_after_initial_failure() {
        let slot: Mutex<Option<u32>> = Mutex::new(None);
        let mut attempts = 0;

        assert_eq!(
            bus_with(&slot, || {
                attempts += 1;
                None
            }),
            None
        );
        assert_eq!(attempts, 1);

        assert_eq!(
            bus_with(&slot, || {
                attempts += 1;
                Some(42)
            }),
            Some(42)
        );
        assert_eq!(attempts, 2);

        // Cached once connected.
        assert_eq!(
            bus_with(&slot, || {
                attempts += 1;
                Some(99)
            }),
            Some(42)
        );
        assert_eq!(attempts, 2);
    }

    #[test]
    fn desktop_file_cache_refreshes_after_cooldown_and_ttl() {
        let mut slot: Option<DesktopFileCache> = None;
        let t0 = Instant::now();
        let mut loads = 0;

        let first = DesktopFileCache::lookup(&mut slot, "vlc", t0, || {
            loads += 1;
            HashMap::from([("vlc".into(), "/usr/share/applications/vlc.desktop".into())])
        });
        assert_eq!(
            first.as_deref(),
            Some("/usr/share/applications/vlc.desktop")
        );
        assert_eq!(loads, 1);

        // Cache hit within TTL does not reload.
        let hit = DesktopFileCache::lookup(&mut slot, "VLC", t0 + Duration::from_secs(1), || {
            loads += 1;
            HashMap::new()
        });
        assert_eq!(hit.as_deref(), Some("/usr/share/applications/vlc.desktop"));
        assert_eq!(loads, 1);

        // Miss within cooldown does not thrash.
        let miss_early =
            DesktopFileCache::lookup(&mut slot, "spotify", t0 + Duration::from_secs(2), || {
                loads += 1;
                HashMap::from([(
                    "spotify".into(),
                    "/usr/share/applications/spotify.desktop".into(),
                )])
            });
        assert_eq!(miss_early, None);
        assert_eq!(loads, 1);

        // Miss after cooldown refreshes and finds newly installed app.
        let miss_refreshed =
            DesktopFileCache::lookup(&mut slot, "spotify", t0 + DESKTOP_MISS_COOLDOWN, || {
                loads += 1;
                HashMap::from([(
                    "spotify".into(),
                    "/usr/share/applications/spotify.desktop".into(),
                )])
            });
        assert_eq!(
            miss_refreshed.as_deref(),
            Some("/usr/share/applications/spotify.desktop")
        );
        assert_eq!(loads, 2);

        // Expired TTL refreshes even for previously cached keys.
        let expired = DesktopFileCache::lookup(
            &mut slot,
            "spotify",
            t0 + DESKTOP_MISS_COOLDOWN + DESKTOP_CACHE_TTL,
            || {
                loads += 1;
                HashMap::from([("spotify".into(), "/var/lib/flatpak/spotify.desktop".into())])
            },
        );
        assert_eq!(expired.as_deref(), Some("/var/lib/flatpak/spotify.desktop"));
        assert_eq!(loads, 3);
    }
}
