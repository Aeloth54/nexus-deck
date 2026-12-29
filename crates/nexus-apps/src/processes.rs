//! Running processes and closing a game.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess,
};
use windows::core::PWSTR;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// Lowercase.
    pub name: String,
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: handle opened by us, closed only once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn list() -> Vec<Process> {
    let mut found = Vec::new();
    // SAFETY: `entry` declares its size and the snapshot stays open until the end.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Owned) else {
            return found;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot.0, &mut entry).is_ok();
        while more {
            let end = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            found.push(Process {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase(),
            });
            more = Process32NextW(snapshot.0, &mut entry).is_ok();
        }
    }
    found
}

/// Its file, lowercase. Also of the programs with more permissions, whose folder can't be read.
pub fn name_of(pid: u32) -> Option<String> {
    list().into_iter().find(|p| p.pid == pid).map(|p| p.name)
}

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> windows::core::Result<Owned> {
    // SAFETY: no pointers; the handle closes by itself.
    unsafe { OpenProcess(access, false, pid) }.map(Owned)
}

/// Milliseconds since 1970.
pub fn started(pid: u32) -> Option<i64> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: four pointers valid for the duration of the call.
    unsafe { GetProcessTimes(process.0, created, exited, kernel, user) }.ok()?;
    let ticks = i64::from(created.dwHighDateTime) << 32 | i64::from(created.dwLowDateTime);
    // From "hundreds of nanoseconds since 1601" to milliseconds since 1970.
    (ticks > 0).then_some(ticks / 10_000 - 11_644_473_600_000)
}

/// The executable of a process.
pub fn path(pid: u32) -> Option<PathBuf> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let text = PWSTR(buffer.as_mut_ptr());
    // SAFETY: `length` tells how big `buffer` is, and it lives for the whole call.
    unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, text, &mut length) }.ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]).into())
}

/// Is the process in that folder? If it can't be read the name counts, as without a folder.
pub fn belongs(pid: u32, folder: Option<&Path>) -> bool {
    let Some(folder) = folder else { return true };
    let Some(path) = path(pid) else { return true };
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    // With links resolved on both sides.
    let Ok(path) = path.canonicalize() else {
        return true;
    };
    low(&path).starts_with(low(folder))
}

#[derive(Debug, PartialEq, Eq)]
pub enum CloseError {
    NotRunning,
    /// The game runs as administrator and Nexus doesn't.
    NeedsAdmin,
    StillOpen,
}

/// First as with the X, so the game can save. If after `grace` it's still there, it's terminated
/// with the processes it started. It blocks: call it off the server's threads.
pub fn close_game(exe: &str, folder: Option<&Path>, grace: Duration) -> Result<(), CloseError> {
    let ours = |p: &Process| p.name == exe && belongs(p.pid, folder);
    let open = || list().iter().any(ours);
    if !open() {
        return Err(CloseError::NotRunning);
    }
    if crate::windows_of::close_some(ours) > 0 {
        let start = Instant::now();
        while start.elapsed() < grace {
            std::thread::sleep(Duration::from_millis(250));
            if !open() {
                return Ok(());
            }
        }
    }
    let mut denied = false;
    for pid in family(ours, &list(), started) {
        match self::open(pid, PROCESS_TERMINATE) {
            // SAFETY: valid handle, opened with the right to terminate.
            Ok(process) => denied |= unsafe { TerminateProcess(process.0, 1) }.is_err(),
            Err(e) => denied |= e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        }
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if !open() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(if denied {
        CloseError::NeedsAdmin
    } else {
        CloseError::StillOpen
    })
}

/// The game's processes and their descendants. Windows reuses the numbers: a real child was born
/// after its parent, whoever is older is a stranger.
fn family(
    first: impl Fn(&Process) -> bool,
    all: &[Process],
    born: impl Fn(u32) -> Option<i64>,
) -> Vec<u32> {
    let mut family: Vec<u32> = all.iter().filter(|p| first(p)).map(|p| p.pid).collect();
    let mut seen: BTreeSet<u32> = family.iter().copied().collect();
    let mut next = 0;
    while let Some(&parent) = family.get(next) {
        next += 1;
        for p in all.iter().filter(|p| p.parent == parent && p.pid > 4) {
            let younger = born(p.pid)
                .zip(born(parent))
                .is_some_and(|(child, parent)| child >= parent);
            if younger && seen.insert(p.pid) {
                family.push(p.pid);
            }
        }
    }
    family
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_game_closes_with_its_children_and_nobody_else() {
        let p = |pid, parent, name: &str| Process {
            pid,
            parent,
            name: name.into(),
        };
        let all = [
            p(10, 1, "gioco.exe"),
            p(11, 10, "crash.exe"),
            p(12, 11, "nipote.exe"),
            p(13, 10, "old.exe"),
            p(14, 1, "spotify.exe"),
        ];
        // 13 was born before the game: its real parent had the same number.
        let born = |pid| Some(if pid == 13 { 5 } else { i64::from(pid) * 10 });
        assert_eq!(family(|p| p.name == "gioco.exe", &all, born), [10, 11, 12]);
        assert!(family(|p| p.name == "altro.exe", &all, born).is_empty());
    }

    /// A harmless program, copied under a name nobody else has.
    #[test]
    fn a_game_without_a_window_is_terminated() {
        let exe = format!("nexus-test-{}.exe", std::process::id());
        let copy = std::env::temp_dir().join(&exe);
        std::fs::copy("C:\\Windows\\System32\\PING.EXE", &copy).unwrap();
        let mut child = std::process::Command::new(&copy)
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // One with the same name, but outside the game's folder, is left alone.
        let elsewhere = close_game(&exe, Some(Path::new("C:\\Giochi")), Duration::ZERO);
        let place = std::env::temp_dir().canonicalize().unwrap();
        let closed = close_game(&exe, Some(&place), Duration::from_secs(1));
        let _ = child.kill();
        child.wait().unwrap();
        std::fs::remove_file(&copy).unwrap();
        assert_eq!(elsewhere, Err(CloseError::NotRunning));
        assert_eq!(closed, Ok(()));
        assert_eq!(
            close_game(&exe, None, Duration::ZERO),
            Err(CloseError::NotRunning)
        );
    }
}
