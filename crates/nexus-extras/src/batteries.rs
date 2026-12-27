//! Batteries of Bluetooth devices (Windows keeps them) and Razer ones (asked of the dongle).

use nexus_text::tr;
use std::ffi::c_void;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::core::{GUID, PCWSTR};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battery {
    /// The same as the Python app: Bluetooth address or `VID_..&PID_..`.
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    /// Da 0 a 100.
    pub level: u8,
    pub charging: bool,
}

const fn key(guid: u128, pid: u32) -> DEVPROPKEY {
    DEVPROPKEY {
        fmtid: GUID::from_u128(guid),
        pid,
    }
}
const BATTERY: DEVPROPKEY = key(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5, 2);
const FRIENDLY_NAME: DEVPROPKEY = key(0xA45C254E_DF1C_4EFD_8020_67D146A850E0, 14);
const DESCRIPTION: DEVPROPKEY = key(0xA45C254E_DF1C_4EFD_8020_67D146A850E0, 2);
const INSTANCE: DEVPROPKEY = key(0x78C34FC8_104A_4ACA_9EA4_524D52996E57, 256);
/// The charge stays in memory even with the device off: this tells whether it's connected now.
const CONNECTED: DEVPROPKEY = key(0x83DA6326_97A6_4088_9453_A1923F573B29, 15);

struct Devices(HDEVINFO);

impl Drop for Devices {
    fn drop(&mut self) {
        // SAFETY: list opened by `SetupDiGetClassDevsW`, closed only once.
        let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

pub fn bluetooth() -> Vec<Battery> {
    let mut found = Vec::new();
    // SAFETY: `info` declares its size and the list stays valid until the end.
    unsafe {
        let flags = DIGCF_PRESENT | DIGCF_ALLCLASSES;
        // All Bluetooth devices sit under these two branches.
        for branch in [windows::core::w!("BTHENUM"), windows::core::w!("BTHLE")] {
            let Ok(list) = SetupDiGetClassDevsW(None, branch, None, flags).map(Devices) else {
                continue;
            };
            for i in 0.. {
                let mut info = SP_DEVINFO_DATA {
                    cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInfo(list.0, i, &mut info).is_err() {
                    break;
                }
                let get = |key: &DEVPROPKEY| property(list.0, &info, key);
                let Some(level) = get(&BATTERY).and_then(|b| b.first().copied()) else {
                    continue;
                };
                if !get(&CONNECTED).is_some_and(|b| b.first().is_some_and(|v| *v != 0)) {
                    continue;
                }
                let name = get(&FRIENDLY_NAME)
                    .or_else(|| get(&DESCRIPTION))
                    .map(|b| text(&b));
                let name = name.unwrap_or_else(|| tr!("Device").into());
                let instance = get(&INSTANCE).map(|b| text(&b)).unwrap_or_default();
                let id = address(&instance).unwrap_or(instance);
                if found.iter().all(|b: &Battery| b.id != id) {
                    let kind = kind(&name);
                    found.push(Battery {
                        id,
                        name,
                        kind,
                        level: level.min(100),
                        charging: false,
                    });
                }
            }
        }
    }
    found.sort_by_key(|b| b.name.to_lowercase());
    found
}

unsafe fn property(list: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut buffer = [0u8; 512];
    let (mut kind, mut size) = (DEVPROPTYPE::default(), 0u32);
    // SAFETY: the wrapper passes the size of the buffer; `size` tells how much was written.
    unsafe {
        SetupDiGetDevicePropertyW(
            list,
            info,
            key,
            &mut kind,
            Some(&mut buffer),
            Some(&mut size),
            0,
        )
        .ok()?;
    }
    Some(buffer[..(size as usize).min(buffer.len())].to_vec())
}

fn text(bytes: &[u8]) -> String {
    let (pairs, _) = bytes.as_chunks::<2>();
    let wide: Vec<u16> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
    String::from_utf16_lossy(&wide)
        .trim_end_matches('\0')
        .to_owned()
}

/// The 12 digits after `DEV_`.
fn address(instance: &str) -> Option<String> {
    let instance = instance.to_uppercase();
    let digits = instance.split("DEV_").nth(1)?.get(..12)?;
    digits
        .chars()
        .all(|c| c.is_ascii_hexdigit())
        .then(|| digits.to_owned())
}

fn kind(name: &str) -> &'static str {
    const KINDS: [(&str, &[&str]); 4] = [
        (
            "headphones",
            &[
                "headset",
                "headphone",
                "buds",
                "cuffie",
                "airpods",
                "barracuda",
                "kraken",
                "blackshark",
            ],
        ),
        (
            "keyboard",
            &[
                "keyboard",
                "tastiera",
                "blackwidow",
                "huntsman",
                "ornata",
                "deathstalker",
            ],
        ),
        (
            "mouse",
            &[
                "mouse",
                "basilisk",
                "deathadder",
                "viper",
                "naga",
                "orochi",
                "cobra",
                "mamba",
            ],
        ),
        (
            "gamepad",
            &[
                "controller",
                "gamepad",
                "8bitdo",
                "xbox",
                "dualsense",
                "joy",
            ],
        ),
    ];
    let name = name.to_lowercase();
    KINDS
        .iter()
        .find(|(_, words)| words.iter().any(|w| name.contains(w)))
        .map_or("other", |(k, _)| k)
}

/// 90-byte HID report plus the report number, as documented by the openrazer project.
const REPORT: usize = 91;

/// Only reads: it changes no setting. A device that is off doesn't answer and is skipped.
pub fn razer() -> Vec<Battery> {
    let mut found: Vec<Battery> = Vec::new();
    for path in razer_paths() {
        let Some(id) = path
            .split('#')
            .nth(1)
            .map(|p| p.split("&mi_").next().unwrap_or(p).to_uppercase())
        else {
            continue;
        };
        // A device has several interfaces: the first one that answers is enough.
        if found.iter().any(|b| b.id == id) {
            continue;
        }
        if let Some((name, level, charging)) = Hid::open(&path).and_then(|h| h.battery()) {
            found.push(Battery {
                id,
                kind: kind(&name),
                name,
                level,
                charging,
            });
        }
    }
    found
}

/// Whoever doesn't answer keeps the last value for a few rounds, then is considered off.
#[derive(Default)]
pub struct Remembered(Vec<(Battery, u8)>);

impl Remembered {
    const MISSES_MAX: u8 = 3;

    pub fn update(&mut self, found: Vec<Battery>) {
        self.0.retain_mut(|(old, misses)| {
            *misses += 1;
            *misses <= Self::MISSES_MAX && found.iter().all(|b| b.id != old.id)
        });
        self.0.extend(found.into_iter().map(|b| (b, 0)));
        self.0.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));
    }

    pub fn list(&self) -> impl Iterator<Item = Battery> {
        self.0.iter().map(|(b, _)| b.clone())
    }
}

fn razer_paths() -> Vec<String> {
    let mut paths = Vec::new();
    // SAFETY: the structures declare their size; `detail` is as big as Windows asks.
    unsafe {
        let class = HidD_GetHidGuid();
        let flags = DIGCF_PRESENT | DIGCF_DEVICEINTERFACE;
        let Ok(list) = SetupDiGetClassDevsW(Some(&class), None, None, flags).map(Devices) else {
            return paths;
        };
        for i in 0.. {
            let mut face = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(list.0, None, &class, i, &mut face).is_err() {
                break;
            }
            let mut size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(list.0, &face, None, 0, Some(&mut size), None);
            // `u64` to get the right alignment.
            let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
            let detail = buffer
                .as_mut_ptr()
                .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(list.0, &face, Some(detail), size, None, None)
                .is_ok()
            {
                let path = PCWSTR(std::ptr::addr_of!((*detail).DevicePath).cast());
                let path = path.to_string().unwrap_or_default().to_lowercase();
                if path.contains("vid_1532") {
                    paths.push(path);
                }
            }
        }
    }
    paths
}

struct Hid(HANDLE);

impl Drop for Hid {
    fn drop(&mut self) {
        // SAFETY: handle opened in `open`, closed only once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Hid {
    fn open(path: &str) -> Option<Self> {
        let path = windows::core::HSTRING::from(path);
        // SAFETY: `path` lives for the whole call. Access 0: it's enough for these reports.
        let handle = unsafe {
            CreateFileW(
                &path,
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
        };
        handle.ok().map(Self).filter(Self::speaks_razer)
    }

    /// Only the interfaces with the 91-byte report: nothing is sent to the others.
    fn speaks_razer(&self) -> bool {
        let mut data = PHIDP_PREPARSED_DATA::default();
        let mut caps = HIDP_CAPS::default();
        // SAFETY: `data` is freed right after use.
        unsafe {
            if HidD_GetPreparsedData(self.0, &mut data) == 0 {
                return false;
            }
            let read = HidP_GetCaps(data, &mut caps);
            let _ = HidD_FreePreparsedData(data);
            read == HIDP_STATUS_SUCCESS && usize::from(caps.FeatureReportByteLength) == REPORT
        }
    }

    fn battery(&self) -> Option<(String, u8, bool)> {
        // The transaction number changes between models.
        let (id, level) = [0x1F, 0x3F, 0xFF]
            .into_iter()
            .find_map(|id| Some((id, self.ask(id, 0x80)?)))?;
        let level = percent(level)?;
        let charging = self.ask(id, 0x84).is_some_and(|v| v != 0);
        let mut name = [0u16; 128];
        // SAFETY: the size passed is that of the buffer, in bytes.
        let named = unsafe {
            HidD_GetProductString(
                self.0,
                name.as_mut_ptr().cast::<c_void>(),
                size_of_val(&name) as u32,
            )
        };
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        let name = if named != 0 {
            String::from_utf16_lossy(&name[..end]).trim().to_owned()
        } else {
            "Razer".into()
        };
        Some((name, level, charging))
    }

    /// If another program queries the dongle at the same moment the answer is lost: try again.
    fn ask(&self, transaction: u8, command: u8) -> Option<u8> {
        (0..3).find_map(|_| self.ask_once(transaction, command))
    }

    fn ask_once(&self, transaction: u8, command: u8) -> Option<u8> {
        let request = question(transaction, command);
        let mut answer = [0u8; REPORT];
        // SAFETY: both buffers are as long as declared.
        unsafe {
            if HidD_SetFeature(self.0, request.as_ptr().cast(), REPORT as u32) == 0 {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            if HidD_GetFeature(self.0, answer.as_mut_ptr().cast(), REPORT as u32) == 0 {
                return None;
            }
        }
        // With Synapse running, the answer to one of its commands may arrive: it's discarded.
        (answer[1] == 0x02 && answer[7] == 0x07 && answer[8] == command).then_some(answer[10])
    }
}

/// Zero is not a level: a device used only by cable, with its radio off, answers that.
fn percent(raw: u8) -> Option<u8> {
    (raw > 0).then(|| (u16::from(raw) * 100).div_ceil(255) as u8)
}

fn question(transaction: u8, command: u8) -> [u8; REPORT] {
    let mut report = [0u8; REPORT];
    report[2] = transaction;
    report[6] = 0x02;
    report[7] = 0x07;
    report[8] = command;
    report[89] = report[3..89].iter().fold(0, |sum, b| sum ^ b);
    report
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_those_of_the_python_app() {
        let id = address("BTHLE\\Dev_02005e10ff02\\8&1a2b&0&02005e10ff02");
        assert_eq!(id.as_deref(), Some("02005E10FF02"));
        assert_eq!(address("USB\\VID_1532"), None);
    }

    #[test]
    fn devices_are_recognized_by_name() {
        assert_eq!(kind("Razer Basilisk V3 Pro"), "mouse");
        assert_eq!(kind("Razer BlackWidow V3 Pro"), "keyboard");
        assert_eq!(kind("8BitDo Ultimate 2C Wireless"), "gamepad");
    }

    #[test]
    fn the_question_to_the_mouse_has_its_checksum() {
        let report = question(0x1F, 0x80);
        assert_eq!((report[2], report[89]), (0x1F, 0x02 ^ 0x07 ^ 0x80));
    }

    #[test]
    fn a_device_by_cable_has_no_battery_to_show() {
        assert_eq!(percent(0), None);
        assert_eq!((percent(1), percent(255)), (Some(1), Some(100)));
    }

    #[test]
    fn a_lost_answer_does_not_make_the_mouse_disappear() {
        let mouse = |level| Battery {
            id: "M".into(),
            name: "Mouse".into(),
            kind: "mouse",
            level,
            charging: false,
        };
        let mut known = Remembered::default();
        known.update(vec![mouse(54)]);
        for _ in 0..3 {
            known.update(Vec::new());
            assert_eq!(known.list().count(), 1);
        }
        known.update(vec![mouse(53)]);
        assert_eq!(known.list().map(|b| b.level).collect::<Vec<_>>(), [53]);
        for _ in 0..4 {
            known.update(Vec::new());
        }
        assert_eq!(known.list().count(), 0, "really off");
    }

    #[test]
    #[ignore = "reads the PC's real devices"]
    fn real_batteries() {
        let start = std::time::Instant::now();
        println!("bluetooth {:?} in {:?}", bluetooth(), start.elapsed());
        let start = std::time::Instant::now();
        println!("razer {:?} in {:?}", razer(), start.elapsed());
    }
}
