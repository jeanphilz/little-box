//! Wi-Fi networks in reach and paired Bluetooth devices. A password is never
//! asked for here: a network that needs one is left to the panel of Windows.

use std::time::Duration;

use lb_core::controls::{Access, Connected, Link, Radio, tidy_links};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Security::Authorization::AppCapabilityAccess::{
    AppCapability, AppCapabilityAccessStatus,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::{
    DOT11_SSID, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
    WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_CONNECTION_PARAMETERS, WlanCloseHandle, WlanConnect,
    WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanOpenHandle, WlanScan, dot11_BSS_type_any, wlan_connection_mode_discovery_unsecure,
    wlan_connection_mode_profile,
};
use windows::core::{GUID, HSTRING, PCWSTR, h};

use crate::batteries::paired;

/// Time that a card takes to look around: Windows answers at once, with what it
/// already knew.
const SCAN: Duration = Duration::from_millis(1500);
/// Time left to a network to accept.
const JOINING: u32 = 20;
const STEP: Duration = Duration::from_millis(400);

/// Session with the Wi-Fi service, closed with it.
struct Wlan(HANDLE);

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

impl Wlan {
    fn open() -> Option<Self> {
        let (mut version, mut handle) = (0, HANDLE::default());
        let answer = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
        (answer == 0).then_some(Self(handle))
    }

    fn cards(&self) -> Vec<GUID> {
        let mut list = std::ptr::null_mut();
        unsafe {
            if WlanEnumInterfaces(self.0, None, &mut list) != 0 || list.is_null() {
                return Vec::new();
            }
            let first = (&raw const (*list).InterfaceInfo).cast();
            let cards: &[windows::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO] =
                std::slice::from_raw_parts(first, (*list).dwNumberOfItems as usize);
            let found = cards.iter().map(|card| card.InterfaceGuid).collect();
            WlanFreeMemory(list.cast());
            found
        }
    }

    /// Nothing if Windows refuses, as when the location is turned off.
    fn networks(&self, card: &GUID) -> Vec<WLAN_AVAILABLE_NETWORK> {
        let mut list = std::ptr::null_mut();
        unsafe {
            if WlanGetAvailableNetworkList(self.0, card, 0, None, &mut list) != 0 || list.is_null()
            {
                return Vec::new();
            }
            let first = (&raw const (*list).Network).cast();
            let found =
                std::slice::from_raw_parts(first, (*list).dwNumberOfItems as usize).to_vec();
            WlanFreeMemory(list.cast());
            found
        }
    }
}

fn ssid(network: &WLAN_AVAILABLE_NETWORK) -> String {
    let length = (network.dot11Ssid.uSSIDLength as usize).min(network.dot11Ssid.ucSSID.len());
    String::from_utf8_lossy(&network.dot11Ssid.ucSSID[..length]).into_owned()
}

fn describe(network: &WLAN_AVAILABLE_NETWORK) -> Link {
    let name = ssid(network);
    let secure = network.bSecurityEnabled.as_bool();
    let known = network.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0;
    Link {
        connected: network.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        ready: known || !secure,
        signal: Some(network.wlanSignalQuality.min(100) as u8),
        secure,
        id: name.clone(),
        name,
    }
}

/// Read without any question to the user. The versions of Windows that do not
/// protect the networks know nothing of it: they are ready.
pub fn links_access(radio: Radio) -> Access {
    if radio == Radio::Bluetooth {
        return Access::Ready;
    }
    let status = AppCapability::Create(h!("wiFiControl")).and_then(|wifi| wifi.CheckAccess());
    match status {
        Ok(AppCapabilityAccessStatus::UserPromptRequired) => Access::Ask,
        Ok(AppCapabilityAccessStatus::DeniedByUser | AppCapabilityAccessStatus::DeniedBySystem) => {
            Access::Denied
        }
        _ => Access::Ready,
    }
}

/// Networks in reach, or paired devices. Blocks while Windows looks around.
pub fn links(radio: Radio) -> Vec<Link> {
    let links = match radio {
        Radio::Wifi => {
            let Some(wlan) = Wlan::open() else {
                return Vec::new();
            };
            let cards = wlan.cards();
            for card in &cards {
                unsafe { WlanScan(wlan.0, card, None, None, None) };
            }
            std::thread::sleep(SCAN);
            cards
                .iter()
                .flat_map(|card| wlan.networks(card))
                .map(|network| describe(&network))
                .collect()
        }
        // Windows lets no program connect any device: its own page does.
        Radio::Bluetooth => paired()
            .into_iter()
            .map(|(id, name, connected)| Link {
                id,
                name,
                connected,
                ..Link::default()
            })
            .collect(),
    };
    tidy_links(links)
}

/// Joins or leaves a network. `false` if it did not answer in time.
pub fn set_link(radio: Radio, link: &Link, on: bool) -> bool {
    let Some(wlan) = Wlan::open().filter(|_| radio == Radio::Wifi) else {
        return false;
    };
    for card in wlan.cards() {
        let networks = wlan.networks(&card);
        let mut same = networks.iter().filter(|network| ssid(network) == link.id);
        // The one that Windows knows, before the same name without a profile.
        let Some(network) = same
            .clone()
            .find(|network| network.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0)
            .or_else(|| same.next())
        else {
            continue;
        };
        if !on {
            return unsafe { WlanDisconnect(wlan.0, &card, None) } == 0;
        }
        let profile = HSTRING::from_wide(
            network
                .strProfileName
                .split(|unit| *unit == 0)
                .next()
                .unwrap_or_default(),
        );
        let mut name: DOT11_SSID = network.dot11Ssid;
        let mut wanted = WLAN_CONNECTION_PARAMETERS {
            dot11BssType: dot11_BSS_type_any,
            ..Default::default()
        };
        if profile.is_empty() {
            wanted.wlanConnectionMode = wlan_connection_mode_discovery_unsecure;
            wanted.pDot11Ssid = &mut name;
        } else {
            wanted.wlanConnectionMode = wlan_connection_mode_profile;
            wanted.strProfile = PCWSTR(profile.as_ptr());
        }
        if unsafe { WlanConnect(wlan.0, &card, &wanted, None) } != 0 {
            return false;
        }
        // Windows answers before the network does.
        return (0..JOINING).any(|_| {
            std::thread::sleep(STEP);
            wlan.networks(&card).iter().any(|network| {
                ssid(network) == link.id && network.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0
            })
        });
    }
    false
}

/// Without looking around: only what is connected now.
pub fn connected() -> Connected {
    let wifi = || -> windows::core::Result<Option<String>> {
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

    /// Reads only: nobody loses a connection. No name is written.
    #[test]
    #[ignore = "depends on the computer"]
    fn the_links_of_this_computer() {
        for radio in [Radio::Wifi, Radio::Bluetooth] {
            let links = links(radio);
            let connected = links.iter().filter(|link| link.connected).count();
            let ready = links.iter().filter(|link| link.ready).count();
            println!(
                "{radio:?}: {} found, {connected} connected, {ready} ready",
                links.len()
            );
        }
        println!("access: {:?}", links_access(Radio::Wifi));
        let now = connected();
        println!(
            "connected: wifi {}, bluetooth {}",
            now.wifi.is_some(),
            now.bluetooth.is_some()
        );
    }
}
