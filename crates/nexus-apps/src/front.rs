//! The app someone is using now, for the time spent at the PC.

use crate::{Exe, PASSING, processes, windows_of};
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::System::Power::{
    CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// How long since anyone touched mouse and keyboard.
pub fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the structure declares its size and lives for the whole call.
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    // SAFETY: no pointers.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(now.wrapping_sub(last.dwTime).into())
}

/// A film or a game keeps the screen on, even if nobody touches anything.
pub fn screen_held() -> bool {
    let mut state = 0u32;
    // SAFETY: Windows writes a number, as big as it's told.
    let done = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<u32>() as u32,
        )
    };
    done.is_ok() && state & ES_DISPLAY_REQUIRED.0 != 0
}

/// Its executable and where it is. `None` with the PC locked.
pub fn front() -> Option<(Exe, PathBuf)> {
    let path = processes::path(windows_of::front_pid()?)?;
    let exe = path.file_name()?.to_string_lossy().to_lowercase();
    let shown = !PASSING.contains(&exe.as_str()) && exe != "logonui.exe";
    shown.then_some((exe, path))
}

/// `2026-12-25`, where the PC is.
pub fn today() -> String {
    // SAFETY: no arguments.
    let now = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}
