//! What was copied, from the newest: texts and pictures. It stays in memory only, and what a password
//! manager asks not to keep isn't kept.

use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_V};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// How many are kept, and how much memory they can take.
const MOST: usize = 60;
const ROOM: usize = 40 << 20;
/// A longer text isn't kept.
const LONG: usize = 2 << 20;
/// How much of a text the page gets.
const SHOWN: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
enum What {
    Text(String),
    /// A PNG file.
    Picture(Vec<u8>),
}

/// The number of a format, and what is in it.
type Raw = (u32, Vec<u8>);

struct Clip {
    id: u32,
    when: i64,
    what: What,
    /// The same text as other programs like it, with its colors and links.
    rich: Vec<Raw>,
    /// A small picture, ready for the page.
    small: Option<String>,
}

impl Clip {
    fn size(&self) -> usize {
        let what = match &self.what {
            What::Text(text) => text.len(),
            What::Picture(png) => png.len(),
        };
        what + self.rich.iter().map(|(_, b)| b.len()).sum::<usize>()
            + self.small.as_ref().map_or(0, String::len)
    }
}

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    pub id: u32,
    /// Thousandths of a second since 1970.
    pub when: i64,
    pub text: Option<String>,
    pub image: Option<String>,
}

static ALL: Mutex<Vec<Clip>> = Mutex::new(Vec::new());
static THREAD: AtomicU32 = AtomicU32::new(0);

pub fn start() {
    if THREAD.load(Ordering::Relaxed) != 0 {
        return;
    }
    // Written here, or a second start wouldn't see it yet.
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: no arguments.
        let me = unsafe { GetCurrentThreadId() };
        THREAD.store(me, Ordering::Relaxed);
        let _ = ready.send(());
        if let Err(e) = listen() {
            tracing::error!("what is copied can't be seen: {e}");
            let _ = THREAD.compare_exchange(me, 0, Ordering::Relaxed, Ordering::Relaxed);
        }
    });
    let _ = wait.recv();
}

/// It also forgets everything.
pub fn stop() {
    let thread = THREAD.swap(0, Ordering::Relaxed);
    if thread != 0 {
        // SAFETY: a message without pointers; if the thread is gone it fails.
        let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    forget(None);
}

/// A window never shown, that Windows tells about each copy. It stays until `stop`.
fn listen() -> windows::core::Result<()> {
    let class = w!("NexusClips");
    let kind = WNDCLASSW {
        lpfnWndProc: Some(told),
        lpszClassName: class,
        ..Default::default()
    };
    // SAFETY: constant texts, `told` lives as long as the program, and the window is of this thread,
    // which reads its messages and then closes it.
    unsafe {
        // Already there the second time.
        RegisterClassW(&kind);
        let (none, no) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
        let window = CreateWindowExW(
            none,
            class,
            w!(""),
            no,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;
        AddClipboardFormatListener(window)?;
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
        DestroyWindow(window)
    }
}

unsafe extern "system" fn told(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // Read at once, the clipboard would be taken from a program that is still copying, and its copy
    // would fail. Many copy in more than one step: each one starts the wait again.
    const CALM: u32 = 150;
    if what == WM_CLIPBOARDUPDATE {
        // SAFETY: a timer of this window, that ends with it.
        unsafe { SetTimer(Some(window), 1, CALM, None) };
        return LRESULT(0);
    }
    if what == WM_TIMER {
        // SAFETY: as above.
        let _ = unsafe { KillTimer(Some(window), 1) };
        if let Some((what, rich)) = read(window) {
            keep(what, rich);
        }
        return LRESULT(0);
    }
    // SAFETY: what isn't for this goes to Windows as it is.
    unsafe { DefWindowProcW(window, what, wide, long) }
}

/// The clipboard, open until it goes out of use.
pub(crate) struct Open;

impl Open {
    pub fn new(window: Option<HWND>) -> Option<Self> {
        // Whoever copied, or another program that listens, may still have it.
        for _ in 0..12 {
            // SAFETY: closed by `drop`.
            if unsafe { OpenClipboard(window) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }

    pub fn get(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the memory belongs to the clipboard, which stays open; it's only copied, as long
        // as Windows says it is.
        unsafe {
            if IsClipboardFormatAvailable(format).is_err() {
                return None;
            }
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let size = GlobalSize(memory);
            let from = GlobalLock(memory).cast::<u8>();
            if from.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(from, size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    pub fn put(&self, format: u32, bytes: &[u8]) {
        // SAFETY: the room is as long as what is written in it; once given, the clipboard frees it.
        unsafe {
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
                return;
            };
            let to = GlobalLock(memory).cast::<u8>();
            if !to.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
                let _ = GlobalUnlock(memory);
                if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
                    return;
                }
            }
            let _ = GlobalFree(Some(memory));
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `new`.
        let _ = unsafe { CloseClipboard() };
    }
}

pub(crate) fn format(name: PCWSTR) -> u32 {
    // SAFETY: a constant text.
    unsafe { RegisterClipboardFormatW(name) }
}

fn has(format: u32) -> bool {
    // SAFETY: a number.
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// What programs write next to something that must not be remembered, such as a password.
pub(crate) fn secret(open: &Open) -> bool {
    let never = [
        w!("ExcludeClipboardContentFromMonitorProcessing"),
        w!("Clipboard Viewer Ignore"),
    ];
    let no = |name| {
        let said = open.get(format(name));
        said.is_some_and(|b| b.iter().take(4).all(|b| *b == 0))
    };
    never.into_iter().any(|n| has(format(n))) || no(w!("CanIncludeInClipboardHistory"))
}

fn read(window: HWND) -> Option<(What, Vec<Raw>)> {
    let open = Open::new(Some(window))?;
    if secret(&open) {
        return None;
    }
    let text = open.get(u32::from(CF_UNICODETEXT.0)).map(|b| said(&b));
    if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
        if text.len() > LONG {
            return None;
        }
        let rich = [w!("HTML Format"), w!("Rich Text Format")].map(format);
        let rich = rich.into_iter().filter_map(|f| Some((f, open.get(f)?)));
        let rich = rich.filter(|(_, b)| b.len() <= LONG).collect();
        return Some((What::Text(text), rich));
    }
    let png = picture(open)?;
    (png.len() <= ROOM / 2).then_some((What::Picture(png), Vec::new()))
}

/// The picture on the clipboard, as a PNG file.
pub(crate) fn picture(open: Open) -> Option<Vec<u8>> {
    let png = open.get(format(w!("PNG")));
    let dib = match png {
        Some(_) => None,
        None => open.get(u32::from(CF_DIB.0)),
    };
    // Making the picture takes a while: others may want the clipboard.
    drop(open);
    png.or_else(|| packed(&drawn(&dib?)?))
}

pub(crate) fn said(bytes: &[u8]) -> String {
    let wide: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|c| *c != 0)
        .collect();
    String::from_utf16_lossy(&wide)
}

/// A picture as Windows copies it.
fn drawn(dib: &[u8]) -> Option<image::RgbImage> {
    let from = std::io::Cursor::new(dib);
    let read = image::codecs::bmp::BmpDecoder::new_without_file_header(from).ok()?;
    // Its transparency is often all zeros, by mistake.
    Some(image::DynamicImage::from_decoder(read).ok()?.into_rgb8())
}

fn packed(picture: &image::RgbImage) -> Option<Vec<u8>> {
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// The opposite of `drawn`.
fn unpacked(png: &[u8]) -> Option<Vec<u8>> {
    let picture = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let picture = picture.into_rgba8();
    let (w, h) = picture.dimensions();
    let mut dib = Vec::with_capacity(40 + picture.len());
    dib.extend(40u32.to_le_bytes());
    dib.extend(w.to_le_bytes());
    dib.extend(h.to_le_bytes());
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    dib.extend([0; 24]);
    // From the bottom up.
    for row in picture.rows().rev() {
        for p in row {
            let [r, g, b, a] = p.0;
            // On white, for the programs that don't know about transparency.
            let on = |c: u8| (u32::from(c) * u32::from(a) / 255 + 255 - u32::from(a)) as u8;
            dib.extend([on(b), on(g), on(r), 255]);
        }
    }
    Some(dib)
}

/// As the first one. If it was already there it only moves.
fn keep(what: What, rich: Vec<Raw>) {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let small = match &what {
        What::Picture(png) => {
            let Ok(p) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
                return;
            };
            let (w, h) = (p.width(), p.height());
            crate::tasks::png(w, h, p.into_rgba8().into_raw(), 480)
        }
        What::Text(_) => None,
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let clip = Clip {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        when: now.map_or(0, |d| d.as_millis() as i64),
        what,
        rich,
        small,
    };
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    // Stopped in the meantime.
    if THREAD.load(Ordering::Relaxed) != 0 {
        add(&mut all, clip);
    }
}

fn add(all: &mut Vec<Clip>, clip: Clip) {
    all.retain(|c| c.what != clip.what);
    all.insert(0, clip);
    all.truncate(MOST);
    let mut room = ROOM;
    all.retain(|c| {
        let fits = c.size() <= room;
        room = room.saturating_sub(c.size());
        fits
    });
}

pub fn list() -> Vec<Shown> {
    let all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    let shown = |c: &Clip| Shown {
        id: c.id,
        when: c.when,
        text: match &c.what {
            What::Text(text) => Some(text.trim().chars().take(SHOWN).collect()),
            What::Picture(_) => None,
        },
        image: c.small.clone(),
    };
    all.iter().map(shown).collect()
}

/// Removes one, or all of them.
pub fn forget(id: Option<u32>) {
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|c| id.is_some_and(|id| id != c.id));
}

/// Copies one again and, if there is a window to go back to, pastes it there. It may wait a moment.
pub fn paste(id: u32, window: Option<i64>) {
    let (what, rich) = {
        let all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(clip) = all.iter().find(|c| c.id == id) else {
            return;
        };
        (clip.what.clone(), clip.rich.clone())
    };
    let formats = match what {
        What::Text(text) => {
            let wide = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
            let mut all = vec![(u32::from(CF_UNICODETEXT.0), wide.collect())];
            all.extend(rich);
            all
        }
        What::Picture(png) => {
            let dib = unpacked(&png).map(|dib| (u32::from(CF_DIB.0), dib));
            let mut all = vec![(format(w!("PNG")), png)];
            all.extend(dib);
            all
        }
    };
    {
        let owner = owner();
        let Some(open) = owner.and_then(|o| Open::new(Some(o))) else {
            return tracing::warn!("the clipboard is busy");
        };
        // SAFETY: open, and owned by a window of this program.
        if unsafe { EmptyClipboard() }.is_err() {
            return;
        }
        for (format, bytes) in formats {
            open.put(format, &bytes);
        }
    }
    let Some(window) = window else {
        return crate::tasks::desktop();
    };
    crate::tasks::focus(window);
    for _ in 0..40 {
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        if !front.is_invalid() && crate::tasks::pid_of(front) != std::process::id() {
            std::thread::sleep(Duration::from_millis(40));
            return crate::win::press(&[VK_CONTROL, VK_V]);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// The window that listens. Without one, what is put on the clipboard would have no owner.
fn owner() -> Option<HWND> {
    // SAFETY: constant texts.
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, w!("NexusClips"), PCWSTR::null()) }.ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn clip(id: u32, what: What) -> Clip {
        Clip {
            id,
            when: 0,
            what,
            rich: Vec::new(),
            small: None,
        }
    }

    #[test]
    fn the_same_thing_stays_once() {
        let mut all = Vec::new();
        for (id, text) in [(1, "a"), (2, "b"), (3, "a")] {
            add(&mut all, clip(id, What::Text(text.into())));
        }
        assert_eq!(all.iter().map(|c| c.id).collect::<Vec<_>>(), [3, 2]);
        for id in 10..200 {
            add(&mut all, clip(id, What::Text(id.to_string())));
        }
        assert_eq!((all.len(), all[0].id), (MOST, 199));
        // The oldest ones make room.
        for id in 200..203 {
            add(
                &mut all,
                clip(id, What::Picture(vec![id as u8; ROOM / 2 - 1])),
            );
        }
        assert_eq!((all[0].id, all[1].id), (202, 201));
        assert!(all.iter().map(Clip::size).sum::<usize>() <= ROOM);
    }

    #[test]
    fn pictures_there_and_back() {
        let mut picture = image::RgbImage::new(3, 2);
        picture.put_pixel(0, 0, image::Rgb([250, 10, 20]));
        picture.put_pixel(2, 1, image::Rgb([1, 2, 3]));
        let dib = unpacked(&packed(&picture).unwrap()).unwrap();
        assert_eq!(drawn(&dib).unwrap(), picture);
    }

    #[test]
    fn texts_end_at_the_zero() {
        let bytes: Vec<u8> = "héy\0rest"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(said(&bytes), "héy");
    }
}
