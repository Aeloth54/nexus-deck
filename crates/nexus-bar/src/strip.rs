//! A strip along an edge that maximized windows leave free. The window is bigger than the strip,
//! to have room for the panels, but only the strip and the open panel can be seen and touched.

use crate::glass::Plates;
use nexus_config::Edge;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, CombineRgn, CreateRectRgn, DeleteObject, FillRect, GetStockObject, HBRUSH, HDC,
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, RGN_OR, SetWindowRgn,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA, DefSubclassProc,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHAppBarMessage, SHQueryUserNotificationState, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// How thick it is, in points: the text of a vertical bar needs more room.
const LYING: i32 = 40;
const STANDING: i32 = 56;
/// Around a bar that floats.
pub(crate) const GAP: i32 = 6;
/// Room for the panels.
const DEEP: i32 = 760;
const WIDE: i32 = 440;

/// Dots per point on the screen that has this pixel.
pub fn scale(x: i32, y: i32) -> f64 {
    let (mut dpi, mut same) = (96, 96);
    // SAFETY: two pointers valid for the duration of the call.
    let _ = unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)
    };
    f64::from(dpi) / 96.0
}

/// The bars behind a full screen window.
static COVERED: Mutex<BTreeSet<isize>> = Mutex::new(BTreeSet::new());

/// How a bar is on its screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    pub edge: Edge,
    /// Off the edge.
    pub floats: bool,
    /// Its window also reaches the middle of the screen.
    pub center: bool,
    /// The page hides it: the windows can use its room too.
    pub hides: bool,
}

/// Lives inside the window, which frees it when it closes.
pub struct Strip {
    window: HWND,
    form: Form,
    /// The whole screen, in pixels.
    screen: RECT,
    scale: f64,
    /// The bar inside the window, with the gap around it if it floats.
    bar: RECT,
    /// What can be seen of the bar, as the page says; empty is all of it.
    shapes: Vec<RECT>,
    /// The open panels inside the window.
    panels: Vec<RECT>,
    /// Something shown for a moment without being asked, and whether it's of glass.
    hint: Option<(RECT, bool)>,
    /// Where the bar and its panels are of glass.
    glass: [Vec<RECT>; 2],
    plates: Plates,
    changed: Box<dyn Fn()>,
}

fn message() -> u32 {
    static ID: AtomicU32 = AtomicU32::new(0);
    if ID.load(Ordering::Relaxed) == 0 {
        // SAFETY: a constant name.
        let id = unsafe { RegisterWindowMessageW(w!("NexusBarStrip")) };
        ID.store(id, Ordering::Relaxed);
    }
    ID.load(Ordering::Relaxed)
}

pub(crate) fn again() -> u32 {
    static ID: AtomicU32 = AtomicU32::new(0);
    if ID.load(Ordering::Relaxed) == 0 {
        // SAFETY: a constant name.
        let id = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        ID.store(id, Ordering::Relaxed);
    }
    ID.load(Ordering::Relaxed)
}

/// The strip of `screen` along `edge`, that many pixels thick.
pub(crate) fn along(screen: RECT, edge: Edge, thick: i32) -> RECT {
    let mut r = screen;
    match edge {
        Edge::Top => r.bottom = r.top + thick,
        Edge::Bottom => r.top = r.bottom - thick,
        Edge::Left => r.right = r.left + thick,
        Edge::Right => r.left = r.right - thick,
    }
    r
}

/// What Windows wants to know about a strip on this edge.
pub(crate) fn data(window: HWND, edge: Edge) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window,
        uEdge: match edge {
            Edge::Top => ABE_TOP,
            Edge::Bottom => ABE_BOTTOM,
            Edge::Left => ABE_LEFT,
            Edge::Right => ABE_RIGHT,
        },
        ..Default::default()
    }
}

fn shift(r: RECT, x: i32, y: i32) -> RECT {
    RECT {
        left: r.left - x,
        top: r.top - y,
        right: r.right - x,
        bottom: r.bottom - y,
    }
}

impl Strip {
    /// To call on the thread of the window. `changed`: the screens are no longer the same.
    pub fn attach(window: isize, changed: impl Fn() + 'static) -> bool {
        let window = HWND(window as *mut _);
        let strip = Box::new(Self {
            window,
            form: Form {
                edge: Edge::Top,
                floats: false,
                center: false,
                hides: false,
            },
            screen: RECT::default(),
            scale: 1.0,
            bar: RECT::default(),
            shapes: Vec::new(),
            panels: Vec::new(),
            hint: None,
            glass: Default::default(),
            plates: Plates::default(),
            changed: Box::new(changed),
        });
        // SAFETY: the window is of this thread; the box is freed only when it's destroyed.
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize;
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_APPWINDOW.0 as isize));
            let mut data = strip.data();
            data.uCallbackMessage = message();
            SHAppBarMessage(ABM_NEW, &mut data);
            let strip = Box::into_raw(strip);
            let done = SetWindowSubclass(window, Some(hear), 1, strip as usize).as_bool();
            if !done {
                SHAppBarMessage(ABM_REMOVE, &mut data);
                drop(Box::from_raw(strip));
            }
            done
        }
    }

    /// Puts the bar there. `screen`: x, y, width and height in pixels.
    pub fn place(window: isize, screen: [i32; 4], form: Form) {
        with(window, |strip| {
            let [x, y, w, h] = screen;
            strip.form = form;
            strip.scale = scale(x + w / 2, y + h / 2);
            strip.screen = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            strip.settle();
        });
    }

    /// Above a game or a video too, until it loses the keyboard.
    pub fn uncover(window: isize) {
        stack(HWND(window as _), HWND_TOPMOST);
    }

    /// The open panels, in points inside the page.
    pub fn open(window: isize, panels: &[[f64; 4]], glass: bool) {
        with(window, |strip| {
            strip.panels = panels.iter().map(|p| strip.pixels(*p)).collect();
            strip.glass[1] = if glass {
                strip.panels.clone()
            } else {
                Vec::new()
            };
            strip.cut();
        });
    }

    /// Something to show for a moment, in points inside the page. Above a game it's there without the
    /// bar, and without taking the keyboard.
    pub fn hint(window: isize, place: Option<[f64; 4]>, glass: bool) {
        with(window, |strip| {
            strip.hint = place.map(|p| (strip.pixels(p), glass));
            let covered = strip.covered();
            // A game that has the screen for itself could be thrown out of it.
            if covered && strip.hint.is_some() && alone_on_screen() {
                strip.hint = None;
            }
            let over = strip.hint.is_some();
            if covered && !over {
                stack(strip.window, HWND_BOTTOM);
            }
            strip.cut();
            if covered && over {
                rise(strip.window);
            }
        });
    }

    /// Behind a full screen window, and not in use.
    fn covered(&self) -> bool {
        let all = COVERED.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: no pointers.
        all.contains(&(self.window.0 as isize)) && unsafe { GetForegroundWindow() } != self.window
    }

    /// Points inside the page, as pixels inside the window.
    pub(crate) fn inside(window: isize, place: [f64; 4]) -> Option<RECT> {
        let mut found = None;
        with(window, |strip| found = Some(strip.pixels(place)));
        found
    }

    /// The parts of the bar, in points inside the page: between them the mouse goes through.
    /// `glass`: those with the blur of Windows behind.
    pub fn shape(window: isize, shapes: &[[f64; 4]], glass: &[[f64; 4]]) {
        with(window, |strip| {
            strip.glass[0] = glass.iter().map(|s| strip.pixels(*s)).collect();
            strip.shapes = shapes.iter().map(|s| strip.pixels(*s)).collect();
            strip.cut();
        });
    }

    fn pixels(&self, [x, y, w, h]: [f64; 4]) -> RECT {
        RECT {
            left: (x * self.scale).floor() as i32,
            top: (y * self.scale).floor() as i32,
            right: ((x + w) * self.scale).ceil() as i32,
            bottom: ((y + h) * self.scale).ceil() as i32,
        }
    }

    /// How much of the screen it takes from its edge, in pixels, with this many points more.
    fn thickness(&self, more: i32) -> i32 {
        let points = match self.form.edge {
            Edge::Top | Edge::Bottom => LYING,
            Edge::Left | Edge::Right => STANDING,
        };
        let gaps = if self.form.floats { 2 * GAP } else { 0 };
        (f64::from(points + gaps + more) * self.scale).round() as i32
    }

    fn data(&self) -> APPBARDATA {
        data(self.window, self.form.edge)
    }

    /// The strip to ask for: never over the taskbar of Windows at the bottom.
    fn wanted(&self) -> RECT {
        let mut screen = self.screen;
        if self.form.edge != Edge::Top
            && let Some(top) = crate::taskbar::top(self.screen)
        {
            screen.bottom = top;
        }
        along(screen, self.form.edge, self.thickness(0))
    }

    /// Where Windows lets it be.
    fn granted(&self) -> RECT {
        let wanted = self.wanted();
        if self.form.hides {
            return wanted;
        }
        let mut data = self.data();
        data.rc = wanted;
        // SAFETY: the structure declares its size and lives for the whole call.
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut data) };
        let mut r = data.rc;
        // The gaps on the other edges are for the windows: the bar already has its own.
        let rim = (f64::from(GAP) * self.scale).round() as i32;
        let own = |now: i32, asked: i32| {
            if (now - asked).abs() <= rim {
                asked
            } else {
                now
            }
        };
        if matches!(self.form.edge, Edge::Left | Edge::Right) {
            r.top = own(r.top, wanted.top);
            r.bottom = own(r.bottom, wanted.bottom);
        } else {
            r.left = own(r.left, wanted.left);
            r.right = own(r.right, wanted.right);
        }
        // Another bar may have moved this one further in: it keeps its thickness.
        along(r, self.form.edge, self.thickness(0))
    }

    /// Asks Windows for the strip and goes there.
    fn settle(&mut self) {
        let mut data = self.data();
        let mut bar = self.granted();
        // A strip of nothing: Windows still tells when a game covers the screen.
        data.rc = if self.form.hides {
            along(self.screen, self.form.edge, 0)
        } else {
            bar
        };
        // SAFETY: as above.
        unsafe { SHAppBarMessage(ABM_SETPOS, &mut data) };
        if !self.form.hides {
            bar = data.rc;
        }
        let room = match self.form.edge {
            Edge::Top | Edge::Bottom => DEEP,
            Edge::Left | Edge::Right => WIDE,
        };
        let mut room = self.thickness(room);
        if self.form.center {
            // Not the whole screen, or Windows would take it for a game.
            let s = self.screen;
            let side = match self.form.edge {
                Edge::Top | Edge::Bottom => s.bottom - s.top,
                Edge::Left | Edge::Right => s.right - s.left,
            };
            room = room.max(side * 4 / 5);
        }
        let mut all = along(bar, self.form.edge, room);
        // Never on the next screen.
        all.left = all.left.max(self.screen.left);
        all.top = all.top.max(self.screen.top);
        all.right = all.right.min(self.screen.right);
        all.bottom = all.bottom.min(self.screen.bottom);
        // The bar is on the outer side: at the bottom and on the right the room is before it.
        self.bar = shift(bar, all.left, all.top);
        self.panels.clear();
        self.hint = None;
        self.glass[1].clear();
        // SAFETY: a window of this thread.
        let _ = unsafe {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                all.left,
                all.top,
                all.right - all.left,
                all.bottom - all.top,
                SWP_NOACTIVATE,
            )
        };
        self.cut();
    }

    /// Leaves only the bar and the panel. The page draws the round corners: outside them it's clear.
    fn cut(&mut self) {
        let whole = [self.bar];
        let bar = if self.shapes.is_empty() {
            &whole[..]
        } else {
            &self.shapes
        };
        // Above a game only the hint is seen.
        let hint = self.hint.as_ref().map(|(place, _)| place);
        let (bar, panels) = if hint.is_some() && self.covered() {
            (&whole[..0], &self.panels[..0])
        } else {
            (bar, &self.panels[..])
        };
        // SAFETY: the regions are ours; the last one passes to the window, the other is freed.
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            for r in bar.iter().chain(panels).chain(hint) {
                let more = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                CombineRgn(Some(region), Some(region), Some(more), RGN_OR);
                let _ = DeleteObject(more.into());
            }
            SetWindowRgn(self.window, Some(region), true);
        }
        self.glaze();
    }
}

impl Strip {
    fn glaze(&mut self) {
        let mut at = RECT::default();
        // SAFETY: a window of this thread and a pointer valid for the call.
        let seen = unsafe {
            IsWindowVisible(self.window).as_bool() && GetWindowRect(self.window, &mut at).is_ok()
        };
        let hint = self.hint.as_ref();
        let [bar, panels] = &self.glass;
        // See `cut`.
        let whole = hint.is_none() || !self.covered();
        let bar = bar.iter().map(|r| (r, self.form.floats));
        let all = bar.chain(panels.iter().map(|r| (r, true)));
        let hint = hint.filter(|(_, glass)| *glass).map(|(r, _)| (r, true));
        let all = all.filter(|_| whole).chain(hint);
        let places: Vec<_> = all
            .filter(|_| seen)
            .map(|(r, round)| (shift(*r, -at.left, -at.top), round))
            .collect();
        self.plates.put(self.window, &places);
    }
}

/// Whether a game has taken the whole screen from Windows, and isn't just a window as big as it.
fn alone_on_screen() -> bool {
    // SAFETY: no arguments.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Above or below the other windows, without touching anything else.
fn stack(window: HWND, place: HWND) {
    let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: no pointers.
    let _ = unsafe { SetWindowPos(window, Some(place), 0, 0, 0, 0, still) };
}

/// Just above the window in use. From behind a full screen window, asking to be on top of all of them
/// does nothing.
fn rise(window: HWND) {
    // SAFETY: no pointers; without a window above that one there is nothing to do.
    let above = unsafe { GetWindow(GetForegroundWindow(), GW_HWNDPREV) };
    if let Ok(above) = above
        && above != window
    {
        stack(window, above);
    }
}

fn with(window: isize, work: impl FnOnce(&mut Strip)) {
    let window = HWND(window as *mut _);
    let mut strip = 0usize;
    // SAFETY: the value is the one passed to `SetWindowSubclass`, alive as long as the window, and
    // everything happens on its thread.
    unsafe {
        let there = windows::Win32::UI::Shell::GetWindowSubclass(
            window,
            Some(hear),
            1,
            Some(&raw mut strip),
        );
        if there.as_bool() && strip != 0 {
            work(&mut *(strip as *mut Strip));
        }
    }
}

unsafe extern "system" fn hear(
    window: HWND,
    what: u32,
    wide: WPARAM,
    long: LPARAM,
    _: usize,
    strip: usize,
) -> LRESULT {
    let strip = strip as *mut Strip;
    // Calls into Windows can come back here before they end: the strip is read again every time
    // and never held.
    // SAFETY: `strip` lives until WM_NCDESTROY, and only this thread uses it.
    unsafe {
        if what == message() {
            match wide.0 as u32 {
                ABN_POSCHANGED => {
                    let _ = PostMessageW(Some(window), WM_APP + 1, WPARAM(0), LPARAM(0));
                }
                // A game or a full screen video on this screen: the bar goes behind.
                ABN_FULLSCREENAPP => {
                    let id = window.0 as isize;
                    let mut all = COVERED.lock().unwrap_or_else(PoisonError::into_inner);
                    let new = if long.0 != 0 {
                        all.insert(id)
                    } else {
                        all.remove(&id)
                    };
                    drop(all);
                    if long.0 == 0 {
                        stack(window, HWND_TOPMOST);
                        whole(strip);
                    } else if (*strip).hint.is_some() {
                        // Windows says it again when the hint goes above the game: it stays there.
                        if new {
                            (*strip).cut();
                        }
                    } else if GetForegroundWindow() != window {
                        stack(window, HWND_BOTTOM);
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        match what {
            // Outside the notification: Windows waits for the answer to that.
            m if m == WM_APP + 1 => {
                resettle(strip);
                return LRESULT(0);
            }
            WM_WINDOWPOSCHANGED => {
                let mut data = (*strip).data();
                SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut data);
                let how = (*(long.0 as *const WINDOWPOS)).flags;
                if how.contains(SWP_SHOWWINDOW) || how.contains(SWP_HIDEWINDOW) {
                    (*strip).glaze();
                } else if !how.contains(SWP_NOZORDER) {
                    (*strip).plates.follow(window);
                }
            }
            // Showing the window would make it an app like the others, also for Alt+Tab.
            WM_STYLECHANGING if wide.0 as i32 == GWL_EXSTYLE.0 => {
                let styles = long.0 as *mut STYLESTRUCT;
                (*styles).styleNew |= WS_EX_TOOLWINDOW.0;
                (*styles).styleNew &= !WS_EX_APPWINDOW.0;
            }
            // On a window cut to a shape Windows paints a title and a background, and they would be
            // seen behind the round corners.
            WM_NCPAINT => return LRESULT(0),
            WM_NCACTIVATE => return DefSubclassProc(window, what, wide, LPARAM(-1)),
            WM_ERASEBKGND => {
                let mut all = RECT::default();
                let _ = GetClientRect(window, &mut all);
                let clear = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                FillRect(HDC(wide.0 as *mut _), &all, clear);
                return LRESULT(1);
            }
            // Its menu can open over a game, and then goes back behind.
            WM_ACTIVATE => {
                let all = COVERED.lock().unwrap_or_else(PoisonError::into_inner);
                let covered = all.contains(&(window.0 as isize));
                drop(all);
                if covered {
                    let away = wide.0 as u32 & 0xffff == WA_INACTIVE;
                    stack(window, if away { HWND_BOTTOM } else { HWND_TOPMOST });
                    whole(strip);
                }
            }
            WM_DISPLAYCHANGE => ((*strip).changed)(),
            // The size is decided here, in pixels of the screen it's on.
            WM_DPICHANGED => {
                ((*strip).changed)();
                return LRESULT(0);
            }
            // Windows started its taskbar again and forgot the strips. It also arrives when the bar
            // asks the apps for their icons: then the strip is still there and nothing changes.
            m if m == again() => {
                let mut data = (*strip).data();
                data.uCallbackMessage = message();
                if SHAppBarMessage(ABM_NEW, &mut data) != 0 {
                    let _ = PostMessageW(Some(window), WM_APP + 2, WPARAM(0), LPARAM(0));
                }
            }
            m if m == WM_APP + 2 => {
                (*strip).settle();
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                let id = window.0 as isize;
                let mut all = COVERED.lock().unwrap_or_else(PoisonError::into_inner);
                all.remove(&id);
                drop(all);
                let mut data = (*strip).data();
                SHAppBarMessage(ABM_REMOVE, &mut data);
                drop(Box::from_raw(strip));
            }
            _ => {}
        }
        DefSubclassProc(window, what, wide, long)
    }
}

/// Without a hint, which could have left only itself to be seen.
unsafe fn whole(strip: *mut Strip) {
    // SAFETY: see `hear`.
    let strip = unsafe { &mut *strip };
    if strip.hint.take().is_some() {
        strip.cut();
    }
}

/// Only if the place given by Windows is no longer that one, or two bars would chase each other.
unsafe fn resettle(strip: *mut Strip) {
    // SAFETY: see `hear`.
    let strip = unsafe { &mut *strip };
    let mut now = RECT::default();
    // SAFETY: a window of this thread and a pointer valid for the call.
    let _ = unsafe { GetWindowRect(strip.window, &mut now) };
    if shift(strip.granted(), now.left, now.top) != strip.bar {
        strip.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_on_every_edge() {
        let screen = RECT {
            left: -1920,
            top: 360,
            right: 0,
            bottom: 1440,
        };
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        assert_eq!(along(screen, Edge::Top, 40), r(-1920, 360, 0, 400));
        assert_eq!(along(screen, Edge::Bottom, 40), r(-1920, 1400, 0, 1440));
        assert_eq!(along(screen, Edge::Left, 56), r(-1920, 360, -1864, 1440));
        assert_eq!(along(screen, Edge::Right, 56), r(-56, 360, 0, 1440));
    }
}
