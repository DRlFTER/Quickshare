//! Lists nearby Bluetooth LE adverts that look like Quick Share, to see what a
//! phone publishes while it is waiting to receive. Run on Windows:
//! `cargo run -p rqs_lib --example blescan`

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use std::collections::HashSet;
    use std::sync::Mutex;
    use std::time::Duration;

    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEScanningMode,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::DataReader;

    let seen = Mutex::new(HashSet::<String>::new());
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
    watcher.Received(&TypedEventHandler::new(
        move |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let ad = args.Advertisement()?;
            let name = ad.LocalName()?.to_string();
            let mut interesting = name.contains("S24");
            let mut text = String::new();
            for section in ad.DataSections()? {
                let kind = section.DataType()?;
                let buffer = section.Data()?;
                let mut bytes = vec![0u8; buffer.Length()? as usize];
                DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
                // Service data for FEF3 / FE2C (Nearby / Quick Share)
                if kind == 0x16 && bytes.len() >= 2 && matches!(bytes[..2], [0xf3, 0xfe] | [0x2c, 0xfe]) {
                    interesting = true;
                }
                let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                text.push_str(&format!("\n    type 0x{kind:02x} ({} bytes): {hex}", bytes.len()));
            }
            if !interesting {
                return Ok(());
            }
            let line = format!(
                "{:012x} rssi {} kind {:?} name {:?}{}",
                args.BluetoothAddress()?,
                args.RawSignalStrengthInDBm()?,
                args.AdvertisementType()?,
                name,
                text
            );
            if seen.lock().unwrap().insert(line.clone()) {
                println!("{line}");
            }
            Ok(())
        },
    ))?;
    watcher.Start()?;
    println!("Listening for 45 seconds...");
    std::thread::sleep(Duration::from_secs(45));
    watcher.Stop()?;
    println!("Done.");
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
