//! Textes affichés hors de la page des réglages (menu de l'icône, titre).
//! Ceux de la page sont dans `src/i18n.ts`.

use lb_core::config::Config;

pub struct Strings {
    pub settings: &'static str,
    pub accents: &'static str,
    pub remap: &'static str,
    pub quit: &'static str,
    pub title: &'static str,
}

/// Langue de l'interface : celle choisie, sinon celle de l'appareil.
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
            quit: "Quitter",
            title: "little-box — Réglages",
        },
        "es" => Strings {
            settings: "Ajustes…",
            accents: "Acentos activados",
            remap: "Reasignación activada",
            quit: "Salir",
            title: "little-box — Ajustes",
        },
        "pt" => Strings {
            settings: "Configurações…",
            accents: "Acentos ativados",
            remap: "Remapeamento ativado",
            quit: "Sair",
            title: "little-box — Configurações",
        },
        "ar" => Strings {
            settings: "الإعدادات…",
            accents: "تفعيل الحروف المشكّلة",
            remap: "تفعيل إعادة تعيين المفاتيح",
            quit: "إنهاء",
            title: "little-box — الإعدادات",
        },
        _ => Strings {
            settings: "Settings…",
            accents: "Accents enabled",
            remap: "Remapping enabled",
            quit: "Quit",
            title: "little-box — Settings",
        },
    }
}
