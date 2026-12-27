//! Start with Windows: a task that starts as soon as the user signs in. The usual entry in the
//! registry comes much later: Windows goes through those slowly, after the desktop, one program
//! after the other. It's only used if the task can't be made.

use crate::tray::HIDDEN;
use std::path::Path;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, HSTRING, PCWSTR, Result, w};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Here Task Manager writes which entries of `KEY` were turned off.
const CHOSEN: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Nexus");

/// `Some` adds or removes it. Returns whether it's there now.
pub fn set(on: Option<bool>) -> bool {
    match on {
        Some(true) => add(),
        Some(false) => {
            if let Err(e) = scheduler(remove) {
                tracing::error!("start with Windows not removed: {e}");
            }
            forget_entry();
        }
        None => {}
    }
    scheduler(enabled).unwrap_or(false) || entry().is_some()
}

/// Whoever already had the entry in the registry moves to the task, unless it was turned off from
/// Task Manager.
pub fn hurry() {
    let mine = std::env::current_exe().is_ok_and(|exe| {
        let program = format!("\"{}\"", exe.display()).to_lowercase();
        entry().is_some_and(|line| line.to_lowercase().starts_with(&program))
    });
    if mine && !turned_off() {
        add();
    }
}

fn add() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    match scheduler(|folder| make(folder, &exe)) {
        Ok(()) => forget_entry(),
        Err(e) => {
            tracing::warn!("start with Windows, without the task: {e}");
            write_entry(&format!("\"{}\" {HIDDEN}", exe.display()));
        }
    }
}

// The task.

/// COM wants its own preparation: on a thread of its own it doesn't touch anyone else's.
fn scheduler<T: Send>(ask: impl FnOnce(&ITaskFolder) -> Result<T> + Send) -> Result<T> {
    let work = || {
        // SAFETY: closed below, on the same thread, after everything made here is gone.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        let answer = folder().and_then(|folder| ask(&folder));
        // SAFETY: as above.
        unsafe { CoUninitialize() };
        answer
    };
    std::thread::scope(|scope| {
        let done = scope.spawn(work).join();
        done.unwrap_or_else(|_| Err(E_FAIL.into()))
    })
}

fn folder() -> Result<ITaskFolder> {
    let nobody = VARIANT::default();
    // SAFETY: COM is ready on this thread; the empty values mean this PC and this user.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        service.Connect(&nobody, &nobody, &nobody, &nobody)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn user() -> (String, String) {
    let of = |name| std::env::var(name).unwrap_or_default();
    (of("USERDOMAIN"), of("USERNAME"))
}

/// One for each user of the PC.
fn task_name() -> BSTR {
    BSTR::from(format!("Nexus {}", user().1))
}

fn make(folder: &ITaskFolder, exe: &Path) -> Result<()> {
    let (domain, name) = user();
    let text = BSTR::from(describe(exe, &format!("{domain}\\{name}")));
    let nobody = VARIANT::default();
    // SAFETY: every text and value lives for the whole call.
    unsafe {
        folder.RegisterTask(
            &task_name(),
            &text,
            TASK_CREATE_OR_UPDATE.0,
            &nobody,
            &nobody,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &nobody,
        )?;
    }
    Ok(())
}

fn enabled(folder: &ITaskFolder) -> Result<bool> {
    // SAFETY: no pointers.
    unsafe { Ok(folder.GetTask(&task_name())?.Enabled()?.as_bool()) }
}

fn remove(folder: &ITaskFolder) -> Result<()> {
    // SAFETY: no pointers.
    unsafe {
        match folder.GetTask(&task_name()) {
            Ok(_) => folder.DeleteTask(&task_name(), 0),
            // It isn't there: that's fine.
            Err(_) => Ok(()),
        }
    }
}

/// At once, at the same priority of any other program (by itself a task gets a lower one), also on
/// battery and with no time limit.
fn describe(exe: &Path, user: &str) -> String {
    let safe = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let user = safe(user);
    let program = safe(&exe.display().to_string());
    let folder = safe(&exe.parent().unwrap_or(exe).display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Nexus when you sign in. Turn it off in Nexus Studio, System.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{program}</Command><Arguments>{HIDDEN}</Arguments><WorkingDirectory>{folder}</WorkingDirectory></Exec></Actions>
</Task>"#
    )
}

// The entry in the registry.

fn entry() -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: `size` is the real size of `text`, in bytes.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let end = text.iter().position(|c| *c == 0)?;
    read.is_ok().then(|| String::from_utf16_lossy(&text[..end]))
}

fn turned_off() -> bool {
    let mut state = [0u8; 12];
    let mut size = size_of_val(&state) as u32;
    // SAFETY: `size` is the real size of `state`.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            CHOSEN,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // Odd when off.
    read.is_ok() && state[0] & 1 == 1
}

fn write_entry(line: &str) {
    let line = HSTRING::from(line);
    // In bytes, with the final zero.
    let size = (line.len() as u32 + 1) * 2;
    // SAFETY: `line` ends with a zero and lives for the whole call.
    let done = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            KEY,
            NAME,
            REG_SZ.0,
            Some(line.as_ptr().cast()),
            size,
        )
    };
    if done.is_err() {
        tracing::error!("start with Windows not set: {done:?}");
    }
}

fn forget_entry() {
    // SAFETY: only constants. If the entry isn't there, that's fine.
    let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_starts_at_once_and_never_ends_by_itself() {
        let text = describe(
            Path::new("C:\\Tom & Ann\\Nexus\\nexus.exe"),
            "PC\\Tom & Ann",
        );
        assert!(text.contains("<Command>C:\\Tom &amp; Ann\\Nexus\\nexus.exe</Command>"));
        assert!(text.contains("<WorkingDirectory>C:\\Tom &amp; Ann\\Nexus</WorkingDirectory>"));
        assert_eq!(
            text.matches("<UserId>PC\\Tom &amp; Ann</UserId>").count(),
            2
        );
        assert!(text.contains(&format!("<Arguments>{HIDDEN}</Arguments>")));
        assert!(text.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(!text.contains("<Delay>"));
    }
}
