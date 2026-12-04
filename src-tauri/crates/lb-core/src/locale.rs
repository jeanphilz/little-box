//! Choix de la langue de l'interface.

pub const AUTO: &str = "auto";
pub const FALLBACK: &str = "en";
/// Langues dans lesquelles l'interface est traduite.
pub const SUPPORTED: [&str; 5] = ["fr", "en", "es", "ar", "pt"];

/// `setting` : le réglage de l'utilisateur ; `system` : la langue de l'appareil,
/// par exemple `fr-FR` ou `pt_BR.UTF-8`.
pub fn resolve(setting: &str, system: Option<&str>) -> &'static str {
    let supported = |code: &str| SUPPORTED.into_iter().find(|s| s.eq_ignore_ascii_case(code));
    supported(setting)
        .or_else(|| supported(system?.split(['-', '_', '.']).next()?))
        .unwrap_or(FALLBACK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_the_device() {
        assert_eq!(resolve(AUTO, Some("fr-FR")), "fr");
        assert_eq!(resolve(AUTO, Some("pt_BR.UTF-8")), "pt");
        assert_eq!(resolve(AUTO, Some("AR-ma")), "ar");
    }

    #[test]
    fn an_explicit_choice_wins() {
        assert_eq!(resolve("es", Some("fr-FR")), "es");
    }

    #[test]
    fn unknown_languages_fall_back_to_english() {
        assert_eq!(resolve(AUTO, Some("ja-JP")), "en");
        assert_eq!(resolve(AUTO, None), "en");
    }
}
