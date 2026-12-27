//! A place of the bar where a click doesn't take the keyboard from the window in use. The page of the
//! bar takes it at every click, whatever the style of its window says: this one never gets there.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Held {
    window: isize,
    /// In pixels of the screen.
    place: RECT,
    pressed: Arc<dyn Fn() + Send + Sync>,
    /// The button went down here.
    down: bool,
    turn: u32,
    /// Zero until it listens.
    thread: u32,
}

struct Now {
    held: Option<Held>,
    turn: u32,
}

static NOW: Mutex<Now> = Mutex::new(Now {
    held: None,
    turn: 0,
});

fn now() -> MutexGuard<'static, Now> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `place`: x, y, width and height in points, inside the window. To call when the mouse gets there,
/// and `leave` when it goes away: meanwhile every movement of the mouse passes through here.
pub fn take(window: isize, place: [f64; 4], pressed: impl Fn() + Send + Sync + 'static) {
    let mut all = RECT::default();
    // SAFETY: the variable outlives the call; a closed window makes it fail.
    if unsafe { GetWindowRect(HWND(window as _), &mut all) }.is_err() {
        return;
    }
    let place = within(all, place, crate::scale(all.left, all.top));
    let mut now = now();
    now.turn += 1;
    let turn = now.turn;
    let before = now.held.replace(Held {
        window,
        place,
        pressed: Arc::new(pressed),
        down: false,
        turn,
        thread: 0,
    });
    drop(now);
    end(before);
    std::thread::spawn(move || listen(turn));
}

/// Only if it's still about that window.
pub fn leave(window: isize) {
    let before = now().held.take_if(|h| h.window == window);
    end(before);
}

fn end(held: Option<Held>) {
    if let Some(held) = held.filter(|h| h.thread != 0) {
        // SAFETY: a message without pointers; if the thread is gone it fails.
        let _ = unsafe { PostThreadMessageW(held.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn listen(turn: u32) {
    // SAFETY: `hear` lives as long as the program; Windows calls it on this thread, which reads its
    // messages and removes it before ending.
    unsafe {
        let mut message = MSG::default();
        // From here on it can be told to end.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(hear), None, 0) {
            Ok(hook) => hook,
            Err(e) => return tracing::warn!("a click will take the keyboard: {e}"),
        };
        let mine = match now().held.as_mut().filter(|h| h.turn == turn) {
            Some(held) => {
                held.thread = GetCurrentThreadId();
                true
            }
            None => false,
        };
        if mine {
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        }
        let _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn hear(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let what = wide.0 as u32;
    if code >= 0 && (what == WM_LBUTTONDOWN || what == WM_LBUTTONUP) {
        // SAFETY: for this hook Windows passes this structure.
        let at = unsafe { (*(long.0 as *const MSLLHOOKSTRUCT)).pt };
        if let Some(held) = &mut now().held
            && held.click(what == WM_LBUTTONDOWN, on_it(held, at))
        {
            return LRESULT(1);
        }
    }
    // SAFETY: the same arguments received from Windows.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

/// Whether that point is there, and nothing else is above it.
fn on_it(held: &Held, at: POINT) -> bool {
    let RECT {
        left,
        top,
        right,
        bottom,
    } = held.place;
    (left..right).contains(&at.x)
        && (top..bottom).contains(&at.y)
        // SAFETY: numbers only.
        && unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) }.0 as isize == held.window
}

impl Held {
    /// Whether the click ends here.
    fn click(&mut self, down: bool, here: bool) -> bool {
        if down {
            self.down = here;
            return here;
        }
        let ours = std::mem::take(&mut self.down);
        if ours && here {
            let pressed = self.pressed.clone();
            // The mouse waits for this function.
            std::thread::spawn(move || pressed());
        }
        ours
    }
}

fn within(all: RECT, [x, y, w, h]: [f64; 4], scale: f64) -> RECT {
    let px = |v: f64| (v * scale).round() as i32;
    RECT {
        left: all.left + px(x),
        top: all.top + px(y),
        right: all.left + px(x + w),
        bottom: all.top + px(y + h),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn a_click_begins_and_ends_there() {
        let (to, pressed) = channel();
        let mut held = Held {
            window: 0,
            place: RECT::default(),
            pressed: Arc::new(move || to.send(()).unwrap()),
            down: false,
            turn: 0,
            thread: 0,
        };
        // Begun elsewhere, or ended elsewhere.
        assert!(!held.click(true, false) && !held.click(false, true));
        assert!(held.click(true, true) && held.click(false, false));
        assert!(pressed.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(held.click(true, true) && held.click(false, true));
        assert!(pressed.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn a_place_in_the_window() {
        let all = RECT {
            left: -100,
            top: 50,
            right: 900,
            bottom: 90,
        };
        let place = within(all, [10.0, 4.0, 32.0, 30.0], 1.5);
        assert_eq!(
            [place.left, place.top, place.right, place.bottom],
            [-85, 56, -37, 101]
        );
    }
}
