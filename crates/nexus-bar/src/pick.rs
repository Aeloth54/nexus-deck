//! The text selected in the window in front, whatever the app: it's copied as the user would, and
//! then the clipboard goes back as it was. And a piece of the screen, cut with the tool of Windows.

use crate::clips::{Open, format, picture, said, secret};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{
    EmptyClipboard, EnumClipboardFormats, GetClipboardFormatNameW, GetClipboardSequenceNumber,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LWIN, VK_RWIN, VK_SHIFT, VK_V,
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
    if !let_go() {
        return None;
    }
    let owner = Owner::new()?;
    let before = {
        let open = Open::new(Some(owner.0))?;
        // A password manager empties the clipboard only if it's still its own: put back, the
        // password would stay there.
        (!secret(&open)).then(|| whole(&open))
    };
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

/// The user cuts a piece of the screen. As an address the page can show; `None` if they gave up. The
/// picture stays on the clipboard, as always with that tool.
pub fn pictured() -> Option<String> {
    let picture = piece()?;
    let (w, h, points) = (picture.width(), picture.height(), picture.into_rgba8());
    // As much as the AIs look at. A photo can still be too heavy to send.
    [1568, 1000, 600]
        .into_iter()
        .filter_map(|side| crate::tasks::png(w, h, points.to_vec(), side))
        .find(|png| png.len() < 4 << 20)
}

/// The same, as it is on the screen.
pub(crate) fn piece() -> Option<image::DynamicImage> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) {
        return None;
    }
    let cut = cut();
    BUSY.store(false, Ordering::Relaxed);
    image::load_from_memory_with_format(&cut?, image::ImageFormat::Png).ok()
}

/// Puts a text on the clipboard.
pub fn copy(text: &str) -> bool {
    Owner::new().is_some_and(|o| put(&o, vec![(u32::from(CF_UNICODETEXT.0), wide(text))], false))
}

/// As Windows keeps it on the clipboard.
fn wide(text: &str) -> Vec<u8> {
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// Pastes a text where the cursor is, then the clipboard goes back as it was.
pub(crate) fn insert(text: &str) {
    let_go();
    let Some(owner) = Owner::new() else { return };
    let before = Open::new(Some(owner.0)).and_then(|open| (!secret(&open)).then(|| whole(&open)));
    if !put(
        &owner,
        vec![(u32::from(CF_UNICODETEXT.0), wide(text))],
        true,
    ) {
        return tracing::warn!("the clipboard is busy");
    }
    crate::win::press(&[VK_CONTROL, VK_V]);
    // The app reads it when it gets to those keys.
    std::thread::sleep(Duration::from_millis(500));
    if let Some(before) = before {
        put(&owner, before, true);
    }
}

fn cut() -> Option<Vec<u8>> {
    if !let_go() {
        return None;
    }
    // SAFETY: no arguments.
    let front = || crate::tasks::pid_of(unsafe { GetForegroundWindow() });
    let (old, before) = (count(), front());
    crate::win::picture(false);
    // The tool covers the screen, and is the one in front until it's done.
    let mut tool = 0;
    let open = || {
        tool = front();
        count() != old || ![0, before].contains(&tool)
    };
    wait(Duration::from_secs(5), open);
    let mut gone: Option<Instant> = None;
    let done = wait(Duration::from_secs(120), || {
        if front() == tool {
            gone = None;
        } else {
            gone.get_or_insert_with(Instant::now);
        }
        // The picture arrives a little after the tool has gone.
        count() != old || gone.is_some_and(|g| g.elapsed() > Duration::from_secs(3))
    });
    if !done || count() == old {
        return None;
    }
    let mut png = None;
    wait(Duration::from_millis(500), || {
        png = Open::new(None).and_then(picture);
        png.is_some()
    });
    // Closing, the tool gives the keyboard back to the window that had it: taken before, it would
    // be lost again.
    wait(Duration::from_secs(1), || ![0, tool].contains(&front()));
    std::thread::sleep(Duration::from_millis(120));
    png
}

/// With Win still held the keys pressed from here would mean something else.
fn let_go() -> bool {
    // SAFETY: numbers only.
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0;
    wait(Duration::from_secs(2), || {
        ![VK_LWIN, VK_RWIN, VK_SHIFT].into_iter().any(held)
    })
}

/// It changes at each copy.
fn count() -> u32 {
    // SAFETY: no arguments.
    unsafe { GetClipboardSequenceNumber() }
}

/// Writes over the selection, that is still there in that window. The text stays on the clipboard.
pub fn replace(text: &str, window: Option<i64>) {
    if !copy(text) {
        return tracing::warn!("the clipboard is busy");
    }
    if reach(window) {
        crate::win::press(&[VK_CONTROL, VK_V]);
    }
}

/// Where the cursor is in that window. The clipboard goes back as it was.
pub fn enter(text: &str, window: Option<i64>) {
    if reach(window) {
        insert(text);
    }
}

/// Gives the keyboard back to that window, and waits until it has it.
fn reach(window: Option<i64>) -> bool {
    let Some(window) = window else {
        crate::tasks::desktop();
        return false;
    };
    crate::tasks::focus(window);
    let there = || {
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        !front.is_invalid() && crate::tasks::pid_of(front) != std::process::id()
    };
    let done = wait(PATIENCE, there);
    if done {
        std::thread::sleep(Duration::from_millis(40));
    }
    done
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
