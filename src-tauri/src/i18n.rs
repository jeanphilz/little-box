//! Texts shown outside the settings page (tray icon menu, title).
//! Those of the page are in `src/i18n.ts`.

use lb_core::config::Config;

pub struct Strings {
    pub settings: &'static str,
    pub accents: &'static str,
    pub remap: &'static str,
    pub key_display: &'static str,
    pub snippets: &'static str,
    pub hot_coffee: &'static str,
    pub profile: &'static str,
    pub resume: &'static str,
    pub quit: &'static str,
    pub title: &'static str,
    pub update: &'static str,
}

/// Interface language: the chosen one, otherwise the device's.
pub fn language(config: &Config) -> &'static str {
    lb_core::locale::resolve(
        &config.general.language,
        sys_locale::get_locale().as_deref(),
    )
}

pub fn strings(config: &Config) -> Strings {
    match language(config) {
        "fr" => Strings {
            settings: "Réglages…",
            accents: "Accents activés",
            remap: "Remappage activé",
            key_display: "Touches affichées à l'écran",
            snippets: "Expanseur de texte activé",
            hot_coffee: "Hot Coffee : garder le PC éveillé",
            profile: "Profil petit PC",
            resume: "Reprendre les applications",
            quit: "Quitter",
            title: "little-box — Réglages",
            update: "Mise à jour",
        },
        "es" => Strings {
            settings: "Ajustes…",
            accents: "Acentos activados",
            remap: "Reasignación activada",
            key_display: "Teclas visibles en pantalla",
            snippets: "Expansor de texto activado",
            hot_coffee: "Hot Coffee: mantener el equipo despierto",
            profile: "Perfil PC modesto",
            resume: "Reanudar las aplicaciones",
            quit: "Salir",
            title: "little-box — Ajustes",
            update: "Actualización",
        },
        "pt" => Strings {
            settings: "Configurações…",
            accents: "Acentos ativados",
            remap: "Remapeamento ativado",
            key_display: "Teclas visíveis na tela",
            snippets: "Expansor de texto ativado",
            hot_coffee: "Hot Coffee: manter o PC acordado",
            profile: "Perfil PC modesto",
            resume: "Retomar as aplicações",
            quit: "Sair",
            title: "little-box — Configurações",
            update: "Atualização",
        },
        "ar" => Strings {
            settings: "الإعدادات…",
            accents: "تفعيل الحروف المشكّلة",
            remap: "تفعيل إعادة تعيين المفاتيح",
            key_display: "إظهار المفاتيح على الشاشة",
            snippets: "تفعيل موسّع النصوص",
            hot_coffee: "Hot Coffee: إبقاء الحاسوب مستيقظًا",
            profile: "وضع الحاسوب المتواضع",
            resume: "استئناف التطبيقات",
            quit: "إنهاء",
            title: "little-box — الإعدادات",
            update: "تحديث",
        },
        _ => Strings {
            settings: "Settings…",
            accents: "Accents enabled",
            remap: "Remapping enabled",
            key_display: "Keys shown on screen",
            snippets: "Text expander enabled",
            hot_coffee: "Hot Coffee: keep the PC awake",
            profile: "Low-end PC profile",
            resume: "Resume applications",
            quit: "Quit",
            title: "little-box — Settings",
            update: "Update",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_supported_locales_have_non_empty_tray_strings() {
        let mut english_cfg = Config::default();
        english_cfg.general.language = "en".into();
        let en = strings(&english_cfg);

        for locale in lb_core::locale::SUPPORTED {
            let mut config = Config::default();
            config.general.language = (*locale).into();
            let s = strings(&config);
            for field in [
                s.settings,
                s.accents,
                s.remap,
                s.key_display,
                s.snippets,
                s.hot_coffee,
                s.profile,
                s.resume,
                s.quit,
                s.title,
                s.update,
            ] {
                assert!(!field.is_empty(), "empty field for locale {locale}");
            }
            if locale != "en" {
                assert_ne!(s.quit, en.quit, "locale {locale} fell back to English");
            }
        }
    }
}
