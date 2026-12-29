//! The app someone is using now, for the time spent at the PC.

use crate::{Exe, PASSING, processes, windows_of};
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::System::Power::{
    CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState,
};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOW,
    WTSQuerySessionInformationW, WTSSessionInfo,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::core::PWSTR;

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

/// The time as `20:30`, and the day from 0 for Monday.
pub fn clock() -> (String, u8) {
    // SAFETY: no arguments.
    let now = unsafe { GetLocalTime() };
    let day = (now.wDayOfWeek + 6) % 7;
    (format!("{:02}:{:02}", now.wHour, now.wMinute), day as u8)
}

/// How long ago someone signed in to Windows. With the fast startup the PC never counts as off.
pub fn signed_in() -> Option<Duration> {
    let (mut data, mut size) = (PWSTR::null(), 0);
    // SAFETY: Windows gives back memory of its own, read only if it's big enough, then freed.
    unsafe {
        let (here, what) = (WTS_CURRENT_SERVER_HANDLE, WTSSessionInfo);
        let session = WTS_CURRENT_SESSION;
        WTSQuerySessionInformationW(Some(here), session, what, &mut data, &mut size).ok()?;
        let info = (size as usize >= size_of::<WTSINFOW>())
            .then(|| data.0.cast::<WTSINFOW>().read_unaligned());
        WTSFreeMemory(data.0.cast());
        let info = info?;
        // In tenths of a microsecond.
        let passed = u64::try_from(info.CurrentTime - info.LogonTime).ok()?;
        Some(Duration::from_micros(passed / 10))
    }
}

/// `2026-12-25`, where the PC is.
pub fn today() -> String {
    // SAFETY: no arguments.
    let now = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}
