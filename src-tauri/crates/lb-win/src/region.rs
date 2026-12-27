//! Habits of the region set in Windows, whatever the language of its windows.

use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_IMEASURE, LOCALE_ITIME, LOCALE_RETURN_NUMBER,
};
use windows::core::PCWSTR;

fn number(what: u32) -> Option<u32> {
    let mut value = [0u16; 2];
    // Without a name: the user's own settings.
    let written = unsafe {
        GetLocaleInfoEx(
            PCWSTR::null(),
            what | LOCALE_RETURN_NUMBER,
            Some(&mut value),
        )
    };
    (written == 2).then(|| u32::from(value[0]) | u32::from(value[1]) << 16)
}

/// First day of the week, from 1 (Monday) to 7.
pub fn week_start() -> u32 {
    number(LOCALE_IFIRSTDAYOFWEEK).map_or(1, |day| day.min(6) + 1)
}

/// The United States measures: temperatures in Fahrenheit.
pub fn fahrenheit() -> bool {
    number(LOCALE_IMEASURE) == Some(1)
}

/// Hours from 0 to 23, rather than twice 12.
pub fn hour24() -> bool {
    number(LOCALE_ITIME) != Some(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_week_starts_on_a_day() {
        assert!((1..=7).contains(&super::week_start()));
    }
}
