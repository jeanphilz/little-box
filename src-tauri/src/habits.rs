//! What is opened from the launcher, to rank it first. A small local file, that
//! the settings can switch off and erase.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use lb_core::search;

const MAX_KNOWN: usize = 400;

/// Times opened, and last time (seconds since 1970).
type Uses = HashMap<String, (u32, u64)>;

#[derive(Default)]
pub struct Habits {
    file: PathBuf,
    uses: Mutex<Uses>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .unwrap_or_default()
}

impl Habits {
    pub fn load(folder: &Path) -> Self {
        let file = folder.join("launcher-habits.json");
        let uses = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file,
            uses: Mutex::new(uses),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Uses> {
        self.uses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn record(&self, path: &str) {
        let mut uses = self.lock();
        let known = uses.entry(path.to_string()).or_default();
        *known = (known.0.saturating_add(1), now());
        if uses.len() > MAX_KNOWN
            && let Some(oldest) = uses
                .iter()
                .min_by_key(|(_, (_, last))| *last)
                .map(|(path, _)| path.clone())
        {
            uses.remove(&oldest);
        }
        if let Ok(bytes) = serde_json::to_vec(&*uses) {
            let _ = std::fs::write(&self.file, bytes);
        }
    }

    /// Bonus by path, for one search.
    pub fn bonus(&self) -> HashMap<String, i32> {
        let now = now();
        self.lock()
            .iter()
            .map(|(path, &(count, last))| {
                (path.clone(), search::habit(count, now.saturating_sub(last)))
            })
            .collect()
    }

    /// Most used paths, best first.
    pub fn favourites(&self, limit: usize) -> Vec<String> {
        let mut list: Vec<(i32, String)> = self
            .bonus()
            .into_iter()
            .map(|(path, bonus)| (bonus, path))
            .collect();
        list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        list.into_iter().take(limit).map(|(_, path)| path).collect()
    }

    pub fn forget(&self) {
        self.lock().clear();
        let _ = std::fs::remove_file(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn habits_are_kept_ranked_and_forgotten() {
        let folder = std::env::temp_dir().join(format!("lb-habits-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let habits = Habits::load(&folder);
        for path in ["a", "b", "b"] {
            habits.record(path);
        }
        let again = Habits::load(&folder);
        assert_eq!(again.favourites(5), ["b", "a"]);
        assert!(again.bonus()["b"] > again.bonus()["a"]);
        again.forget();
        assert!(Habits::load(&folder).favourites(5).is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
