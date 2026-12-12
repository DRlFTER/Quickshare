//! Finds a phone's Quick Share BLE advert (service data FEF3), connects to it
//! over Bluetooth LE and lists its GATT services and characteristics. Used to
//! check whether the phone runs the Nearby "Weave" GATT socket (service FEF3,
//! characteristics 00000100-0004-1000-8000-001A11000101 / ...0102) while its
//! share sheet is open. Run on Windows:
//! `cargo run -p rqs_lib --example gattprobe`

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEScanningMode,
    };
    use windows::Devices::Bluetooth::GenericAttributeProfile::GattCommunicationStatus;
    use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothLEDevice};
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::DataReader;

    // (address, address type, advert hex) of FEF3 adverts as they arrive
    let (tx, rx) = mpsc::channel();
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
    watcher.SetAllowExtendedAdvertisements(true)?;
    watcher.Received(&TypedEventHandler::new(
        move |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            for section in args.Advertisement()?.DataSections()? {
                let buffer = section.Data()?;
                let mut bytes = vec![0u8; buffer.Length()? as usize];
                DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
                if section.DataType()? == 0x16 && bytes.starts_with(&[0xf3, 0xfe]) {
                    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                    let _ = tx.send((
                        args.BluetoothAddress()?,
                        args.BluetoothAddressType()?,
                        args.RawSignalStrengthInDBm()?,
                        format!("{:?} connectable={} scannable={} {hex}", args.AdvertisementType()?, args.IsConnectable()?, args.IsScannable()?),
                    ));
                }
            }
            Ok(())
        },
    ))?;
    watcher.Start()?;
    println!("Scanning for a Quick Share (FEF3) advert for up to 90 s...");

    let deadline = Instant::now() + Duration::from_secs(90);
    let mut tried = std::collections::HashSet::new();
    let mut found_weave = false;
    while Instant::now() < deadline && !found_weave {
        let Ok((addr, kind, rssi, hex)) = rx.recv_timeout(Duration::from_secs(1)) else {
            continue;
        };
        if !tried.insert(addr) {
            continue;
        }
        println!("\nadvert from {addr:012x} ({kind:?}) rssi {rssi}: {hex}");
        let device = match BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(
            addr, kind,
        )
        .and_then(|op| op.get())
        {
            Ok(d) => d,
            Err(e) => {
                println!("  could not open device: {e}");
                continue;
            }
        };
        println!("  name {:?}", device.Name().unwrap_or_default().to_string());
        let started = Instant::now();
        let result = match device
            .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| op.get())
        {
            Ok(r) => r,
            Err(e) => {
                println!("  GATT query failed: {e}");
                continue;
            }
        };
        let status = result.Status()?;
        println!("  GATT status {:?} after {:?}", status, started.elapsed());
        if status != GattCommunicationStatus::Success {
            if let Ok(code) = result.ProtocolError() {
                println!("  protocol error {code:?}");
            }
            continue;
        }
        for service in result.Services()? {
            let uuid = format!("{:?}", service.Uuid()?).to_lowercase();
            println!("  service {uuid}");
            let Ok(chars) = service
                .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
                .and_then(|op| op.get())
            else {
                println!("    (could not list characteristics)");
                continue;
            };
            if chars.Status()? != GattCommunicationStatus::Success {
                println!("    characteristics status {:?}", chars.Status()?);
                continue;
            }
            for c in chars.Characteristics()? {
                let cu = format!("{:?}", c.Uuid()?).to_lowercase();
                let props = c.CharacteristicProperties()?.0;
                let mut names = Vec::new();
                for (bit, name) in [
                    (0x02, "read"),
                    (0x04, "write-no-resp"),
                    (0x08, "write"),
                    (0x10, "notify"),
                    (0x20, "indicate"),
                ] {
                    if props & bit != 0 {
                        names.push(name);
                    }
                }
                println!("    char {cu} [{}]", names.join(", "));
                if cu.starts_with("00000100-0004-1000-8000-001a1100010") {
                    found_weave = true;
                }
            }
        }
        if let Ok(session) = windows::Devices::Bluetooth::GenericAttributeProfile::GattSession::FromDeviceIdAsync(&device.BluetoothDeviceId()?).and_then(|op| op.get()) {
            println!("  max PDU size {}", session.MaxPduSize().unwrap_or(0));
        }
        let _ = device.Close();
    }
    watcher.Stop()?;
    println!(
        "\n{}",
        if found_weave {
            "RESULT: Weave GATT socket found on the phone."
        } else {
            "RESULT: no Weave GATT socket seen."
        }
    );
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
