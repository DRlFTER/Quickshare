//! This PC's own Wi-Fi connection, and pausing it for a faster direct link.
//!
//! The laptop has one Wi-Fi radio. While it is connected to a 2.4 GHz network,
//! the network we host for a phone has to share that channel, and a transfer
//! runs at about 9.5 MB/s. Started while the radio is free, the same network
//! carried 113 MB at 47 MB/s (measured 2026-12-12, Realtek RTL8852BE, S24).
//! So for big files the user can let us drop the PC's Wi-Fi until the
//! transfer is over; [`Paused`] reconnects it when dropped.

/// The Wi-Fi network this PC is connected to.
#[derive(Debug, Clone)]
pub struct HomeWifi {
    /// The profile name, as Windows shows it
    pub name: String,
    pub channel: u32,
    /// The adapter connected to it can also work on 5 GHz
    pub adapter_5_ghz: bool,
}

impl HomeWifi {
    pub fn is_2_4_ghz(&self) -> bool {
        (1..=14).contains(&self.channel)
    }

    /// Our network is stuck on 2.4 GHz only while connected, so leaving helps.
    /// A 2.4 GHz-only adapter would stay there either way.
    pub fn worth_pausing(&self) -> bool {
        self.is_2_4_ghz() && self.adapter_5_ghz
    }
}

/// Measured speeds of the direct link, for the estimates shown to the user
const SHARED_RADIO_BYTES_PER_SEC: u64 = 9_000_000;
const FREE_RADIO_BYTES_PER_SEC: u64 = 40_000_000;
/// Pausing Wi-Fi, starting a fresh network and the phone joining it
const PAUSE_SETUP_SECS: u64 = 8;
/// Only worth asking when it saves at least this much time
const WORTH_ASKING_SECS: u64 = 15;

/// Estimated seconds for `bytes` with the radio shared and with it free,
/// if pausing Wi-Fi would save enough time to be worth asking about.
pub fn pause_estimate(bytes: u64) -> Option<(u32, u32)> {
    let shared = bytes / SHARED_RADIO_BYTES_PER_SEC;
    let free = bytes / FREE_RADIO_BYTES_PER_SEC + PAUSE_SETUP_SECS;
    (shared >= free + WORTH_ASKING_SECS).then_some((shared as u32, free as u32))
}

#[cfg(windows)]
pub use windows_impl::{current, pause, Paused};

#[cfg(windows)]
mod windows_impl {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use anyhow::{anyhow, bail};
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::WiFi::*;

    use super::HomeWifi;

    /// How often a pause checks that Windows hasn't reconnected on its own
    const WATCH_EVERY: Duration = Duration::from_millis(500);

    struct Client(HANDLE);

    impl Client {
        fn open() -> Result<Self, anyhow::Error> {
            let mut version = 0;
            let mut handle = HANDLE::default();
            let r = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
            if r != 0 {
                bail!("WLAN service unavailable ({r})");
            }
            Ok(Self(handle))
        }

        fn interfaces(&self) -> Vec<(GUID, WLAN_INTERFACE_STATE)> {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if unsafe { WlanEnumInterfaces(self.0, None, &mut list) } != 0 || list.is_null() {
                return Vec::new();
            }
            let found = unsafe {
                let n = (*list).dwNumberOfItems as usize;
                std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n)
                    .iter()
                    .map(|i| (i.InterfaceGuid, i.isState))
                    .collect()
            };
            unsafe { WlanFreeMemory(list as *const _) };
            found
        }

        fn query<T: Copy>(&self, interface: &GUID, opcode: WLAN_INTF_OPCODE) -> Option<T> {
            let mut size = 0u32;
            let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
            let r = unsafe {
                WlanQueryInterface(self.0, interface, opcode, None, &mut size, &mut data, None)
            };
            if r != 0 || data.is_null() {
                return None;
            }
            let value = (size as usize >= std::mem::size_of::<T>())
                .then(|| unsafe { std::ptr::read_unaligned(data as *const T) });
            unsafe { WlanFreeMemory(data) };
            value
        }

        fn state(&self, interface: &GUID) -> Option<WLAN_INTERFACE_STATE> {
            self.interfaces()
                .into_iter()
                .find(|(g, _)| g == interface)
                .map(|(_, s)| s)
        }

        /// 802.11a and 802.11ac exist on 5 GHz only. An adapter Windows won't
        /// describe counts as capable.
        fn has_5_ghz(&self, interface: &GUID) -> bool {
            let mut capability: *mut WLAN_INTERFACE_CAPABILITY = std::ptr::null_mut();
            let r = unsafe {
                WlanGetInterfaceCapability(self.0, interface, None, &mut capability)
            };
            if r != 0 || capability.is_null() {
                return true;
            }
            let found = unsafe {
                let n = (*capability).dwNumberOfSupportedPhys as usize;
                let phys = &(*capability).dot11PhyTypes;
                phys[..n.min(phys.len())]
                    .iter()
                    .any(|&p| p == dot11_phy_type_ofdm || p == dot11_phy_type_vht)
            };
            unsafe { WlanFreeMemory(capability as *const _) };
            found
        }

        /// The connected interface and what it is connected to
        fn connected(&self) -> Option<(GUID, HomeWifi)> {
            let (interface, _) = self
                .interfaces()
                .into_iter()
                .find(|(_, s)| *s == wlan_interface_state_connected)?;
            let attributes: WLAN_CONNECTION_ATTRIBUTES =
                self.query(&interface, wlan_intf_opcode_current_connection)?;
            let name = &attributes.strProfileName;
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            let channel: u32 = self
                .query(&interface, wlan_intf_opcode_channel_number)
                .unwrap_or(0);
            Some((
                interface,
                HomeWifi {
                    name: String::from_utf16_lossy(&name[..end]),
                    channel,
                    adapter_5_ghz: self.has_5_ghz(&interface),
                },
            ))
        }

        fn disconnect(&self, interface: &GUID) -> u32 {
            unsafe { WlanDisconnect(self.0, interface, None) }
        }

        fn connect(&self, interface: &GUID, profile: &str) -> u32 {
            let profile: Vec<u16> = profile.encode_utf16().chain(Some(0)).collect();
            let parameters = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(profile.as_ptr()),
                dot11BssType: dot11_BSS_type_infrastructure,
                ..Default::default()
            };
            unsafe { WlanConnect(self.0, interface, &parameters, None) }
        }
    }

    impl Drop for Client {
        fn drop(&mut self) {
            unsafe { WlanCloseHandle(self.0, None) };
        }
    }

    /// The Wi-Fi network this PC is connected to right now, if any.
    pub fn current() -> Option<HomeWifi> {
        Client::open().ok()?.connected().map(|(_, wifi)| wifi)
    }

    /// This PC's Wi-Fi, paused. Dropping it reconnects to the same network.
    #[derive(Debug)]
    pub struct Paused {
        interface: GUID,
        network: HomeWifi,
        done: Arc<AtomicBool>,
    }

    impl Paused {
        pub fn network(&self) -> &HomeWifi {
            &self.network
        }
    }

    /// Disconnect this PC from its Wi-Fi network until the result is dropped.
    pub async fn pause() -> Result<Paused, anyhow::Error> {
        tokio::task::spawn_blocking(|| {
            let client = Client::open()?;
            let (interface, network) = client
                .connected()
                .ok_or_else(|| anyhow!("this PC isn't on Wi-Fi"))?;
            let r = client.disconnect(&interface);
            if r != 0 {
                bail!("Windows wouldn't disconnect from {} ({r})", network.name);
            }
            // The radio has to be free before our network starts
            for _ in 0..30 {
                if client.state(&interface) != Some(wlan_interface_state_connected) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            info!(
                "Wi-Fi: paused {} (channel {}) for a faster direct link",
                network.name, network.channel
            );

            // Windows reconnects by itself after a while (43 s in a test),
            // which would pull our network back onto the shared channel
            let done = Arc::new(AtomicBool::new(false));
            let watch = done.clone();
            let name = network.name.clone();
            std::thread::spawn(move || {
                let Ok(client) = Client::open() else { return };
                while !watch.load(Ordering::Relaxed) {
                    std::thread::sleep(WATCH_EVERY);
                    if watch.load(Ordering::Relaxed) {
                        break;
                    }
                    if client.state(&interface) == Some(wlan_interface_state_connected) {
                        info!("Wi-Fi: Windows reconnected to {name} during the transfer; pausing it again");
                        client.disconnect(&interface);
                    }
                }
            });

            Ok(Paused {
                interface,
                network,
                done,
            })
        })
        .await?
    }

    impl Drop for Paused {
        fn drop(&mut self) {
            self.done.store(true, Ordering::Relaxed);
            let interface = self.interface;
            let name = self.network.name.clone();
            // Off the async threads: the WLAN calls can take a moment
            std::thread::spawn(move || {
                let Ok(client) = Client::open() else { return };
                if client.state(&interface) == Some(wlan_interface_state_connected) {
                    return info!("Wi-Fi: already back on {name}");
                }
                match client.connect(&interface, &name) {
                    0 => info!("Wi-Fi: reconnecting to {name}"),
                    r => warn!("Wi-Fi: couldn't reconnect to {name} ({r})"),
                }
            });
        }
    }
}

#[cfg(not(windows))]
pub use other_impl::{current, pause, Paused};

#[cfg(not(windows))]
mod other_impl {
    use super::HomeWifi;

    #[derive(Debug)]
    pub struct Paused;

    impl Paused {
        pub fn network(&self) -> &HomeWifi {
            unreachable!("never created")
        }
    }

    pub fn current() -> Option<HomeWifi> {
        None
    }

    pub async fn pause() -> Result<Paused, anyhow::Error> {
        Err(anyhow::anyhow!("not supported on this system"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_big_transfers_are_worth_pausing_for() {
        assert_eq!(pause_estimate(50_000_000), None);
        assert_eq!(pause_estimate(200_000_000), None);
        // 1 GB: about 1:51 shared, 33 s with the radio free
        assert_eq!(pause_estimate(1_000_000_000), Some((111, 33)));
        let wifi = |channel, adapter_5_ghz| HomeWifi {
            name: "x".into(),
            channel,
            adapter_5_ghz,
        };
        assert!(wifi(7, true).is_2_4_ghz());
        assert!(!wifi(36, true).is_2_4_ghz());
        assert!(wifi(7, true).worth_pausing());
        assert!(!wifi(7, false).worth_pausing());
        assert!(!wifi(36, true).worth_pausing());
    }

    /// Prints what this PC reports; the answer depends on the hardware.
    #[test]
    #[ignore = "depends on this PC's Wi-Fi"]
    #[cfg(windows)]
    fn report_current_wifi() {
        println!("{:?}", current());
    }
}
