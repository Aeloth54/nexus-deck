//! The panel that Windows opens on top of the screen for a dragged window, turned off while Nexus
//! has its own. How it was before is written in a file, to put it back.

use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{Error, HRESULT, HSTRING, IInspectable, Interface, PCWSTR, s, w};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
const NAME: PCWSTR = w!("EnableSnapBar");

fn setting() -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: constant texts; the pointers live for the whole call, with the size of the value.
    let read = unsafe {
        let into = Some((&raw mut value).cast());
        let root = HKEY_CURRENT_USER;
        RegGetValueW(
            root,
            KEY,
            NAME,
            RRF_RT_REG_DWORD,
            None,
            into,
            Some(&mut size),
        )
    };
    read.is_ok().then_some(value)
}

/// Explorer keeps its own copy of this value, that only the handler of the Settings app changes. If
/// that fails, what is written here counts from the next sign-in.
fn set(value: Option<u32>) {
    let on = value != Some(0);
    let asked = std::env::current_exe().and_then(|exe| {
        use std::os::windows::process::CommandExt;
        let mut asked = std::process::Command::new(exe);
        asked.args(["windows-snap-bar", if on { "on" } else { "off" }]);
        asked.creation_flags(CREATE_NO_WINDOW.0).status()
    });
    if !asked.as_ref().is_ok_and(std::process::ExitStatus::success) {
        tracing::warn!("the snap bar of Windows changes only at the next sign-in: {asked:?}");
    }
    write(value);
}

/// What the Settings app does with its own switch. This isn't documented, so it's done by a process
/// of its own, and only if what answers is really that switch.
pub fn switch(on: bool) -> windows::core::Result<()> {
    type Get = unsafe extern "system" fn(*mut c_void, *mut *mut c_void, *mut c_void) -> HRESULT;
    type Text = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type Value = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
    type SetValue = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;
    // After the six of every WinRT object.
    const ID: usize = 6;
    const GET_VALUE: usize = 13;
    const SET_VALUE: usize = 14;
    let id = HSTRING::from("SystemSettings_MultiTasking_SnapBar");
    let name = HSTRING::from("Value");
    let raw = |text: &HSTRING| -> *mut c_void {
        // SAFETY: a string is one pointer, that here is only lent.
        unsafe { std::mem::transmute_copy(text) }
    };
    // SAFETY: the library is the one of Windows and stays loaded; the object is freed on drop, and
    // what it gives passes to types that free it.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let library = LoadLibraryExW(
            w!("SettingsHandlers_nt.dll"),
            None,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )?;
        let get = GetProcAddress(library, s!("GetSetting")).ok_or_else(Error::from_thread)?;
        let get: Get = std::mem::transmute(get);
        let mut item = std::ptr::null_mut();
        get(raw(&id), &mut item, std::ptr::null_mut()).ok()?;
        if item.is_null() {
            return Err(E_FAIL.into());
        }
        let item = IInspectable::from_raw(item);
        let this = item.as_raw();
        let table = *this.cast::<*const *const c_void>();
        let mut found = std::ptr::null_mut();
        std::mem::transmute::<*const c_void, Text>(*table.add(ID))(this, &mut found).ok()?;
        if std::mem::transmute::<*mut c_void, HSTRING>(found) != id {
            return Err(E_FAIL.into());
        }
        let value = || -> windows::core::Result<bool> {
            let mut now = std::ptr::null_mut();
            std::mem::transmute::<*const c_void, Value>(*table.add(GET_VALUE))(
                this,
                raw(&name),
                &mut now,
            )
            .ok()?;
            if now.is_null() {
                return Err(E_FAIL.into());
            }
            IInspectable::from_raw(now)
                .cast::<IPropertyValue>()?
                .GetBoolean()
        };
        value()?;
        let new = PropertyValue::CreateBoolean(on)?;
        let set = std::mem::transmute::<*const c_void, SetValue>(*table.add(SET_VALUE));
        set(this, raw(&name), new.as_raw()).ok()?;
        // It may end its work after it answered.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(50));
            if value()? == on {
                std::thread::sleep(Duration::from_millis(200));
                return Ok(());
            }
        }
        Err(E_FAIL.into())
    }
}

fn write(value: Option<u32>) {
    // SAFETY: as above.
    let done = unsafe {
        match value {
            Some(v) => {
                let from = Some((&raw const v).cast());
                RegSetKeyValueW(HKEY_CURRENT_USER, KEY, NAME, REG_DWORD.0, from, 4)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME),
        }
    };
    if done.is_err() {
        tracing::warn!("the snap bar of Windows stays as it is: {done:?}");
    }
}

/// Turns off the one of Windows. `memory`: where to write how it was.
pub fn hide(memory: &Path) {
    if memory.exists() {
        return;
    }
    let old = setting();
    if old == Some(0) {
        return;
    }
    let text = old.map(|v| v.to_string()).unwrap_or_default();
    match std::fs::write(memory, text) {
        Ok(()) => set(Some(0)),
        // Without it, it couldn't be put back.
        Err(e) => tracing::error!("the snap bar of Windows stays: {e}"),
    }
}

/// Puts it back as it was, if it had been turned off here.
pub fn restore(memory: &Path) {
    let Ok(text) = std::fs::read_to_string(memory) else {
        return;
    };
    // If someone turned it on again meanwhile, that choice stays.
    if setting() == Some(0) {
        set(text.trim().parse().ok());
    }
    let _ = std::fs::remove_file(memory);
}
