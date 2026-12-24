//! Start with Windows: an entry in the user's registry, which can also be removed from Task
//! Manager.

use crate::tray::HIDDEN;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Nexus");

/// `Some` adds or removes it. Returns whether it's there now.
pub fn set(on: Option<bool>) -> bool {
    match on {
        Some(true) => {
            if let Ok(exe) = std::env::current_exe() {
                let line = HSTRING::from(format!("\"{}\" {HIDDEN}", exe.display()));
                // In bytes, with the final zero.
                let size = (line.len() as u32 + 1) * 2;
                // SAFETY: `line` ends with a zero and lives for the whole call.
                let done = unsafe {
                    RegSetKeyValueW(
                        HKEY_CURRENT_USER,
                        KEY,
                        NAME,
                        REG_SZ.0,
                        Some(line.as_ptr().cast()),
                        size,
                    )
                };
                if done.is_err() {
                    tracing::error!("start with Windows not set: {done:?}");
                }
            }
        }
        // SAFETY: only constants. If the entry isn't there, that's fine.
        Some(false) => drop(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME) }.ok()),
        None => {}
    }
    // SAFETY: it only asks whether the value exists, without reading it.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    }
    .is_ok()
}
