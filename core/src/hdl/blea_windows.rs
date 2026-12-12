//! Bluetooth LE "I'm sharing" beacon. Android keeps quiet on the network until
//! it hears this, so without it a phone rarely shows up in the device list.

use tokio_util::sync::CancellationToken;
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementDataSection, BluetoothLEAdvertisementPublisher,
    BluetoothLEAdvertisementPublisherStatus,
};
use windows::Storage::Streams::DataWriter;

const INNER_NAME: &str = "BleAdvertiser";

/// AD type "Service Data - 16-bit UUID"
const SERVICE_DATA_16: u8 = 0x16;

/// The FE2C service UUID (little endian) followed by the same payload the Linux
/// advertiser uses.
const PAYLOAD: [u8; 26] = [
    0x2C, 0xFE, 252, 18, 142, 1, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 45, 91, 160, 225, 216, 117, 36,
    202, 0,
];

fn start() -> windows::core::Result<BluetoothLEAdvertisementPublisher> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(&PAYLOAD)?;
    let section =
        BluetoothLEAdvertisementDataSection::Create(SERVICE_DATA_16, &writer.DetachBuffer()?)?;

    let publisher = BluetoothLEAdvertisementPublisher::new()?;
    publisher.Advertisement()?.DataSections()?.Append(&section)?;
    publisher.Start()?;
    Ok(publisher)
}

/// Advertise until cancelled.
pub async fn run(ctk: CancellationToken) {
    if crate::radio::bluetooth_faked_off() {
        return;
    }
    let publisher = match start() {
        Ok(p) => p,
        Err(e) => {
            warn!("{INNER_NAME}: couldn't advertise, phones may not appear: {e}");
            return;
        }
    };

    // Start() only queues the request, so check what became of it
    tokio::select! {
        _ = ctk.cancelled() => {}
        _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {
            match publisher.Status() {
                Ok(BluetoothLEAdvertisementPublisherStatus::Started) => {
                    info!("{INNER_NAME}: advertising")
                }
                status => warn!("{INNER_NAME}: not advertising: {status:?}"),
            }
            ctk.cancelled().await;
        }
    }

    let _ = publisher.Stop();
}
