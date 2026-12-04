//! Classement des résultats du lanceur.

/// Plus le score est élevé, meilleur est le résultat. `None` si un des mots de
/// la recherche manque. `name` et les mots sont en minuscules.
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
    // À égalité, le nom le plus court est le plus pertinent.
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
        assert!(score("rapport annuel 2026.pdf", &terms("rapport 2026")).is_some());
        assert!(score("rapport.pdf", &terms("rapport 2026")).is_none());
    }
}
