//! The gap between the windows and the edges of the screen, the same as around a bar that floats.
//! On each edge a window that nobody sees keeps a thin strip: Windows itself stops the others there,
//! and gives the room back if this program goes away.

use crate::strip::{GAP, again, along, data, scale};
use nexus_config::Edge;
use std::cell::RefCell;
use std::sync::Once;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{
    ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABN_POSCHANGED, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[derive(Clone, Copy, PartialEq)]
struct Rim {
    window: HWND,
    /// x, y, width and height in pixels.
    screen: [i32; 4],
    edge: Edge,
    /// What Windows gave it.
    at: RECT,
}

thread_local! {
    static RIMS: RefCell<Vec<Rim>> = const { RefCell::new(Vec::new()) };
}

/// To call always on the same thread, one with windows. These are the edges without a bar; `afresh`
/// asks for them again even if they are the same, because the screens changed.
pub fn set(wanted: &[([i32; 4], Edge)], afresh: bool) {
    let old = RIMS.take();
    let (keep, gone): (Vec<Rim>, Vec<Rim>) = old
        .into_iter()
        .partition(|r| !afresh && wanted.contains(&(r.screen, r.edge)));
    for rim in gone {
        // SAFETY: a window made here, on this thread.
        let _ = unsafe { DestroyWindow(rim.window) };
    }
    let mut new = Vec::new();
    for &(screen, edge) in wanted {
        if keep.iter().any(|r| (r.screen, r.edge) == (screen, edge)) {
            continue;
        }
        match make() {
            Ok(window) => new.push(Rim {
                window,
                screen,
                edge,
                at: RECT::default(),
            }),
            Err(e) => tracing::error!("gap at the edge: {e}"),
        }
    }
    let windows: Vec<HWND> = new.iter().map(|r| r.window).collect();
    RIMS.set(keep.into_iter().chain(new).collect());
    for window in windows {
        enter(window);
    }
}

fn make() -> windows::core::Result<HWND> {
    static CLASS: Once = Once::new();
    let class = w!("NexusRim");
    // SAFETY: constant texts, and `hear` lives as long as the program.
    unsafe {
        CLASS.call_once(|| {
            let kind = WNDCLASSW {
                lpfnWndProc: Some(hear),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&kind);
        });
        // Never shown.
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let title = w!("");
        CreateWindowExW(
            style, class, title, WS_POPUP, 0, 0, 0, 0, None, None, None, None,
        )
    }
}

/// Nothing is held while Windows is called: it can come back here before it ends.
fn find(window: HWND) -> Option<Rim> {
    RIMS.with_borrow(|all| all.iter().find(|r| r.window == window).copied())
}

fn enter(window: HWND) {
    let Some(rim) = find(window) else { return };
    let mut asked = data(window, rim.edge);
    asked.uCallbackMessage = WM_APP;
    // SAFETY: the structure declares its size and lives for the whole call.
    unsafe { SHAppBarMessage(ABM_NEW, &mut asked) };
    settle(window);
}

fn settle(window: HWND) {
    let Some(rim) = find(window) else { return };
    let [x, y, w, h] = rim.screen;
    let mut screen = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    if let Some(top) = crate::taskbar::top(screen).filter(|_| rim.edge == Edge::Bottom) {
        screen.bottom = top;
    }
    let thick = (f64::from(GAP) * scale(x + w / 2, y + h / 2)).round() as i32;
    let mut asked = data(window, rim.edge);
    asked.rc = along(screen, rim.edge, thick);
    // SAFETY: as above.
    unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut asked) };
    asked.rc = along(asked.rc, rim.edge, thick);
    // Its length doesn't matter, and following it the strips would chase each other.
    let depth = |r: RECT| match rim.edge {
        Edge::Top | Edge::Bottom => (r.top, r.bottom),
        Edge::Left | Edge::Right => (r.left, r.right),
    };
    if rim.at != RECT::default() && depth(asked.rc) == depth(rim.at) {
        return;
    }
    RIMS.with_borrow_mut(|all| {
        if let Some(r) = all.iter_mut().find(|r| r.window == window) {
            r.at = asked.rc;
        }
    });
    // SAFETY: as above.
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut asked) };
}

unsafe extern "system" fn hear(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    match what {
        WM_APP => {
            if wide.0 as u32 == ABN_POSCHANGED {
                // Outside the notification: Windows waits for the answer to that.
                // SAFETY: no pointers; a window of this thread.
                let _ = unsafe { PostMessageW(Some(window), WM_APP + 1, WPARAM(0), LPARAM(0)) };
            }
            return LRESULT(0);
        }
        m if m == WM_APP + 1 => {
            settle(window);
            return LRESULT(0);
        }
        // Windows started its taskbar again and forgot the strips.
        m if m == again() => {
            RIMS.with_borrow_mut(|all| {
                if let Some(r) = all.iter_mut().find(|r| r.window == window) {
                    r.at = RECT::default();
                }
            });
            enter(window);
        }
        WM_DESTROY => {
            // The edge doesn't matter to leave.
            let mut asked = data(window, Edge::Top);
            // SAFETY: the structure declares its size and lives for the whole call.
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut asked) };
        }
        _ => {}
    }
    // SAFETY: goes to Windows as it is.
    unsafe { DefWindowProcW(window, what, wide, long) }
}
