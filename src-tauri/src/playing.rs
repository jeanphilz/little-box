//! What is being played, read once for everything that shows it: the capsule,
//! the widget and the screen saver ask at their own pace, the players answer to
//! one question at a time.

use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use lb_core::media::{Playing, position_now};

use crate::desktop;

/// An answer serves for this long.
const FRESH: Duration = Duration::from_millis(900);
/// Without any answer yet, how long to wait for the one that is on its way.
const WAIT: Duration = Duration::from_secs(1);

struct Read {
    playing: Option<Playing>,
    at: Instant,
    /// Something was asked to the player since.
    old: bool,
}

static LAST: Mutex<Option<Read>> = Mutex::new(None);
/// A program that does not answer must not pile up threads.
static ASKING: Mutex<()> = Mutex::new(());
static PICTURE: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The last answer, with the position of this moment. `None`: none yet, or too
/// old when it has to be `fresh`.
fn known(fresh: bool) -> Option<Option<Playing>> {
    let last = lock(&LAST);
    let read = last.as_ref()?;
    if fresh && (read.old || read.at.elapsed() >= FRESH) {
        return None;
    }
    let mut playing = read.playing.clone();
    if let Some(now) = &mut playing
        && now.duration > 0
    {
        let since = read.at.elapsed().as_millis() as u64;
        now.position = position_now(now.position, since, now.playing, now.duration);
    }
    Some(playing)
}

/// What plays, else what is paused. May block for a moment.
pub fn now() -> Option<Playing> {
    if let Some(playing) = known(true) {
        return playing;
    }
    let started = Instant::now();
    let _one = loop {
        match ASKING.try_lock() {
            Ok(guard) => break guard,
            Err(TryLockError::Poisoned(guard)) => break guard.into_inner(),
            Err(TryLockError::WouldBlock) => {
                if let Some(playing) = known(false) {
                    return playing;
                }
                if started.elapsed() > WAIT {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    };
    // Another one has just asked.
    if let Some(playing) = known(true) {
        return playing;
    }
    let last = lock(&LAST)
        .as_ref()
        .and_then(|read| read.playing.as_ref().map(|playing| playing.source.clone()));
    let playing = desktop::now_playing(last.as_deref());
    *lock(&LAST) = Some(Read {
        playing: playing.clone(),
        at: Instant::now(),
        old: false,
    });
    playing
}

/// The next question goes to the players: one of them was asked something.
pub fn changed() {
    if let Some(read) = lock(&LAST).as_mut() {
        read.old = true;
    }
}

/// Its picture, one at a time.
pub fn cover(source: &str) -> Option<Vec<u8>> {
    let _one = lock(&PICTURE);
    desktop::media_cover(source)
}
