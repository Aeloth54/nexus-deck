//! The pointer crosses from one screen to the next at the same physical height.
//!
//! Windows calls `moved` at every mouse movement, before moving the pointer: it must finish at
//! once, so it lives in a thread of its own that does nothing else.

use crate::monitors::{Area, Monitor};
use nexus_config::Place;
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, CallNextHookEx, GetClipCursor, GetCursorInfo, GetCursorPos,
    GetMessageW, GetSystemMetrics, HC_ACTION, HHOOK, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SetCursorPos,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_MOUSEMOVE,
};

type Screen = (Area, Place);

thread_local! {
    /// The screens, read only by the mouse thread.
    static SCREENS: RefCell<Vec<Screen>> = const { RefCell::new(Vec::new()) };
}

pub struct Mouse {
    thread: u32,
    wanted: Sender<Vec<Screen>>,
}

impl Mouse {
    /// `done`: whether the correction is active, after every change.
    pub fn start(done: impl Fn(bool) + Send + 'static) -> Option<Self> {
        let (wanted, inbox) = channel();
        let (ready, thread) = channel();
        std::thread::Builder::new()
            .name("mouse".into())
            .spawn(move || run(&inbox, &ready, &done))
            .ok()?;
        Some(Self {
            thread: thread.recv().ok()?,
            wanted,
        })
    }

    /// No screens: correction off, and Windows no longer calls us.
    pub fn set(&self, monitors: &[Monitor]) {
        let screens = monitors.iter().map(|m| (m.area, m.place)).collect();
        if self.wanted.send(screens).is_ok() {
            // SAFETY: no pointers. If the thread is gone, sending simply fails.
            let _ = unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }
}

fn run(inbox: &Receiver<Vec<Screen>>, ready: &Sender<u32>, done: &dyn Fn(bool)) {
    let mut message = MSG::default();
    // SAFETY: they concern only this thread. `PeekMessageW` creates the message queue, so those of
    // `set` aren't lost.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
    }
    let mut hook: Option<HHOOK> = None;
    // SAFETY: `message` lives for the whole loop. 0 means the end, -1 an error.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        let Some(screens) = inbox.try_iter().last() else {
            continue;
        };
        if let Some(old) = hook.take() {
            // SAFETY: it's ours and no longer used.
            let _ = unsafe { UnhookWindowsHookEx(old) };
        }
        let on = screens.len() > 1;
        SCREENS.set(screens);
        if on {
            // SAFETY: `moved` has the right signature and is in this program, which stays loaded.
            let made = unsafe {
                let module = GetModuleHandleW(None).ok().map(Into::into);
                SetWindowsHookExW(WH_MOUSE_LL, Some(moved), module, 0)
            };
            hook = made
                .inspect_err(|e| tracing::error!("mouse across screens not active: {e}"))
                .ok();
        }
        done(hook.is_some());
    }
}

unsafe extern "system" fn moved(code: i32, kind: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && kind.0 as u32 == WM_MOUSEMOVE {
        // SAFETY: for WM_MOUSEMOVE Windows passes an MSLLHOOKSTRUCT valid during the call.
        let to = unsafe { (*(data.0 as *const MSLLHOOKSTRUCT)).pt };
        let mut from = POINT::default();
        // SAFETY: `from` is ours.
        let known = unsafe { GetCursorPos(&mut from) }.is_ok();
        let new = SCREENS.with_borrow(|s| cross(s, (from.x, from.y), (to.x, to.y)));
        if known
            && let Some((x, y)) = new
            && is_free()
        {
            // SAFETY: no pointers, except `now` which is ours.
            unsafe {
                let _ = SetCursorPos(x, y);
                // Between screens with different scaling Windows sometimes misses the first shot.
                let mut now = POINT::default();
                if GetCursorPos(&mut now).is_ok() && (now.x, now.y) != (x, y) {
                    let _ = SetCursorPos(x, y);
                }
            }
            return LRESULT(1);
        }
    }
    // SAFETY: the same values received are passed on.
    unsafe { CallNextHookEx(None, code, kind, data) }
}

/// A program that hides or locks the pointer (an unrecognized game, a 3D drawing) wants to control
/// it by itself.
fn is_free() -> bool {
    let mut cursor = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    let mut clip = RECT::default();
    // SAFETY: our structures, with their size declared.
    unsafe {
        GetCursorInfo(&mut cursor).is_ok()
            && cursor.flags == CURSOR_SHOWING
            && GetClipCursor(&mut clip).is_ok()
            && clip.right - clip.left >= GetSystemMetrics(SM_CXVIRTUALSCREEN)
            && clip.bottom - clip.top >= GetSystemMetrics(SM_CYVIRTUALSCREEN)
    }
}

/// Where the pointer must go. `None`: it stays on the same screen, Windows takes care of it.
fn cross(screens: &[Screen], from: (i32, i32), to: (i32, i32)) -> Option<(i32, i32)> {
    let here = screens.iter().find(|(a, _)| a.contains(from.0, from.1))?;
    let (area, place) = here;
    if area.contains(to.0, to.1) {
        return None;
    }
    // The arrival point in millimeters, as if the screen went on beyond the edge.
    let x = place.x + (f64::from(to.0 - area.x) + 0.5) * place.w / f64::from(area.w);
    let y = place.y + (f64::from(to.1 - area.y) + 0.5) * place.h / f64::from(area.h);
    let across = |forward: bool| {
        let gap = |p: &Place| {
            if forward {
                p.x - place.right()
            } else {
                place.x - p.right()
            }
        };
        let level = |p: &Place| {
            (p.y < place.bottom() && place.y < p.bottom()).then(|| away(y, p.y, p.bottom()))
        };
        nearest(screens, here, gap, level)
    };
    let along = |forward: bool| {
        let gap = |p: &Place| {
            if forward {
                p.y - place.bottom()
            } else {
                place.y - p.bottom()
            }
        };
        let level = |p: &Place| {
            (p.x < place.right() && place.x < p.right()).then(|| away(x, p.x, p.right()))
        };
        nearest(screens, here, gap, level)
    };
    // How far beyond the edge it went: the space between screens isn't traveled.
    let beyond = |v: f64, start: f64, end: f64| {
        if v < start {
            v - start
        } else {
            (v - end).max(0.0)
        }
    };
    let sideways = (to.0 < area.x || to.0 >= area.right())
        .then(|| across(to.0 >= area.right()))
        .flatten();
    if let Some((a, p)) = sideways {
        let over = beyond(x, place.x, place.right());
        let x = if over < 0.0 {
            p.right() + over
        } else {
            p.x + over
        };
        return Some(pixel(a, p, x, y));
    }
    let upright = (to.1 < area.y || to.1 >= area.bottom())
        .then(|| along(to.1 >= area.bottom()))
        .flatten();
    if let Some((a, p)) = upright {
        let over = beyond(y, place.y, place.bottom());
        let y = if over < 0.0 {
            p.bottom() + over
        } else {
            p.y + over
        };
        return Some(pixel(a, p, x, y));
    }
    Some(pixel(area, place, x, y))
}

fn away(v: f64, start: f64, end: f64) -> f64 {
    (start - v).max(v - end).max(0.0)
}

/// The screen on that side: the one at the same height, otherwise the least distant.
fn nearest<'a>(
    screens: &'a [Screen],
    here: &Screen,
    gap: impl Fn(&Place) -> f64,
    level: impl Fn(&Place) -> Option<f64>,
) -> Option<&'a Screen> {
    // Dragged by hand, the screens may overlap a little.
    const OVERLAP: f64 = -30.0;
    let found = screens.iter().filter(|s| *s != here).filter_map(|s| {
        let gap = gap(&s.1);
        (gap >= OVERLAP).then_some((level(&s.1)?, gap, s))
    });
    found
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, s)| s)
}

fn pixel(area: &Area, place: &Place, x: f64, y: f64) -> (i32, i32) {
    let one = |v: f64, start: f64, size: f64, first: i32, pixels: i32| {
        let at = ((v - start) * f64::from(pixels) / size).floor() as i32;
        first + at.clamp(0, pixels - 1)
    };
    (
        one(x, place.x, place.w, area.x, area.w),
        one(y, place.y, place.h, area.y, area.h),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::monitors::tests::{desk, monitor};

    fn screens() -> Vec<Screen> {
        desk().iter().map(|m| (m.area, m.place)).collect()
    }

    #[test]
    fn inside_the_same_screen_nothing_is_touched() {
        assert_eq!(cross(&screens(), (100, 100), (3439, 1439)), None);
        assert_eq!(cross(&screens(), (99_999, 0), (0, 0)), None);
    }

    #[test]
    fn crossing_at_the_same_physical_height() {
        // Halfway down the 34-inch: 170 mm from the top, that is 120 mm on the right screen.
        let (x, y) = cross(&screens(), (3439, 720), (3445, 720)).unwrap();
        assert!((3440..3465).contains(&x), "{x}");
        assert!((y - (360 + 1080 * 120 / 290)).abs() <= 2, "{y}");
        // And back: it ends where it started.
        let (x, back) = cross(&screens(), (3440, y), (3435, y)).unwrap();
        assert!((3410..3440).contains(&x), "{x}");
        assert!((back - 720).abs() <= 2, "{back}");
    }

    #[test]
    fn no_more_getting_stuck_at_the_top() {
        // There is no screen next to here: it enters from the closest point.
        let (x, y) = cross(&screens(), (0, 10), (-3, 10)).unwrap();
        assert!((-1920..0).contains(&x));
        assert_eq!(y, 360);
    }

    #[test]
    fn the_outer_edges_stop_the_pointer() {
        assert_eq!(cross(&screens(), (500, 3), (520, -9)), Some((520, 0)));
        assert_eq!(
            cross(&screens(), (5359, 700), (5400, 700)),
            Some((5359, 700))
        );
        assert_eq!(
            cross(&screens(), (-1920, 1439), (-1999, 1500)),
            Some((-1920, 1439))
        );
    }

    #[test]
    fn the_gap_between_screens_is_not_traveled() {
        let mut far = desk();
        far[2].place.x += 40.0;
        let far: Vec<Screen> = far.iter().map(|m| (m.area, m.place)).collect();
        let (x, _) = cross(&far, (3439, 720), (3441, 720)).unwrap();
        assert!((3440..3445).contains(&x), "{x}");
    }

    #[test]
    fn crossing_vertically_too() {
        let mut all = vec![
            monitor("sotto", [0, 0, 1000, 1000], 500.0, 500.0),
            monitor("sopra", [0, -2000, 2000, 2000], 500.0, 500.0),
        ];
        crate::monitors::arrange(&mut all);
        let all: Vec<Screen> = all.iter().map(|m| (m.area, m.place)).collect();
        let (x, y) = cross(&all, (500, 0), (500, -2)).unwrap();
        assert!((x - 1000).abs() <= 2 && (-10..0).contains(&y), "{x} {y}");
    }

    /// Really moves the pointer for a moment, then puts it back where it was.
    #[test]
    #[ignore = "moves the real mouse"]
    fn the_real_mouse_crosses_the_screens() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
        };
        // SAFETY: it concerns only this thread.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let monitors = crate::monitors::list(&Default::default());
        let middle = monitors.iter().find(|m| m.primary).unwrap().area;
        let right = monitors
            .iter()
            .find(|m| m.area.x == middle.right())
            .unwrap()
            .area;
        let (tell, told) = channel();
        let mouse = Mouse::start(move |on| tell.send(on).unwrap()).unwrap();
        let mut before = POINT::default();
        let push = |y: i32| {
            let mut now = POINT::default();
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 30,
                        dy: 0,
                        dwFlags: MOUSEEVENTF_MOVE,
                        ..Default::default()
                    },
                },
            };
            // SAFETY: our structures, with the right size.
            unsafe {
                SetCursorPos(middle.right() - 2, y).unwrap();
                SendInput(&[input], size_of::<INPUT>() as i32);
                std::thread::sleep(std::time::Duration::from_millis(60));
                GetCursorPos(&mut now).unwrap();
            }
            (now.x, now.y)
        };
        // SAFETY: our structure.
        unsafe { GetCursorPos(&mut before) }.unwrap();
        mouse.set(&monitors);
        assert!(told.recv().unwrap());
        let (top, half) = (push(5), push(720));
        mouse.set(&[]);
        assert!(!told.recv().unwrap());
        let off = push(5);
        // SAFETY: no pointers.
        unsafe { SetCursorPos(before.x, before.y) }.unwrap();
        println!("top {top:?}, half {half:?}, off {off:?}");
        assert!(right.contains(top.0, top.1) && right.contains(half.0, half.1));
        assert!(
            middle.contains(off.0, off.1),
            "when off it must do as Windows"
        );
    }
}
