//! Ranking of the launcher results.

/// The higher the score, the better the result. `None` if one of the search
/// words is missing. `name` and the words are in lowercase.
pub fn score(name: &str, terms: &[String]) -> Option<i32> {
    let mut total = 0;
    for term in terms {
        let at = name.find(term.as_str())?;
        let word_start = name[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        total += if at == 0 {
            100
        } else if word_start {
            60
        } else {
            20
        };
    }
    // On a tie, the shortest name is the most relevant.
    Some(total * 10 - name.chars().count().min(200) as i32)
}

pub fn terms(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_matches_rank_higher() {
        let query = terms("Note");
        let start = score("notepad", &query).unwrap();
        let word = score("my notes", &query).unwrap();
        let inside = score("keynote", &query).unwrap();
        assert!(start > word && word > inside);
        assert_eq!(score("paint", &query), None);
    }

    #[test]
    fn every_term_is_required() {
        assert!(score("annual report 2026.pdf", &terms("report 2026")).is_some());
        assert!(score("report.pdf", &terms("report 2026")).is_none());
    }
}
