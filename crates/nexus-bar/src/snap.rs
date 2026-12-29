//! Drag a window to the top of the screen: a panel opens with the places it can go to. In place of
//! the one of Windows, which would come out from under the bar.

use crate::strip::GAP;
use nexus_config::snap::Layout;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

/// A screen and what it offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Desk {
    /// x, y, width and height in pixels.
    pub screen: [i32; 4],
    pub layouts: Vec<Layout>,
}

/// Empty: windows are dragged as always.
static DESKS: Mutex<Vec<Desk>> = Mutex::new(Vec::new());
/// Windows that began (`true`) or ended to move.
static MOVES: Mutex<Vec<(isize, bool)>> = Mutex::new(Vec::new());

fn lock<T>(what: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the windows side by side keep a gap between them.
static GAPS: AtomicBool = AtomicBool::new(false);
/// The thread that follows the windows.
static THREAD: AtomicU32 = AtomicU32::new(0);

/// From now on these are the screens; with none the panel doesn't open.
pub fn offer(desks: Vec<Desk>, gaps: bool) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    let any = gaps || !desks.is_empty();
    *lock(&DESKS) = desks;
    GAPS.store(gaps, Ordering::Relaxed);
    if any && !STARTED.swap(true, Ordering::Relaxed) {
        std::thread::spawn(run);
    }
    wake(THREAD.load(Ordering::Relaxed));
}

/// A thread waiting for a message goes on. If it isn't waiting yet it reads everything by itself.
fn wake(thread: u32) {
    if thread != 0 {
        // SAFETY: no pointers; the message says nothing.
        let _ = unsafe { PostThreadMessageW(thread, WM_NULL, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn heard(
    _: HWINEVENTHOOK,
    what: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    lock(&MOVES).push((window.0 as isize, what == EVENT_SYSTEM_MOVESIZESTART));
    // It's called while the thread waits for a message, and doesn't end that wait.
    // SAFETY: no pointers.
    wake(unsafe { GetCurrentThreadId() });
}

fn run() {
    // SAFETY: `heard` carries nothing; the events arrive on this thread, which reads them below.
    unsafe {
        let (from, to) = (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let _ = SetWinEventHook(from, to, None, Some(heard), 0, 0, flags);
        // From here on it has a queue, and can be woken.
        let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    }
    let Ok(sheets) = Sheets::new().inspect_err(|e| tracing::error!("places for windows: {e}"))
    else {
        return;
    };
    let mut drag: Option<Drag> = None;
    let mut placed = HashMap::new();
    let mut sides = Sides::default();
    loop {
        sides.follow(GAPS.load(Ordering::Relaxed));
        // SAFETY: an empty list of handles; `message` lives for the whole loop.
        unsafe {
            let mut message = MSG::default();
            if drag.is_some() {
                MsgWaitForMultipleObjects(None, false, 10, QS_ALLINPUT);
            } else if GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        for (window, began) in std::mem::take(&mut *lock(&MOVES)) {
            if began {
                let desks = lock(&DESKS).clone();
                drag = Drag::begin(HWND(window as *mut _), desks);
            } else if let Some(done) = drag.take_if(|d| d.window.0 as isize == window) {
                sheets.close();
                done.end(&mut placed);
            }
        }
        if let Some(drag) = &mut drag {
            drag.step(&sheets);
        } else {
            sides.look();
        }
    }
}

fn pressed() -> bool {
    // SAFETY: no pointers.
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let main = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(i32::from(main.0)) < 0
    }
}

fn mouse() -> POINT {
    let mut at = POINT::default();
    // SAFETY: a pointer valid for the call.
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

fn inside(r: RECT, p: POINT, more: i32) -> bool {
    (r.left - more..r.right + more).contains(&p.x) && (r.top - more..r.bottom + more).contains(&p.y)
}

/// What can be seen of a window: Windows counts the shadow at its sides too.
pub(crate) fn seen(window: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    let size = size_of::<RECT>() as u32;
    // SAFETY: a pointer valid for the call, with its size.
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size,
        )
    };
    read.ok().map(|()| r)
}

fn whole(window: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: a pointer valid for the call.
    unsafe { GetWindowRect(window, &mut r) }.ok().map(|()| r)
}

pub(crate) fn size(r: RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

/// A place in the panel and on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Zone {
    /// Inside the panel.
    small: RECT,
    /// On the screen.
    big: RECT,
    full: bool,
}

/// The open panel.
struct Panel {
    at: RECT,
    zones: Vec<Zone>,
}

impl Panel {
    /// Below `mouse`, at the top of the part of the screen that windows can use.
    fn new(desk: &Desk, work: RECT, scale: f64, mouse: i32, gaps: bool) -> Self {
        let px = |points: f64| (points * scale).round() as i32;
        let [_, _, w, h] = desk.screen;
        let tall = px(if w < h { 72.0 } else { 48.0 });
        let wide = (tall * w / h.max(1)).clamp(px(40.0), px(112.0));
        let (pad, gap) = (px(12.0), px(10.0));
        // On a narrow screen they go on more rows.
        let room = size(work).0 - 2 * pad;
        let a_row = ((room - pad) / (wide + gap)).max(1) as usize;
        let columns = desk.layouts.len().min(a_row) as i32;
        let rows = desk.layouts.len().div_ceil(a_row) as i32;
        let all_w = 2 * pad + columns * wide + (columns - 1) * gap;
        let all_h = 2 * pad + rows * tall + (rows - 1) * gap;
        let left = (mouse - all_w / 2)
            .min(work.right - pad - all_w)
            .max(work.left + pad);
        let top = work.top + px(10.0);
        let mut zones = Vec::new();
        for (i, layout) in desk.layouts.iter().enumerate() {
            let x = pad + (i % a_row) as i32 * (wide + gap);
            let y = pad + (i / a_row) as i32 * (tall + gap);
            for zone in &layout.zones {
                let gap = if gaps { px(f64::from(GAP)) } else { 0 };
                let part = |r: RECT| {
                    let (w, h) = size(r);
                    let [x, y, zw, zh] = zone.map(i32::from);
                    RECT {
                        left: r.left + w * x / 24,
                        top: r.top + h * y / 24,
                        right: r.left + w * (x + zw) / 24,
                        bottom: r.top + h * (y + zh) / 24,
                    }
                };
                zones.push(Zone {
                    small: part(RECT {
                        left: x,
                        top: y,
                        right: x + wide,
                        bottom: y + tall,
                    }),
                    big: apart(part(work), work, gap),
                    full: layout.zones.len() == 1,
                });
            }
        }
        Self {
            at: RECT {
                left,
                top,
                right: left + all_w,
                bottom: top + all_h,
            },
            zones,
        }
    }

    fn under(&self, mouse: POINT) -> Option<usize> {
        let here = POINT {
            x: mouse.x - self.at.left,
            y: mouse.y - self.at.top,
        };
        self.zones.iter().position(|z| inside(z.small, here, 0))
    }
}

struct Drag {
    window: HWND,
    desks: Vec<Desk>,
    from: POINT,
    /// Where the window was.
    first: RECT,
    /// A window already at the top doesn't open the panel until it really moves.
    ready: bool,
    panel: Option<Panel>,
    chosen: Option<usize>,
}

impl Drag {
    /// Nothing if the window doesn't move, or can't be moved from here.
    fn begin(window: HWND, desks: Vec<Desk>) -> Option<Self> {
        if desks.is_empty() || !pressed() || sizing() {
            return None;
        }
        let at = mouse();
        let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        // SAFETY: no pointers; Windows also accepts windows already closed.
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
            if style & WS_THICKFRAME.0 == 0 {
                return None;
            }
            // A program running as administrator doesn't listen to the others.
            SetWindowPos(window, None, 0, 0, 0, 0, still).ok()?;
        }
        Some(Self {
            window,
            desks,
            first: whole(window)?,
            from: at,
            ready: false,
            panel: None,
            chosen: None,
        })
    }

    fn step(&mut self, sheets: &Sheets) {
        // Released: what was chosen stays so until Windows says that it's over.
        if !pressed() {
            return;
        }
        // Some programs draw their own arrows, and `sizing` doesn't know them.
        if whole(self.window).is_some_and(|now| stretched(self.first, now)) {
            self.desks.clear();
            if self.panel.take().is_some() {
                self.chosen = None;
                sheets.close();
            }
            return;
        }
        let at = mouse();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: the structure declares its size and lives for the whole call.
        let known = unsafe {
            let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            GetMonitorInfoW(monitor, &mut info).as_bool()
        };
        if !known {
            return;
        }
        let scale = crate::scale(at.x, at.y);
        let px = |points: f64| (points * scale).round() as i32;
        let top = at.y < info.rcWork.top + px(12.0);
        let gone = (at.x - self.from.x).abs().max((at.y - self.from.y).abs());
        self.ready |= !top || gone > px(40.0);
        let near = |p: &Panel| top || inside(p.at, at, px(48.0));
        if self.panel.as_ref().is_some_and(|p| !near(p)) {
            self.panel = None;
            self.chosen = None;
            sheets.close();
        }
        // Along the top it follows the mouse; further down it stays, to be reached.
        if top && self.ready {
            let m = info.rcMonitor;
            let (w, h) = size(m);
            let desk = self
                .desks
                .iter()
                .find(|d| d.screen == [m.left, m.top, w, h]);
            if let Some(desk) = desk.filter(|d| !d.layouts.is_empty()) {
                let panel =
                    Panel::new(desk, info.rcWork, scale, at.x, GAPS.load(Ordering::Relaxed));
                if self.panel.as_ref().is_none_or(|p| p.at != panel.at) {
                    sheets.draw(&panel, self.chosen, scale);
                    self.panel = Some(panel);
                }
            }
        }
        if let Some(panel) = &self.panel {
            let now = panel.under(at);
            if now != self.chosen {
                self.chosen = now;
                sheets.draw(panel, now, scale);
                sheets.show_place(now.map(|n| panel.zones[n].big), self.window, scale);
            }
        }
    }

    /// `placed`: where a window was put, and how big it was before.
    fn end(self, placed: &mut HashMap<isize, (RECT, (i32, i32))>) {
        let window = self.window;
        let key = window.0 as isize;
        let (Some(now), Some(whole)) = (seen(window), whole(window)) else {
            return;
        };
        // SAFETY: Windows also accepts windows already closed.
        placed.retain(|w, _| unsafe { IsWindow(Some(HWND(*w as *mut _))) }.as_bool());
        let before = placed.remove(&key);
        let same = |r: RECT| {
            let ((a, b), (c, d)) = (size(r), size(now));
            (a - c).abs() < 3 && (b - d).abs() < 3
        };
        let before = before.filter(|(place, _)| same(*place));
        // Still pressed: it was Esc.
        let zone = self.chosen.filter(|_| !pressed());
        let zone = zone.and_then(|n| Some(self.panel?.zones[n]));
        if let Some(zone) = zone {
            let old = before.map_or(size(whole), |(_, old)| old);
            if !zone.full {
                placed.insert(key, (zone.big, old));
            }
            // A slow window doesn't have to hold the next one.
            std::thread::spawn(move || put(key, zone));
        } else if let Some((place, old)) = before {
            if place.left == now.left && place.top == now.top {
                placed.insert(key, (place, old));
                return;
            }
            // Taken away from its place it's as big as before, still under the mouse.
            let x = mouse().x;
            let left = x - (x - whole.left) * old.0 / size(whole).0.max(1);
            let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            // SAFETY: as above.
            let _ = unsafe { SetWindowPos(window, None, left, whole.top, old.0, old.1, how) };
        }
    }
}

/// Pulled up by its top edge, or by a corner of it: the bottom doesn't move. Lower down the panel
/// never opens.
fn stretched(first: RECT, now: RECT) -> bool {
    let sides = first.left == now.left || first.right == now.right;
    first.bottom == now.bottom && first.top != now.top && sides
}

/// The mouse has the arrows that change the size of a window.
fn sizing() -> bool {
    let mut now = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure declares its size; the cursors are those of Windows, never freed.
    unsafe {
        let known = GetCursorInfo(&mut now).is_ok();
        known
            && [IDC_SIZENS, IDC_SIZEWE, IDC_SIZENESW, IDC_SIZENWSE]
                .iter()
                .any(|c| LoadCursorW(None, *c).is_ok_and(|c| c == now.hCursor))
    }
}

/// On a screen with other points per pixel a window changes its size by itself: it's asked again.
fn put(window: isize, zone: Zone) {
    let window = HWND(window as *mut _);
    let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    let pause = || std::thread::sleep(Duration::from_millis(60));
    // SAFETY: Windows also accepts windows already closed.
    unsafe {
        if IsZoomed(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
            pause();
        }
        if zone.full {
            // Windows maximizes it on the screen where it is, which can be another one.
            let Some(r) = whole(window) else { return };
            let ((w, h), z) = (size(r), zone.big);
            let (x, y) = ((z.left + z.right - w) / 2, (z.top + z.bottom - h) / 2);
            if MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
                != MonitorFromRect(&z, MONITOR_DEFAULTTONEAREST)
            {
                let _ = SetWindowPos(window, None, x, y, w, h, how);
                pause();
            }
            let _ = ShowWindowAsync(window, SW_MAXIMIZE);
            return;
        }
    }
    fit(window, zone.big);
}

/// Puts a window on a part of a screen (x, y, width and height, from 0 to 1): the one with the
/// point `on`, or the one it's on. It blocks for a moment.
pub fn place(window: isize, part: [f64; 4], on: Option<(i32, i32)>, gaps: bool) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` declares its size; Windows also accepts windows already closed.
    let read = unsafe {
        let _ = ShowWindowAsync(HWND(window as *mut _), SW_SHOWNOACTIVATE);
        let monitor = match on {
            Some((x, y)) => MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(HWND(window as *mut _), MONITOR_DEFAULTTONEAREST),
        };
        GetMonitorInfoW(monitor, &mut info)
    };
    if !read.as_bool() {
        return;
    }
    std::thread::sleep(Duration::from_millis(60));
    let work = info.rcWork;
    let gap = if gaps { GAP } else { 0 };
    let gap = (f64::from(gap) * crate::scale(work.left, work.top)).round() as i32;
    let ((w, h), [x, y, pw, ph]) = (size(work), part);
    let at = |start: i32, all: i32, how: f64| start + (f64::from(all) * how).round() as i32;
    let big = RECT {
        left: at(work.left, w, x),
        top: at(work.top, h, y),
        right: at(work.left, w, x + pw),
        bottom: at(work.top, h, y + ph),
    };
    let zone = Zone {
        small: big,
        big: apart(big, work, gap),
        full: part == [0.0, 0.0, 1.0, 1.0],
    };
    put(window, zone);
}

/// What can be seen of the window goes exactly there.
fn fit(window: HWND, to: RECT) {
    let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    for turn in 0..3 {
        // The user took it in the meantime.
        if turn > 0 && pressed() {
            return;
        }
        let (Some(all), Some(part)) = (whole(window), seen(window)) else {
            return;
        };
        if part == to {
            return;
        }
        let (left, top) = (
            to.left - (part.left - all.left),
            to.top - (part.top - all.top),
        );
        let right = to.right + (all.right - part.right);
        let bottom = to.bottom + (all.bottom - part.bottom);
        // SAFETY: Windows also accepts windows already closed.
        let _ = unsafe { SetWindowPos(window, None, left, top, right - left, bottom - top, how) };
        std::thread::sleep(Duration::from_millis(60));
    }
}

// ---- The windows that Windows itself puts side by side

/// The two halves of a gap.
fn halves(gap: i32) -> (i32, i32) {
    (gap / 2, gap - gap / 2)
}

/// A place away from the ones next to it; at the edges of `work` it stays there.
fn apart(mut r: RECT, work: RECT, gap: i32) -> RECT {
    let (before, after) = halves(gap);
    r.left += if r.left > work.left { after } else { 0 };
    r.top += if r.top > work.top { after } else { 0 };
    r.right -= if r.right < work.right { before } else { 0 };
    r.bottom -= if r.bottom < work.bottom { before } else { 0 };
    r
}

/// The same for windows already side by side on one screen. Those `still`, that already have their
/// gap, stay as they are: the others go around them.
fn loosen(all: &[(RECT, bool)], work: RECT, gap: i32) -> Vec<RECT> {
    let wide: Vec<Side> = all
        .iter()
        .map(|(r, still)| Side {
            ends: [r.left, r.right],
            across: [r.top, r.bottom],
            still: *still,
        })
        .collect();
    let tall: Vec<Side> = all
        .iter()
        .map(|(r, still)| Side {
            ends: [r.top, r.bottom],
            across: [r.left, r.right],
            still: *still,
        })
        .collect();
    let new = |i: usize| {
        let (h, v) = ([work.left, work.right], [work.top, work.bottom]);
        RECT {
            left: end(i, 0, &wide, h, gap),
            top: end(i, 0, &tall, v, gap),
            right: end(i, 1, &wide, h, gap),
            bottom: end(i, 1, &tall, v, gap),
        }
    };
    (0..all.len()).map(new).collect()
}

/// A window in one direction.
struct Side {
    ends: [i32; 2],
    /// In the other direction.
    across: [i32; 2],
    still: bool,
}

/// Where the end `n` (0 is the first) of a window goes. `room` is the screen.
fn end(me: usize, n: usize, all: &[Side], room: [i32; 2], gap: i32) -> i32 {
    let mine = &all[me];
    let x = mine.ends[n];
    // At the edge of the screen, or already in its place.
    if mine.still || (x - room[n]).abs() <= gap {
        return x;
    }
    // Which way is inside the window.
    let (sign, half) = match n {
        0 => (1, halves(gap).1),
        _ => (-1, halves(gap).0),
    };
    // The places of Windows are at fractions of the screen.
    let on_grid = |x: i32| {
        let part = f64::from(room[1] - room[0]) / 24.0;
        let steps = f64::from(x - room[0]) / part;
        (steps - steps.round()).abs() * part <= 1.5
    };
    let beside = all
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != me && s.across[0] < mine.across[1] && mine.across[0] < s.across[1]);
    // How far the end of the other is, from it to this one.
    let far = |s: &Side| (x - s.ends[1 - n]) * sign;
    match beside.map(|(_, s)| s).find(|s| far(s).abs() <= gap) {
        Some(s) if far(s) == gap => x,
        Some(s) if s.still => s.ends[1 - n] + sign * gap,
        // Only one of the two may be where Windows put it.
        Some(s) => {
            let other = s.ends[1 - n];
            let line = match (on_grid(x), on_grid(other)) {
                (true, _) => x,
                (_, true) => other,
                _ => (x + other).div_euclid(2),
            };
            line + sign * half
        }
        None if on_grid(x) => x + sign * half,
        None => x,
    }
}

/// Keeps the gap between the windows put side by side with the keys, the edges of the screen or the
/// button that maximizes. No event says it, short of one for every pixel the mouse moves.
#[derive(Default)]
struct Sides {
    timer: usize,
    /// The window in front and where it was the last time.
    front: Option<(isize, RECT)>,
    /// Windows can move it before saying that it's beside another: it's looked at twice.
    twice: bool,
    /// The windows that have their gap, and where they are.
    still: HashMap<isize, RECT>,
}

impl Sides {
    fn follow(&mut self, on: bool) {
        // SAFETY: a timer of this thread, without a function: it only ends the wait.
        unsafe {
            if on && self.timer == 0 {
                self.timer = SetTimer(None, 0, 200, None);
            } else if !on && self.timer != 0 {
                let _ = KillTimer(None, std::mem::take(&mut self.timer));
                self.front = None;
                self.still.clear();
            }
        }
    }

    fn look(&mut self) {
        if self.timer == 0 || pressed() {
            return;
        }
        // SAFETY: no pointers.
        let front = unsafe { GetForegroundWindow() };
        let now = seen(front).map(|r| (front.0 as isize, r));
        let moved = now != self.front;
        if now.is_none() || !(moved || self.twice) || choosing(front) {
            return;
        }
        self.front = now;
        self.twice = moved;
        let mut found: Vec<HWND> = Vec::new();
        // SAFETY: the list lives for the whole call, which ends before going on.
        let _ = unsafe { EnumWindows(Some(arranged), LPARAM(&raw mut found as isize)) };
        let mut screens: HashMap<isize, Vec<(HWND, RECT)>> = HashMap::new();
        for window in found {
            // SAFETY: Windows also accepts windows already closed.
            let screen = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
            if let Some(r) = seen(window) {
                screens
                    .entry(screen.0 as isize)
                    .or_default()
                    .push((window, r));
            }
        }
        let known = std::mem::take(&mut self.still);
        for (screen, windows) in screens {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: the structure declares its size and lives for the whole call.
            if !unsafe { GetMonitorInfoW(HMONITOR(screen as *mut _), &mut info) }.as_bool() {
                continue;
            }
            let work = info.rcWork;
            let scale = crate::scale(work.left, work.top);
            let gap = (f64::from(GAP) * scale).round() as i32;
            let place = |(window, r): &(HWND, RECT)| {
                let still = known.get(&(window.0 as isize)) == Some(r);
                (*r, still)
            };
            let places: Vec<_> = windows.iter().map(place).collect();
            for ((window, old), new) in windows.iter().zip(loosen(&places, work, gap)) {
                let window = window.0 as isize;
                if *old == new {
                    self.still.insert(window, new);
                } else {
                    // A slow window doesn't have to hold the others.
                    std::thread::spawn(move || fit(HWND(window as *mut _), new));
                }
            }
        }
    }
}

/// Windows is asking what to put in the space left: moving a window now would close it.
fn choosing(front: HWND) -> bool {
    crate::tasks::class_of(front) == "XamlExplorerHostIslandWindow"
}

unsafe extern "system" fn arranged(window: HWND, list: LPARAM) -> BOOL {
    let mut cloaked = 0u32;
    // SAFETY: `list` is the one of `look`, which waits for the end; the pointer is valid for the
    // call, with its size.
    unsafe {
        if IsWindowVisible(window).as_bool()
            && IsWindowArranged(window).as_bool()
            && !IsIconic(window).as_bool()
        {
            let to = (&raw mut cloaked).cast();
            let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, to, size_of::<u32>() as u32);
            if cloaked == 0 {
                (*(list.0 as *mut Vec<HWND>)).push(window);
            }
        }
    }
    true.into()
}

// ---- Drawing

use crate::paint::{self, Part};

/// The panel, and the place shown where the window would go. The mouse goes through both.
struct Sheets {
    panel: HWND,
    place: HWND,
}

unsafe extern "system" fn plain(what: HWND, m: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // SAFETY: Windows gives the drawing surface of its own window; the rest goes to it as it is.
    unsafe {
        if m != WM_ERASEBKGND {
            return DefWindowProcW(what, m, wide, long);
        }
        let mut all = RECT::default();
        let _ = GetClientRect(what, &mut all);
        let brush = CreateSolidBrush(paint::reversed(paint::of(Part::Main)));
        FillRect(HDC(wide.0 as _), &all, brush);
        let _ = DeleteObject(brush.into());
        LRESULT(1)
    }
}

impl Sheets {
    fn new() -> windows::core::Result<Self> {
        let class = w!("NexusSnap");
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        // SAFETY: constant texts, and `plain` lives as long as the program.
        unsafe {
            let kind = WNDCLASSW {
                lpfnWndProc: Some(plain),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&kind);
            let make = |style| {
                let (x, y, w, h) = (0, 0, 0, 0);
                let title = w!("");
                CreateWindowExW(
                    style, class, title, WS_POPUP, x, y, w, h, None, None, None, None,
                )
            };
            let place = make(style & !WS_EX_TOPMOST)?;
            SetLayeredWindowAttributes(place, COLORREF(0), 72, LWA_ALPHA)?;
            let round = DWMWCP_ROUND;
            let size = size_of_val(&round) as u32;
            let what = DWMWA_WINDOW_CORNER_PREFERENCE;
            let _ = DwmSetWindowAttribute(place, what, (&raw const round).cast(), size);
            Ok(Self {
                panel: make(style)?,
                place,
            })
        }
    }

    fn close(&self) {
        for window in [self.panel, self.place] {
            // SAFETY: windows of this thread.
            let _ = unsafe { ShowWindow(window, SW_HIDE) };
        }
    }

    /// Behind the window that moves, or it would hide it.
    fn show_place(&self, place: Option<RECT>, moving: HWND, scale: f64) {
        // SAFETY: windows of this thread, and one that may be gone.
        unsafe {
            let Some(r) = place else {
                let _ = ShowWindow(self.place, SW_HIDE);
                return;
            };
            if !IsWindowVisible(self.place).as_bool() {
                // The theme may have changed since the last time.
                let _ = InvalidateRect(Some(self.place), None, true);
            }
            let gap = (4.0 * scale).round() as i32;
            let (w, h) = size(r);
            let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let (x, y) = (r.left + gap, r.top + gap);
            let (w, h) = (w - 2 * gap, h - 2 * gap);
            let _ = SetWindowPos(self.place, Some(moving), x, y, w, h, how);
        }
    }

    fn draw(&self, panel: &Panel, chosen: Option<usize>, scale: f64) {
        let (w, h) = size(panel.at);
        let s = scale as f32;
        let mut picture = Picture::new(w, h);
        let all = [0.0, 0.0, w as f32, h as f32];
        picture.fill(all, 12.0 * s, paint::of(Part::Line));
        picture.fill(
            [s, s, all[2] - s, all[3] - s],
            11.0 * s,
            paint::of(Part::Back),
        );
        for (i, zone) in panel.zones.iter().enumerate() {
            let r = zone.small;
            let half = 1.5 * s;
            let part = [
                r.left as f32 + half,
                r.top as f32 + half,
                r.right as f32 - half,
                r.bottom as f32 - half,
            ];
            let color = if chosen == Some(i) {
                Part::Main
            } else {
                Part::Zone
            };
            picture.fill(part, 4.0 * s, paint::of(color));
        }
        picture.show(self.panel, panel.at);
    }
}

/// Colors already multiplied by how much they cover, as Windows wants them.
struct Picture {
    w: i32,
    h: i32,
    dots: Vec<u32>,
}

impl Picture {
    fn new(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            dots: vec![0; (w.max(0) * h.max(0)) as usize],
        }
    }

    /// A rectangle with round corners: left, top, right, bottom.
    fn fill(&mut self, [l, t, r, b]: [f32; 4], round: f32, color: u32) {
        let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
        for y in (t as i32).max(0)..(b.ceil() as i32).min(self.h) {
            for x in (l as i32).max(0)..(r.ceil() as i32).min(self.w) {
                // How far the dot is from the border.
                let dx = (x as f32 + 0.5 - cx).abs() - (r - l) / 2.0 + round;
                let dy = (y as f32 + 0.5 - cy).abs() - (b - t) / 2.0 + round;
                let out = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round;
                let part = (0.5 - out).clamp(0.0, 1.0);
                let dot = &mut self.dots[(y * self.w + x) as usize];
                let mix = |shift: u32, new: f32| {
                    let old = (*dot >> shift & 0xff) as f32;
                    ((new * part + old * (1.0 - part)).round() as u32) << shift
                };
                let of = |shift: u32| (color >> shift & 0xff) as f32;
                *dot = mix(24, 255.0) | mix(16, of(16)) | mix(8, of(8)) | mix(0, of(0));
            }
        }
    }

    fn show(&self, window: HWND, at: RECT) {
        let kind = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.w,
                // From the top down.
                biHeight: -self.h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: the bitmap has exactly `dots.len()` pixels of 4 bytes; all that is made here is
        // freed here.
        unsafe {
            let ink = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            if let Ok(sheet) =
                CreateDIBSection(Some(ink), &kind, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                std::ptr::copy_nonoverlapping(self.dots.as_ptr(), bits.cast(), self.dots.len());
                let old = SelectObject(ink, sheet.into());
                let (place, all) = (
                    POINT {
                        x: at.left,
                        y: at.top,
                    },
                    SIZE {
                        cx: self.w,
                        cy: self.h,
                    },
                );
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                };
                let from = POINT::default();
                let _ = UpdateLayeredWindow(
                    window,
                    None,
                    Some(&place),
                    Some(&all),
                    Some(ink),
                    Some(&from),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(ink, old);
                let _ = DeleteObject(sheet.into());
                let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, still);
            }
            let _ = DeleteDC(ink);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use nexus_config::snap::ready;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_panel_stays_on_its_screen() {
        for (screen, scale) in [
            ([0, 0, 1920, 1080], 1.0),
            ([-1080, -300, 1080, 1920], 1.5),
            ([1920, 0, 3440, 1440], 1.25),
        ] {
            let [x, y, w, h] = screen;
            let desk = Desk {
                screen,
                layouts: ready(),
            };
            let work = rect(x, y + 52, x + w, y + h);
            for mouse in [x, x + w / 2, x + w - 1] {
                let panel = Panel::new(&desk, work, scale, mouse, false);
                assert!(panel.at.left >= x && panel.at.right <= x + w, "{screen:?}");
                assert!(panel.at.top > work.top);
                let (pw, ph) = size(panel.at);
                for (i, z) in panel.zones.iter().enumerate() {
                    assert!(z.small.left > 0 && z.small.right < pw);
                    assert!(z.small.top > 0 && z.small.bottom < ph);
                    let middle = POINT {
                        x: panel.at.left + (z.small.left + z.small.right) / 2,
                        y: panel.at.top + (z.small.top + z.small.bottom) / 2,
                    };
                    assert_eq!(panel.under(middle), Some(i));
                }
            }
        }
    }

    #[test]
    fn places_have_no_gaps() {
        let desk = Desk {
            screen: [0, 0, 1921, 1081],
            layouts: vec![ready().swap_remove(4)],
        };
        let work = rect(0, 40, 1921, 1081);
        let panel = Panel::new(&desk, work, 1.0, 500, false);
        let big: Vec<RECT> = panel.zones.iter().map(|z| z.big).collect();
        assert_eq!((big[0].left, big[2].right), (0, 1921));
        assert_eq!((big[0].right, big[1].right), (big[1].left, big[2].left));
        assert!(big.iter().all(|r| (r.top, r.bottom) == (40, 1081)));
        let panel = Panel::new(&desk, work, 1.0, 500, true);
        let big: Vec<RECT> = panel.zones.iter().map(|z| z.big).collect();
        assert_eq!((big[0].left, big[2].right), (0, 1921));
        assert_eq!(big[0].right + GAP, big[1].left);
        assert_eq!(big[1].right + GAP, big[2].left);
    }

    #[test]
    fn windows_side_by_side_get_one_gap() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let work = r(-1914, 46, -6, 1074);
        let middle = -960;
        for gap in [6, 7, 9] {
            let new_ones = |all: &[RECT]| -> Vec<_> { all.iter().map(|r| (*r, false)).collect() };
            let all = [
                r(-1914, 46, middle, 1074),
                r(middle, 46, -6, 560),
                r(middle, 560, -6, 1074),
            ];
            let new = loosen(&new_ones(&all), work, gap);
            assert_eq!(new[1].left - new[0].right, gap);
            assert_eq!(new[2].top - new[1].bottom, gap);
            assert_eq!((new[0].left, new[0].top, new[0].bottom), (-1914, 46, 1074));
            assert_eq!((new[1].right, new[1].top, new[2].bottom), (-6, 46, 1074));
            // Once is enough.
            assert_eq!(loosen(&new_ones(&new), work, gap), new);
            // One at a time: Windows puts the second against the first, which has its gap already.
            let first = loosen(&new_ones(&all[..1]), work, gap)[0];
            assert_eq!(first, new[0]);
            assert_eq!(loosen(&[(first, true)], work, gap)[0], first);
            let second = r(first.right, 46, -6, 1074);
            let both = loosen(&[(first, true), (second, false)], work, gap);
            assert_eq!(both, [first, r(new[1].left, 46, -6, 1074)]);
        }
        // The user moved the line between them.
        let mine = [r(-1914, 46, -701, 1074), r(-701, 46, -6, 1074)];
        let new = loosen(&mine.map(|r| (r, false)), work, 6);
        assert_eq!((new[0].right, new[1].left), (-704, -698));
        assert_eq!(loosen(&[(mine[0], false)], work, 6), mine[..1]);
    }

    #[test]
    fn a_window_pulled_by_its_edge_is_not_moved() {
        let at = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let first = at(100, 100, 500, 400);
        assert!(stretched(first, at(100, 20, 500, 400)));
        assert!(stretched(first, at(80, 20, 500, 400)));
        assert!(!stretched(first, at(100, 20, 500, 320)));
        assert!(!stretched(first, first));
        // A maximized window goes back to its size as soon as it's moved.
        assert!(!stretched(at(0, 0, 1920, 1040), at(300, 2, 1100, 602)));
    }

    #[test]
    fn corners_are_clear() {
        let mut picture = Picture::new(20, 20);
        picture.fill([0.0, 0.0, 20.0, 20.0], 6.0, 0xdcb86f);
        assert_eq!(picture.dots[0], 0);
        assert_eq!(picture.dots[10 * 20 + 10], 0xffdc_b86f);
    }
}
