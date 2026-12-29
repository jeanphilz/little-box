//! Timer and stopwatch of the desktop: one at a time. The hours are those of the
//! computer, in milliseconds, so that a sleep does not stop it.

use serde::{Deserialize, Serialize};

/// Longest timer: a day.
const LONGEST: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Timer {
    /// What it counts down from; 0 for a stopwatch.
    pub total: u64,
    /// Counted before the last start.
    pub kept: u64,
    /// When it was last started; nothing while it is stopped.
    pub since: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase", tag = "do", content = "total")]
pub enum Action {
    /// Another duration, ready to start.
    Set(u64),
    Start,
    Pause,
    Reset,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            total: 5 * 60 * 1000,
            kept: 0,
            since: None,
        }
    }
}

impl Timer {
    pub fn spent(&self, now: u64) -> u64 {
        self.kept + self.since.map_or(0, |since| now.saturating_sub(since))
    }

    /// Until it rings; nothing when it is stopped, or for a stopwatch.
    pub fn left(&self, now: u64) -> Option<u64> {
        (self.total > 0 && self.since.is_some()).then(|| self.total.saturating_sub(self.spent(now)))
    }

    pub fn apply(&mut self, action: Action, now: u64) {
        match action {
            Action::Set(total) => {
                *self = Self {
                    total: total.min(LONGEST),
                    kept: 0,
                    since: None,
                }
            }
            Action::Start if self.since.is_none() => self.since = Some(now),
            Action::Start => {}
            Action::Pause => {
                self.kept = self.spent(now);
                self.since = None;
            }
            Action::Reset => {
                self.kept = 0;
                self.since = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_keeps_what_was_counted() {
        let mut timer = Timer::default();
        timer.apply(Action::Set(60_000), 0);
        assert_eq!(timer.left(0), None);
        timer.apply(Action::Start, 1_000);
        timer.apply(Action::Start, 5_000);
        assert_eq!(timer.left(11_000), Some(50_000));
        timer.apply(Action::Pause, 21_000);
        assert_eq!((timer.left(90_000), timer.spent(90_000)), (None, 20_000));
        timer.apply(Action::Start, 100_000);
        assert_eq!(timer.left(140_000), Some(0));
        // After a sleep, or when the hour goes back.
        assert_eq!(timer.left(999_999), Some(0));
        assert_eq!(timer.left(50_000), Some(40_000));
        timer.apply(Action::Reset, 150_000);
        assert_eq!((timer.total, timer.spent(150_000)), (60_000, 0));
    }

    #[test]
    fn a_stopwatch_never_rings() {
        let mut timer = Timer::default();
        timer.apply(Action::Set(0), 0);
        timer.apply(Action::Start, 0);
        assert_eq!((timer.left(1 << 40), timer.spent(5_000)), (None, 5_000));
        timer.apply(Action::Set(u64::MAX), 0);
        assert_eq!(timer.total, LONGEST);
    }

    #[test]
    fn the_page_says_what_to_do() {
        let read = |text| serde_json::from_str::<Action>(text).unwrap();
        assert_eq!(read(r#"{"do":"set","total":9}"#), Action::Set(9));
        assert_eq!(read(r#"{"do":"pause"}"#), Action::Pause);
    }
}
