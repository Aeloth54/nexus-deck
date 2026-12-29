//! The icons that apps put next to the clock. Windows has no way to ask for them: apps send them to
//! the first window called `Shell_TrayWnd`. The one made here stays above that of Windows, takes
//! note and always passes everything on, so without the bar Windows still has its icons.
//! The layout of the messages is the one worked out by ManagedShell (Apache 2.0).

use crate::strip::again;
use crate::tasks::png;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, ReleaseDC,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::Shell::{SHAllocShared, SHFreeShared, SHLockShared, SHUnlockShared};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Icon {
    pub id: u32,
    /// What it says with the mouse over it.
    pub name: String,
    /// The program, lowercase.
    pub path: String,
    /// The picture, ready for the page.
    pub image: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Touch {
    Left,
    /// The second of a double click.
    Twice,
    Middle,
    Right,
}

#[derive(Default, Clone)]
struct Entry {
    icon: Icon,
    window: isize,
    uid: u32,
    guid: u128,
    callback: u32,
    version: u32,
    hidden: bool,
    /// Where it was last touched, for the apps that ask where it is.
    at: Option<(i32, i32)>,
}

#[derive(Default)]
struct Host {
    window: isize,
    icons: Vec<Entry>,
    next: u32,
    dirty: bool,
    /// Another window was in front: some icon may have gone only there.
    missed: bool,
    /// Explorer has just started again.
    renewed: bool,
}

static HOST: Mutex<Host> = Mutex::new(Host {
    window: 0,
    icons: Vec::new(),
    next: 0,
    dirty: false,
    missed: false,
    renewed: false,
});

/// How often it checks that it's in front of the taskbar of Windows, in milliseconds.
const CALM: u32 = 200;
/// While all the apps add their icons.
const ALERT: u32 = 20;
/// How long that takes, and how many times they are asked at most.
const ROUND: Duration = Duration::from_secs(3);
const ROUNDS: u32 = 4;

/// When to ask the apps for their icons again.
struct Rounds {
    left: u32,
    since: Instant,
}

impl Rounds {
    /// Whether to ask now. `missed`: in this round another window was in front.
    fn next(&mut self, missed: bool, now: Instant) -> Option<bool> {
        if self.left == 0 || now.duration_since(self.since) < ROUND {
            return None;
        }
        self.since = now;
        self.left = if missed { self.left - 1 } else { 0 };
        Some(self.left > 0)
    }
}

fn host() -> MutexGuard<'static, Host> {
    HOST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Volume, network, battery and security: the bar and Windows already show them their own way.
const OF_WINDOWS: std::ops::RangeInclusive<u32> = 0x7820_ae73..=0x7820_ae76;

/// What an app says about its icon.
#[derive(Debug, Default, PartialEq)]
struct Said {
    what: u32,
    window: isize,
    uid: u32,
    callback: Option<u32>,
    picture: Option<isize>,
    name: Option<String>,
    hidden: Option<bool>,
    version: u32,
    guid: u128,
}

fn number(data: &[u8], at: usize) -> u32 {
    let four = data.get(at..at + 4).and_then(|b| b.try_into().ok());
    four.map_or(0, u32::from_le_bytes)
}

fn guid(data: &[u8], at: usize) -> u128 {
    let tail = data.get(at + 8..at + 16).and_then(|b| b.try_into().ok());
    let half = |at| u128::from(number(data, at));
    let (b, c) = (half(at + 4) & 0xffff, half(at + 4) >> 16);
    half(at) << 96 | b << 80 | c << 64 | u128::from(tail.map_or(0, u64::from_be_bytes))
}

/// Handles are 32 bits also between programs of different kinds, with the sign.
fn handle(value: u32) -> isize {
    value as i32 as isize
}

fn read(data: &[u8]) -> Option<Said> {
    if data.len() < 960 {
        return None;
    }
    let flags = number(data, 20);
    let has = |flag: u32| flags & flag != 0;
    let name = || {
        let wide = data[32..288].as_chunks::<2>().0;
        let wide = wide.iter().map(|b| u16::from_le_bytes(*b));
        let text: Vec<u16> = wide.take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&text)
    };
    Some(Said {
        what: number(data, 4),
        window: handle(number(data, 12)),
        uid: number(data, 16),
        callback: has(0x1).then(|| number(data, 24)),
        picture: has(0x2).then(|| handle(number(data, 28))),
        name: has(0x4).then(name),
        hidden: (has(0x8) && number(data, 292) & 1 != 0).then(|| number(data, 288) & 1 != 0),
        version: number(data, 808),
        guid: if has(0x20) { guid(data, 944) } else { 0 },
    })
}

impl Host {
    fn find(&mut self, window: isize, uid: u32, guid: u128) -> Option<&mut Entry> {
        self.icons.iter_mut().find(|e| {
            if guid != 0 || e.guid != 0 {
                e.guid == guid && guid != 0 || (guid == 0 && e.window == window && e.uid == uid)
            } else {
                e.window == window && e.uid == uid
            }
        })
    }

    /// `false` if it's about an icon never seen.
    fn hear(&mut self, said: Said, draw: impl Fn(isize) -> Option<String>) -> bool {
        const ADD: u32 = 0;
        const MODIFY: u32 = 1;
        const DELETE: u32 = 2;
        const SET_VERSION: u32 = 4;
        if OF_WINDOWS.contains(&((said.guid >> 96) as u32)) {
            return false;
        }
        let known = self.find(said.window, said.uid, said.guid).is_some();
        match said.what {
            ADD | MODIFY => {
                if !known {
                    if said.window == 0 {
                        return false;
                    }
                    self.next += 1;
                    let id = self.next;
                    let exe = nexus_apps::exe_of(crate::tasks::pid_of(HWND(said.window as _)));
                    self.icons.push(Entry {
                        icon: Icon {
                            id,
                            path: exe
                                .map_or_else(String::new, |p| p.to_string_lossy().to_lowercase()),
                            ..Icon::default()
                        },
                        window: said.window,
                        uid: said.uid,
                        guid: said.guid,
                        ..Entry::default()
                    });
                }
                let Some(entry) = self.find(said.window, said.uid, said.guid) else {
                    return false;
                };
                let before = (entry.icon.clone(), entry.hidden);
                if said.window != 0 {
                    (entry.window, entry.uid) = (said.window, said.uid);
                }
                if let Some(callback) = said.callback {
                    entry.callback = callback;
                }
                if let Some(hidden) = said.hidden {
                    entry.hidden = hidden;
                }
                if let Some(name) = said.name {
                    entry.icon.name = name;
                }
                // Windows doesn't say where the apps with more permissions are, only their name. The
                // text of the icon changes, and would lose its place on the bar.
                if entry.icon.path.is_empty() {
                    let pid = crate::tasks::pid_of(HWND(entry.window as _));
                    let its = nexus_apps::name_of(pid);
                    entry.icon.path = its.unwrap_or_else(|| entry.icon.name.to_lowercase());
                }
                if let Some(picture) = said.picture {
                    entry.icon.image = draw(picture).unwrap_or_default();
                }
                self.dirty |= !known
                    || before
                        != self
                            .find(said.window, said.uid, said.guid)
                            .map_or((Icon::default(), false), |e| (e.icon.clone(), e.hidden));
                // To an app that changes an icon it never added, Windows answers no: it adds it.
                known || said.what == ADD
            }
            DELETE => {
                let id = self
                    .find(said.window, said.uid, said.guid)
                    .map(|e| e.icon.id);
                self.icons.retain(|e| Some(e.icon.id) != id);
                self.dirty |= known;
                known
            }
            SET_VERSION if said.version <= 4 => {
                if let Some(entry) = self.find(said.window, said.uid, said.guid) {
                    entry.version = said.version;
                }
                known
            }
            _ => known,
        }
    }

    fn shown(&self) -> Vec<Icon> {
        let shown = self.icons.iter().filter(|e| !e.hidden);
        shown
            .filter(|e| !e.icon.image.is_empty())
            .map(|e| e.icon.clone())
            .collect()
    }
}

/// Starts collecting the icons. `changed` is called on another thread.
pub fn start(changed: impl Fn(Vec<Icon>) + Send + 'static) {
    if host().window != 0 {
        return;
    }
    std::thread::spawn(move || {
        let Some(window) = make() else {
            return tracing::error!("the icons next to the clock can't be collected");
        };
        host().window = window.0 as isize;
        crate::marks::make(window);
        // SAFETY: a window of this thread; the messages carry no pointers.
        unsafe {
            above(window);
            SetTimer(Some(window), 1, ALERT, None);
        }
        ask(window);
        let mut rounds = Rounds {
            left: ROUNDS,
            since: Instant::now(),
        };
        let mut last = Instant::now();
        let mut message = MSG::default();
        // SAFETY: `message` lives for the whole loop.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            // SAFETY: as above.
            unsafe { DispatchMessageW(&message) };
            if std::mem::take(&mut host().renewed) {
                // The apps are adding them right now: what is lost is asked for after this round.
                rounds = Rounds {
                    left: ROUNDS,
                    since: Instant::now(),
                };
                // SAFETY: a timer of this window, which only changes its pace.
                unsafe { SetTimer(Some(window), 1, ALERT, None) };
            }
            let missed = host().missed;
            match rounds.next(missed, Instant::now()) {
                Some(true) => ask(window),
                // SAFETY: as above.
                Some(false) => _ = unsafe { SetTimer(Some(window), 1, CALM, None) },
                None => {}
            }
            // Some icons are animated.
            if last.elapsed() < Duration::from_millis(200) {
                continue;
            }
            last = Instant::now();
            let fresh = {
                let mut host = host();
                let count = host.icons.len();
                // SAFETY: Windows also accepts windows already closed.
                host.icons
                    .retain(|e| unsafe { IsWindow(Some(HWND(e.window as _))) }.as_bool());
                let changed = std::mem::take(&mut host.dirty) || host.icons.len() != count;
                changed.then(|| host.shown())
            };
            if let Some(icons) = fresh {
                changed(icons);
            }
        }
        *host() = Host::default();
        changed(Vec::new());
    });
}

/// Every app adds its icon again, as after a crash of the Windows taskbar.
fn ask(window: HWND) {
    above(window);
    host().missed = false;
    // SAFETY: numbers only, and it doesn't wait for the apps. This window hears it right away.
    let _ = unsafe { SendNotifyMessageW(HWND_BROADCAST, again(), WPARAM(0), LPARAM(0)) };
    host().renewed = false;
}

/// Something that isn't an icon changed.
pub(crate) fn stale() {
    host().dirty = true;
}

/// Windows goes back to being the only one with the icons: it always had them too.
pub fn stop() {
    let window = host().window;
    if window != 0 {
        // SAFETY: the message carries no pointers.
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn make() -> Option<HWND> {
    let class = w!("Shell_TrayWnd");
    let kind = WNDCLASSW {
        lpfnWndProc: Some(hear),
        lpszClassName: class,
        ..Default::default()
    };
    // SAFETY: the texts are constants and `hear` lives as long as the program. Registering the
    // class twice fails, but it's the same one.
    unsafe {
        RegisterClassW(&kind);
        let extra = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let window = CreateWindowExW(
            extra,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .ok()?;
        // Also from the apps with fewer permissions.
        let _ = ChangeWindowMessageFilterEx(window, WM_COPYDATA, MSGFLT_ALLOW, None);
        Some(window)
    }
}

/// The taskbar of Windows.
pub(crate) fn of_windows() -> Option<HWND> {
    let mut after = None;
    loop {
        // SAFETY: a constant text; the window is only used to go on from there.
        let window =
            unsafe { FindWindowExW(None, after, w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
        let exe = nexus_apps::exe_of(crate::tasks::pid_of(window));
        let name = exe.as_deref().and_then(|p| p.file_name());
        if name.is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe")) {
            return Some(window);
        }
        after = Some(window);
    }
}

fn above(window: HWND) {
    let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: a window of this thread and a constant text.
    unsafe {
        let first = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null());
        if first.is_ok_and(|w| w != window) {
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, still);
            host().missed = true;
        }
    }
}

/// To Windows, without ever waiting for it forever.
fn pass(what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let Some(window) = of_windows() else {
        return LRESULT(0);
    };
    let mut answer = 0usize;
    // SAFETY: what `long` points to lives until the app that sent it has its answer.
    unsafe {
        let how = SMTO_ABORTIFHUNG;
        SendMessageTimeoutW(window, what, wide, long, how, 2000, Some(&raw mut answer));
    }
    LRESULT(answer as isize)
}

/// A bar, this one or that of another app, asks Windows for its place. The answer comes back in a
/// piece of memory made for the program of this window: Windows couldn't open it, so it gets one of
/// its own.
fn room(wide: WPARAM, data: &[u8]) -> LRESULT {
    /// The place, its edge and its window.
    const SIZE: usize = 40;
    let mut data = data.to_vec();
    let send = |data: &[u8]| {
        let sent = COPYDATASTRUCT {
            dwData: 0,
            cbData: data.len() as u32,
            lpData: data.as_ptr().cast_mut().cast(),
        };
        pass(WM_COPYDATA, wide, LPARAM(&raw const sent as isize))
    };
    // For a bar of this same program it's an address, that takes all the 64 bits.
    let theirs = u64::from(number(&data, 48)) | u64::from(number(&data, 52)) << 32;
    let me = std::process::id();
    let explorer = of_windows().map_or(0, crate::tasks::pid_of);
    // Some questions have no such memory.
    if theirs == 0 || number(&data, 56) != me || explorer == 0 {
        return send(&data);
    }
    // SAFETY: the first block was made for this program by whoever asks, who waits for the answer
    // with the memory still there; the second is made, read and freed here. Both have `SIZE` bytes.
    unsafe {
        let asked = SHLockShared(HANDLE(theirs as _), me);
        if asked.is_null() {
            return send(&data);
        }
        let block = SHAllocShared(Some(asked), SIZE as u32, explorer);
        data[48..56].copy_from_slice(&(block.0 as u64).to_le_bytes());
        data[56..60].copy_from_slice(&explorer.to_le_bytes());
        let answer = send(&data);
        let told = SHLockShared(block, explorer);
        if !told.is_null() {
            std::ptr::copy_nonoverlapping(told.cast::<u8>(), asked.cast::<u8>(), SIZE);
            let _ = SHUnlockShared(told);
        }
        let _ = SHFreeShared(block, explorer);
        let _ = SHUnlockShared(asked);
        answer
    }
}

unsafe extern "system" fn hear(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    match what {
        WM_TIMER => {
            above(window);
            LRESULT(0)
        }
        WM_COPYDATA if long.0 != 0 => {
            // SAFETY: with this message Windows guarantees the structure and its bytes until the
            // answer.
            let (kind, data) = unsafe {
                let sent = &*(long.0 as *const COPYDATASTRUCT);
                if sent.lpData.is_null() {
                    return LRESULT(0);
                }
                let bytes = sent.lpData.cast::<u8>().cast_const();
                let data = std::slice::from_raw_parts(bytes, sent.cbData as usize);
                (sent.dwData, data)
            };
            // Where is my icon?
            if kind == 3 {
                let uid = (number(data, 16), number(data, 20), guid(data, 24));
                let at = host().find(handle(uid.0), uid.1, uid.2).map(|e| e.at);
                if let Some(at) = at {
                    let (x, y) = at.unwrap_or_else(mouse_at);
                    let half = if number(data, 4) == 1 { -12 } else { 12 };
                    return LRESULT(pair(x + half, y + half) as i32 as isize);
                }
            }
            if kind == 0 && data.len() == 64 {
                return room(wide, data);
            }
            let known = kind == 1 && read(data).is_some_and(|said| host().hear(said, draw));
            let answer = pass(what, wide, long);
            if known { LRESULT(1) } else { answer }
        }
        // Windows hears it by itself.
        _ if what == again() => {
            host().renewed = true;
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: no arguments that matter.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_ACTIVATEAPP | WM_COMMAND | WM_USER.. => pass(what, wide, long),
        // SAFETY: what arrives here goes to Windows as it is.
        _ => unsafe { DefWindowProcW(window, what, wide, long) },
    }
}

fn pair(x: i32, y: i32) -> u32 {
    (x as u32 & 0xffff) | (y as u32 & 0xffff) << 16
}

/// Where the mouse is, in pixels.
pub fn mouse_at() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: a pointer valid for the call.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

fn tell(entry: &Entry, what: u32) {
    let (x, y) = entry.at.unwrap_or_else(mouse_at);
    // From version 4 the place goes with the message.
    let (wide, long) = if entry.version >= 4 {
        (pair(x, y), what | entry.uid << 16)
    } else {
        (entry.uid, what)
    };
    let (wide, long) = (WPARAM(wide as usize), LPARAM(long as i32 as isize));
    // SAFETY: numbers only, and it doesn't wait for the app.
    let _ = unsafe { SendNotifyMessageW(HWND(entry.window as _), entry.callback, wide, long) };
}

fn touched(id: u32) -> Option<Entry> {
    let mut host = host();
    let entry = host.icons.iter_mut().find(|e| e.icon.id == id)?;
    entry.at = Some(mouse_at());
    Some(entry.clone())
}

/// A click on an icon. Returns the window of the icon.
pub(crate) fn press(id: u32, touch: Touch) -> Option<isize> {
    const SELECT: u32 = WM_USER;
    let entry = touched(id)?;
    // Or the menu of the app would stay open.
    // SAFETY: a number only.
    let _ = unsafe { AllowSetForegroundWindow(crate::tasks::pid_of(HWND(entry.window as _))) };
    let (down, up, after) = match touch {
        Touch::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, Some(SELECT)),
        Touch::Twice => (WM_LBUTTONDBLCLK, WM_LBUTTONUP, None),
        Touch::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, None),
        Touch::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, Some(WM_CONTEXTMENU)),
    };
    tell(&entry, down);
    tell(&entry, up);
    if let Some(after) = after.filter(|_| entry.version >= 3) {
        tell(&entry, after);
    }
    Some(entry.window)
}

/// The mouse arrives on an icon or leaves it: some apps show a panel of their own.
pub fn hover(id: u32, on: bool) {
    const POPUP_OPEN: u32 = WM_USER + 6;
    const POPUP_CLOSE: u32 = WM_USER + 7;
    let Some(entry) = touched(id) else { return };
    if on {
        tell(&entry, WM_MOUSEMOVE);
    }
    if entry.version >= 4 {
        tell(&entry, if on { POPUP_OPEN } else { POPUP_CLOSE });
    }
}

/// An icon of another program, copied right away: it may delete it as soon as it has the answer.
pub(crate) fn draw(icon: isize) -> Option<String> {
    let mut parts = ICONINFO::default();
    // SAFETY: a wrong handle only makes the call fail; the two bitmaps are ours and freed here.
    unsafe {
        GetIconInfo(HICON(icon as _), &mut parts).ok()?;
        let color = (!parts.hbmColor.is_invalid()).then(|| points(parts.hbmColor));
        let mask = points(parts.hbmMask);
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        let (w, h, rgba) = join(color.flatten(), mask?)?;
        png(w, h, rgba, 32)
    }
}

type Points = (u32, u32, Vec<u8>);

fn points(bitmap: HBITMAP) -> Option<Points> {
    let mut shape = BITMAP::default();
    // SAFETY: `all` has exactly the bytes asked for and the structures declare their size.
    unsafe {
        let size = size_of::<BITMAP>() as i32;
        GetObjectW(bitmap.into(), size, Some((&raw mut shape).cast()));
        let (w, h) = (shape.bmWidth.clamp(0, 512), shape.bmHeight.clamp(0, 1024));
        let mut all = vec![0u8; (w * h * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative: from the top row.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let screen = GetDC(None);
        let data = Some(all.as_mut_ptr().cast());
        let lines = GetDIBits(screen, bitmap, 0, h as u32, data, &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        (lines == h && h > 0).then_some((w as u32, h as u32, all))
    }
}

/// Colors and mask become RGBA. Old icons have no transparency of their own, and those in black
/// and white keep everything in the mask, one half above the other.
fn join(color: Option<Points>, mask: Points) -> Option<Points> {
    let (w, mut h, mask) = mask;
    let mut out = match color {
        Some((cw, ch, points)) if (cw, ch) == (w, h) => points,
        Some(_) => return None,
        None => {
            h /= 2;
            mask.get((w * h * 4) as usize..)?.to_vec()
        }
    };
    let clear = out.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    let holes = mask.as_chunks::<4>().0;
    for (p, hole) in out.as_chunks_mut::<4>().0.iter_mut().zip(holes) {
        p.swap(0, 2);
        if clear {
            p[3] = if hole[0] == 0 { 255 } else { 0 };
        }
    }
    Some((w, h, out))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// As an app sends it.
    fn message(what: u32, window: u32, uid: u32, flags: u32, name: &str) -> Vec<u8> {
        let mut data = vec![0u8; 964];
        let mut put = |at: usize, v: u32| data[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(4, what);
        put(12, window);
        put(16, uid);
        put(20, flags);
        put(24, 0x8001);
        put(28, 7);
        put(808, 4);
        for (i, c) in name.encode_utf16().enumerate() {
            data[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        data
    }

    #[test]
    fn icons_come_change_and_go() {
        let mut host = Host::default();
        let mut hear = |data: Vec<u8>| {
            let done = host.hear(read(&data).unwrap(), |i| Some(format!("picture {i}")));
            (done, host.shown())
        };
        let (done, shown) = hear(message(0, 10, 1, 0x7, "Chat"));
        assert!(done);
        assert_eq!((&*shown[0].name, &*shown[0].image), ("Chat", "picture 7"));
        let id = shown[0].id;
        let (done, shown) = hear(message(1, 10, 1, 0x4, "Chat, 3 new"));
        assert!(done && shown.len() == 1 && shown[0].id == id);
        assert_eq!(shown[0].name, "Chat, 3 new");
        assert!(hear(message(4, 10, 1, 0, "")).0, "version");
        assert_eq!(hear(message(0, 11, 1, 0x7, "Other")).1.len(), 2);
        assert_eq!(hear(message(2, 10, 1, 0, "")).1.len(), 1);
        assert!(!hear(message(2, 10, 1, 0, "")).0, "already gone");
        assert!(!hear(message(1, 12, 1, 0x7, "Late")).0, "asked to add it");
    }

    #[test]
    fn it_asks_again_only_if_something_may_be_lost() {
        let start = Instant::now();
        let fresh = || Rounds {
            left: ROUNDS,
            since: start,
        };
        let mut rounds = fresh();
        assert_eq!(rounds.next(true, start), None, "too early");
        assert_eq!(rounds.next(false, start + ROUND), Some(false));
        assert_eq!(rounds.next(true, start + ROUND * 9), None, "all heard");
        let mut rounds = fresh();
        let asked = (1..20).filter(|n| rounds.next(true, start + ROUND * *n) == Some(true));
        assert_eq!(asked.count() as u32, ROUNDS - 1, "not forever");
    }

    #[test]
    fn icons_of_windows_stay_out() {
        let mut data = message(0, 10, 1, 0x27, "Volume");
        data[944..948].copy_from_slice(&0x7820_ae73u32.to_le_bytes());
        let said = read(&data).unwrap();
        assert_eq!((said.guid >> 96) as u32, 0x7820_ae73);
        assert!(!Host::default().hear(said, |_| None));
        assert_eq!(read(&[0; 100]), None);
    }

    #[test]
    fn icons_without_transparency_use_the_mask() {
        let color = (1, 2, vec![1, 2, 3, 0, 1, 2, 3, 0]);
        let mask = (1, 2, vec![0, 0, 0, 0, 255, 255, 255, 0]);
        let (_, _, out) = join(Some(color), mask.clone()).unwrap();
        assert_eq!(out, [3, 2, 1, 255, 3, 2, 1, 0]);
        assert_eq!(join(None, mask).unwrap(), (1, 1, vec![255, 255, 255, 255]));
    }

    #[test]
    fn a_real_icon_becomes_a_picture() {
        // SAFETY: an icon of Windows, shared: it must not be freed.
        let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
        assert!(draw(icon.0 as isize).is_some_and(|i| i.starts_with("data:image/png")));
    }
}
