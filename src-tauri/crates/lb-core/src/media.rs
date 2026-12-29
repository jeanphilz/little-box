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
    pub album: String,
    pub playing: bool,
    pub previous: bool,
    pub next: bool,
    /// Play and pause work.
    pub toggle: bool,
    pub seek: bool,
    /// `None`: the program does not let it be changed.
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    /// Milliseconds. A duration of 0: unknown, or a live stream.
    pub position: u64,
    pub duration: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    /// What the button gives next.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Previous,
    Toggle,
    Play,
    Pause,
    Next,
    Shuffle,
    Repeat,
}

impl Command {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "previous" => Some(Self::Previous),
            "toggle" => Some(Self::Toggle),
            "play" => Some(Self::Play),
            "pause" => Some(Self::Pause),
            "next" => Some(Self::Next),
            "shuffle" => Some(Self::Shuffle),
            "repeat" => Some(Self::Repeat),
            _ => None,
        }
    }
}

/// The sound of a notification: a web page that plays one is said to play music,
/// under its own title. A duration of 0 is an unknown one.
pub fn is_sound(duration: u64) -> bool {
    (1..8_000).contains(&duration)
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

/// Whether this program, by the name of its file without extension, is the one
/// that plays.
pub fn same_program(program: &str, source: &str, app: &str) -> bool {
    let (program, source, app) = (fold(program), fold(source), fold(app));
    !program.is_empty()
        && (source.trim_end_matches(".exe") == program
            || app.replace(' ', "") == program
            || app.split_whitespace().any(|word| word == program))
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
    match (same_program(program, source, app), shows) {
        (true, true) => 2,
        (true, false) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_is_not_music() {
        assert!(is_sound(92) && is_sound(3_000));
        assert!(!is_sound(0) && !is_sound(61_000));
    }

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
    fn the_program_that_plays_is_recognised() {
        assert!(same_program(
            "Spotify",
            "SpotifyAB.SpotifyMusic_x!Spotify",
            "Spotify"
        ));
        assert!(same_program(
            "AppleMusic",
            "AppleInc.AppleMusicWin_x!App",
            "Apple Music"
        ));
        assert!(same_program("chrome", "Chrome", "Google Chrome"));
        assert!(!same_program("music", "Spotify.exe", "Spotify"));
        assert!(!same_program("", "", ""));
    }

    #[test]
    fn repeat_goes_round() {
        assert_eq!(Repeat::Off.next().next().next(), Repeat::Off);
    }

    #[test]
    fn only_known_commands_are_sent() {
        assert_eq!(Command::parse("toggle"), Some(Command::Toggle));
        assert_eq!(Command::parse("stop"), None);
    }
}
