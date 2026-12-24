//! An app's main windows: bringing them to the front and closing them as with the X.

use crate::processes::{self, Process};
use std::collections::BTreeSet;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

/// From the topmost to the bottommost.
fn windows_of(ours: impl Fn(&Process) -> bool) -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, alive for the whole enumeration.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let pids: BTreeSet<u32> = processes::list()
        .into_iter()
        .filter(ours)
        .map(|p| p.pid)
        .collect();
    if pids.is_empty() {
        return Vec::new();
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: see `each`.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all.retain(|w| pid_of(*w).is_some_and(|pid| pids.contains(&pid)) && is_main(*w));
    all
}

fn is_main(window: HWND) -> bool {
    // SAFETY: Windows also accepts windows already closed and answers no.
    unsafe {
        IsWindowVisible(window).as_bool()
            && GetWindow(window, GW_OWNER).map_or(true, |owner| owner.is_invalid())
            && GetWindowTextLengthW(window) > 0
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

fn pid_of(window: HWND) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: `pid` is valid for the duration of the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

pub fn front_pid() -> Option<u32> {
    // SAFETY: no arguments.
    pid_of(unsafe { GetForegroundWindow() })
}

/// `false` if the app has no windows: it's closed or hidden in the tray.
pub fn focus(exe: &str) -> bool {
    let Some(window) = windows_of(|p| p.name == exe).first().copied() else {
        return false;
    };
    // SAFETY: no pointers; a window closed in the meantime only makes the calls fail.
    unsafe {
        let _ = ShowWindow(
            window,
            if IsIconic(window).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        // Windows denies the foreground to those behind; a tap of Alt unlocks the permission.
        keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        if !SetForegroundWindow(window).as_bool() {
            tracing::info!("Windows won't bring {exe} to the front");
        }
    }
    true
}

/// Like pressing the X on every window: the app can ask to save. Returns how many there were.
pub fn close(exe: &str) -> usize {
    close_some(|p| p.name == exe)
}

pub fn close_some(ours: impl Fn(&Process) -> bool) -> usize {
    let windows = windows_of(ours);
    for window in &windows {
        // SAFETY: the message carries no pointers.
        let _ = unsafe { PostMessageW(Some(*window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    windows.len()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::core::w;

    /// Opens a window of this process, brings it to the front and closes it.
    #[test]
    #[ignore = "opens a window for a moment"]
    fn a_real_window() {
        let exe = std::env::current_exe().unwrap();
        let exe = exe.file_name().unwrap().to_string_lossy().to_lowercase();
        let (opened, wait_open) = std::sync::mpsc::channel();
        let window = std::thread::spawn(move || {
            // SAFETY: a ready-made Windows class; its messages are read on this same thread.
            unsafe {
                let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
                let (class, title) = (w!("STATIC"), w!("Nexus test"));
                let made = CreateWindowExW(
                    Default::default(),
                    class,
                    title,
                    style,
                    200,
                    200,
                    260,
                    90,
                    None,
                    None,
                    None,
                    None,
                );
                let window = made.unwrap();
                opened.send(()).unwrap();
                let start = Instant::now();
                let mut message = MSG::default();
                while start.elapsed() < Duration::from_secs(5) && IsWindow(Some(window)).as_bool() {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&message);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                !IsWindow(Some(window)).as_bool()
            }
        });
        wait_open.recv().unwrap();
        assert!(focus(&exe));
        std::thread::sleep(Duration::from_millis(200));
        println!(
            "in primo piano: {}",
            front_pid() == Some(std::process::id())
        );
        assert_eq!(close(&exe), 1);
        assert!(window.join().unwrap(), "the window did not close");
        assert!(!focus(&exe));
    }
}
