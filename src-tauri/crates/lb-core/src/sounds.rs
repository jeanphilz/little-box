//! Dix sons de clavier mécanique, calculés par le code : aucun fichier audio à
//! distribuer ni licence à vérifier. Chaque son est un bruit bref filtré (le
//! choc) et quelques résonances amorties (le boîtier).

use std::f32::consts::TAU;

pub const SAMPLE_RATE: u32 = 44_100;
/// Légères variantes d'une même touche, pour éviter l'effet mitraillette.
pub const VARIANTS: usize = 4;

struct Profile {
    id: &'static str,
    /// Durée totale en millisecondes.
    ms: f32,
    /// Bruit du choc : fréquence centrale, finesse, volume, extinction (ms).
    noise: (f32, f32, f32, f32),
    /// Résonances : fréquence (Hz), volume, extinction (ms).
    modes: &'static [(f32, f32, f32)],
    /// Second choc après ce délai (ms) : les interrupteurs « clic ».
    click: Option<f32>,
}

const PROFILES: [Profile; 10] = [
    Profile {
        id: "linear",
        ms: 55.0,
        noise: (1800.0, 0.8, 0.55, 5.0),
        modes: &[(210.0, 0.45, 11.0), (480.0, 0.2, 8.0)],
        click: None,
    },
    Profile {
        id: "tactile",
        ms: 65.0,
        noise: (2600.0, 1.2, 0.7, 6.0),
        modes: &[(310.0, 0.45, 12.0), (1100.0, 0.18, 6.0)],
        click: None,
    },
    Profile {
        id: "clicky",
        ms: 75.0,
        noise: (4800.0, 2.5, 0.9, 3.5),
        modes: &[(2350.0, 0.35, 5.0), (380.0, 0.25, 10.0)],
        click: Some(11.0),
    },
    Profile {
        id: "thock",
        ms: 90.0,
        noise: (700.0, 0.9, 0.5, 7.0),
        modes: &[(115.0, 0.85, 22.0), (255.0, 0.35, 14.0)],
        click: None,
    },
    Profile {
        id: "clack",
        ms: 60.0,
        noise: (3400.0, 1.4, 0.85, 5.0),
        modes: &[(720.0, 0.4, 9.0), (1650.0, 0.28, 7.0)],
        click: None,
    },
    Profile {
        id: "creamy",
        ms: 70.0,
        noise: (1100.0, 0.7, 0.45, 9.0),
        modes: &[(175.0, 0.55, 16.0), (395.0, 0.3, 12.0)],
        click: None,
    },
    Profile {
        id: "typewriter",
        ms: 110.0,
        noise: (3000.0, 0.9, 1.0, 9.0),
        modes: &[
            (520.0, 0.35, 18.0),
            (1830.0, 0.3, 28.0),
            (2740.0, 0.18, 35.0),
        ],
        click: Some(18.0),
    },
    Profile {
        id: "spring",
        ms: 120.0,
        noise: (3900.0, 1.8, 0.75, 4.0),
        modes: &[
            (1480.0, 0.32, 38.0),
            (2230.0, 0.2, 30.0),
            (260.0, 0.3, 12.0),
        ],
        click: Some(9.0),
    },
    Profile {
        id: "bubble",
        ms: 80.0,
        noise: (900.0, 1.0, 0.1, 3.0),
        modes: &[(430.0, 0.8, 18.0), (860.0, 0.2, 10.0)],
        click: None,
    },
    Profile {
        id: "wood",
        ms: 75.0,
        noise: (1500.0, 2.0, 0.4, 3.0),
        modes: &[(640.0, 0.7, 13.0), (1390.0, 0.35, 8.0), (2210.0, 0.15, 5.0)],
        click: None,
    },
];

pub const DEFAULT_SOUND: &str = "linear";

pub fn ids() -> impl Iterator<Item = &'static str> {
    PROFILES.iter().map(|profile| profile.id)
}

pub fn exists(id: &str) -> bool {
    ids().any(|known| known == id)
}

/// Générateur pseudo-aléatoire minimal, pour un résultat reproductible.
fn random(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Échantillons mono 16 bits à `SAMPLE_RATE`. `release` : le son, plus léger et
/// plus aigu, d'une touche qui remonte. `None` si le son est inconnu.
pub fn render(id: &str, variant: usize, release: bool) -> Option<Vec<i16>> {
    let index = PROFILES.iter().position(|profile| profile.id == id)?;
    let profile = &PROFILES[index];

    let pitch = [1.0, 0.965, 1.035, 0.985][variant % VARIANTS] * if release { 1.3 } else { 1.0 };
    let level = if release { 0.45 } else { 1.0 };
    let length =
        (profile.ms * if release { 0.7 } else { 1.0 } / 1000.0 * SAMPLE_RATE as f32) as usize;

    let mut seed = 0x9E37_79B9_u32 ^ ((index * VARIANTS + variant % VARIANTS) as u32 + 1);
    let (frequency, quality, noise_level, noise_ms) = profile.noise;
    let filter = Bandpass::new(frequency * pitch, quality);
    let mut samples = vec![0.0_f32; length];

    // Le choc, puis le clic éventuel.
    let delay = profile
        .click
        .filter(|_| !release)
        .map(|ms| (ms / 1000.0 * SAMPLE_RATE as f32) as usize);
    for (start, gain) in std::iter::once((0, 1.0)).chain(delay.map(|start| (start, 0.7))) {
        let mut filter = filter;
        for (i, sample) in samples.iter_mut().enumerate().skip(start) {
            let seconds = (i - start) as f32 / SAMPLE_RATE as f32;
            let envelope = (-seconds * 1000.0 / noise_ms).exp();
            *sample += filter.next(random(&mut seed)) * envelope * noise_level * gain * 2.0;
        }
    }

    for &(frequency, volume, decay_ms) in profile.modes {
        for (i, sample) in samples.iter_mut().enumerate() {
            let seconds = i as f32 / SAMPLE_RATE as f32;
            let envelope = (-seconds * 1000.0 / decay_ms).exp();
            *sample += (TAU * frequency * pitch * seconds).sin() * envelope * volume;
        }
    }

    // Attaque d'une milliseconde et fin à zéro : pas de craquement parasite.
    let attack = SAMPLE_RATE as usize / 1000;
    let fade = length.min(attack * 6);
    for (i, sample) in samples.iter_mut().enumerate() {
        if i < attack / 2 {
            *sample *= i as f32 / (attack / 2) as f32;
        }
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
