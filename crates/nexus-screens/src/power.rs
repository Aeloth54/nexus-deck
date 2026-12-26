//! Whether Windows keeps the screens on, and keeping them on.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::watch;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerCreateRequest,
    PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
    PowerSettingRegisterNotification,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::PWSTR;

/// The version of the structure that says why.
const REASON: u32 = 0;

#[derive(Clone)]
pub struct Power {
    lit: Arc<watch::Sender<bool>>,
    /// The request to Windows, as a number, while the PC must stay awake.
    held: Arc<Mutex<Option<isize>>>,
    real: bool,
}

impl Power {
    pub(crate) fn start() -> Self {
        let power = Self {
            real: true,
            ..Self::fake()
        };
        // The connection with Windows lasts as long as Nexus: these are never freed.
        let lit = Arc::into_raw(power.lit.clone());
        let how = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: lit.cast_mut().cast(),
        }));
        let mut connection = std::ptr::null_mut();
        // SAFETY: the parameters and what they point at live until the end of the program.
        let failed = unsafe {
            PowerSettingRegisterNotification(
                &GUID_CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE(std::ptr::from_mut(how).cast()),
                &mut connection,
            )
        };
        if failed.0 != 0 {
            tracing::warn!("no news about the screens turning off: {}", failed.0);
        }
        power
    }

    pub(crate) fn fake() -> Self {
        Self {
            lit: Arc::new(watch::Sender::new(true)),
            held: Arc::default(),
            real: false,
        }
    }

    /// Whether the screens are on, all together: Windows turns them off when nobody is there.
    pub fn lit(&self) -> watch::Receiver<bool> {
        self.lit.subscribe()
    }

    /// Only for tests, together with `fake`.
    pub fn pretend(&self, lit: bool) {
        self.lit.send_replace(lit);
    }

    /// While it's on neither the PC sleeps nor the screens turn off by themselves.
    pub fn stay_awake(&self, on: bool) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if on == held.is_some() || !self.real {
            return;
        }
        if let Some(request) = held.take() {
            // SAFETY: opened below and closed only here. Closing it ends what it asked for.
            let _ = unsafe { CloseHandle(HANDLE(request as *mut _)) };
            tracing::info!("the PC can sleep again");
            return;
        }
        match ask() {
            Ok(request) => {
                *held = Some(request.0 as isize);
                tracing::info!("the PC stays awake");
            }
            Err(e) => tracing::error!("the PC can't be kept awake: {e}"),
        }
    }

    /// Like touching the mouse: the screens turn on again.
    pub fn wake(&self) {
        if !self.real {
            return;
        }
        let step = |dx| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dwFlags: MOUSEEVENTF_MOVE,
                    ..Default::default()
                },
            },
        };
        // SAFETY: the list is ours, and its size is that of its items.
        let sent = unsafe { SendInput(&[step(1), step(-1)], size_of::<INPUT>() as i32) };
        if sent == 0 {
            tracing::warn!("the screens can't be woken up");
        }
    }
}

fn ask() -> windows::core::Result<HANDLE> {
    let mut why: Vec<u16> = "Nexus keeps the PC awake\0".encode_utf16().collect();
    let reason = REASON_CONTEXT {
        Version: REASON,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: PWSTR(why.as_mut_ptr()),
        },
    };
    // SAFETY: Windows copies the text during the call; the handle is closed if it's of no use.
    unsafe {
        let request = PowerCreateRequest(&reason)?;
        let done = PowerSetRequest(request, PowerRequestDisplayRequired)
            .and_then(|()| PowerSetRequest(request, PowerRequestSystemRequired));
        if done.is_err() {
            let _ = CloseHandle(request);
        }
        done.map(|()| request)
    }
}

/// Windows calls it from a thread of its own, also at once with how things are now.
unsafe extern "system" fn changed(context: *const c_void, _: u32, what: *const c_void) -> u32 {
    // SAFETY: the context is the sender given in `start`, never freed; the setting is valid for the
    // call.
    let (lit, what) = unsafe {
        (
            &*context.cast::<watch::Sender<bool>>(),
            what.cast::<POWERBROADCAST_SETTING>().as_ref(),
        )
    };
    if let Some(what) = what.filter(|w| w.PowerSetting == GUID_CONSOLE_DISPLAY_STATE) {
        // 0 off, 1 on, 2 dimmed.
        let now = what.Data[0] != 0;
        lit.send_if_modified(|old| std::mem::replace(old, now) != now);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_twice_is_the_same() {
        let power = Power {
            real: true,
            ..Power::fake()
        };
        for on in [true, true, false, false] {
            power.stay_awake(on);
            let held = power.held.lock().unwrap_or_else(PoisonError::into_inner);
            assert_eq!(held.is_some(), on);
        }
    }
}
