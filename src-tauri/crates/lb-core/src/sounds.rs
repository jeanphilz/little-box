//! Dix sons de clavier mécanique, calculés par le code : aucun fichier audio à
//! distribuer ni licence à vérifier. Un appui est une suite de chocs (bruit très
//! bref) qui font vibrer quelques résonateurs étroits, comme le boîtier et la
//! plaque d'un clavier. Un son importé par l'utilisateur porte l'identifiant
//! `CUSTOM`.

use std::f32::consts::TAU;

pub const SAMPLE_RATE: u32 = 44_100;
/// Légères variantes d'une même touche, pour éviter l'effet mitraillette.
pub const VARIANTS: usize = 4;
pub const CUSTOM: &str = "custom";
/// Durée maximale d'un son importé : deux secondes.
pub const MAX_CUSTOM_SAMPLES: usize = SAMPLE_RATE as usize * 2;

struct Profile {
    id: &'static str,
    /// Durée totale en millisecondes.
    ms: f32,
    /// Chocs : instant (ms), force, extinction (ms).
    hits: &'static [(f32, f32, f32)],
    /// Résonateurs : fréquence (Hz), finesse, volume.
    modes: &'static [(f32, f32, f32)],
}

const PROFILES: [Profile; 10] = [
    Profile {
        id: "linear",
        ms: 45.0,
        hits: &[(0.0, 0.25, 0.6), (7.0, 1.0, 1.4)],
        modes: &[(320.0, 2.5, 1.0), (1150.0, 2.0, 0.55), (3200.0, 1.2, 0.2)],
    },
    Profile {
        id: "tactile",
        ms: 50.0,
        hits: &[(0.0, 0.6, 0.5), (9.0, 1.0, 1.2)],
        modes: &[(420.0, 3.0, 0.8), (1800.0, 2.5, 0.7), (4200.0, 1.5, 0.25)],
    },
    Profile {
        id: "clicky",
        ms: 55.0,
        hits: &[(0.0, 0.9, 0.2), (3.0, 0.7, 0.2), (14.0, 0.8, 1.0)],
        modes: &[(550.0, 3.0, 0.5), (3600.0, 7.0, 1.0), (6200.0, 5.0, 0.6)],
    },
    Profile {
        id: "thock",
        ms: 75.0,
        hits: &[(0.0, 0.15, 0.8), (8.0, 1.0, 2.8)],
        modes: &[(160.0, 4.0, 1.2), (390.0, 3.5, 0.8), (900.0, 1.5, 0.25)],
    },
    Profile {
        id: "clack",
        ms: 45.0,
        hits: &[(0.0, 0.3, 0.3), (6.0, 1.0, 0.7)],
        modes: &[(900.0, 3.0, 0.7), (2400.0, 3.5, 1.0), (5200.0, 2.0, 0.4)],
    },
    Profile {
        id: "creamy",
        ms: 60.0,
        hits: &[(0.0, 0.2, 1.5), (10.0, 0.9, 3.5)],
        modes: &[(260.0, 2.0, 1.0), (720.0, 1.6, 0.7), (1600.0, 1.0, 0.2)],
    },
    Profile {
        id: "typewriter",
        ms: 130.0,
        hits: &[(0.0, 0.6, 0.6), (16.0, 1.0, 2.0), (34.0, 0.3, 0.8)],
        modes: &[(700.0, 6.0, 0.8), (2100.0, 25.0, 0.9), (3900.0, 30.0, 0.5)],
    },
    Profile {
        id: "spring",
        ms: 120.0,
        hits: &[(0.0, 0.8, 0.3), (11.0, 1.0, 1.0)],
        modes: &[(480.0, 4.0, 0.6), (1550.0, 45.0, 1.0), (2900.0, 40.0, 0.6)],
    },
    Profile {
        id: "bubble",
        ms: 60.0,
        hits: &[(0.0, 1.0, 0.8)],
        modes: &[(520.0, 18.0, 1.0), (1040.0, 14.0, 0.25)],
    },
    Profile {
        id: "wood",
        ms: 55.0,
        hits: &[(0.0, 0.2, 0.3), (5.0, 1.0, 0.8)],
        modes: &[(680.0, 11.0, 1.0), (1750.0, 9.0, 0.5), (3100.0, 6.0, 0.2)],
    },
];

pub const DEFAULT_SOUND: &str = "thock";

pub fn ids() -> impl Iterator<Item = &'static str> {
    PROFILES.iter().map(|profile| profile.id)
}

pub fn exists(id: &str) -> bool {
    id == CUSTOM || ids().any(|known| known == id)
}

/// Générateur pseudo-aléatoire minimal, pour un résultat reproductible.
fn random(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Échantillons mono 16 bits à `SAMPLE_RATE`. `release` : le son, plus léger et
/// plus aigu, d'une touche qui remonte. `None` si le son n'est pas synthétisé.
pub fn render(id: &str, variant: usize, release: bool) -> Option<Vec<i16>> {
    let index = PROFILES.iter().position(|profile| profile.id == id)?;
    let profile = &PROFILES[index];

    let pitch = [1.0, 0.96, 1.04, 0.985][variant % VARIANTS] * if release { 1.35 } else { 1.0 };
    let level = if release { 0.45 } else { 1.0 };
    let to_samples = |ms: f32| (ms / 1000.0 * SAMPLE_RATE as f32) as usize;
    let length = to_samples(profile.ms * if release { 0.7 } else { 1.0 });

    let mut seed = 0x9E37_79B9_u32 ^ ((index * VARIANTS + variant % VARIANTS) as u32 + 1);
    let mut excitation = vec![0.0_f32; length];
    // Au relâchement, un seul choc.
    let hits = if release {
        &profile.hits[..1]
    } else {
        profile.hits
    };
    for &(at, force, decay_ms) in hits {
        for (i, sample) in excitation.iter_mut().enumerate().skip(to_samples(at)) {
            let ms = (i - to_samples(at)) as f32 * 1000.0 / SAMPLE_RATE as f32;
            let envelope = (-ms / decay_ms).exp();
            if envelope < 0.001 {
                break;
            }
            *sample += random(&mut seed) * envelope * force;
        }
    }

    let mut samples = vec![0.0_f32; length];
    for &(frequency, quality, volume) in profile.modes {
        let mut filter = Bandpass::new(frequency * pitch, quality);
        // Les résonateurs étroits laissent passer moins d'énergie.
        let gain = volume * quality.sqrt();
        for (sample, &input) in samples.iter_mut().zip(&excitation) {
            *sample += filter.next(input) * gain;
        }
    }

    // Fin à zéro : pas de craquement parasite.
    let fade = length.min(to_samples(8.0));
    for (i, sample) in samples.iter_mut().enumerate() {
        let remaining = length - 1 - i;
        if remaining < fade {
            *sample *= remaining as f32 / fade as f32;
        }
    }

    let peak = samples.iter().fold(0.0_f32, |max, s| max.max(s.abs()));
    let gain = if peak > 0.0 { 0.85 / peak * level } else { 0.0 };
    Some(
        samples
            .iter()
            .map(|s| (s * gain * f32::from(i16::MAX)) as i16)
            .collect(),
    )
}

/// Filtre passe-bande du second ordre.
#[derive(Clone, Copy)]
struct Bandpass {
    b0: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Bandpass {
    fn new(frequency: f32, quality: f32) -> Self {
        let omega = TAU * frequency / SAMPLE_RATE as f32;
        let alpha = omega.sin() / (2.0 * quality);
        let a0 = 1.0 + alpha;
        Self {
            b0: alpha / a0,
            a1: -2.0 * omega.cos() / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn next(&mut self, x: f32) -> f32 {
        let y = self.b0 * (x - self.x2) - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_distinct_sounds() {
        assert_eq!(ids().count(), 10);
        let rendered: Vec<_> = ids().map(|id| render(id, 0, false).unwrap()).collect();
        for (i, a) in rendered.iter().enumerate() {
            assert!(rendered.iter().skip(i + 1).all(|b| a != b));
        }
    }

    #[test]
    fn every_sound_is_audible_and_ends_silently() {
        for id in ids() {
            for variant in 0..VARIANTS {
                for release in [false, true] {
                    let samples = render(id, variant, release).unwrap();
                    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
                    assert!(peak > 8_000 && peak < 30_000, "{id} : {peak}");
                    assert_eq!(*samples.last().unwrap(), 0, "{id}");
                    assert!(samples.len() < SAMPLE_RATE as usize / 5);
                }
            }
        }
    }

    #[test]
    fn unknown_sound() {
        assert!(render("nope", 0, false).is_none());
        assert!(exists(DEFAULT_SOUND));
    }
}
