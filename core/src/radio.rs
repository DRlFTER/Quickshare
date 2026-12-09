//! Turning the Bluetooth radio on, through Windows.Devices.Radios (the same API
//! behind the Bluetooth toggle in Settings).

/// Result of trying to make sure Bluetooth is on.
#[derive(Debug, PartialEq)]
pub enum BluetoothPower {
    AlreadyOn,
    TurnedOn,
}

#[cfg(windows)]
pub fn ensure_bluetooth_on() -> Result<BluetoothPower, anyhow::Error> {
    use anyhow::{anyhow, bail};
    use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

    let access = Radio::RequestAccessAsync()?.get()?;
    if access != RadioAccessStatus::Allowed {
        bail!(
            "Windows won't let apps switch radios ({access:?}). Turn on \"Let apps control \
             device radios\" in Settings > Privacy & security > Radios"
        );
    }

    let radios = Radio::GetRadiosAsync()?.get()?;
    for i in 0..radios.Size()? {
        let radio = radios.GetAt(i)?;
        if radio.Kind()? != RadioKind::Bluetooth {
            continue;
        }
        if radio.State()? == RadioState::On {
            return Ok(BluetoothPower::AlreadyOn);
        }
        let res = radio.SetStateAsync(RadioState::On)?.get()?;
        if res != RadioAccessStatus::Allowed {
            bail!("Windows refused to turn Bluetooth on ({res:?})");
        }
        // The stack takes a moment before scanning works
        for _ in 0..20 {
            if radio.State()? == RadioState::On {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
        return Ok(BluetoothPower::TurnedOn);
    }

    Err(anyhow!("no Bluetooth radio found"))
}

#[cfg(not(windows))]
pub fn ensure_bluetooth_on() -> Result<BluetoothPower, anyhow::Error> {
    Ok(BluetoothPower::AlreadyOn)
}
