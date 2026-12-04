//! Windows settings that little-box can turn off on request, in the user's part
//! of the registry only. The old value is noted before writing and is only put
//! back if nobody has changed it since.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegDeleteTreeW,
    RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, Result, w};

/// Where the old values are noted.
const JOURNAL: PCWSTR = w!("Software\\little-box\\Windows");
/// In the journal: the value did not exist.
const ABSENT: u32 = u32::MAX;
const OFF: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsSetting {
    /// Text suggestions while typing on a physical keyboard.
    TextSuggestions,
    /// Clipboard history (Win+V).
    ClipboardHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingState {
    /// Turned off in Windows.
    pub off: bool,
    /// Turned off by little-box, which will know how to put the old value back.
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

    /// Key and name of the value that Windows reads.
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

    /// Name of the old value in the journal.
    fn journal_name(self) -> PCWSTR {
        match self {
            Self::TextSuggestions => w!("TextSuggestions"),
            Self::ClipboardHistory => w!("ClipboardHistory"),
        }
    }

    pub fn state(self) -> SettingState {
        let (key, name) = self.location();
        let current = read(key, name);
        // When absent, the value means "off" for these two settings.
        let off = current.unwrap_or(OFF) == OFF;
        SettingState {
            off,
            held: current == Some(OFF) && read(JOURNAL, self.journal_name()).is_some(),
        }
    }

    /// Turns the setting off. No effect if it already is.
    pub fn turn_off(self) -> Result<()> {
        if self.state().off {
            return Ok(());
        }
        let (key, name) = self.location();
        // The old value first: without it, there would be no way back.
        write(
            JOURNAL,
            self.journal_name(),
            read(key, name).unwrap_or(ABSENT),
        )?;
        write(key, name, OFF)
    }

    /// Puts the old value back, unless the setting was changed in the meantime.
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

    /// On uninstall: put everything back and erase the journal.
    pub fn restore_all() {
        for setting in Self::ALL {
            if let Err(error) = setting.restore() {
                eprintln!("Windows setting {}: {error}", setting.id());
            }
        }
        // The journal only: the installer also stores its own keys next to it.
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
