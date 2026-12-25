//! The network: how the PC is connected, the Wi-Fi around, the VPNs of Windows.
//! The functions block, except `link`.

use serde::Serialize;
use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use windows::Devices::WiFi::{
    WiFiAccessStatus, WiFiAdapter, WiFiAvailableNetwork, WiFiConnectionStatus, WiFiReconnectionKind,
};
use windows::Networking::Connectivity::{NetworkAuthenticationType, NetworkInformation};
use windows::Security::Credentials::PasswordCredential;
use windows::Win32::NetworkManagement::Rras::{
    RASCONNW, RASENTRYNAMEW, RasEnumConnectionsW, RasEnumEntriesW,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::{HSTRING, PCWSTR, Result as WinResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Wire,
    Wifi,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    pub kind: Kind,
    pub name: String,
}

/// The connection to the internet in use.
pub fn link() -> Link {
    let now = || -> WinResult<Link> {
        let profile = NetworkInformation::GetInternetConnectionProfile()?;
        let wifi = profile.IsWlanConnectionProfile()?;
        Ok(Link {
            kind: if wifi { Kind::Wifi } else { Kind::Wire },
            name: profile.ProfileName()?.to_string_lossy(),
        })
    };
    // Without a connection there is no profile.
    now().unwrap_or(Link {
        kind: Kind::None,
        name: String::new(),
    })
}

/// Why something about the Wi-Fi didn't work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Trouble {
    /// The PC has no Wi-Fi.
    Missing,
    /// Windows wants the permission for the location.
    Denied,
    /// The network isn't there any more.
    Gone,
    Password,
    Failed,
}

fn failed(e: windows::core::Error) -> Trouble {
    tracing::warn!("Wi-Fi: {e}");
    Trouble::Failed
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Network {
    pub name: String,
    /// From 0 to 4.
    pub bars: u8,
    pub secured: bool,
    pub on: bool,
    /// `2.4`, `5` or `6`.
    pub ghz: &'static str,
}

fn adapter() -> Result<WiFiAdapter, Trouble> {
    let open = || -> WinResult<Result<WiFiAdapter, Trouble>> {
        // Without an adapter there is no need to ask for the permission.
        let all = windows::Devices::Enumeration::DeviceInformation::FindAllAsyncAqsFilter(
            &WiFiAdapter::GetDeviceSelector()?,
        )?
        .join()?;
        if all.Size()? == 0 {
            return Ok(Err(Trouble::Missing));
        }
        if WiFiAdapter::RequestAccessAsync()?.join()? != WiFiAccessStatus::Allowed {
            return Ok(Err(Trouble::Denied));
        }
        let id = all.GetAt(0)?.Id()?;
        Ok(Ok(WiFiAdapter::FromIdAsync(&id)?.join()?))
    };
    open().unwrap_or_else(|e| Err(failed(e)))
}

fn band(khz: i32) -> &'static str {
    match khz {
        5_925_000.. => "6",
        4_900_000.. => "5",
        _ => "2.4",
    }
}

fn joined(adapter: &WiFiAdapter) -> WinResult<String> {
    let profile = adapter
        .NetworkAdapter()?
        .GetConnectedProfileAsync()?
        .join()?;
    let details = profile.WlanConnectionProfileDetails()?;
    Ok(details.GetConnectedSsid()?.to_string_lossy())
}

/// The strongest signal of each network.
fn around(adapter: &WiFiAdapter) -> WinResult<BTreeMap<String, WiFiAvailableNetwork>> {
    let mut all = BTreeMap::new();
    for found in adapter.NetworkReport()?.AvailableNetworks()? {
        let name = found.Ssid()?.to_string_lossy();
        let level = found.NetworkRssiInDecibelMilliwatts()?;
        let better = match all.get(&name) {
            Some(old) => {
                let old: &WiFiAvailableNetwork = old;
                level > old.NetworkRssiInDecibelMilliwatts()?
            }
            None => !name.trim().is_empty(),
        };
        if better {
            all.insert(name, found);
        }
    }
    Ok(all)
}

/// It takes a few seconds.
pub fn networks() -> Result<Vec<Network>, Trouble> {
    let adapter = adapter()?;
    let look = || -> WinResult<Vec<Network>> {
        adapter.ScanAsync()?.join()?;
        let now = joined(&adapter).unwrap_or_default();
        let mut list = Vec::new();
        for (name, found) in around(&adapter)? {
            let lock = found.SecuritySettings()?.NetworkAuthenticationType()?;
            let open = [
                NetworkAuthenticationType::None,
                NetworkAuthenticationType::Open80211,
            ];
            list.push(Network {
                on: name == now,
                bars: found.SignalBars()?.min(4),
                secured: !open.contains(&lock),
                ghz: band(found.ChannelCenterFrequencyInKilohertz()?),
                name,
            });
        }
        list.sort_by_key(|n| (!n.on, std::cmp::Reverse(n.bars)));
        Ok(list)
    };
    look().map_err(failed)
}

/// Without a password it uses the one Windows remembers.
pub fn join(name: &str, password: Option<&str>) -> Result<(), Trouble> {
    let adapter = adapter()?;
    let go = || -> WinResult<Result<(), Trouble>> {
        let all = around(&adapter)?;
        let Some(network) = all.get(name) else {
            return Ok(Err(Trouble::Gone));
        };
        let again = WiFiReconnectionKind::Automatic;
        let done = match password {
            Some(password) => {
                let secret = PasswordCredential::new()?;
                secret.SetPassword(&HSTRING::from(password))?;
                adapter.ConnectWithPasswordCredentialAsync(network, again, &secret)?
            }
            None => adapter.ConnectAsync(network, again)?,
        };
        Ok(match done.join()?.ConnectionStatus()? {
            WiFiConnectionStatus::Success => Ok(()),
            WiFiConnectionStatus::InvalidCredential => Err(Trouble::Password),
            WiFiConnectionStatus::NetworkNotAvailable => Err(Trouble::Gone),
            WiFiConnectionStatus::AccessRevoked => Err(Trouble::Denied),
            _ => Err(Trouble::Failed),
        })
    };
    go().unwrap_or_else(|e| Err(failed(e)))
}

pub fn part() -> Result<(), Trouble> {
    adapter()?.Disconnect().map_err(failed)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Vpn {
    pub name: String,
    pub on: bool,
}

/// Asks twice: first how many, then the list. `size` is the field where Windows wants the size.
fn list<T: Default + Clone>(
    size: fn(&mut T),
    ask: impl Fn(*mut T, &mut u32, &mut u32) -> u32,
) -> Vec<T> {
    let mut all = vec![T::default(); 1];
    for _ in 0..3 {
        size(&mut all[0]);
        let mut bytes = (all.len() * size_of::<T>()) as u32;
        let mut count = 0;
        match ask(all.as_mut_ptr(), &mut bytes, &mut count) {
            0 => {
                all.truncate(count as usize);
                return all;
            }
            // Too small: `bytes` says how much it takes.
            603 => all.resize(
                (bytes as usize).div_ceil(size_of::<T>()).max(1),
                T::default(),
            ),
            e => {
                tracing::warn!("VPN list: error {e}");
                break;
            }
        }
    }
    Vec::new()
}

fn word(letters: &[u16]) -> String {
    let end = letters
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(letters.len());
    String::from_utf16_lossy(&letters[..end])
}

/// Those set up in Windows. The ones with their own program aren't here.
pub fn vpns() -> Vec<Vpn> {
    let entries: Vec<RASENTRYNAMEW> = list(
        |e: &mut RASENTRYNAMEW| e.dwSize = size_of::<RASENTRYNAMEW>() as u32,
        // SAFETY: the pointers are to a list of `bytes` bytes and to two numbers, alive for the call.
        |all, bytes, count| unsafe {
            RasEnumEntriesW(PCWSTR::null(), PCWSTR::null(), Some(all), bytes, count)
        },
    );
    let open: Vec<RASCONNW> = list(
        |c: &mut RASCONNW| c.dwSize = size_of::<RASCONNW>() as u32,
        // SAFETY: as above.
        |all, bytes, count| unsafe { RasEnumConnectionsW(Some(all), bytes, count) },
    );
    // Copied before use: these structures aren't aligned.
    let open: Vec<String> = open.iter().map(|c| word(&{ c.szEntryName })).collect();
    let mut all: Vec<Vpn> = entries
        .iter()
        .map(|e| word(&{ e.szEntryName }))
        .map(|name| Vpn {
            on: open.contains(&name),
            name,
        })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all.dedup();
    all
}

/// With the name and password that Windows remembers. In case of error, its number.
pub fn vpn(name: &str, on: bool) -> Result<(), i32> {
    if !vpns().iter().any(|v| v.name == name) {
        return Err(623);
    }
    let mut command = std::process::Command::new("rasdial.exe");
    command.arg(name);
    if !on {
        command.arg("/disconnect");
    }
    // Without an input it fails instead of waiting for a password.
    let done = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
    match done.map(|s| s.code().unwrap_or(-1)) {
        Ok(0) => Ok(()),
        Ok(code) => Err(code),
        Err(e) => {
            tracing::warn!("rasdial: {e}");
            Err(-1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_and_names() {
        assert_eq!(
            [band(2_437_000), band(5_180_000), band(5_975_000)],
            ["2.4", "5", "6"]
        );
        assert_eq!(word(&[72, 105, 0, 9]), "Hi");
    }

    /// Whatever this PC has, the answers must make sense.
    #[test]
    fn this_pc_answers() {
        let link = link();
        assert_eq!(link.kind == Kind::None, link.name.is_empty());
        assert!(vpns().iter().all(|v| !v.name.is_empty()));
        assert_eq!(vpn("a VPN that isn't there", true), Err(623));
    }
}
