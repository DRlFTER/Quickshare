use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdns_sd::{AddrType, ServiceDaemon, ServiceInfo};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::Receiver;
use tokio::sync::watch;
use tokio::time::{interval_at, Instant};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::utils::{gen_mdns_endpoint_info, gen_mdns_name, DeviceType};

const INNER_NAME: &str = "MDnsServer";
/// How long `Visibility::Temporarily` lasts
const TICK_INTERVAL: Duration = Duration::from_secs(10 * 60);
const REANNOUNCE_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Visibility {
    Visible = 0,
    Invisible = 1,
    Temporarily = 2,
}

#[allow(dead_code)]
impl Visibility {
    pub fn from_raw_value(value: u64) -> Self {
        match value {
            0 => Visibility::Visible,
            1 => Visibility::Invisible,
            2 => Visibility::Temporarily,
            _ => unreachable!(),
        }
    }
}

/// Service types we announce. The classic Nearby one, plus `_quickshare._tcp`,
/// which current Quick Share builds (seen on a Galaxy S24, Dec 2026) browse for
/// instead of the classic type.
const SERVICE_TYPES: [&str; 2] = ["_FC9F5ED42C8A._tcp.local.", "_quickshare._tcp.local."];

pub struct MDnsServer {
    daemon: ServiceDaemon,
    services: Vec<ServiceInfo>,
    ble_receiver: Receiver<()>,
    visibility_sender: Arc<Mutex<watch::Sender<Visibility>>>,
    visibility_receiver: watch::Receiver<Visibility>,
    renamed: watch::Receiver<()>,
    endpoint_id: [u8; 4],
    service_port: u16,
    /// Whether the records are announced right now
    registered: std::sync::atomic::AtomicBool,
}

impl MDnsServer {
    pub fn new(
        endpoint_id: [u8; 4],
        service_port: u16,
        ble_receiver: Receiver<()>,
        visibility_sender: Arc<Mutex<watch::Sender<Visibility>>>,
        visibility_receiver: watch::Receiver<Visibility>,
        renamed: watch::Receiver<()>,
    ) -> Result<Self, anyhow::Error> {
        let services = Self::build_services(endpoint_id, service_port, DeviceType::Laptop)?;

        let daemon = ServiceDaemon::new()?;
        crate::utils::skip_unusable_interfaces(&daemon);

        Ok(Self {
            daemon,
            services,
            ble_receiver,
            visibility_sender,
            visibility_receiver,
            renamed,
            endpoint_id,
            service_port,
            registered: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn lan_disabled() -> bool {
        crate::utils::direct_only()
    }

    fn register_all(&self) -> Result<(), anyhow::Error> {
        if Self::lan_disabled() {
            return Ok(());
        }
        for si in &self.services {
            self.daemon.register(si.clone())?;
        }
        self.registered
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn resend_all(&self) -> Result<(), anyhow::Error> {
        if Self::lan_disabled() || !self.registered.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        for si in &self.services {
            self.daemon.register_resend(si.get_fullname())?;
        }
        Ok(())
    }

    fn unregister_all(&self) -> Result<(), anyhow::Error> {
        if !self.registered.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        for si in &self.services {
            let receiver = self.daemon.unregister(si.get_fullname())?;
            if let Ok(event) = receiver.recv() {
                debug!("{INNER_NAME}: unregistered {}: {:?}", si.get_fullname(), event);
            }
        }
        Ok(())
    }

    pub async fn run(&mut self, ctk: CancellationToken) -> Result<(), anyhow::Error> {
        info!("{INNER_NAME}: service starting");
        let monitor = self.daemon.monitor()?;
        let mut visibility = *self.visibility_receiver.borrow();
        let mut interval = interval_at(Instant::now() + TICK_INTERVAL, TICK_INTERVAL);
        // Android only picks up mDNS records it sees while its share sheet is
        // scanning. Re-announce regularly so we don't depend on the BLE trigger.
        let mut reannounce = interval_at(Instant::now() + REANNOUNCE_INTERVAL, REANNOUNCE_INTERVAL);

        loop {
            tokio::select! {
                _ = ctk.cancelled() => {
                    info!("{INNER_NAME}: tracker cancelled, breaking");
                    break;
                }
                _ = reannounce.tick() => {
                    if visibility != Visibility::Invisible {
                        trace!("{INNER_NAME}: periodic re-announce");
                        self.resend_all()?;
                    }
                }
                r = monitor.recv_async() => {
                    match r {
                        Ok(_) => continue,
                        Err(err) => return Err(err.into()),
                    }
                },
                _ = self.visibility_receiver.changed() => {
                    visibility = *self.visibility_receiver.borrow_and_update();

                    debug!("{INNER_NAME}: visibility changed: {visibility:?}");
                    match visibility {
                        Visibility::Visible => self.register_all()?,
                        Visibility::Invisible => self.unregister_all()?,
                        Visibility::Temporarily => {
                            self.register_all()?;
                            interval.reset();
                        }
                    }
                }
                Ok(()) = self.renamed.changed() => {
                    // Withdraw the old records so phones drop the old name
                    let visible = visibility != Visibility::Invisible;
                    self.unregister_all()?;
                    self.services = Self::build_services(
                        self.endpoint_id,
                        self.service_port,
                        DeviceType::Laptop,
                    )?;
                    if visible {
                        self.register_all()?;
                    }
                }
                r = self.ble_receiver.recv() => {
                    if r.is_err() || visibility == Visibility::Invisible {
                        continue;
                    }

                    // Android can miss a service that was announced before its
                    // share sheet started scanning, so re-announce when a nearby
                    // device starts sharing.
                    debug!("{INNER_NAME}: ble_receiver: got event");
                    self.resend_all()?;
                },
                _ = interval.tick() => {
                    if visibility != Visibility::Temporarily {
                        continue;
                    }

                    self.unregister_all()?;
                    let _ = self.visibility_sender.lock().unwrap().send(Visibility::Invisible);
                }
            }
        }

        // We're shutting down
        self.unregister_all()?;
        info!("{INNER_NAME}: services unregistered");

        Ok(())
    }

    fn build_services(
        endpoint_id: [u8; 4],
        service_port: u16,
        device_type: DeviceType,
    ) -> Result<Vec<ServiceInfo>, anyhow::Error> {
        let name = gen_mdns_name(endpoint_id);
        // Name shown on the phone, and a DNS-safe host name for the mDNS A record
        let display_name = crate::utils::device_name();
        let mdns_host = crate::utils::mdns_host_name();
        info!("Broadcasting as {display_name} ({mdns_host})");
        let endpoint_info = gen_mdns_endpoint_info(device_type as u8, &display_name);

        SERVICE_TYPES
            .iter()
            .map(|ty| {
                let properties = [("n", endpoint_info.clone())];
                Ok(ServiceInfo::new(
                    ty,
                    &name,
                    &mdns_host,
                    "",
                    service_port,
                    &properties[..],
                )?
                .enable_addr_auto(AddrType::V4))
            })
            .collect()
    }
}
