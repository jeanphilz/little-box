//! Reading and writing `config.json`.

use std::path::Path;
use std::{fs, io};

use lb_core::config::Config;

/// Saved settings, or the default ones. An unreadable file is set aside rather
/// than overwritten.
pub fn load(path: &Path) -> Config {
    let Ok(text) = fs::read_to_string(path) else {
        return Config::default().sanitized();
    };
    match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
        Ok(parsed) => {
            let cleaned = parsed.clone().sanitized();
            if cleaned != parsed {
                let _ = save(path, &cleaned);
            }
            cleaned
        }
        Err(error) => {
            eprintln!("unreadable config.json: {error}");
            let _ = fs::rename(path, path.with_extension("json.bak"));
            Config::default().sanitized()
        }
    }
}

/// Atomic write: temporary file, then rename.
pub fn save(path: &Path, config: &Config) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(config)?)?;
    fs::rename(temporary, path)
}

/// Imported sound: raw samples next to `config.json`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use lb_core::sounds::MAX_CUSTOM_SAMPLES;
    use std::path::PathBuf;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "little-box-config-store-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn load_returns_sanitized_defaults_when_missing() {
        let dir = temp_dir("missing");
        let loaded = load(&dir.join("config.json"));
        assert_eq!(loaded, Config::default().sanitized());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_strips_utf8_bom_and_sanitizes() {
        let dir = temp_dir("bom");
        let path = dir.join("config.json");
        fs::write(&path, "\u{feff}{\"accents\":{\"holdMs\":50}}").unwrap();

        let loaded = load(&path);
        assert_eq!(loaded.accents.hold_ms, lb_core::config::MIN_HOLD_MS);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn corrupt_config_is_backed_up_and_replaced_with_defaults() {
        let dir = temp_dir("corrupt");
        let path = dir.join("config.json");
        fs::write(&path, "{not valid json").unwrap();

        let loaded = load(&path);
        assert_eq!(loaded, Config::default().sanitized());
        assert!(!path.exists());
        assert!(path.with_extension("json.bak").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_and_load_roundtrip_leaves_no_temp_file() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("config.json");
        let mut config = Config::default().sanitized();
        config.general.ui_scale = 120;

        save(&path, &config).unwrap();
        assert!(!path.with_extension("json.tmp").exists());
        assert_eq!(load(&path), config);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_migrates_legacy_windows_excluded_apps_and_persists_on_linux() {
        let dir = temp_dir("migrate-excluded");
        let path = dir.join("config.json");
        let legacy = r#"{
            "version": 1,
            "accents": {
                "excludedApps": ["searchhost.exe", "startmenuexperiencehost.exe"]
            },
            "keyDisplay": {
                "excludedApps": ["1password.exe", "bitwarden.exe", "keepass.exe", "keepassxc.exe"]
            }
        }"#;
        fs::write(&path, legacy).unwrap();

        let loaded = load(&path);
        let on_disk = fs::read_to_string(&path).unwrap();
        if cfg!(target_os = "linux") {
            assert!(loaded.accents.excluded_apps.is_empty());
            assert_eq!(
                loaded.key_display.excluded_apps,
                ["1password", "bitwarden", "keepass", "keepassxc"]
            );
            assert!(!on_disk.contains("searchhost.exe"));
            assert!(!on_disk.contains("1password.exe"));
            assert!(on_disk.contains("\"keepassxc\""));
        } else {
            assert_eq!(
                loaded.accents.excluded_apps,
                ["searchhost.exe", "startmenuexperiencehost.exe"]
            );
            assert_eq!(
                loaded.key_display.excluded_apps,
                [
                    "1password.exe",
                    "bitwarden.exe",
                    "keepass.exe",
                    "keepassxc.exe"
                ]
            );
        }
        assert!(!path.with_extension("json.tmp").exists());
        assert_eq!(load(&path), loaded);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sound_roundtrip_empty_and_truncation() {
        let dir = temp_dir("sound");
        let config_path = dir.join("config.json");

        assert!(load_sound(&config_path).is_none());

        save_sound(&config_path, &[]).unwrap();
        assert!(load_sound(&config_path).is_none());

        let samples = vec![42i16; MAX_CUSTOM_SAMPLES + 128];
        save_sound(&config_path, &samples).unwrap();
        let loaded = load_sound(&config_path).unwrap();
        assert_eq!(loaded.len(), MAX_CUSTOM_SAMPLES);
        assert!(loaded.iter().all(|&s| s == 42));
        fs::remove_dir_all(&dir).unwrap();
    }
}
