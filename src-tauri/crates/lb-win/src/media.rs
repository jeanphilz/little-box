//! Media being played, through the media controls of Windows: the same source
//! as the flyout of the volume and the keys of the keyboard.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use lb_core::media::{Command, Playing, Repeat, is_sound, position_now};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationRangeValuePattern, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_RangeValuePatternId,
};
use windows::core::Result;

use crate::desktop::{APPS_FOLDER, shell_name};
use crate::foreground::open_windows;

/// Hundreds of nanoseconds in a millisecond.
const TICKS: i64 = 10_000;
/// Between the origin of the dates of Windows (1601) and that of Unix, in ms.
const EPOCH: i64 = 11_644_473_600_000;
/// Time that a player has to find its slider.
const PATIENCE: u32 = 1500;
const MAX_COVER: u64 = 8 * 1024 * 1024;

/// The one door to the players, kept open. Windows never closes one of its own: with
/// a new one for each question, every move of a song wakes them all, more each minute.
fn manager() -> Result<Manager> {
    static KEPT: Mutex<Option<Manager>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    // Its service may have been started again.
    if let Some(manager) = kept
        .as_ref()
        .filter(|manager| manager.GetSessions().is_ok())
    {
        return Ok(manager.clone());
    }
    let manager = Manager::RequestAsync()?.join()?;
    *kept = Some(manager.clone());
    Ok(manager)
}

fn status(session: &Session) -> Result<Status> {
    session.GetPlaybackInfo()?.PlaybackStatus()
}

/// What plays, else what is paused: `last` first, then what the system considers
/// current.
fn best(last: Option<&str>) -> Result<Option<Session>> {
    let manager = manager()?;
    for session in manager.GetSessions()? {
        if status(&session) == Ok(Status::Playing) && !is_short(&session) {
            return Ok(Some(session));
        }
    }
    let paused = |session: &Session| status(session) == Ok(Status::Paused) && !is_short(session);
    if let Some(session) = last.and_then(|last| find(last).ok()?)
        && paused(&session)
    {
        return Ok(Some(session));
    }
    // An error here means that there is none.
    let current = manager.GetCurrentSession().ok();
    Ok(current.filter(paused))
}

fn is_short(session: &Session) -> bool {
    timeline(session, false).is_ok_and(|(_, duration)| is_sound(duration))
}

/// This program, or without a name the one shown first.
fn chosen(source: Option<&str>) -> Result<Option<Session>> {
    source.map_or_else(|| best(None), find)
}

fn shuffle(session: &Session) -> bool {
    let read = || session.GetPlaybackInfo()?.IsShuffleActive()?.Value();
    read().unwrap_or(false)
}

fn repeat(session: &Session) -> Repeat {
    let read = || session.GetPlaybackInfo()?.AutoRepeatMode()?.Value();
    match read() {
        Ok(Mode::Track) => Repeat::One,
        Ok(Mode::List) => Repeat::All,
        _ => Repeat::Off,
    }
}

fn find(source: &str) -> Result<Option<Session>> {
    let manager = manager()?;
    Ok(manager
        .GetSessions()?
        .into_iter()
        .find(|session| session.SourceAppUserModelId().is_ok_and(|id| id == source)))
}

fn describe(session: &Session) -> Result<Playing> {
    let source = session.SourceAppUserModelId()?.to_string();
    let about = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let (position, duration) = timeline(session, playing).unwrap_or_default();
    // A second profile of a browser: "Chrome.UserData.Profile1".
    let base = source.split('.').next().unwrap_or_default();
    let known = [source.as_str(), base].into_iter().find_map(|id| {
        let entry = format!("{APPS_FOLDER}\\{id}");
        Some((shell_name(&entry)?, entry))
    });
    let (known, entry) = known.unzip();
    let app = known.unwrap_or_else(|| {
        // A program without an identifier gives the name of its file.
        let stem = Path::new(&source).file_stem();
        stem.unwrap_or_default().to_string_lossy().into_owned()
    });
    Ok(Playing {
        icon: entry,
        app,
        title: about.Title()?.to_string(),
        artist: about.Artist()?.to_string(),
        album: about
            .AlbumTitle()
            .map(|album| album.to_string())
            .unwrap_or_default(),
        playing,
        previous: controls.IsPreviousEnabled()?,
        next: controls.IsNextEnabled()?,
        toggle: controls.IsPlayPauseToggleEnabled()?
            || controls.IsPlayEnabled()?
            || controls.IsPauseEnabled()?,
        seek: duration > 0 && (controls.IsPlaybackPositionEnabled()? || slider(&source).is_some()),
        shuffle: controls.IsShuffleEnabled()?.then(|| shuffle(session)),
        repeat: controls.IsRepeatEnabled()?.then(|| repeat(session)),
        position,
        duration,
        source,
    })
}

/// Position and duration, in milliseconds.
fn timeline(session: &Session, playing: bool) -> Result<(u64, u64)> {
    let line = session.GetTimelineProperties()?;
    let start = line.StartTime()?.Duration;
    let ms = |ticks: i64| u64::try_from(ticks / TICKS).unwrap_or_default();
    let duration = ms(line.EndTime()?.Duration - start);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
        + EPOCH;
    let told = line.LastUpdatedTime()?.UniversalTime / TICKS;
    // Programs that never say when leave the origin of the dates.
    let since = if told > EPOCH { now - told } else { 0 };
    let since = u64::try_from(since).unwrap_or_default();
    let position = ms(line.Position()?.Duration - start);
    Ok((position_now(position, since, playing, duration), duration))
}

/// `last`: program shown until now, so that a pause does not switch to another
/// one. Blocks for a moment: never on the thread of the interface.
pub fn now_playing(last: Option<&str>) -> Option<Playing> {
    describe(&best(last).ok()??).ok()
}

/// Picture of what this program plays, in the format it gave.
pub fn media_cover(source: &str) -> Option<Vec<u8>> {
    let read = || -> Result<Vec<u8>> {
        let Some(session) = find(source)? else {
            return Ok(Vec::new());
        };
        let about = session.TryGetMediaPropertiesAsync()?.join()?;
        let stream = about.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if size > MAX_COVER {
            return Ok(Vec::new());
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        let loaded = reader.LoadAsync(size as u32)?.join()?;
        let mut bytes = vec![0; loaded as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    read().ok().filter(|bytes| !bytes.is_empty())
}

/// `source`: the program, or `None` for the one that plays.
pub fn media_command(source: Option<&str>, command: Command) -> bool {
    let send = || -> Result<bool> {
        let Some(session) = chosen(source)? else {
            return Ok(false);
        };
        match command {
            Command::Previous => session.TrySkipPreviousAsync()?,
            Command::Next => session.TrySkipNextAsync()?,
            // Some programs have play and pause, but not the toggle.
            Command::Toggle if status(&session)? == Status::Playing => session.TryPauseAsync()?,
            Command::Toggle | Command::Play => session.TryPlayAsync()?,
            Command::Pause => session.TryPauseAsync()?,
            Command::Shuffle => session.TryChangeShuffleActiveAsync(!shuffle(&session))?,
            Command::Repeat => {
                session.TryChangeAutoRepeatModeAsync(match repeat(&session).next() {
                    Repeat::Off => Mode::None,
                    Repeat::All => Mode::List,
                    Repeat::One => Mode::Track,
                })?
            }
        }
        .join()
    };
    send().unwrap_or(false)
}

/// Players that let Windows move nothing in the song, with their program and the
/// name of the slider that does it in their own window.
fn slider(source: &str) -> Option<(&'static str, &'static str)> {
    source
        .starts_with("AppleInc.AppleMusic")
        .then_some(("AppleMusic.exe", "LCDScrubber"))
}

/// Moves this slider, that counts in seconds. The window stays where it is.
fn slide(program: &str, slider: &str, position: u64) -> Result<bool> {
    let window = open_windows()
        .into_iter()
        .find(|window| window.path.rsplit('\\').next() == Some(program));
    let Some(window) = window else {
        return Ok(false);
    };
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let run = || unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetTransactionTimeout(PATIENCE)?;
        let named = automation
            .CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(slider))?;
        automation
            .ElementFromHandle(HWND(window.id as *mut _))?
            .FindFirst(TreeScope_Descendants, &named)?
            .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)?
            .SetValue(position as f64 / 1000.0)
    };
    let done = run();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    done.map(|()| true)
}

/// `position`: milliseconds from the start.
pub fn media_seek(source: &str, position: u64) -> bool {
    let send = || -> Result<bool> {
        let Some(session) = find(source)? else {
            return Ok(false);
        };
        let controls = session.GetPlaybackInfo()?.Controls()?;
        if !controls.IsPlaybackPositionEnabled()?
            && let Some((program, slider)) = slider(source)
        {
            return slide(program, slider, position);
        }
        let start = session.GetTimelineProperties()?.StartTime()?.Duration;
        let ticks = i64::try_from(position)
            .unwrap_or_default()
            .saturating_mul(TICKS);
        session
            .TryChangePlaybackPositionAsync(start.saturating_add(ticks))?
            .join()
    };
    send().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the media of this computer; sends nothing.
    #[test]
    #[ignore]
    fn the_media_of_this_computer() {
        let start = std::time::Instant::now();
        let playing = now_playing(None);
        println!("{:?} in {:?}", playing, start.elapsed());
        if let Some(playing) = playing {
            let cover = media_cover(&playing.source);
            println!("cover: {:?} bytes", cover.map(|bytes| bytes.len()));
            let icon = playing.icon.and_then(|entry| crate::icon_png(&entry));
            let volume = crate::media_volume(&playing.source, &playing.app, None);
            println!("volume: {volume:?}");
            println!("icon: {:?} bytes", icon.map(|bytes| bytes.len()));
        }
    }
}
