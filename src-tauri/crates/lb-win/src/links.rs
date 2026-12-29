//! What the computer is connected to: its Wi-Fi network and a Bluetooth device.

use lb_core::controls::Connected;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};

use crate::batteries::paired;

/// Without looking around: only what is connected now.
pub fn connected() -> Connected {
    let wifi = || -> windows::core::Result<Option<String>> {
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
    Connected {
        wifi: wifi().ok().flatten(),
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
