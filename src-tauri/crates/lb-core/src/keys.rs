//! Identifiant d'une touche physique, commun au remappage, au test du clavier et
//! à la page des réglages (src/keyboard-layout.ts).
//!
//! Scancode de la touche, plus `EXTENDED` pour les touches « étendues » ; les
//! touches sans scancode (certaines touches multimédia) utilisent leur touche
//! virtuelle plus `VIRTUAL`.

pub const EXTENDED: u32 = 0x100;
pub const VIRTUAL: u32 = 0x200;

/// Maj droite : Windows la signale parfois comme étendue.
const RIGHT_SHIFT: u32 = 0x36;
/// Faux Ctrl gauche que Windows ajoute devant AltGr.
const ALTGR_CONTROL: u32 = 0x21D;
const RIGHT_ALT: u32 = 0x38 | EXTENDED;

pub fn id(vk: u32, scan: u32, extended: bool) -> u32 {
    match scan {
        0 => VIRTUAL | (vk & 0xFF),
        RIGHT_SHIFT => RIGHT_SHIFT,
        ALTGR_CONTROL => ALTGR_CONTROL,
        _ => (scan & 0xFF) | if extended { EXTENDED } else { 0 },
    }
}

/// Ctrl, Maj, Alt ou Win, d'un côté ou de l'autre.
pub fn is_modifier(id: u32) -> bool {
    matches!(
        id,
        0x1D | 0x11D | 0x2A | 0x36 | 0x38 | 0x138 | 0x15B | 0x15C
    )
}

/// Raccourci global : des modificateurs et une seule autre touche. Maj ne suffit
/// pas : le raccourci prendrait la place d'une majuscule.
pub fn is_hotkey(keys: &[u32]) -> bool {
    let others = keys.iter().filter(|&&key| !is_modifier(key)).count();
    let more_than_shift = keys
        .iter()
        .any(|&key| is_modifier(key) && !matches!(key, 0x2A | 0x36));
    (2..=4).contains(&keys.len()) && others == 1 && more_than_shift && !keys.contains(&0)
}

/// Vrai pour l'événement ajouté par Windows, sans touche physique.
pub fn is_altgr_control(id: u32) -> bool {
    id == ALTGR_CONTROL
}

pub fn is_right_alt(id: u32) -> bool {
    id == RIGHT_ALT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_and_special_keys() {
        assert_eq!(id(0xA2, 0x1D, false), 0x1D);
        assert_eq!(id(0xA3, 0x1D, true), 0x11D);
        assert_eq!(id(0xA1, 0x36, true), id(0xA1, 0x36, false));
        assert_eq!(id(0xB3, 0, false), VIRTUAL | 0xB3);
        assert!(is_altgr_control(id(0xA2, 0x21D, false)));
    }
}
