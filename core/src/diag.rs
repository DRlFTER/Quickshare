//! Discovery diagnostics: shows which Bluetooth LE adverts and mDNS packets
//! actually reach this PC. Run it, then open the Quick Share sheet on the phone.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use btleplug::api::{Central, CentralEvent, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::Manager;
use futures::StreamExt;
use socket2::{Domain, Protocol, Socket, Type};

const QS_UUID: &str = "0000fe2c-0000-1000-8000-00805f9b34fb";

pub async fn run() -> anyhow::Result<()> {
    let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(45);
    let watch_ip: Option<Ipv4Addr> = std::env::args().nth(3).and_then(|s| s.parse().ok());
    println!("Listening for {secs}s. Open Quick Share on the phone now and keep the share sheet open.");
    if let Some(ip) = watch_ip {
        println!("Highlighting traffic from {ip}");
    }

    tokio::spawn(ble_task());
    tokio::task::spawn_blocking(move || mdns_task(watch_ip));

    tokio::time::sleep(Duration::from_secs(secs)).await;
    println!("\nDone.");
    std::process::exit(0);
}

async fn ble_task() {
    let res: anyhow::Result<()> = async {
        let manager = Manager::new().await?;
        let adapters = manager.adapters().await?;
        let adapter = adapters.into_iter().next().ok_or_else(|| anyhow::anyhow!("no BLE adapter"))?;
        println!("[BLE] adapter: {}", adapter.adapter_info().await.unwrap_or_default());
        let mut events = adapter.events().await?;
        adapter.start_scan(ScanFilter::default()).await?;

        let mut total = 0u64;
        let mut devices: HashMap<String, u64> = HashMap::new();
        let mut last_summary = Instant::now();
        while let Some(e) = events.next().await {
            total += 1;
            match &e {
                CentralEvent::ServiceDataAdvertisement { id, service_data } => {
                    for (uuid, data) in service_data {
                        let u = uuid.to_string();
                        if u == QS_UUID {
                            println!("[BLE] *** Quick Share beacon from {id}: {} bytes {:02x?}", data.len(), data);
                        }
                    }
                }
                CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id) => {
                    *devices.entry(format!("{id:?}")).or_default() += 1;
                    if let Ok(p) = adapter.peripheral(id).await {
                        if let Ok(Some(props)) = p.properties().await {
                            if props.service_data.keys().any(|k| k.to_string() == QS_UUID)
                                || props.services.iter().any(|k| k.to_string() == QS_UUID)
                            {
                                println!("[BLE] *** device {:?} name={:?} advertises FE2C", id, props.local_name);
                            }
                        }
                    }
                }
                _ => {}
            }
            if last_summary.elapsed() > Duration::from_secs(10) {
                println!("[BLE] {total} events so far, {} distinct devices", devices.len());
                last_summary = Instant::now();
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = res {
        println!("[BLE] error: {e}");
    }
}

fn mdns_task(watch_ip: Option<Ipv4Addr>) {
    let res: anyhow::Result<()> = (|| {
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        sock.set_reuse_address(true)?;
        sock.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 5353).into())?;
        let mdns_group = Ipv4Addr::new(224, 0, 0, 251);
        // Join on every non-loopback IPv4 interface
        for ifa in if_addrs()? {
            let _ = sock.join_multicast_v4(&mdns_group, &ifa);
            println!("[mDNS] joined 224.0.0.251 on {ifa}");
        }
        let sock: std::net::UdpSocket = sock.into();
        let mut buf = [0u8; 9000];
        let mut seen_hosts: HashMap<Ipv4Addr, u64> = HashMap::new();
        loop {
            let (n, src) = sock.recv_from(&mut buf)?;
            let ip = match src.ip() {
                std::net::IpAddr::V4(v4) => v4,
                _ => continue,
            };
            let count = seen_hosts.entry(ip).or_default();
            *count += 1;
            let names = dns_names(&buf[..n]);
            let interesting = names.iter().any(|n| { let u = n.to_ascii_uppercase(); u.contains("FC9F5ED42C8A") || u.contains("QUICKSHARE") });
            let watched = watch_ip == Some(ip);
            if interesting || watched || *count == 1 {
                let flags = if buf.len() > 3 && (buf[2] & 0x80) != 0 { "response" } else { "query" };
                println!(
                    "[mDNS] {}{} {flags} from {src}: {}",
                    if interesting { "*** QUICK SHARE " } else { "" },
                    if watched { "(watched)" } else { "" },
                    names.join(", ")
                );
            }
        }
    })();
    if let Err(e) = res {
        println!("[mDNS] error: {e}");
    }
}

fn if_addrs() -> anyhow::Result<Vec<Ipv4Addr>> {
    // Use the OS routing trick: pick the address used to reach the LAN gateway,
    // plus anything mdns-sd's if-addrs crate would see.
    let mut out = vec![];
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if s.connect("192.168.1.1:9").is_ok() {
            if let Ok(std::net::SocketAddr::V4(a)) = s.local_addr() {
                out.push(*a.ip());
            }
        }
    }
    if out.is_empty() {
        out.push(Ipv4Addr::UNSPECIFIED);
    }
    Ok(out)
}

/// Extract question/answer names from a DNS packet (best effort, handles compression).
fn dns_names(p: &[u8]) -> Vec<String> {
    let mut out = vec![];
    if p.len() < 12 {
        return out;
    }
    let qd = u16::from_be_bytes([p[4], p[5]]) as usize;
    let an = u16::from_be_bytes([p[6], p[7]]) as usize;
    let mut pos = 12;
    for i in 0..(qd + an).min(20) {
        let (name, next) = match read_name(p, pos) {
            Some(v) => v,
            None => break,
        };
        pos = next;
        if i < qd {
            pos += 4;
            out.push(format!("?{name}"));
        } else {
            if pos + 10 > p.len() {
                break;
            }
            let rdlen = u16::from_be_bytes([p[pos + 8], p[pos + 9]]) as usize;
            pos += 10 + rdlen;
            out.push(name);
        }
    }
    out.dedup();
    out
}

fn read_name(p: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut labels = vec![];
    let mut end = None;
    let mut jumps = 0;
    loop {
        let len = *p.get(pos)? as usize;
        if len == 0 {
            pos += 1;
            break;
        }
        if len & 0xC0 == 0xC0 {
            let ptr = ((len & 0x3F) << 8) | *p.get(pos + 1)? as usize;
            if end.is_none() {
                end = Some(pos + 2);
            }
            jumps += 1;
            if jumps > 10 {
                return None;
            }
            pos = ptr;
            continue;
        }
        labels.push(String::from_utf8_lossy(p.get(pos + 1..pos + 1 + len)?).into_owned());
        pos += 1 + len;
    }
    Some((labels.join("."), end.unwrap_or(pos)))
}
