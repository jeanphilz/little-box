//! Time spent in each application today, for the widget that shows it. It stays on
//! the computer, and yesterday is forgotten.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Applications kept in a day.
const MAX_KNOWN: usize = 200;

/// In front for a moment, but nobody works in them.
const NOT_APPLICATIONS: [&str; 8] = [
    "lockapp.exe",
    "logonui.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    /// "2026-12-29".
    pub day: String,
    /// Seconds, by path of the program.
    pub apps: HashMap<String, u64>,
}

impl Day {
    /// Nothing left of another day.
    pub fn turn(&mut self, today: &str) {
        if self.day != today {
            *self = Self {
                day: today.into(),
                apps: HashMap::new(),
            };
        }
    }

    pub fn add(&mut self, today: &str, program: &str, seconds: u64) {
        self.turn(today);
        let file = program.rsplit(['\\', '/']).next().unwrap_or_default();
        if file.is_empty() || NOT_APPLICATIONS.contains(&file.to_lowercase().as_str()) {
            return;
        }
        if self.apps.len() < MAX_KNOWN || self.apps.contains_key(program) {
            *self.apps.entry(program.into()).or_default() += seconds;
        }
    }

    pub fn total(&self) -> u64 {
        self.apps.values().sum()
    }

    /// The longest first.
    pub fn top(&self, count: usize) -> Vec<(String, u64)> {
        let mut all: Vec<(String, u64)> = self
            .apps
            .iter()
            .map(|(program, seconds)| (program.clone(), *seconds))
            .collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        all.truncate(count);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_adds_up_and_the_next_one_starts_from_nothing() {
        let mut day = Day::default();
        day.add("2026-12-29", r"C:\a\Code.exe", 5);
        day.add("2026-12-29", r"C:\b\brave.exe", 5);
        day.add("2026-12-29", r"C:\a\Code.exe", 5);
        day.add("2026-12-29", r"C:\Windows\LockApp.exe", 500);
        assert_eq!(day.total(), 15);
        assert_eq!(day.top(1), [(r"C:\a\Code.exe".to_string(), 10)]);
        day.add("2026-12-30", "/usr/bin/gimp", 5);
        assert_eq!(day.top(9), [("/usr/bin/gimp".to_string(), 5)]);
    }
}
