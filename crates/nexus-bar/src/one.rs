//! One bar at a time: a new one sends the old one away, and so does Nexus when it closes.

use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    WaitForSingleObject,
};
use windows::core::HSTRING;

fn name(port: u16) -> HSTRING {
    HSTRING::from(format!("Local\\NexusBar-{port}"))
}

/// Asks the open bar to close. `false` if there is none.
pub fn quit(port: u16) -> bool {
    // SAFETY: the name lives for the whole call; the handle is ours and closed only once.
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &name(port)) else {
            return false;
        };
        let _ = SetEvent(event);
        let _ = CloseHandle(event);
        true
    }
}

/// Whether there is a bar.
pub fn is_open(port: u16) -> bool {
    // SAFETY: the name lives for the whole call; the handle is ours and closed only once.
    unsafe {
        let event = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &name(port));
        event.is_ok_and(|e| CloseHandle(e).is_ok())
    }
}

/// Sends away the bar that was there, then calls `leave` when it's this one's turn.
pub fn only_one(port: u16, leave: impl FnOnce() + Send + 'static) {
    for _ in 0..30 {
        if !quit(port) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // SAFETY: the name lives for the whole call.
    let event = match unsafe { CreateEventW(None, false, false, &name(port)) } {
        Ok(event) => event.0 as isize,
        Err(e) => return tracing::error!("the bar can't be closed from outside: {e}"),
    };
    std::thread::spawn(move || {
        // SAFETY: the handle stays open until the program ends.
        unsafe { WaitForSingleObject(HANDLE(event as *mut _), INFINITE) };
        leave();
    });
}
