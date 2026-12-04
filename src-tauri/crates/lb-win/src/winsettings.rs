//! Réglages de Windows que little-box peut couper à la demande, dans la partie
//! du registre de l'utilisateur seulement. L'ancienne valeur est notée avant
//! d'écrire et n'est remise que si personne ne l'a changée depuis.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegDeleteTreeW,
    RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, Result, w};

/// Où sont notées les anciennes valeurs.
const JOURNAL: PCWSTR = w!("Software\\little-box\\Windows");
/// Dans le journal : la valeur n'existait pas.
const ABSENT: u32 = u32::MAX;
const OFF: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsSetting {
    /// Suggestions de texte pendant la frappe au clavier physique.
    TextSuggestions,
    /// Historique du presse-papiers (Win+V).
    ClipboardHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingState {
    /// Coupé dans Windows.
    pub off: bool,
    /// Coupé par little-box, qui saura remettre l'ancienne valeur.
    pub held: bool,
}

impl WindowsSetting {
    pub const ALL: [Self; 2] = [Self::TextSuggestions, Self::ClipboardHistory];

    pub fn id(self) -> &'static str {
        match self {
            Self::TextSuggestions => "textSuggestions",
            Self::ClipboardHistory => "clipboardHistory",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|setting| setting.id() == id)
    }

    /// Clé et nom de la valeur que Windows lit.
    fn location(self) -> (PCWSTR, PCWSTR) {
        match self {
            Self::TextSuggestions => (
                w!("Software\\Microsoft\\input\\Settings"),
                w!("EnableHwkbTextPrediction"),
            ),
            Self::ClipboardHistory => (
                w!("Software\\Microsoft\\Clipboard"),
                w!("EnableClipboardHistory"),
            ),
        }
    }

    /// Nom de l'ancienne valeur dans le journal.
    fn journal_name(self) -> PCWSTR {
        match self {
            Self::TextSuggestions => w!("TextSuggestions"),
            Self::ClipboardHistory => w!("ClipboardHistory"),
        }
    }

    pub fn state(self) -> SettingState {
        let (key, name) = self.location();
        let current = read(key, name);
        // Absente, la valeur vaut « coupé » pour ces deux réglages.
        let off = current.unwrap_or(OFF) == OFF;
        SettingState {
            off,
            held: current == Some(OFF) && read(JOURNAL, self.journal_name()).is_some(),
        }
    }

    /// Coupe le réglage. Sans effet s'il l'est déjà.
    pub fn turn_off(self) -> Result<()> {
        if self.state().off {
            return Ok(());
        }
        let (key, name) = self.location();
        // L'ancienne valeur d'abord : sans elle, on ne saurait pas revenir.
        write(
            JOURNAL,
            self.journal_name(),
            read(key, name).unwrap_or(ABSENT),
        )?;
        write(key, name, OFF)
    }

    /// Remet l'ancienne valeur, sauf si le réglage a été changé entre-temps.
    pub fn restore(self) -> Result<()> {
        let Some(previous) = read(JOURNAL, self.journal_name()) else {
            return Ok(());
        };
        let (key, name) = self.location();
        if read(key, name) == Some(OFF) {
            if previous == ABSENT {
                delete(key, name)?;
            } else {
                write(key, name, previous)?;
            }
        }
        delete(JOURNAL, self.journal_name())
    }

    /// À la désinstallation : tout remettre et effacer le journal.
    pub fn restore_all() {
        for setting in Self::ALL {
            if let Err(error) = setting.restore() {
                eprintln!("Réglage Windows {} : {error}", setting.id());
            }
        }
        // Le journal seulement : l'installateur range aussi ses clés à côté.
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, JOURNAL);
        }
    }
}

fn read(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

fn write(key: PCWSTR, name: PCWSTR, value: u32) -> Result<()> {
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            REG_DWORD.0,
            Some((&raw const value).cast()),
            size_of::<u32>() as u32,
        )
    }
    .ok()
}

fn delete(key: PCWSTR, name: PCWSTR) -> Result<()> {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) }.ok()
}
