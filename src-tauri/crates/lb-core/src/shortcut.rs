//! Raccourcis globaux suivis par le hook clavier, pour passer avant ceux de
//! Windows : la touche est prise, ainsi que ses répétitions et son relâchement.

use std::collections::HashMap;

use crate::keys;

/// Au-delà, un nouvel appui n'est plus la répétition d'un appui pris : son
/// relâchement a été perdu (verrouillage, fenêtre élevée). Le délai de
/// répétition le plus long de Windows est d'une seconde.
const REPEAT_GAP_MS: u32 = 1100;

const L: u32 = 0x26;
const DELETE: [u32; 2] = [0x53, 0x53 | keys::EXTENDED];

/// Modificateurs, côtés gauche et droit confondus. AltGr n'en fait pas partie.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Combo {
    pub modifiers: Modifiers,
    /// Identifiant de `crate::keys`.
    pub key: u32,
}

impl Combo {
    /// `None` si la liste n'est pas un raccourci (voir `keys::is_hotkey`).
    pub fn parse(ids: &[u32]) -> Option<Self> {
        if !keys::is_hotkey(ids) {
            return None;
        }
        let mut modifiers = Modifiers::default();
        let mut key = 0;
        for &id in ids {
            match id {
                0x1D | 0x11D => modifiers.ctrl = true,
                0x2A | 0x36 => modifiers.shift = true,
                0x38 | 0x138 => modifiers.alt = true,
                0x15B | 0x15C => modifiers.win = true,
                _ => key = id,
            }
        }
        Some(Self { modifiers, key })
    }

    /// Win+L et Ctrl+Alt+Suppr : Windows les garde, quoi qu'on fasse.
    pub fn is_reserved(&self) -> bool {
        let Modifiers {
            ctrl,
            shift,
            alt,
            win,
        } = self.modifiers;
        (win && !ctrl && !shift && !alt && self.key == L)
            || (ctrl && alt && DELETE.contains(&self.key))
    }
}

/// Code de touche X11 (code du noyau Linux + 8) d'un identifiant de
/// `crate::keys`, pour les touches qu'un raccourci peut utiliser.
pub fn x_keycode(id: u32) -> Option<u8> {
    let code = match id {
        // Le noyau reprend les scancodes pour le bloc principal.
        0x01..=0x44 | 0x47..=0x53 | 0x56..=0x58 => id,
        0x45 => 119,  // Pause
        0x46 => 70,   // Arrêt défil.
        0x145 => 69,  // Verr. num.
        0x11C => 96,  // Entrée du pavé
        0x11D => 97,  // Ctrl droit
        0x135 => 98,  // / du pavé
        0x137 => 99,  // Impr. écran
        0x138 => 100, // Alt droit
        0x147 => 102, // Origine
        0x148 => 103, // Haut
        0x149 => 104, // Page précédente
        0x14B => 105, // Gauche
        0x14D => 106, // Droite
        0x14F => 107, // Fin
        0x150 => 108, // Bas
        0x151 => 109, // Page suivante
        0x152 => 110, // Insertion
        0x153 => 111, // Suppression
        0x15B => 125, // Super gauche
        0x15C => 126, // Super droit
        0x15D => 127, // Menu
        _ => return None,
    };
    u8::try_from(code + 8).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// La touche ne nous concerne pas.
    Pass,
    /// Répétition ou relâchement d'une touche prise : l'avaler.
    Swallow,
    /// Raccourci reconnu : l'avaler et lancer l'action portant ce numéro.
    Trigger(usize),
}

#[derive(Debug, Default)]
pub struct Matcher {
    combos: Vec<(usize, Combo)>,
    /// Touches prises, avec l'heure de leur dernier appui.
    taken: HashMap<u32, u32>,
}

impl Matcher {
    /// Les touches déjà prises le restent jusqu'à leur relâchement.
    pub fn set(&mut self, combos: Vec<(usize, Combo)>) {
        self.combos = combos;
    }

    /// Vrai si le hook n'a rien à surveiller.
    pub fn is_idle(&self) -> bool {
        self.combos.is_empty() && self.taken.is_empty()
    }

    /// `time` est l'horloge de l'événement, en millisecondes. `modifiers` n'est
    /// appelé que si la touche termine un raccourci.
    pub fn key(
        &mut self,
        key: u32,
        pressed: bool,
        time: u32,
        modifiers: impl FnOnce() -> Modifiers,
    ) -> Match {
        if !pressed {
            return match self.taken.remove(&key) {
                Some(_) => Match::Swallow,
                None => Match::Pass,
            };
        }
        if let Some(last) = self.taken.get_mut(&key) {
            if time.wrapping_sub(*last) < REPEAT_GAP_MS {
                *last = time;
                return Match::Swallow;
            }
            self.taken.remove(&key);
        }
        let mut candidates = self.combos.iter().filter(|(_, c)| c.key == key).peekable();
        if candidates.peek().is_none() {
            return Match::Pass;
        }
        let held = modifiers();
        match candidates.find(|(_, combo)| combo.modifiers == held) {
            Some(&(action, _)) => {
                self.taken.insert(key, time);
                Match::Trigger(action)
            }
            None => Match::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN_V: [u32; 2] = [0x15B, 0x2F];
    const V: u32 = 0x2F;

    fn win() -> Modifiers {
        Modifiers {
            win: true,
            ..Default::default()
        }
    }

    fn matcher() -> Matcher {
        let mut matcher = Matcher::default();
        matcher.set(vec![(7, Combo::parse(&WIN_V).unwrap())]);
        matcher
    }

    #[test]
    fn press_repeats_and_release_are_taken() {
        let mut m = matcher();
        assert_eq!(m.key(V, true, 0, win), Match::Trigger(7));
        assert_eq!(m.key(V, true, 500, win), Match::Swallow);
        // Win relâché avant V : la répétition ne doit rien écrire.
        assert_eq!(m.key(V, true, 530, Modifiers::default), Match::Swallow);
        assert_eq!(m.key(V, false, 560, Modifiers::default), Match::Swallow);
        assert_eq!(m.key(V, true, 600, Modifiers::default), Match::Pass);
        assert_eq!(m.key(V, false, 650, Modifiers::default), Match::Pass);
    }

    #[test]
    fn lost_release_does_not_eat_the_next_press() {
        let mut m = matcher();
        assert_eq!(m.key(V, true, 0, win), Match::Trigger(7));
        assert_eq!(m.key(V, true, 5000, Modifiers::default), Match::Pass);
        assert_eq!(m.key(V, false, 5050, Modifiers::default), Match::Pass);
    }

    #[test]
    fn modifiers_must_match_exactly() {
        let mut m = matcher();
        let with_shift = Modifiers {
            shift: true,
            ..win()
        };
        assert_eq!(m.key(V, true, 0, || with_shift), Match::Pass);
        assert_eq!(m.key(0x30, true, 0, win), Match::Pass);
    }

    #[test]
    fn removing_a_shortcut_keeps_the_pending_release() {
        let mut m = matcher();
        m.key(V, true, 0, win);
        m.set(Vec::new());
        assert!(!m.is_idle());
        assert_eq!(m.key(V, false, 10, win), Match::Swallow);
        assert!(m.is_idle());
    }

    #[test]
    fn keycodes_for_x11() {
        assert_eq!(x_keycode(V), Some(55));
        assert_eq!(x_keycode(0x39), Some(65), "Espace");
        assert_eq!(x_keycode(0x15B), Some(133), "Super");
        assert_eq!(x_keycode(0x148), Some(111), "Haut");
        assert_eq!(x_keycode(0x999), None);
    }

    #[test]
    fn invalid_and_reserved_combos() {
        assert!(Combo::parse(&[0x2A, 0x2F]).is_none(), "Maj seule");
        assert!(Combo::parse(&[0x2F]).is_none());
        assert!(Combo::parse(&[0x15B, 0x26]).unwrap().is_reserved());
        assert!(Combo::parse(&[0x1D, 0x38, 0x153]).unwrap().is_reserved());
        assert!(!Combo::parse(&WIN_V).unwrap().is_reserved());
    }
}
