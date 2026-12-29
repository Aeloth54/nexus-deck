//! The right click on a widget of the desktop. The desktop opens its own menu even when it's told to
//! let go of the mouse: the click must not get there. Every movement of the mouse passes through
//! here, so only while it's on a widget.

use crate::tasks::{class_of, pid_of};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{PtInRect, ScreenToClient};
use windows::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_WRITE};
use windows::Win32::UI::Controls::{LVHITTESTINFO, LVM_HITTEST};
use windows::Win32::UI::WindowsAndMessaging::*;

/// For the window of the widgets: a right click there, at this point of the screen.
pub(crate) const RIGHT: u32 = WM_APP + 0x3A7;
/// How often it looks whether the mouse is on a widget.
const LOOK: u32 = 200;

struct Spots {
    /// The widgets of each window, in pixels of the screen.
    all: Vec<(isize, Vec<RECT>)>,
    looking: bool,
}

static SPOTS: Mutex<Spots> = Mutex::new(Spots {
    all: Vec::new(),
    looking: false,
});

fn spots() -> MutexGuard<'static, Spots> {
    SPOTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// None when the window closes.
pub(crate) fn mark(window: isize, places: Vec<RECT>) {
    let mut spots = spots();
    spots.all.retain(|(w, _)| *w != window);
    if places.is_empty() {
        return;
    }
    spots.all.push((window, places));
    if !std::mem::replace(&mut spots.looking, true) {
        std::thread::spawn(look);
    }
}

thread_local! {
    /// The window whose widget the button went down on.
    static DOWN: Cell<Option<isize>> = const { Cell::new(None) };
}

fn look() {
    let mut hook = None::<HHOOK>;
    // SAFETY: `hear` lives as long as the program; Windows calls it on this thread, which reads its
    // messages and removes it before ending. The destinations live as long as the calls.
    unsafe {
        SetTimer(None, 0, LOOK, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            {
                let mut spots = spots();
                if spots.all.is_empty() {
                    spots.looking = false;
                    break;
                }
            }
            let mut at = POINT::default();
            let on = GetCursorPos(&mut at).is_ok() && under(at).is_some();
            match hook {
                None if on => hook = SetWindowsHookExW(WH_MOUSE_LL, Some(hear), None, 0).ok(),
                Some(old) if !on && DOWN.get().is_none() => {
                    let _ = UnhookWindowsHookEx(old);
                    hook = None;
                }
                _ => {}
            }
        }
        if let Some(old) = hook {
            let _ = UnhookWindowsHookEx(old);
        }
        let _ = KillTimer(None, message.wParam.0);
    }
}

/// The window with a widget at that point, and the list of the icons that has the mouse there.
fn under(at: POINT) -> Option<(isize, HWND)> {
    // SAFETY: numbers only.
    let here = |r: &RECT| unsafe { PtInRect(r, at) }.as_bool();
    let window = spots().all.iter().find(|(_, all)| all.iter().any(here))?.0;
    // SAFETY: numbers only.
    let (list, root) = unsafe {
        let list = WindowFromPoint(at);
        (list, GetAncestor(list, GA_ROOT))
    };
    let desktop = ["Progman", "WorkerW"].contains(&class_of(root).as_str());
    (desktop && class_of(list) == "SysListView32").then_some((window, list))
}

unsafe extern "system" fn hear(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let what = wide.0 as u32;
    if code >= 0 && (what == WM_RBUTTONDOWN || what == WM_RBUTTONUP) {
        // SAFETY: for this hook Windows passes this structure.
        let at = unsafe { (*(long.0 as *const MSLLHOOKSTRUCT)).pt };
        if what == WM_RBUTTONDOWN {
            let found = under(at).filter(|(_, list)| !on_icon(*list, at));
            DOWN.set(found.map(|(window, _)| window));
            if found.is_some() {
                return LRESULT(1);
            }
        } else if let Some(window) = DOWN.take() {
            let place = LPARAM(((at.y as u16 as isize) << 16) | at.x as u16 as isize);
            // SAFETY: a message without pointers; a closed window makes it fail.
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), RIGHT, WPARAM(0), place) };
            return LRESULT(1);
        }
    }
    // SAFETY: the same arguments received from Windows.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

/// The point of a [`RIGHT`].
pub(crate) fn point(long: LPARAM) -> POINT {
    POINT {
        x: i32::from(long.0 as u16 as i16),
        y: i32::from((long.0 >> 16) as u16 as i16),
    }
}

/// An icon keeps its own menu. If Explorer can't be asked it counts as one.
fn on_icon(list: HWND, at: POINT) -> bool {
    let mut ask = LVHITTESTINFO {
        pt: at,
        ..Default::default()
    };
    let size = size_of::<LVHITTESTINFO>();
    // SAFETY: Explorer reads the question from memory of its own, written here first and freed
    // after the answer; if it doesn't answer in time that memory stays, as it may still read it.
    unsafe {
        let _ = ScreenToClient(list, &mut ask.pt);
        let access = PROCESS_VM_OPERATION | PROCESS_VM_WRITE;
        let Ok(explorer) = OpenProcess(access, false, pid_of(list)) else {
            return true;
        };
        let there = VirtualAllocEx(explorer, None, size, MEM_COMMIT, PAGE_READWRITE);
        let mut found = 0;
        let from = (&raw const ask).cast::<c_void>();
        let asked =
            !there.is_null() && WriteProcessMemory(explorer, there, from, size, None).is_ok();
        let answered = asked
            && SendMessageTimeoutW(
                list,
                LVM_HITTEST,
                WPARAM(0),
                LPARAM(there as isize),
                SMTO_ABORTIFHUNG,
                100,
                Some(&raw mut found),
            )
            .0 != 0;
        if !there.is_null() && (answered || !asked) {
            let _ = VirtualFreeEx(explorer, there, 0, MEM_RELEASE);
        }
        let _ = CloseHandle(explorer);
        !answered || found as i32 != -1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_survives_the_message() {
        for (x, y) in [(10, 20), (-1920, 300), (3000, -5)] {
            let long = LPARAM(((y as u16 as isize) << 16) | x as u16 as isize);
            let at = point(long);
            assert_eq!((at.x, at.y), (x, y));
        }
    }
}
