//! Lists the Bluetooth (RFCOMM) services a paired phone offers right now.
//! `cargo run -p rqs_lib --example rfcommprobe -- 001122AABBCC`

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothDevice};

    let address = std::env::args().nth(1).expect("Bluetooth address, 12 hex digits");
    let address = u64::from_str_radix(&address, 16).expect("hex address");

    let device = BluetoothDevice::FromBluetoothAddressAsync(address)?.get()?;
    println!(
        "device {:?}, connection {:?}",
        device.Name()?.to_string(),
        device.ConnectionStatus()?
    );

    let found = device
        .GetRfcommServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)?
        .get()?;
    println!("result: {:?}", found.Error()?);
    for service in found.Services()? {
        let id = service.ServiceId()?;
        println!("service {:?}  {}", id.Uuid()?, id.AsString()?);
    }
    println!("Done.");
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
