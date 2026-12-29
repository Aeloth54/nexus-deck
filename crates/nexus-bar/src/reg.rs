//! The registry of the user: reading a few values, and knowing when they change.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_CHANGE_NAME, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW, RegNotifyChangeKeyValue,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{HSTRING, PWSTR};

pub(crate) struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by `under`, and closed only here.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    pub fn open(path: &str) -> Option<Self> {
        Self::under(HKEY_CURRENT_USER, path)
    }

    /// Among the settings of the whole PC.
    pub fn of_all(path: &str) -> Option<Self> {
        Self::under(HKEY_LOCAL_MACHINE, path)
    }

    pub fn inside(&self, name: &str) -> Option<Self> {
        Self::under(self.0, name)
    }

    fn under(key: HKEY, path: &str) -> Option<Self> {
        let mut found = HKEY::default();
        let rights = KEY_READ | KEY_NOTIFY;
        // SAFETY: the name and the result live for the whole call.
        let done =
            unsafe { RegOpenKeyExW(key, &HSTRING::from(path), None, rights, &raw mut found) };
        done.is_ok().then_some(Self(found))
    }

    /// The names of the keys inside.
    pub fn names(&self) -> Vec<String> {
        let one = |at| {
            let mut name = [0u16; 256];
            let mut size = name.len() as u32;
            let room = Some(PWSTR(name.as_mut_ptr()));
            // SAFETY: `size` says how long the room is.
            let done =
                unsafe { RegEnumKeyExW(self.0, at, room, &raw mut size, None, None, None, None) };
            done.is_ok()
                .then(|| String::from_utf16_lossy(&name[..size as usize]))
        };
        (0..).map_while(one).collect()
    }

    pub fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        let name = HSTRING::from(name);
        let (mut kind, mut size) = (REG_VALUE_TYPE::default(), 0);
        // SAFETY: the first call only asks for the size, the second has that much room.
        unsafe {
            let ask = |data, size: &mut u32, kind: &mut REG_VALUE_TYPE| {
                RegQueryValueExW(self.0, &name, None, Some(kind), data, Some(size)).is_ok()
            };
            if !ask(None, &mut size, &mut kind) {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if !ask(Some(data.as_mut_ptr()), &mut size, &mut kind) {
                return None;
            }
            data.truncate(size as usize);
            Some(data)
        }
    }

    pub fn number(&self, name: &str) -> Option<u64> {
        let bytes = self.bytes(name)?;
        Some(u64::from_le_bytes(bytes.try_into().ok()?))
    }

    /// A number of 32 bits.
    pub fn whole(&self, name: &str) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(name)?.try_into().ok()?))
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let bytes = self.bytes(name)?;
        let wide: Vec<u16> = bytes
            .as_chunks()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|c| *c != 0)
            .collect();
        Some(String::from_utf16_lossy(&wide))
    }
}

/// Changes a value of the user that is already there.
pub(crate) fn write(path: &str, name: &str, data: &[u8]) -> bool {
    use windows::Win32::System::Registry::{KEY_SET_VALUE, REG_BINARY, RegSetValueExW};
    let mut key = HKEY::default();
    // SAFETY: the texts and the bytes live for the whole call; the key is closed by `Key`.
    unsafe {
        let path = HSTRING::from(path);
        if RegOpenKeyExW(HKEY_CURRENT_USER, &path, None, KEY_SET_VALUE, &raw mut key).is_err() {
            return false;
        }
        let key = Key(key);
        RegSetValueExW(key.0, &HSTRING::from(name), None, REG_BINARY, Some(data)).is_ok()
    }
}

/// Whether a watch goes on. Odd while it does.
pub(crate) struct Turn(AtomicU32);

impl Turn {
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    /// Nothing if it's already on.
    pub fn start(&self) -> Option<u32> {
        let now = self.0.load(Ordering::Relaxed);
        if now % 2 == 1 {
            return None;
        }
        self.0.store(now + 1, Ordering::Relaxed);
        Some(now + 1)
    }

    pub fn stop(&self) {
        let now = self.0.load(Ordering::Relaxed);
        if now % 2 == 1 {
            self.0.store(now + 1, Ordering::Relaxed);
        }
    }

    pub fn is(&self, turn: u32) -> bool {
        self.0.load(Ordering::Relaxed) == turn
    }
}

/// Calls `look` now and every time something changes under `path`, until `turn` ends. While `look`
/// returns true it's also called every few seconds.
pub(crate) fn watch(path: &str, on: &Turn, turn: u32, mut look: impl FnMut() -> bool) {
    const STEP: u32 = 1000;
    // SAFETY: an event without a name, closed below.
    let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else {
        return;
    };
    while on.is(turn) {
        let key = Key::open(path);
        let asked = key.as_ref().is_some_and(|key| {
            let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
            // SAFETY: the key and the event stay open until the wait below ends.
            unsafe { RegNotifyChangeKeyValue(key.0, true, what, Some(event), true) }.is_ok()
        });
        let again = look();
        for turns in 1.. {
            // SAFETY: the event is open.
            let changed = unsafe { WaitForSingleObject(event, STEP) } == WAIT_OBJECT_0;
            if changed || !on.is(turn) || ((again || !asked) && turns == 4) {
                break;
            }
        }
        // Many values change together.
        std::thread::sleep(Duration::from_millis(30));
        drop(key);
    }
    // SAFETY: no longer used by anyone: the key that would signal it is closed.
    let _ = unsafe { CloseHandle(event) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watch_runs_once() {
        let turn = Turn::new();
        let first = turn.start().unwrap_or_default();
        assert!(turn.is(first) && turn.start().is_none());
        turn.stop();
        turn.stop();
        assert!(!turn.is(first) && turn.start().is_some());
    }

    #[test]
    fn reads_what_is_there() {
        let key = Key::open("Software\\Microsoft\\Windows\\CurrentVersion");
        assert!(key.is_some_and(|k| k.names().iter().any(|n| n == "Explorer")));
        assert!(Key::open("Software\\Nexus nothing here").is_none());
    }
}
