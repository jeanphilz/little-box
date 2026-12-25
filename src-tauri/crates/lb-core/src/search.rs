//! Ranking of the launcher results.
//!
//! Names and words are compared once folded: lowercase, without accents. A word
//! can match, from best to worst: the start of the name, the start of a word,
//! the initials ("vsc" for Visual Studio Code), anywhere, or with one typing
//! mistake. The last two families only apply to short lists (`Reach::Close`).

/// How far a match may be from what was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The words must be in the name: for the files, which are many.
    Exact,
    /// Initials and one typing mistake are accepted: for the applications.
    Close,
}

/// Letter without its accent, for the Latin alphabets.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'ğ' | 'ĝ' | 'ģ' => "g",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'ł' | 'ľ' | 'ĺ' | 'ļ' => "l",
        'ñ' | 'ń' | 'ň' | 'ņ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'ŕ' | 'ř' => "r",
        'ś' | 'š' | 'ş' | 'ș' | 'ŝ' => "s",
        'ť' | 'ţ' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ž' | 'ż' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        // Combining accents: file names from macOS carry them apart.
        '\u{300}'..='\u{36f}' => "",
        _ => return None,
    })
}

/// Lowercase, without accents.
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match plain(c) {
            Some(letters) => folded.push_str(letters),
            None => folded.push(c),
        }
    }
    folded
}

/// Words of a search, folded.
pub fn terms(query: &str) -> Vec<String> {
    fold(query).split_whitespace().map(String::from).collect()
}

const START: i32 = 100;
const WORD: i32 = 60;
const INITIALS: i32 = 55;
const INSIDE: i32 = 20;
const MISTAKE: i32 = 10;

fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// `term` spells the first letters of consecutive words.
fn is_initials(name: &str, term: &str) -> bool {
    if term.chars().count() < 2 {
        return false;
    }
    let initials: String = words(name).filter_map(|word| word.chars().next()).collect();
    initials.contains(term)
}

/// One letter missing, added, replaced, or two letters swapped, compared with
/// the start of `word`: the end may still be to type.
fn has_one_mistake(word: &str, term: &str) -> bool {
    let word: Vec<char> = word.chars().collect();
    let term: Vec<char> = term.chars().collect();
    if term.len() < 4 || word.len() + 1 < term.len() {
        return false;
    }
    let same = word.iter().zip(&term).take_while(|(a, b)| a == b).count();
    // The first letter is almost never the wrong one.
    if same == 0 {
        return false;
    }
    let starts =
        |from: usize, rest: &[char]| word.get(from..).is_some_and(|left| left.starts_with(rest));
    let rest = &term[same..];
    let swapped = rest.len() >= 2
        && word.get(same) == Some(&rest[1])
        && word.get(same + 1) == Some(&rest[0])
        && starts(same + 2, &rest[2..]);
    rest.is_empty()
        || starts(same + 1, rest)
        || starts(same + 1, &rest[1..])
        || starts(same, &rest[1..])
        || swapped
}

/// Score of one word of the search, or `None` if it does not match.
fn score_term(name: &str, term: &str, reach: Reach) -> Option<i32> {
    let mut best = None;
    for (at, _) in name.match_indices(term) {
        if at == 0 {
            return Some(START);
        }
        let word_start = name[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        if word_start {
            return Some(WORD);
        }
        best = Some(INSIDE);
    }
    if reach == Reach::Exact {
        return best;
    }
    if is_initials(name, term) {
        return Some(INITIALS);
    }
    best.or_else(|| {
        words(name)
            .any(|word| has_one_mistake(word, term))
            .then_some(MISTAKE)
    })
}

/// The higher the score, the better the result. `None` if one of the search
/// words is missing. `name` and the words are folded.
pub fn score(name: &str, terms: &[String], reach: Reach) -> Option<i32> {
    let mut total = 0;
    for term in terms {
        total += score_term(name, term, reach)?;
    }
    Some(rank(name, total))
}

/// Same, for a file: once one word is in the name, the others may be in the
/// names of its folders ("invoice 2024" finds `2024/invoice.pdf`).
pub fn score_file(name: &str, path: &str, terms: &[String]) -> Option<i32> {
    let mut total = 0;
    let mut missing = Vec::new();
    for term in terms {
        match score_term(name, term, Reach::Exact) {
            Some(found) => total += found,
            None => missing.push(term),
        }
    }
    if missing.len() == terms.len() {
        return None;
    }
    if !missing.is_empty() {
        let path = fold(path);
        if !missing.iter().all(|term| path.contains(term.as_str())) {
            return None;
        }
        total += missing.len() as i32 * MISTAKE;
    }
    Some(rank(name, total))
}

/// On a tie, the shortest name is the most relevant.
fn rank(name: &str, total: i32) -> i32 {
    total * 10 - name.chars().count().min(200) as i32
}

const DAY: u64 = 24 * 60 * 60;

/// Bonus of an item already opened `count` times, the last one `age` seconds
/// ago. Stays below the gap between a match at the start and one inside.
pub fn habit(count: u32, age: u64) -> i32 {
    let recent = match age {
        0..DAY => 200,
        _ if age < 7 * DAY => 120,
        _ if age < 30 * DAY => 50,
        _ => 0,
    };
    recent + count.min(20) as i32 * 20
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(name: &str, query: &str) -> Option<i32> {
        score(&fold(name), &terms(query), Reach::Close)
    }

    #[test]
    fn better_matches_rank_higher() {
        let start = close("Notepad", "Note").unwrap();
        let word = close("My notes", "Note").unwrap();
        let inside = close("Keynote", "Note").unwrap();
        assert!(start > word && word > inside);
        assert_eq!(close("Paint", "Note"), None);
    }

    #[test]
    fn every_term_is_required() {
        assert!(close("annual report 2026.pdf", "report 2026").is_some());
        assert!(close("report.pdf", "report 2026").is_none());
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        assert_eq!(fold("Éditeur d'Œuvres"), "editeur d'oeuvres");
        assert!(close("Paramètres", "parametres").is_some());
        assert!(close("Parametres", "paramètres").is_some());
        // Accent written apart, as macOS does.
        assert!(close("re\u{301}sume\u{301}.pdf", "résumé").is_some());
    }

    #[test]
    fn initials_and_mistakes_find_applications_only() {
        assert!(close("Visual Studio Code", "vsc").is_some());
        for typed in ["chorme", "chrme", "chroome", "chrime"] {
            assert!(close("Google Chrome", typed).is_some(), "{typed}");
        }
        assert!(close("Google Chrome", "paint").is_none());
        assert!(close("Google Chrome", "xhrome").is_none());
        let files = |query| score("visual studio code", &terms(query), Reach::Exact);
        assert_eq!(files("vsc"), None);
        assert_eq!(files("visaul"), None);
    }

    #[test]
    fn a_folder_name_completes_a_file_name() {
        let find = |query| {
            score_file(
                "invoice.pdf",
                r"C:\Docs\Été 2024\invoice.pdf",
                &terms(query),
            )
        };
        let both = score_file("invoice 2024.pdf", "", &terms("invoice 2024"));
        assert!(both.unwrap() > find("invoice 2024").unwrap());
        assert!(find("invoice ete").is_some());
        assert_eq!(find("2024"), None);
        assert_eq!(find("invoice 2025"), None);
    }

    #[test]
    fn habits_help_without_hiding_a_better_match() {
        assert!(habit(5, 60) > habit(1, 60));
        assert!(habit(5, 60) > habit(5, 40 * DAY));
        let inside = close("Keynote", "note").unwrap() + habit(1000, 0);
        assert!(inside < close("Notepad", "note").unwrap());
    }
}
