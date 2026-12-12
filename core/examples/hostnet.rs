//! Hosts the PC's own Wi-Fi network with a fixed name and password, so a phone
//! can join it as ordinary Wi-Fi (and remember it). Same Windows method as the
//! direct link in core/src/hdl/upgrade.rs. Run on Windows:
//! `cargo run -p rqs_lib --example hostnet -- [ssid] [password] [minutes]`

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use std::time::{Duration, Instant};

    use windows::core::HSTRING;
    use windows::Devices::WiFiDirect::{
        WiFiDirectAdvertisementPublisher, WiFiDirectConnectionListener,
        WiFiDirectConnectionRequestedEventArgs, WiFiDirectDevice,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Security::Credentials::PasswordCredential;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let ssid = args.first().cloned().unwrap_or_else(|| "QuickShare-PC".into());
    let password = args.get(1).cloned().unwrap_or_else(|| "quickshare1".into());
    let minutes: u64 = args.get(2).and_then(|m| m.parse().ok()).unwrap_or(15);

    // Register each phone that joins, so Windows doesn't drop it every ~2 min
    let clients = std::sync::Arc::new(std::sync::Mutex::new(Vec::<WiFiDirectDevice>::new()));
    let listener = WiFiDirectConnectionListener::new()?;
    let held = clients.clone();
    listener.ConnectionRequested(&TypedEventHandler::<
        WiFiDirectConnectionListener,
        WiFiDirectConnectionRequestedEventArgs,
    >::new(move |_, args| {
        if let Some(args) = args.as_ref() {
            let id = args.GetConnectionRequest()?.DeviceInformation()?.Id()?;
            match WiFiDirectDevice::FromIdAsync(&id).and_then(|op| op.get()) {
                Ok(device) => {
                    println!("phone joined and registered with Windows");
                    held.lock().unwrap().push(device);
                }
                Err(e) => println!("phone joined, couldn't register it: {e}"),
            }
        }
        Ok(())
    }))?;

    let publisher = WiFiDirectAdvertisementPublisher::new()?;
    let advertisement = publisher.Advertisement()?;
    advertisement.SetIsAutonomousGroupOwnerEnabled(true)?;
    let legacy = advertisement.LegacySettings()?;
    legacy.SetIsEnabled(true)?;
    legacy.SetSsid(&HSTRING::from(ssid.as_str()))?;
    let credential = PasswordCredential::new()?;
    credential.SetPassword(&HSTRING::from(password.as_str()))?;
    legacy.SetPassphrase(&credential)?;
    publisher.Start()?;

    let started = Instant::now();
    let mut last = None;
    while started.elapsed() < Duration::from_secs(minutes * 60) {
        let status = publisher.Status()?;
        if last != Some(status) {
            println!("network {ssid:?} password {password:?}: {status:?}");
            last = Some(status);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    publisher.Stop()?;
    println!("stopped");
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
