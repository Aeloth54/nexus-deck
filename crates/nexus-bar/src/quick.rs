//! What Windows has in its quick settings: the night light, do not disturb, the second screen and the
//! language of the keyboard.

use crate::reg;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoW, LOCALE_SISO639LANGNAME, LOCALE_SLANGUAGE};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_D, VK_K, VK_L, VK_LWIN, VK_OEM_PERIOD,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
};
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows_core::{IUnknown, interface};

/// Nothing where Windows doesn't say.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Quick {
    pub night: Option<bool>,
    pub quiet: Option<bool>,
}

/// It blocks for a moment.
pub fn now() -> Quick {
    Quick {
        night: night().map(|data| warm(&data)),
        quiet: quiet().map(|its| its != ALL),
    }
}

const NIGHT: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current\\default$windows.data.bluelightreduction.bluelightreductionstate\\windows.data.bluelightreduction.bluelightreductionstate";
/// How each part of it begins.
const HEAD: [u8; 4] = [0x43, 0x42, 1, 0];

fn night() -> Option<Vec<u8>> {
    let data = reg::Key::open(NIGHT)?.bytes("Data")?;
    data.starts_with(&HEAD).then_some(data)
}

/// The second part begins with this only if it's on.
fn warm(data: &[u8]) -> bool {
    let inside = data.get(4..).unwrap_or_default();
    let at = inside.windows(4).position(|w| w == HEAD);
    at.is_some_and(|at| inside[at + 4..].starts_with(&[0x10, 0]))
}

/// Numbers of seven bits at a time, from the smallest.
fn small(mut n: u64) -> Vec<u8> {
    let mut all = Vec::new();
    while n > 0x7f {
        all.push(n as u8 | 0x80);
        n >>= 7;
    }
    all.push(n as u8);
    all
}

/// The setting as Windows writes it. `since`: seconds since 1970.
fn lit(on: bool, since: u64) -> Vec<u8> {
    /// From 1601, in tenths of a microsecond.
    const EPOCH: u64 = 11_644_473_600;
    let mut inside = HEAD.to_vec();
    if on {
        inside.extend([0x10, 0]);
    }
    inside.extend([0xd0, 0x0a, 2, 0xc6, 0x14]);
    inside.extend(small((since + EPOCH) * 10_000_000));
    inside.extend([0; 4]);
    let mut all = HEAD.to_vec();
    all.extend([0x0a, 2, 1, 0, 0x2a, 6]);
    all.extend(small(since));
    all.extend([0x2a, 0x2b, 0x0e, inside.len() as u8 - 3]);
    all.extend(inside);
    all
}

/// Only if Windows has it the way it's known.
pub fn set_night(on: bool) -> bool {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let (Some(_), Ok(since)) = (night(), since) else {
        return false;
    };
    reg::write(NIGHT, "Data", &lit(on, since.as_secs()))
}

/// Nobody is left out.
const ALL: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const FEW: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHours: IUnknown {
    fn get(&self, name: *mut PWSTR) -> HRESULT;
    fn set(&self, name: PCWSTR) -> HRESULT;
}

fn hours() -> Option<IQuietHours> {
    const ID: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
    // SAFETY: no pointers of ours.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&ID, None, CLSCTX_ALL).ok()
    }
}

fn quiet() -> Option<String> {
    let mut name = PWSTR::null();
    // SAFETY: the text is copied and freed by `text`.
    unsafe {
        hours()?.get(&raw mut name).ok().ok()?;
        (!name.is_null()).then(|| crate::tasks::text(name))?
    }
}

pub fn set_quiet(on: bool) -> bool {
    let name = HSTRING::from(if on { FEW } else { ALL });
    // SAFETY: the text lives for the whole call.
    hours().is_some_and(|h| unsafe { h.set(PCWSTR(name.as_ptr())) }.is_ok())
}

/// What the second screen shows.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    Internal,
    Clone,
    Extend,
    External,
}

/// It takes a few seconds.
pub fn show(what: Show) {
    let home = std::env::var("WINDIR").unwrap_or_default();
    let what = match what {
        Show::Internal => "/internal",
        Show::Clone => "/clone",
        Show::Extend => "/extend",
        Show::External => "/external",
    };
    let done = std::process::Command::new(format!("{home}\\System32\\DisplaySwitch.exe"))
        .arg(what)
        .status();
    if let Err(e) = done {
        tracing::warn!("screens: {e}");
    }
}

/// What Windows only opens with its own keys.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    /// Live captions.
    Captions,
    /// Screens and speakers without a wire.
    Cast,
    Emoji,
    /// Minimizes everything, or brings it back.
    Desktop,
}

pub fn ask(what: Ask) {
    crate::win::press(match what {
        Ask::Captions => &[VK_LWIN, VK_CONTROL, VK_L],
        Ask::Cast => &[VK_LWIN, VK_K],
        Ask::Emoji => &[VK_LWIN, VK_OEM_PERIOD],
        Ask::Desktop => &[VK_LWIN, VK_D],
    });
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tongue {
    pub id: i64,
    /// Such as IT.
    pub short: String,
    pub name: String,
    pub on: bool,
}

/// The languages of the keyboard. More than one with the same name: they differ in the layout.
pub fn tongues(front: Option<i64>) -> Vec<Tongue> {
    let mut room = [HKL::default(); 32];
    // SAFETY: the room says how long it is; Windows also accepts windows already closed.
    let (count, now) = unsafe {
        let window = front.map_or_else(|| GetForegroundWindow(), |id| HWND(id as isize as _));
        let thread = GetWindowThreadProcessId(window, None);
        (
            GetKeyboardLayoutList(Some(&mut room)),
            GetKeyboardLayout(thread),
        )
    };
    let all = &room[..count.clamp(0, 32) as usize];
    let one = |layout: &HKL| {
        let language = layout.0 as usize as u32 & 0xffff;
        let get = |what| {
            let mut room = [0u16; 128];
            // SAFETY: the room says how long it is.
            let long = unsafe { GetLocaleInfoW(language, what, Some(&mut room)) };
            String::from_utf16_lossy(&room[..(long - 1).max(0) as usize])
        };
        Tongue {
            id: layout.0 as i64,
            short: get(LOCALE_SISO639LANGNAME).to_uppercase(),
            name: get(LOCALE_SLANGUAGE),
            on: *layout == now,
        }
    };
    all.iter().map(one).collect()
}

/// In the window with the keyboard, as Windows does.
pub fn speak(front: i64, id: i64) {
    let window = HWND(front as isize as *mut _);
    // SAFETY: the message carries two numbers.
    let _ = unsafe {
        let what = WM_INPUTLANGCHANGEREQUEST;
        PostMessageW(Some(window), what, WPARAM(0), LPARAM(id as isize))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Vec<u8> {
        let two = text.as_bytes().as_chunks::<2>().0.iter();
        two.filter_map(|b| u8::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok())
            .collect()
    }

    #[test]
    fn the_night_light_as_windows_writes_it() {
        let on = bytes(
            "434201000a0201002a06a481cad9062a2b0e15434201001000d00a02c614f2f1b3bb86dce5ee0100000000",
        );
        let off = bytes(
            "434201000a0201002a06a281cad9062a2b0e1343420100d00a02c614da9bc1b186dce5ee0100000000",
        );
        assert!(warm(&on) && !warm(&off));
        assert!(!warm(&bytes("434201000a0201002a2a000000")) && !warm(&[]));
        // The same moment, but for what is less than a second.
        let since = 0xa4 & 0x7f | 1 << 7 | (0xca & 0x7f) << 14 | (0xd9 & 0x7f) << 21 | 6 << 28;
        let mine = lit(true, since);
        assert_eq!(mine[..27], on[..27]);
        assert_eq!(mine.len(), on.len());
        assert_eq!(lit(false, since).len(), off.len());
        assert!(warm(&mine) && !warm(&lit(false, since)));
    }

    #[test]
    fn the_keyboard_has_a_language() {
        let all = tongues(None);
        assert!(!all.is_empty() && all.iter().all(|t| !t.short.is_empty()));
    }
}
