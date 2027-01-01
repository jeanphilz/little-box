//! What the computer is connected to: its Wi-Fi network and a Bluetooth device.

use lb_core::controls::{Connected, Wifi};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};

use crate::batteries::paired;
use crate::radios::radios;

/// Name of the Wi-Fi network the computer is on.
fn network() -> Option<String> {
    let read = || -> windows::core::Result<Option<String>> {
        // Going through all the known networks costs ten times more.
        if let Ok(profile) = NetworkInformation::GetInternetConnectionProfile()
            && profile.IsWlanConnectionProfile()?
        {
            return Ok(Some(profile.ProfileName()?.to_string()));
        }
        for profile in NetworkInformation::GetConnectionProfiles()? {
            if profile.IsWlanConnectionProfile()?
                && profile.GetNetworkConnectivityLevel()? != NetworkConnectivityLevel::None
            {
                return Ok(Some(profile.ProfileName()?.to_string()));
            }
        }
        Ok(None)
    };
    read().ok().flatten()
}

/// Blocks for a moment. Nothing on a computer without Wi-Fi.
pub fn wifi() -> Option<Wifi> {
    Wifi::read(radios().wifi, network())
}

/// Without looking around: only what is connected now.
pub fn connected() -> Connected {
    Connected {
        wifi: network(),
        bluetooth: paired()
            .into_iter()
            .find_map(|(_, name, connected)| connected.then_some(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads only. No name is written.
    #[test]
    #[ignore = "depends on the computer"]
    fn what_this_computer_is_connected_to() {
        let now = connected();
        println!(
            "connected: wifi {}, bluetooth {}",
            now.wifi.is_some(),
            now.bluetooth.is_some()
        );
    }
}
