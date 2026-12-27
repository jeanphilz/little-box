//! Lyrics of what is being played: the timed text of LRC files, and the
//! addresses of the service that has them (LRCLIB).

use serde::{Deserialize, Serialize};

use crate::search::fold;
use crate::websearch::encode;

pub const SERVICE: &str = "https://lrclib.net";
/// Same recording: the services round the lengths, and videos add a silence.
const SAME_LENGTH: f64 = 6.0;
const MAX_LINES: usize = 1000;
const MAX_LINE: usize = 300;

/// One line and when it starts, in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub at: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Lyrics {
    /// The lines say when they start.
    pub timed: bool,
    pub lines: Vec<Line>,
}

/// Answer of the service for one recording.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Record {
    pub artist_name: Option<String>,
    pub duration: Option<f64>,
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

/// "03:07.52" as milliseconds.
fn stamp(text: &str) -> Option<u64> {
    let (minutes, seconds) = text.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let seconds: f64 = seconds.trim().replace(':', ".").parse().ok()?;
    (0.0..60.0)
        .contains(&seconds)
        .then(|| minutes.min(600) * 60_000 + (seconds * 1000.0).round() as u64)
}

fn line(text: &str) -> String {
    text.trim().chars().take(MAX_LINE).collect()
}

/// Lines of an LRC file, in order. A line can have several times.
pub fn parse_timed(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for row in text.lines() {
        let mut rest = row.trim_start();
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            // Others give the title, the author…
            let Some(at) = stamp(tag) else { break };
            times.push(at);
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|at| Line {
            at,
            text: line(rest),
        }));
        if lines.len() >= MAX_LINES {
            break;
        }
    }
    lines.sort_by_key(|line| line.at);
    lines
}

impl Record {
    pub fn lyrics(&self) -> Option<Lyrics> {
        let lines = parse_timed(self.synced_lyrics.as_deref().unwrap_or_default());
        if lines.iter().any(|line| !line.text.is_empty()) {
            return Some(Lyrics { timed: true, lines });
        }
        let plain = self.plain_lyrics.as_deref()?.trim();
        let lines: Vec<_> = plain
            .lines()
            .take(MAX_LINES)
            .map(|text| Line {
                at: 0,
                text: line(text),
            })
            .collect();
        (!plain.is_empty()).then_some(Lyrics {
            timed: false,
            lines,
        })
    }
}

/// Name of the artist alone. Whatever the player, more can follow it: the album
/// ("Artist — Album"), or the kind of channel ("Artist - Topic").
fn lone_artist(artist: &str) -> &str {
    // Between spaces: "Jay-Z" and "AC/DC" are whole names.
    const SEPARATORS: [&str; 8] = [" - ", " – ", " — ", " ― ", " • ", " · ", " | ", " ∙ "];
    let artist = artist.trim();
    let end = SEPARATORS
        .iter()
        .filter_map(|separator| artist.find(separator))
        .filter(|at| !artist[..*at].trim().is_empty())
        .min()
        .unwrap_or(artist.len());
    artist[..end].trim_end_matches("VEVO").trim()
}

/// Title and artist as the service knows them. A video says "Artist - Title
/// (Official Video)", with the name of the channel as the artist.
pub fn tidy(title: &str, artist: &str) -> (String, String) {
    const NOISE: [&str; 10] = [
        "official",
        "officiel",
        "video",
        "clip",
        "audio",
        "lyric",
        "paroles",
        "visualizer",
        "remaster",
        "hd",
    ];
    let mut clean = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(end) = rest[open..].find(close).map(|end| open + end + 1) else {
            break;
        };
        let inside = fold(&rest[open..end]);
        let kept = if NOISE.iter().any(|word| inside.contains(word)) {
            open
        } else {
            end
        };
        clean.push_str(&rest[..kept]);
        rest = &rest[end..];
    }
    clean.push_str(rest);
    let artist = lone_artist(artist);
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    match clean.split_once(" - ") {
        // The channel is the artist, or says nothing of them.
        Some((before, after))
            if !after.trim().is_empty()
                && (artist.is_empty()
                    || fold(before).replace(' ', "") == fold(artist).replace(' ', "")) =>
        {
            (words(after), words(before))
        }
        _ => (words(&clean), words(artist)),
    }
}

/// Address that lists the recordings of this title.
pub fn address(title: &str, artist: &str) -> String {
    let mut address = format!("{SERVICE}/api/search?track_name={}", encode(title));
    if !artist.is_empty() {
        address.push_str("&artist_name=");
        address.push_str(&encode(artist));
    }
    address
}

/// The recording that is being played, timed if possible. `duration`:
/// milliseconds, 0 if it is not known.
pub fn choose(records: &[Record], artist: &str, duration: u64) -> Option<Lyrics> {
    let wanted = duration as f64 / 1000.0;
    let away = |record: &Record| match record.duration {
        Some(length) if duration > 0 => (length - wanted).abs(),
        _ => 0.0,
    };
    let same = |record: &Record| {
        let name = fold(record.artist_name.as_deref().unwrap_or_default());
        let artist = fold(artist);
        artist.is_empty() || name.contains(&artist) || (!name.is_empty() && artist.contains(&name))
    };
    let mut found: Vec<_> = records
        .iter()
        .filter(|record| !record.instrumental && same(record))
        .filter_map(|record| Some((record.lyrics()?, away(record))))
        .collect();
    // The times of another recording would be wrong: only its text is used.
    for (lyrics, away) in &mut found {
        lyrics.timed &= *away <= SAME_LENGTH;
    }
    found.sort_by(|(x, near), (y, far)| y.timed.cmp(&x.timed).then(near.total_cmp(far)));
    found.into_iter().next().map(|(lyrics, _)| lyrics)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_times() {
        let lines = parse_timed(
            "[ar:Someone]\n[00:12.50] First\n[01:02]Third\n[00:20.1][02:00.00]Twice\n[00:05.00]",
        );
        let at: Vec<_> = lines
            .iter()
            .map(|line| (line.at, line.text.as_str()))
            .collect();
        assert_eq!(
            at,
            [
                (5000, ""),
                (12_500, "First"),
                (20_100, "Twice"),
                (62_000, "Third"),
                (120_000, "Twice")
            ]
        );
        assert!(parse_timed("no time\n[xx:yy]nothing\n[").is_empty());
    }

    #[test]
    fn cleans_the_title_of_a_video() {
        let pair = |title, artist| tidy(title, artist);
        let is = |title: &str, artist: &str| (title.to_string(), artist.to_string());
        assert_eq!(
            pair("Les Îles - Soir (Clip officiel)", "LesÎlesVEVO"),
            is("Soir", "Les Îles")
        );
        assert_eq!(
            pair("Soir (Live) [Official Video]", "Les Îles"),
            is("Soir (Live)", "Les Îles")
        );
        assert_eq!(pair("Soir", "Les Îles - Topic"), is("Soir", "Les Îles"));
        // The album after the artist, as several players write it.
        for artist in [
            "Les Îles — Les Marées",
            "Les Îles – Les Marées - EP",
            "Les Îles • Les Marées • 2024",
            "Les Îles · Les Marées",
            " Les Îles | Les Marées ",
        ] {
            assert_eq!(pair("Soir", artist), is("Soir", "Les Îles"), "{artist}");
        }
        assert_eq!(pair("Soir", "Jay-Î"), is("Soir", "Jay-Î"));
        assert_eq!(pair("Soir", "— Les Îles"), is("Soir", "— Les Îles"));
        // A dash that belongs to the title.
        assert_eq!(
            pair("Nuit - Acte II", "Les Îles"),
            is("Nuit - Acte II", "Les Îles")
        );
        assert_eq!(pair("Soir (sans fin", "X"), is("Soir (sans fin", "X"));
    }

    #[test]
    fn chooses_the_recording_that_plays() {
        let record = |artist: &str, duration: f64, synced: &str, plain: &str| Record {
            artist_name: Some(artist.into()),
            duration: Some(duration),
            instrumental: false,
            plain_lyrics: Some(plain.into()),
            synced_lyrics: Some(synced.into()),
        };
        let records = [
            record("Les Îles", 300.0, "[00:01.00]long version", "long version"),
            record("Les Iles", 201.0, "[00:01.00]this one", "this one"),
            record("Others", 200.0, "[00:01.00]other", "other"),
        ];
        let found = choose(&records, "les îles", 200_000).unwrap();
        assert!(found.timed);
        assert_eq!(found.lines[0].text, "this one");
        // Another length: the text, without its times.
        let found = choose(&records[..1], "Les Îles", 200_000).unwrap();
        assert!(!found.timed);
        assert_eq!(choose(&records[2..], "Les Îles", 200_000), None);
    }

    #[test]
    fn the_address_only_has_the_title_and_the_artist() {
        assert_eq!(
            address("a&b", "c d"),
            "https://lrclib.net/api/search?track_name=a%26b&artist_name=c%20d"
        );
    }
}
