//! Stays next to the bar, as a program of its own: if the bar goes, or stops answering, someone is
//! left to give back what it had hidden.

use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_TIMEOUT, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SMTO_NORMAL,
    SendMessageTimeoutW, WM_NULL,
};
use windows::core::BOOL;

const TURN: Duration = Duration::from_secs(2);
/// Turns in a row without an answer: with the PC just started, or very busy, some seconds are normal.
const PATIENCE: u32 = 10;

/// Returns when the bar with this process number has ended. If it stops answering, it's closed.
pub fn wait(bar: u32) {
    // SAFETY: no pointers; the handle is closed below.
    let opened = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, bar) };
    // Already gone.
    let Ok(process) = opened else { return };
    let mut silent = 0;
    // SAFETY: the handle is open until the end of this function.
    while unsafe { WaitForSingleObject(process, TURN.as_millis() as u32) } == WAIT_TIMEOUT {
        silent = if hung(bar) { silent + 1 } else { 0 };
        if silent == PATIENCE {
            // SAFETY: as above.
            let _ = unsafe { TerminateProcess(process, 1) };
        }
    }
    // SAFETY: ours, and closed only here.
    let _ = unsafe { CloseHandle(process) };
}

/// Whether a window of this program that can be seen doesn't answer. Windows has its own sign for
/// this, but it only comes once someone has clicked there.
fn hung(process: u32) -> bool {
    let mut look = (process, false);
    // SAFETY: `look` lives for the whole call, which is over when all the windows have been seen.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut look as isize)) };
    look.1
}

unsafe extern "system" fn each(window: HWND, look: LPARAM) -> BOOL {
    // SAFETY: the pair of `hung`, that waits for the end of the list.
    let look = unsafe { &mut *(look.0 as *mut (u32, bool)) };
    let mut owner = 0;
    // SAFETY: a pointer valid for the call; Windows also accepts windows already closed.
    unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
    // SAFETY: as above.
    if owner == look.0 && unsafe { IsWindowVisible(window) }.as_bool() {
        let (w, l) = (WPARAM(0), LPARAM(0));
        // SAFETY: an empty message, with nothing to give back.
        let answer = unsafe { SendMessageTimeoutW(window, WM_NULL, w, l, SMTO_NORMAL, 1000, None) };
        // SAFETY: as above. A window just closed doesn't answer either.
        look.1 = answer.0 == 0 && unsafe { IsWindow(Some(window)) }.as_bool();
    }
    (!look.1).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_with_the_program() -> std::io::Result<()> {
        let mut program = std::process::Command::new("cmd")
            .args(["/c", "exit"])
            .spawn()?;
        wait(program.id());
        assert!(program.try_wait()?.is_some());
        assert!(!hung(std::process::id()));
        Ok(())
    }
}
