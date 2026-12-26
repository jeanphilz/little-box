//! Text expander: an abbreviation typed anywhere becomes a longer text.
//!
//! `Expander` follows what is typed, key after key, and says when to replace
//! what; the platform layer erases and types. The few characters it remembers
//! stay in memory and are forgotten as soon as the word is left.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

pub const MAX_SNIPPETS: usize = 500;
pub const MAX_ABBREVIATION: usize = 32;
pub const MAX_TEXT: usize = 10_000;

/// little-box ignores its own windows, except its try-out field: the settings
/// page raises this flag while that field has the focus.
pub static TRYING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snippet {
    pub abbreviation: String,
    /// Name shown in the lists; may be empty.
    pub label: String,
    /// What is typed, with its placeholders (see `expand`).
    pub text: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    /// As soon as the last character is typed.
    #[default]
    Instant,
    /// After a space, Tab, Enter or a punctuation mark.
    Delimiter,
    /// Never by itself: the text is offered next to the caret, Tab or Enter takes
    /// it. Only where a key can be held back (Windows).
    Suggest,
}

/// Capitals of the abbreviation, given to the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    AsWritten,
    /// "Btw": the first letter.
    Capital,
    /// "BTW": all of them.
    Upper,
}

/// An abbreviation has just been completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    /// Position in the list given to `set`.
    pub index: usize,
    /// Characters already on screen to erase. The one that completed the
    /// abbreviation is not counted: the platform swallows it when it can.
    pub erase: usize,
    pub case: Case,
    /// Character to type again after the text.
    pub delimiter: Option<char>,
}

#[derive(Debug, Default)]
pub struct Expander {
    /// Abbreviations with their position, the longest first.
    known: Vec<(Vec<char>, usize)>,
    trigger: Trigger,
    follow_case: bool,
    typed: Vec<char>,
}

fn is_delimiter(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')' | '"')
}

/// Capitals of what was typed, or `None` if it is not that abbreviation.
fn compare(typed: &[char], wanted: &[char], follow_case: bool) -> Option<Case> {
    if typed == wanted {
        return Some(Case::AsWritten);
    }
    let same_letters = typed
        .iter()
        .zip(wanted)
        .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()));
    // An abbreviation that has its own capitals must be typed as it is.
    if !follow_case || !same_letters || wanted.iter().any(|c| c.is_uppercase()) {
        return None;
    }
    let letters: Vec<char> = typed
        .iter()
        .copied()
        .filter(|c| c.is_alphabetic())
        .collect();
    let (first, rest) = letters.split_first()?;
    if first.is_uppercase() && rest.iter().all(|c| !c.is_uppercase()) {
        Some(Case::Capital)
    } else if letters.iter().all(|c| c.is_uppercase()) {
        Some(Case::Upper)
    } else {
        None
    }
}

impl Expander {
    pub fn set(&mut self, snippets: &[Snippet], trigger: Trigger, follow_case: bool) {
        self.known = snippets
            .iter()
            .enumerate()
            .filter(|(_, snippet)| !snippet.abbreviation.is_empty())
            .map(|(index, snippet)| (snippet.abbreviation.chars().collect(), index))
            .collect();
        self.known
            .sort_by_key(|(abbreviation, _)| std::cmp::Reverse(abbreviation.len()));
        self.trigger = trigger;
        self.follow_case = follow_case;
        self.typed.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// The caret has moved, or another window is active: start over.
    pub fn reset(&mut self) {
        self.typed.clear();
    }

    pub fn backspace(&mut self) {
        self.typed.pop();
    }

    /// The accents module has replaced the last letter.
    pub fn replace_last(&mut self, ch: char) {
        self.typed.pop();
        self.typed.push(ch);
    }

    /// A character is about to be written.
    pub fn typed(&mut self, ch: char) -> Option<Hit> {
        if ch.is_control() && !matches!(ch, '\n' | '\t') {
            self.reset();
            return None;
        }
        if self.trigger == Trigger::Suggest {
            self.push(ch);
            // What was typed is kept: a longer abbreviation may follow.
            let found = self.find().map(|(index, length, case)| Hit {
                index,
                erase: length,
                case,
                delimiter: None,
            });
            if matches!(ch, '\n' | '\t') {
                self.reset();
            }
            return found;
        }
        let hit = match self.trigger {
            Trigger::Instant => {
                self.push(ch);
                self.find().map(|(index, length, case)| Hit {
                    index,
                    erase: length - 1,
                    case,
                    delimiter: None,
                })
            }
            Trigger::Delimiter if is_delimiter(ch) => {
                let found = self.find().map(|(index, length, case)| Hit {
                    index,
                    erase: length,
                    case,
                    delimiter: Some(ch),
                });
                self.push(ch);
                found
            }
            Trigger::Delimiter | Trigger::Suggest => {
                self.push(ch);
                None
            }
        };
        if hit.is_some() || matches!(ch, '\n' | '\t') {
            self.reset();
        }
        hit
    }

    fn push(&mut self, ch: char) {
        // One more than the longest: the character before decides the word start.
        if self.typed.len() > MAX_ABBREVIATION {
            self.typed.remove(0);
        }
        self.typed.push(ch);
    }

    /// Abbreviation at the end of what was typed: position, length, capitals.
    fn find(&self) -> Option<(usize, usize, Case)> {
        self.known.iter().find_map(|(wanted, index)| {
            let start = self.typed.len().checked_sub(wanted.len())?;
            // "btw" must not fire at the end of another word.
            let inside_a_word =
                wanted[0].is_alphanumeric() && start > 0 && self.typed[start - 1].is_alphanumeric();
            if inside_a_word {
                return None;
            }
            let case = compare(&self.typed[start..], wanted, self.follow_case)?;
            Some((*index, wanted.len(), case))
        })
    }
}

/// Local date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year as i32, month, day)
}

impl Now {
    fn plus_days(self, days: i64) -> Self {
        let (year, month, day) =
            civil_from_days(days_from_civil(self.year, self.month, self.day) + days);
        Self {
            year,
            month,
            day,
            ..self
        }
    }

    /// `YYYY YY MM DD HH mm ss`; everything else is kept as it is.
    fn format(self, pattern: &str) -> String {
        let mut out = String::new();
        let mut rest = pattern;
        while let Some(first) = rest.chars().next() {
            let (token, value) = if rest.starts_with("YYYY") {
                ("YYYY", format!("{:04}", self.year))
            } else if rest.starts_with("YY") {
                ("YY", format!("{:02}", self.year.rem_euclid(100)))
            } else if rest.starts_with("MM") {
                ("MM", format!("{:02}", self.month))
            } else if rest.starts_with("DD") {
                ("DD", format!("{:02}", self.day))
            } else if rest.starts_with("HH") {
                ("HH", format!("{:02}", self.hour))
            } else if rest.starts_with("mm") {
                ("mm", format!("{:02}", self.minute))
            } else if rest.starts_with("ss") {
                ("ss", format!("{:02}", self.second))
            } else {
                out.push(first);
                rest = &rest[first.len_utf8()..];
                continue;
            };
            out.push_str(&value);
            rest = &rest[token.len()..];
        }
        out
    }
}

static DAY_FIRST: AtomicBool = AtomicBool::new(false);

/// Interface language, for `{date}` without a pattern.
pub fn set_language(language: &str) {
    DAY_FIRST.store(date_pattern(language).starts_with("DD"), Ordering::Relaxed);
}

pub fn current_date_pattern() -> &'static str {
    date_pattern(if DAY_FIRST.load(Ordering::Relaxed) {
        "fr"
    } else {
        "en"
    })
}

/// Usual way to write a date in an interface language.
pub fn date_pattern(language: &str) -> &'static str {
    match language {
        "fr" | "es" | "pt" | "ar" => "DD/MM/YYYY",
        _ => "YYYY-MM-DD",
    }
}

/// Text ready to be typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expanded {
    pub text: String,
    /// Moves to the left once typed, to reach `{cursor}`.
    pub left: usize,
    pub has_cursor: bool,
}

/// Does this text need the clipboard?
pub fn wants_clipboard(text: &str) -> bool {
    text.contains("{clipboard}")
}

/// `date`, `date+7`, `date-1:DD/MM`, `time`, `time:HH:mm`.
fn moment(name: &str, now: Now, date_pattern: &str) -> Option<String> {
    let (head, pattern) = match name.split_once(':') {
        Some((head, pattern)) => (head, Some(pattern)),
        None => (name, None),
    };
    if head == "time" {
        return Some(now.format(pattern.unwrap_or("HH:mm")));
    }
    let shift = head.strip_prefix("date")?;
    let days: i64 = if shift.is_empty() {
        0
    } else if shift.starts_with(['+', '-']) {
        shift
            .parse()
            .ok()
            .filter(|days: &i64| days.abs() < 40_000)?
    } else {
        return None;
    };
    Some(now.plus_days(days).format(pattern.unwrap_or(date_pattern)))
}

/// Replaces the placeholders: `{date}`, `{date+7}`, `{date:DD/MM}`, `{time}`,
/// `{clipboard}` and `{cursor}`. An unknown one is left as it is.
pub fn expand(
    text: &str,
    case: Case,
    now: Now,
    date_pattern: &str,
    clipboard: Option<&str>,
) -> Expanded {
    let mut out = String::with_capacity(text.len());
    let mut cursor = None;
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(close) = rest.find('}') else { break };
        let name = &rest[1..close];
        let value = match name {
            "cursor" => {
                cursor.get_or_insert(out.len());
                Some(String::new())
            }
            "clipboard" => Some(clipboard.unwrap_or_default().to_string()),
            _ => moment(name, now, date_pattern),
        };
        if let Some(value) = value {
            out.push_str(&value);
            rest = &rest[close + 1..];
        } else {
            // Only the brace: another placeholder may follow inside.
            out.push('{');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);

    // A line break is a single character everywhere.
    let before = cursor.map(|at| tidy(&out[..at]));
    let after = cursor.map(|at| tidy(&out[at..]));
    let text = match (&before, &after) {
        (Some(before), Some(after)) => format!("{before}{after}"),
        _ => tidy(&out),
    };
    Expanded {
        text: match case {
            Case::AsWritten => text,
            Case::Upper => text.to_uppercase(),
            Case::Capital => capitalized(&text),
        },
        left: after.map_or(0, |after| after.chars().count()),
        has_cursor: cursor.is_some(),
    }
}

/// Longest text shown when an abbreviation is offered.
const MAX_GLIMPSE: usize = 44;

/// One short line that says what an abbreviation would write. The clipboard is
/// not read for it.
pub fn glimpse(text: &str, case: Case, now: Now, date_pattern: &str) -> String {
    let text = expand(text, case, now, date_pattern, Some(ELLIPSIS)).text;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_GLIMPSE {
        return line;
    }
    let short: String = line.chars().take(MAX_GLIMPSE - 1).collect();
    format!("{}{ELLIPSIS}", short.trim_end())
}

const ELLIPSIS: &str = "…";

fn tidy(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Usable snippets: an abbreviation without spaces, unique, and a text.
pub fn clean(list: &[Snippet]) -> Vec<Snippet> {
    let mut kept: Vec<Snippet> = Vec::new();
    for snippet in list {
        let abbreviation: String = snippet
            .abbreviation
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control())
            .take(MAX_ABBREVIATION)
            .collect();
        let text: String = snippet.text.chars().take(MAX_TEXT).collect();
        let known = kept.iter().any(|other| other.abbreviation == abbreviation);
        if abbreviation.is_empty() || text.is_empty() || known || kept.len() >= MAX_SNIPPETS {
            continue;
        }
        kept.push(Snippet {
            abbreviation,
            label: snippet.label.trim().chars().take(80).collect(),
            text,
        });
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(abbreviations: &[&str]) -> Vec<Snippet> {
        abbreviations
            .iter()
            .map(|abbreviation| Snippet {
                abbreviation: (*abbreviation).into(),
                text: "text".into(),
                ..Default::default()
            })
            .collect()
    }

    fn expander(abbreviations: &[&str], trigger: Trigger) -> Expander {
        let mut expander = Expander::default();
        expander.set(&list(abbreviations), trigger, true);
        expander
    }

    fn type_in(expander: &mut Expander, text: &str) -> Vec<Hit> {
        text.chars().filter_map(|ch| expander.typed(ch)).collect()
    }

    const NOW: Now = Now {
        year: 2026,
        month: 12,
        day: 28,
        hour: 9,
        minute: 5,
        second: 7,
    };

    fn plain(text: &str) -> Expanded {
        expand(text, Case::AsWritten, NOW, "DD/MM/YYYY", Some("copied"))
    }

    #[test]
    fn instant_fires_on_the_last_character() {
        let mut expander = expander(&[";adr"], Trigger::Instant);
        let hits = type_in(&mut expander, "hello ;adr");
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].index, hits[0].erase), (0, 3));
        assert_eq!(hits[0].delimiter, None);
        // Nothing is left over from the previous word.
        assert!(type_in(&mut expander, "adr").is_empty());
    }

    #[test]
    fn a_delimiter_is_required_when_asked() {
        let mut expander = expander(&["btw"], Trigger::Delimiter);
        assert!(type_in(&mut expander, "btw").is_empty());
        let hits = type_in(&mut expander, " ");
        assert_eq!((hits[0].erase, hits[0].delimiter), (3, Some(' ')));
        assert!(type_in(&mut expander, "btwice ").is_empty());
        assert_eq!(type_in(&mut expander, "btw\n")[0].delimiter, Some('\n'));
    }

    #[test]
    fn a_suggestion_follows_what_is_typed() {
        let mut expander = expander(&["st", "stp"], Trigger::Suggest);
        assert!(type_in(&mut expander, "s").is_empty());
        // The whole abbreviation is on screen when the offer is taken.
        let first = type_in(&mut expander, "t");
        assert_eq!((first[0].index, first[0].erase), (0, 2));
        let longer = type_in(&mut expander, "p");
        assert_eq!((longer[0].index, longer[0].erase), (1, 3));
        assert_eq!(longer[0].delimiter, None);
        assert!(type_in(&mut expander, "x").is_empty());
        expander.backspace();
        expander.backspace();
        assert_eq!(type_in(&mut expander, "p").len(), 1);
        assert!(type_in(&mut expander, " post").is_empty());
    }

    #[test]
    fn a_glimpse_is_one_short_line() {
        let short = |text: &str| glimpse(text, Case::AsWritten, NOW, "DD/MM/YYYY");
        assert_eq!(
            short("Best regards,\n  First {cursor}Last"),
            "Best regards, First Last"
        );
        assert_eq!(short("[]({clipboard})"), "[](…)");
        let long = short(&"été ".repeat(40));
        assert!(long.chars().count() <= MAX_GLIMPSE && long.ends_with('…'));
    }

    #[test]
    fn a_word_does_not_fire_inside_another() {
        for trigger in [Trigger::Instant, Trigger::Delimiter] {
            assert!(type_in(&mut expander(&["br"], trigger), "zebr ").is_empty());
        }
        // An abbreviation that starts with a sign can follow a letter.
        assert_eq!(
            type_in(&mut expander(&[";a"], Trigger::Instant), "x;a").len(),
            1
        );
    }

    #[test]
    fn the_longest_abbreviation_wins() {
        let mut expander = expander(&["dr", "adr"], Trigger::Delimiter);
        assert_eq!(type_in(&mut expander, "adr ")[0].index, 1);
    }

    #[test]
    fn corrections_and_moves_are_followed() {
        let mut expander = expander(&[";ab"], Trigger::Instant);
        type_in(&mut expander, ";ax");
        expander.backspace();
        assert_eq!(type_in(&mut expander, "b").len(), 1);
        type_in(&mut expander, ";a");
        expander.reset();
        assert!(type_in(&mut expander, "b").is_empty());
        type_in(&mut expander, ";e");
        expander.replace_last('a');
        assert_eq!(type_in(&mut expander, "b").len(), 1);
    }

    #[test]
    fn capitals_are_followed() {
        let case = |typed: &str| {
            type_in(&mut expander(&["btw"], Trigger::Delimiter), typed)
                .first()
                .map(|hit| hit.case)
        };
        assert_eq!(case("btw "), Some(Case::AsWritten));
        assert_eq!(case("Btw "), Some(Case::Capital));
        assert_eq!(case("BTW "), Some(Case::Upper));
        assert_eq!(case("bTw "), None);
        let mut strict = Expander::default();
        strict.set(&list(&["btw"]), Trigger::Delimiter, false);
        assert!(type_in(&mut strict, "Btw ").is_empty());
        let mixed = &mut expander(&["iOS"], Trigger::Delimiter);
        assert!(type_in(mixed, "ios ").is_empty());
    }

    #[test]
    fn placeholders_are_replaced() {
        assert_eq!(plain("{date}").text, "28/12/2026");
        assert_eq!(plain("{date+7}").text, "04/01/2027");
        assert_eq!(plain("{date-28:YYYY-MM-DD}").text, "2026-11-30");
        assert_eq!(plain("{time} / {time:HH:mm:ss}").text, "09:05 / 09:05:07");
        assert_eq!(plain("<{clipboard}>").text, "<copied>");
        assert_eq!(plain("{nope} {date+x} {").text, "{nope} {date+x} {");
        assert_eq!(plain("{ {time}").text, "{ 09:05");
    }

    #[test]
    fn the_caret_goes_back_to_its_place() {
        let expanded = plain("<b>{cursor}</b>\r\n!");
        assert_eq!(expanded.text, "<b></b>\n!");
        assert_eq!((expanded.left, expanded.has_cursor), (6, true));
        assert_eq!(plain("abc").left, 0);
    }

    #[test]
    fn dates_go_through_leap_years() {
        for days in [-800_000, -1, 0, 59, 11_016, 20_000, 800_000] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
        let leap = Now {
            year: 2028,
            month: 2,
            day: 28,
            ..NOW
        };
        assert_eq!(leap.plus_days(1).format("DD/MM"), "29/02");
    }

    #[test]
    fn capitals_reach_the_text() {
        let text = |case| expand("été à venir", case, NOW, "", None).text;
        assert_eq!(text(Case::Capital), "Été à venir");
        assert_eq!(text(Case::Upper), "ÉTÉ À VENIR");
    }

    #[test]
    fn the_list_is_cleaned() {
        let mut dirty = list(&[" ;a b ", ";ab", "", "ok"]);
        dirty[3].text.clear();
        let kept = clean(&dirty);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].abbreviation, ";ab");
    }
}
