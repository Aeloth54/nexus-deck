//! Hides the taskbar of Windows while the bar is there. How it was before is written in a file, so
//! that Nexus can put it back even if the bar crashes.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

static HIDDEN: AtomicBool = AtomicBool::new(false);

/// The one on the main screen and those on the others.
fn all() -> Vec<HWND> {
    let mut found: Vec<HWND> = crate::tray::of_windows().into_iter().collect();
    let mut after = None;
    // SAFETY: a constant text; the window is only used to go on from there.
    while let Ok(window) =
        unsafe { FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) }
    {
        found.push(window);
        after = Some(window);
    }
    found
}

/// Where the taskbar at the bottom of this screen begins, if it's always there.
pub(crate) fn top(screen: RECT) -> Option<i32> {
    // SAFETY: the structure declares its size and lives for the whole call.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(0)) };
    if HIDDEN.load(Ordering::Relaxed) || state as u32 & ABS_AUTOHIDE != 0 {
        return None;
    }
    all().into_iter().find_map(|window| {
        let mut r = RECT::default();
        // SAFETY: a pointer valid for the call; Windows also accepts windows already closed.
        let there =
            unsafe { IsWindowVisible(window).as_bool() && GetWindowRect(window, &mut r).is_ok() };
        let here = r.left == screen.left && r.right == screen.right && r.bottom == screen.bottom;
        (there && here && r.top > screen.top).then_some(r.top)
    })
}

fn show(on: bool) {
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS;
    let how = how | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
    for window in all() {
        // SAFETY: Windows also accepts windows already closed.
        unsafe {
            if IsWindowVisible(window).as_bool() != on {
                let _ = SetWindowPos(window, None, 0, 0, 0, 0, how);
            }
        }
    }
}

fn data(state: u32) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: crate::tray::of_windows().unwrap_or_default(),
        lParam: LPARAM(state as isize),
        ..Default::default()
    }
}

/// `memory`: where to write how it was.
pub fn hide(memory: &Path) {
    if HIDDEN.swap(true, Ordering::Relaxed) {
        return;
    }
    if !memory.exists() {
        // SAFETY: the structure declares its size and lives for the whole call.
        let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(0)) };
        if let Err(e) = std::fs::write(memory, state.to_string()) {
            // Without it, it couldn't be put back.
            HIDDEN.store(false, Ordering::Relaxed);
            return tracing::error!("the Windows taskbar stays: {e}");
        }
    }
    std::thread::spawn(|| {
        // Windows shows it again on its own, for example when an app asks for attention.
        while HIDDEN.load(Ordering::Relaxed) {
            // Hidden but not automatic, it would still keep its strip of the screen. A taskbar that
            // Windows started again has forgotten it.
            // SAFETY: as above.
            unsafe {
                if SHAppBarMessage(ABM_GETSTATE, &mut data(0)) as u32 & ABS_AUTOHIDE == 0 {
                    SHAppBarMessage(ABM_SETSTATE, &mut data(ABS_AUTOHIDE));
                }
            }
            show(false);
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Puts it back as it was, if it had been hidden.
pub fn restore(memory: &Path) {
    HIDDEN.store(false, Ordering::Relaxed);
    let Ok(state) = std::fs::read_to_string(memory) else {
        return;
    };
    // The last turn of the thread that hides it.
    std::thread::sleep(Duration::from_millis(300));
    // SAFETY: as in `hide`.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut data(state.trim().parse().unwrap_or(0))) };
    show(true);
    let _ = std::fs::remove_file(memory);
}
