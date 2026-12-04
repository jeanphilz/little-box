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
