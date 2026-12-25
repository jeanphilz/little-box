//! Music or video being played, as the launcher shows it.

use serde::Serialize;

use crate::search::fold;

/// What a program plays, or has paused.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    /// Identifier of the program for the system, to send it the commands.
    pub source: String,
    /// Entry of the launcher that has its icon.
    pub icon: Option<String>,
    /// Name of the program.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub previous: bool,
    pub next: bool,
    /// Play and pause work.
    pub toggle: bool,
    pub seek: bool,
    /// Milliseconds. A duration of 0: unknown, or a live stream.
    pub position: u64,
    pub duration: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

impl Command {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "previous" => Some(Self::Previous),
            "toggle" => Some(Self::Toggle),
            "next" => Some(Self::Next),
            _ => None,
        }
    }
}

/// Where the playback is now: programs only tell their position now and then.
/// `since`: milliseconds elapsed since they did.
pub fn position_now(told: u64, since: u64, playing: bool, duration: u64) -> u64 {
    let now = if playing {
        told.saturating_add(since)
    } else {
        told
    };
    now.min(duration)
}

/// How likely a window is the one that plays this title; 0: another program.
/// `program`: name of its file without extension, empty if it is not known.
pub fn window_rank(window: &str, program: &str, source: &str, app: &str, title: &str) -> u8 {
    let (window, title) = (fold(window), fold(title));
    // The browser names its window after the tab in front.
    let shows = title.chars().count() > 3 && window.contains(&title);
    if program.is_empty() {
        return u8::from(shows);
    }
    let program = fold(program);
    let source = fold(source);
    let same = source.trim_end_matches(".exe") == program
        || fold(app).split_whitespace().any(|word| word == program);
    match (same, shows) {
        (true, true) => 2,
        (true, false) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_of_the_player_is_recognised() {
        let rank =
            |window, program| window_rank(window, program, "MSEdge", "Microsoft Edge", "Une vidéo");
        assert_eq!(rank("(2) Une vidéo - YouTube", "msedge"), 2);
        assert_eq!(rank("Courrier", "msedge"), 1);
        assert_eq!(rank("Une vidéo.txt", "notepad"), 0);
        assert_eq!(rank("Une vidéo", ""), 1);
        assert_eq!(
            window_rank("Accueil", "chrome", "Chrome", "Google Chrome", ""),
            1
        );
        assert_eq!(window_rank("x", "vlc", "vlc.exe", "vlc", ""), 1);
    }

    #[test]
    fn the_position_moves_only_while_playing_and_stops_at_the_end() {
        assert_eq!(position_now(1000, 500, true, 10_000), 1500);
        assert_eq!(position_now(1000, 500, false, 10_000), 1000);
        assert_eq!(position_now(9900, 500, true, 10_000), 10_000);
        // Length unknown: no position either.
        assert_eq!(position_now(9900, 500, true, 0), 0);
    }

    #[test]
    fn only_known_commands_are_sent() {
        assert_eq!(Command::parse("toggle"), Some(Command::Toggle));
        assert_eq!(Command::parse("stop"), None);
    }
}
