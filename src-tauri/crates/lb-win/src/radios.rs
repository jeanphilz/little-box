//! Wi-Fi and Bluetooth, switched as in the quick settings of Windows.

use lb_core::controls::{Radio as Wanted, Radios};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::core::Result;

fn kind(wanted: Wanted) -> RadioKind {
    match wanted {
        Wanted::Wifi => RadioKind::WiFi,
        Wanted::Bluetooth => RadioKind::Bluetooth,
    }
}

/// Those that a program can switch: not one turned off by a button of the
/// computer, or by its administrator.
fn all() -> Result<Vec<Radio>> {
    let radios = Radio::GetRadiosAsync()?.join()?;
    Ok(radios
        .into_iter()
        .filter(|radio| matches!(radio.State(), Ok(RadioState::On | RadioState::Off)))
        .collect())
}

/// Blocks for a moment.
pub fn radios() -> Radios {
    let all = all().unwrap_or_default();
    let state = |wanted| {
        let mut states = all
            .iter()
            .filter(|radio| radio.Kind() == Ok(kind(wanted)))
            .map(|radio| radio.State() == Ok(RadioState::On))
            .peekable();
        states.peek()?;
        Some(states.any(|on| on))
    };
    Radios {
        wifi: state(Wanted::Wifi),
        bluetooth: state(Wanted::Bluetooth),
    }
}

/// `false` if Windows refused, or if there is nothing to switch.
pub fn set_radio(wanted: Wanted, on: bool) -> bool {
    let state = if on { RadioState::On } else { RadioState::Off };
    let run = || -> Result<bool> {
        if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
            return Ok(false);
        }
        let mut done = false;
        for radio in all()? {
            if radio.Kind()? == kind(wanted) {
                done |= radio.SetStateAsync(state)?.join()? == RadioAccessStatus::Allowed;
            }
        }
        Ok(done)
    };
    run().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    /// Reads only: nobody loses a connection.
    #[test]
    #[ignore = "depends on the computer"]
    fn the_radios_of_this_computer() {
        println!("{:?}", super::radios());
    }
}
