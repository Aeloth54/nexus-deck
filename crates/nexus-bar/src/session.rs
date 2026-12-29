//! Who is using the PC, and the ways of leaving it that Windows has in its Start menu.

use crate::reg::Key;
use base64::Engine;
use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::NetworkManagement::NetManagement::{
    NetApiBufferFree, NetUserGetInfo, USER_INFO_10,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::{
    GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES, SetSuspendState,
};
use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SESSION, WTSDisconnectSession};
use windows::Win32::System::Shutdown::{
    InitiateShutdownW, SHTDN_REASON_FLAG_PLANNED, SHUTDOWN_INSTALL_UPDATES, SHUTDOWN_RESTART,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PCWSTR};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct User {
    pub name: String,
    /// The picture of the account, ready for the page.
    pub image: Option<String>,
    pub hibernates: bool,
    /// An update waits for the PC to start again.
    pub updates: bool,
}

/// It blocks for a moment.
pub fn user() -> User {
    let login = std::env::var("USERNAME").unwrap_or_default();
    User {
        name: full_name(&login).unwrap_or(login),
        image: picture(),
        hibernates: hibernates(),
        updates: Key::of_all(WAITING).is_some(),
    }
}

const WAITING: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired";

fn full_name(login: &str) -> Option<String> {
    let mut found = std::ptr::null_mut();
    // SAFETY: Windows fills the structure of this level, copied before it's freed.
    unsafe {
        let done = NetUserGetInfo(PCWSTR::null(), &HSTRING::from(login), 10, &raw mut found);
        if done != 0 || found.is_null() {
            return None;
        }
        let name = (*found.cast::<USER_INFO_10>()).usri10_full_name;
        let name = (!name.is_null()).then(|| name.to_string().ok()).flatten();
        NetApiBufferFree(Some(found.cast()));
        name.filter(|n| !n.trim().is_empty())
    }
}

fn picture() -> Option<String> {
    let home = std::env::var("USERPROFILE").ok()?;
    let list = Key::of_all("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProfileList")?;
    let mine = list.names().into_iter().find(|id| {
        let its = list.inside(id).and_then(|k| k.text("ProfileImagePath"));
        its.is_some_and(|p| p.eq_ignore_ascii_case(&home))
    })?;
    let place =
        format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{mine}");
    let file = Key::of_all(&place)?.text("Image96")?;
    let kind = if file.ends_with(".png") {
        "png"
    } else {
        "jpeg"
    };
    let data = std::fs::read(file).ok()?;
    let text = base64::engine::general_purpose::STANDARD.encode(data);
    Some(format!("data:image/{kind};base64,{text}"))
}

fn hibernates() -> bool {
    let mut can = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: the structure lives for the whole call.
    let read = unsafe { GetPwrCapabilities(&raw mut can) };
    read != 0 && can.SystemS4 != 0 && can.HiberFilePresent != 0
}

pub fn hibernate() {
    // SAFETY: no pointers.
    if unsafe { SetSuspendState(1, 0, 0) } == 0 {
        tracing::error!("the PC doesn't hibernate");
    }
}

/// To the screen where another account can come in: this one stays open.
pub fn switch() {
    // SAFETY: no pointers.
    if let Err(e) = unsafe { WTSDisconnectSession(None, WTS_CURRENT_SESSION, false) } {
        tracing::error!("the account isn't changed: {e}");
    }
}

/// Restarts the PC and installs what is waiting.
pub fn update() {
    let how = SHUTDOWN_RESTART | SHUTDOWN_INSTALL_UPDATES;
    // SAFETY: no texts.
    let done = unsafe {
        allow();
        InitiateShutdownW(
            PCWSTR::null(),
            PCWSTR::null(),
            0,
            how,
            SHTDN_REASON_FLAG_PLANNED,
        )
    };
    if done != 0 {
        tracing::error!("the PC doesn't restart: {done}");
    }
}

/// Every program has to say that it's about to do it.
unsafe fn allow() {
    // SAFETY: the structures live for the whole call; the handle is closed here.
    unsafe {
        let mut token = HANDLE::default();
        let rights = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
        if OpenProcessToken(GetCurrentProcess(), rights, &mut token).is_err() {
            return;
        }
        let mut id = LUID::default();
        if LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut id).is_ok() {
            let mut new = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                ..Default::default()
            };
            new.Privileges[0].Luid = id;
            new.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let _ = AdjustTokenPrivileges(token, false, Some(&raw const new), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_is_here() {
        assert!(!user().name.is_empty());
    }
}
