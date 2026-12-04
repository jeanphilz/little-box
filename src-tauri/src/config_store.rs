//! Lecture et écriture de `config.json`.

use std::path::Path;
use std::{fs, io};

use lb_core::config::Config;

/// Réglages enregistrés, ou ceux par défaut. Un fichier illisible est mis de
/// côté plutôt qu'écrasé.
pub fn load(path: &Path) -> Config {
    let Ok(text) = fs::read_to_string(path) else {
        return Config::default().sanitized();
    };
    match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
        Ok(config) => config.sanitized(),
        Err(error) => {
            eprintln!("config.json illisible : {error}");
            let _ = fs::rename(path, path.with_extension("json.bak"));
            Config::default().sanitized()
        }
    }
}

/// Écriture atomique : fichier temporaire puis renommage.
pub fn save(path: &Path, config: &Config) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(config)?)?;
    fs::rename(temporary, path)
}

/// Son importé : échantillons bruts à côté de `config.json`.
pub fn load_sound(config: &Path) -> Option<Vec<i16>> {
    let bytes = fs::read(config.with_file_name("custom-sound.pcm")).ok()?;
    let samples: Vec<i16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .take(lb_core::sounds::MAX_CUSTOM_SAMPLES)
        .map(|pair| i16::from_le_bytes(*pair))
        .collect();
    (!samples.is_empty()).then_some(samples)
}

pub fn save_sound(config: &Path, samples: &[i16]) -> io::Result<()> {
    if let Some(folder) = config.parent() {
        fs::create_dir_all(folder)?;
    }
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    fs::write(config.with_file_name("custom-sound.pcm"), bytes)
}
