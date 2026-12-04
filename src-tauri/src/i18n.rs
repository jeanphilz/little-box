//! Textes affichés hors de la page des réglages (menu de l'icône, titre).
//! Ceux de la page sont dans `src/i18n.ts`.

use lb_core::config::Config;

pub struct Strings {
    pub settings: &'static str,
    pub accents: &'static str,
    pub remap: &'static str,
    pub profile: &'static str,
    pub resume: &'static str,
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
            profile: "Profil petit PC",
            resume: "Reprendre les applications",
            quit: "Quitter",
            title: "little-box — Réglages",
        },
        "es" => Strings {
            settings: "Ajustes…",
            accents: "Acentos activados",
            remap: "Reasignación activada",
            profile: "Perfil PC modesto",
            resume: "Reanudar las aplicaciones",
            quit: "Salir",
            title: "little-box — Ajustes",
        },
        "pt" => Strings {
            settings: "Configurações…",
            accents: "Acentos ativados",
            remap: "Remapeamento ativado",
            profile: "Perfil PC modesto",
            resume: "Retomar as aplicações",
            quit: "Sair",
            title: "little-box — Configurações",
        },
        "ar" => Strings {
            settings: "الإعدادات…",
            accents: "تفعيل الحروف المشكّلة",
            remap: "تفعيل إعادة تعيين المفاتيح",
            profile: "وضع الحاسوب المتواضع",
            resume: "استئناف التطبيقات",
            quit: "إنهاء",
            title: "little-box — الإعدادات",
        },
        _ => Strings {
            settings: "Settings…",
            accents: "Accents enabled",
            remap: "Remapping enabled",
            profile: "Low-end PC profile",
            resume: "Resume applications",
            quit: "Quit",
            title: "little-box — Settings",
        },
    }
}
