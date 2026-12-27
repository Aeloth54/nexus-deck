//! The text selected in the window in front, whatever the app. It's copied as the user would, and
//! then the clipboard goes back as it was.

use crate::clips::{Open, format, said, secret};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{
    EmptyClipboard, EnumClipboardFormats, GetClipboardFormatNameW, GetClipboardSequenceNumber,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_INSERT, VK_LWIN, VK_RWIN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetForegroundWindow, HWND_MESSAGE, WINDOW_EX_STYLE,
    WINDOW_STYLE,
};
use windows::core::w;

/// More than this isn't put back.
const ROOM: usize = 256 << 20;
/// How long an app has to copy.
const PATIENCE: Duration = Duration::from_millis(600);

/// `None` without a selection, or if the app can't be asked. It takes a moment.
pub fn selected() -> Option<String> {
    // With Win still held the keys below would mean something else.
    let held = || {
        // SAFETY: numbers only.
        [VK_LWIN, VK_RWIN].map(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0)
    };
    if !wait(Duration::from_secs(2), || held() == [false; 2]) {
        return None;
    }
    let owner = Owner::new()?;
    let before = {
        let open = Open::new(Some(owner.0))?;
        // A password manager empties the clipboard only if it's still its own: put back, the
        // password would stay there.
        (!secret(&open)).then(|| whole(&open))
    };
    // SAFETY: no arguments.
    let count = || unsafe { GetClipboardSequenceNumber() };
    let old = count();
    // Not Ctrl+C: in a terminal without a selection it would stop what is running.
    crate::win::press(&[VK_CONTROL, VK_INSERT]);
    if !wait(PATIENCE, || count() != old) {
        return None;
    }
    let mut text = None;
    // Many copy in more than one step.
    wait(Duration::from_millis(300), || {
        let open = Open::new(Some(owner.0));
        let bytes = open.and_then(|o| o.get(u32::from(CF_UNICODETEXT.0)));
        text = bytes.map(|b| said(&b)).filter(|t| !t.trim().is_empty());
        text.is_some()
    });
    if let Some(before) = before {
        put(&owner, before, true);
    }
    text
}

/// Writes over the selection, that is still there in that window. The text stays on the clipboard.
pub fn replace(text: &str, window: Option<i64>) {
    let wide = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let wide = wide.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    let formats = vec![(u32::from(CF_UNICODETEXT.0), wide.collect())];
    if !Owner::new().is_some_and(|o| put(&o, formats, false)) {
        return tracing::warn!("the clipboard is busy");
    }
    let Some(window) = window else {
        return crate::tasks::desktop();
    };
    crate::tasks::focus(window);
    let there = || {
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        !front.is_invalid() && crate::tasks::pid_of(front) != std::process::id()
    };
    if wait(PATIENCE, there) {
        std::thread::sleep(Duration::from_millis(40));
        crate::win::press(&[VK_CONTROL, VK_V]);
    }
}

fn wait(most: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() > most {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `quiet`: whoever keeps what is copied must not see it as something new.
fn put(owner: &Owner, formats: Vec<(u32, Vec<u8>)>, quiet: bool) -> bool {
    let Some(open) = Open::new(Some(owner.0)) else {
        return false;
    };
    // SAFETY: open, and owned by a window of this program.
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    if quiet && !formats.is_empty() {
        open.put(
            format(w!("ExcludeClipboardContentFromMonitorProcessing")),
            &[0],
        );
    }
    for (format, bytes) in formats {
        open.put(format, &bytes);
    }
    true
}

/// Everything on the clipboard that is plain memory: files, texts, pictures and what apps add.
fn whole(open: &Open) -> Vec<(u32, Vec<u8>)> {
    let (mut all, mut size, mut last) = (Vec::new(), 0, 0);
    loop {
        // SAFETY: `open` keeps it open.
        last = unsafe { EnumClipboardFormats(last) };
        if last == 0 {
            return all;
        }
        if !plain(last) || theirs(last) {
            continue;
        }
        if let Some(bytes) = open.get(last) {
            size += bytes.len();
            if size > ROOM {
                return all;
            }
            all.push((last, bytes));
        }
    }
}

/// The others are handles of pictures, or only have a meaning for the window that copied.
fn plain(format: u32) -> bool {
    // Bitmap, metafile, palette and enhanced metafile: Windows makes them again from the rest.
    !matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8E | 0x200..=0x3FF)
}

/// Pointers of the app that copied.
fn theirs(format: u32) -> bool {
    let mut name = [0; 64];
    // SAFETY: the room is as long as Windows is told.
    let long = unsafe { GetClipboardFormatNameW(format, &mut name) };
    let name = String::from_utf16_lossy(&name[..usize::try_from(long).unwrap_or(0)]);
    ["DataObject", "Ole Private Data"].contains(&name.as_str())
}

/// Without a window what is put on the clipboard would have no owner.
struct Owner(HWND);

impl Owner {
    fn new() -> Option<Self> {
        // SAFETY: constant texts; a window never shown, closed by `drop` on this same thread.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        };
        window.ok().map(Self)
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: made by `new`. What was put stays on the clipboard.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_memory_is_put_back() {
        // Text, files, pictures, names of the apps.
        assert!([1, 8, 13, 15, 16, 17, 0xC0FF].into_iter().all(plain));
        assert!(![2, 3, 9, 14, 0x82, 0x300].into_iter().any(plain));
    }
}
