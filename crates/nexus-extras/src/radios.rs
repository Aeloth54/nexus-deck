//! The PC's Wi-Fi and Bluetooth: on or off.

use nexus_text::tr;
use windows::Devices::Radios::{Radio as Device, RadioAccessStatus, RadioKind, RadioState};
use windows::core::Result as WinResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    Wifi,
    Bluetooth,
}

/// `None`: the PC doesn't have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

impl Radios {
    pub fn get(&self, radio: Radio) -> Option<bool> {
        match radio {
            Radio::Wifi => self.wifi,
            Radio::Bluetooth => self.bluetooth,
        }
    }
}

fn devices(radio: Radio) -> WinResult<Vec<Device>> {
    let kind = match radio {
        Radio::Wifi => RadioKind::WiFi,
        Radio::Bluetooth => RadioKind::Bluetooth,
    };
    let all = Device::GetRadiosAsync()?.join()?;
    Ok(all
        .into_iter()
        .filter(|r| r.Kind().is_ok_and(|k| k == kind))
        .collect())
}

fn is_on(devices: &[Device]) -> Option<bool> {
    let on = |r: &Device| r.State().is_ok_and(|s| s == RadioState::On);
    (!devices.is_empty()).then(|| devices.iter().any(on))
}

/// It blocks.
pub fn read() -> Radios {
    let state = |radio| {
        devices(radio)
            .inspect_err(|e| tracing::debug!("{radio:?}: {e}"))
            .ok()
            .and_then(|d| is_on(&d))
    };
    Radios {
        wifi: state(Radio::Wifi),
        bluetooth: state(Radio::Bluetooth),
    }
}

/// `None`: the opposite of now. It blocks.
pub fn set(radio: Radio, on: Option<bool>) -> Result<(), String> {
    let name = match radio {
        Radio::Wifi => "Wi-Fi",
        Radio::Bluetooth => "Bluetooth",
    };
    let change = || -> WinResult<Result<(), String>> {
        let devices = devices(radio)?;
        let Some(now) = is_on(&devices) else {
            return Ok(Err(tr!("this PC has no {name}", name = name)));
        };
        let state = match on.unwrap_or(!now) {
            true => RadioState::On,
            false => RadioState::Off,
        };
        let refused = || Ok(Err(tr!("Windows won't let {name} be changed", name = name)));
        if Device::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
            return refused();
        }
        for device in devices {
            if device.SetStateAsync(state)?.join()? != RadioAccessStatus::Allowed {
                return refused();
            }
        }
        Ok(Ok(()))
    };
    change().unwrap_or_else(|e| Err(e.to_string()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Sets each one as it already is: it tests Windows' permission without changing anything.
    #[test]
    #[ignore = "usa Wi-Fi e Bluetooth veri"]
    fn they_can_be_read_and_set() {
        let before = read();
        println!("{before:?}");
        for radio in [Radio::Wifi, Radio::Bluetooth] {
            if let Some(on) = before.get(radio) {
                set(radio, Some(on)).unwrap();
            }
        }
        assert_eq!(read(), before);
    }
}
