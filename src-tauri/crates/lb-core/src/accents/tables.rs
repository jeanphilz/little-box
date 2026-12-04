//! Variantes proposées pour chaque lettre, par langue.

use std::collections::HashMap;

pub struct Language {
    pub id: &'static str,
    letters: &'static [(char, &'static str)],
}

pub const LANGUAGES: &[Language] = &[
    Language {
        id: "fr",
        letters: &[
            ('a', "àâæ"),
            ('c', "ç"),
            ('e', "èéêë"),
            ('i', "îï"),
            ('o', "ôœ"),
            ('u', "ùûü"),
            ('y', "ÿ"),
        ],
    },
    Language {
        id: "ext",
        letters: &[
            ('a', "àáâäæãåāą"),
            ('c', "çćčċ"),
            ('d', "ďð"),
            ('e', "èéêëěẽēėę"),
            ('g', "ğġ"),
            ('h', "ħ"),
            ('i', "ìíîïǐĩīįı"),
            ('k', "ķ"),
            ('l', "łļľ"),
            ('n', "ńñņň"),
            ('o', "òóôöœøõōő"),
            ('r', "řŕ"),
            ('s', "ßśšş"),
            ('t', "ťþţ"),
            ('u', "ùúûüǔũūůű"),
            ('w', "ŵ"),
            ('y', "ýŷÿ"),
            ('z', "źžż"),
        ],
    },
    Language {
        id: "es",
        letters: &[
            ('a', "á"),
            ('e', "é"),
            ('i', "í"),
            ('n', "ñ"),
            ('o', "ó"),
            ('u', "úü"),
        ],
    },
    Language {
        id: "de",
        letters: &[('a', "ä"), ('o', "ö"), ('s', "ß"), ('u', "ü")],
    },
    Language {
        id: "pt",
        letters: &[
            ('a', "áàâã"),
            ('c', "ç"),
            ('e', "éê"),
            ('i', "í"),
            ('o', "óôõ"),
            ('u', "ú"),
        ],
    },
    Language {
        id: "it",
        letters: &[('a', "à"), ('e', "èé"), ('i', "ì"), ('o', "ò"), ('u', "ù")],
    },
    Language {
        id: "pl",
        letters: &[
            ('a', "ą"),
            ('c', "ć"),
            ('e', "ę"),
            ('l', "ł"),
            ('n', "ń"),
            ('o', "ó"),
            ('s', "ś"),
            ('z', "żź"),
        ],
    },
    Language {
        id: "cs",
        letters: &[
            ('a', "á"),
            ('c', "č"),
            ('d', "ď"),
            ('e', "éě"),
            ('i', "í"),
            ('n', "ň"),
            ('o', "ó"),
            ('r', "ř"),
            ('s', "š"),
            ('t', "ť"),
            ('u', "úů"),
            ('y', "ý"),
            ('z', "ž"),
        ],
    },
    Language {
        id: "ro",
        letters: &[('a', "ăâ"), ('i', "î"), ('s', "ș"), ('t', "ț")],
    },
    Language {
        id: "tr",
        letters: &[
            ('c', "ç"),
            ('g', "ğ"),
            ('i', "ı"),
            ('o', "ö"),
            ('s', "ş"),
            ('u', "ü"),
        ],
    },
    Language {
        id: "nordic",
        letters: &[('a', "åäæ"), ('o', "öø")],
    },
];

pub fn language(id: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.id == id)
}

/// Variantes fusionnées des langues choisies, minuscules et majuscules.
#[derive(Debug, Default, Clone)]
pub struct VariantTable {
    map: HashMap<char, Vec<char>>,
}

impl VariantTable {
    /// L'ordre des identifiants donne l'ordre des variantes ; les doublons sont ignorés.
    pub fn new<S: AsRef<str>>(language_ids: &[S]) -> Self {
        let mut map: HashMap<char, Vec<char>> = HashMap::new();
        for lang in language_ids.iter().filter_map(|id| language(id.as_ref())) {
            for &(base, variants) in lang.letters {
                for variant in variants.chars() {
                    push_unique(map.entry(base).or_default(), variant);
                    if let (Some(upper_base), Some(upper)) = (to_upper(base), to_upper(variant)) {
                        // La majuscule de « ı » est « I » : sur la touche I, la
                        // variante utile est le « İ » turc.
                        let upper = if upper == upper_base { 'İ' } else { upper };
                        push_unique(map.entry(upper_base).or_default(), upper);
                    }
                }
            }
        }
        Self { map }
    }

    pub fn get(&self, c: char) -> Option<&[char]> {
        self.map.get(&c).map(Vec::as_slice)
    }
}

fn push_unique(list: &mut Vec<char>, c: char) {
    if !list.contains(&c) {
        list.push(c);
    }
}

fn to_upper(c: char) -> Option<char> {
    if c == 'ß' {
        return Some('ẞ');
    }
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => Some(u),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variants(table: &VariantTable, c: char) -> String {
        table.get(c).unwrap_or_default().iter().collect()
    }

    #[test]
    fn default_languages_give_the_macos_order_for_e() {
        let table = VariantTable::new(&["fr", "ext"]);
        assert_eq!(variants(&table, 'e'), "èéêëěẽēėę");
        assert_eq!(variants(&table, 'E'), "ÈÉÊËĚẼĒĖĘ");
    }

    #[test]
    fn language_order_is_the_priority() {
        let table = VariantTable::new(&["es", "fr"]);
        assert_eq!(variants(&table, 'e'), "éèêë");
    }

    #[test]
    fn special_uppercase_forms() {
        let table = VariantTable::new(&["de", "tr"]);
        assert_eq!(variants(&table, 'S'), "ẞŞ");
        assert_eq!(variants(&table, 'I'), "İ");
    }

    #[test]
    fn letters_without_variants_are_absent() {
        let table = VariantTable::new(&["fr"]);
        assert!(table.get('b').is_none());
        assert!(table.get('1').is_none());
        assert!(table.get('é').is_none());
    }

    #[test]
    fn every_language_entry_is_a_single_known_letter() {
        for lang in LANGUAGES {
            for (base, variants) in lang.letters {
                assert!(base.is_ascii_lowercase(), "{} : {base}", lang.id);
                assert!(!variants.is_empty());
            }
        }
    }
}
