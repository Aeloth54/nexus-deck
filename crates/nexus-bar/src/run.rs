//! What one writes in the Run box of Windows: commands, folders, files and addresses.

use serde::Serialize;
use std::path::Path;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    File,
    Program,
    /// It writes in a black window, that often closes at once.
    Console,
    Address,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Known {
    pub kind: Kind,
    /// What it opens.
    pub path: String,
}

/// The kinds of file that can be left out of a command.
const ENDS: [&str; 6] = ["exe", "msc", "cpl", "com", "bat", "cmd"];

/// Nothing if Windows wouldn't know what to do with it. It may block on a slow disk.
pub fn known(text: &str) -> Option<Known> {
    resolve(text).map(|(known, _)| known)
}

/// As from the Run box. `admin` makes Windows ask for the permission.
pub fn run(text: &str, admin: bool) -> bool {
    let (path, rest) = match resolve(text) {
        Some((known, rest)) => (known.path, rest),
        // An app of the list, or something that only Windows knows.
        None => (text.trim().to_owned(), String::new()),
    };
    let home = HSTRING::from(std::env::var("USERPROFILE").unwrap_or_default());
    let verb = if admin { w!("runas") } else { w!("open") };
    let rest = HSTRING::from(rest);
    // SAFETY: the texts live for the whole call.
    let done = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let path = HSTRING::from(&path);
        let rest = PCWSTR(rest.as_ptr());
        ShellExecuteW(None, verb, &path, rest, &home, SW_SHOWNORMAL)
    };
    // Up to 32 it's an error code.
    let done = done.0 as usize > 32;
    if !done {
        tracing::warn!("not run: {path}");
    }
    done
}

/// Opens a file with a program. It blocks.
pub(crate) fn open_with(program: &str, file: &str) -> bool {
    let rest = HSTRING::from(format!("\"{file}\""));
    // SAFETY: the texts live for the whole call.
    let done = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let rest = PCWSTR(rest.as_ptr());
        let program = HSTRING::from(program);
        ShellExecuteW(None, w!("open"), &program, rest, None, SW_SHOWNORMAL)
    };
    done.0 as usize > 32
}

fn resolve(text: &str) -> Option<(Known, String)> {
    let text = expand(text.trim());
    if text.is_empty() {
        return None;
    }
    let as_is = |kind, path: &str| Some((known_as(kind, path), String::new()));
    if let Some(server) = text.trim_start_matches('"').strip_prefix("\\\\") {
        // Without asking the network before the user wants to go there.
        let path = format!("\\\\{}", server.trim_end_matches('"'));
        return as_is(Kind::Folder, &path);
    }
    if text.len() == 2 && text.ends_with(':') {
        let disk = format!("{text}\\");
        return Path::new(&disk)
            .exists()
            .then(|| (known_as(Kind::Folder, &disk), String::new()));
    }
    if let Some((scheme, _)) = text.split_once(':')
        && scheme.len() > 1
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-.+".contains(c))
    {
        let its = text.starts_with("shell:")
            || registry(HKEY_CLASSES_ROOT, scheme, "URL Protocol").is_some();
        return if its {
            as_is(Kind::Address, &text)
        } else {
            None
        };
    }
    let (file, rest) = split(&text, |p| Path::new(p).exists());
    if file.contains(['\\', '/']) {
        // Only from the root of a disk: the bar has no folder of its own.
        let path = Path::new(file);
        let good = path.is_absolute() && path.exists();
        return good.then(|| (known_as(kind(path), file), rest.to_owned()));
    }
    let path = command(file)?;
    Some((known_as(kind(Path::new(&path)), &path), rest.to_owned()))
}

fn known_as(kind: Kind, path: &str) -> Known {
    let path = path.to_owned();
    Known { kind, path }
}

/// What to open and what to tell it. A path with spaces is taken as long as it can be.
fn split(text: &str, exists: impl Fn(&str) -> bool) -> (&str, &str) {
    if let Some((file, rest)) = text.strip_prefix('"').and_then(|t| t.split_once('"')) {
        return (file, rest.trim());
    }
    let first = text.split_once(' ').unwrap_or((text, ""));
    if !first.0.contains('\\') || exists(text) {
        return if first.0.contains('\\') {
            (text, "")
        } else {
            (first.0, first.1.trim())
        };
    }
    let spaces = text.rmatch_indices(' ').map(|(i, _)| i);
    let mut spaces = spaces.filter(|i| exists(&text[..*i]));
    let end = spaces.next();
    end.map_or(first, |i| (&text[..i], text[i..].trim()))
}

pub(crate) fn expand(text: &str) -> String {
    let from = HSTRING::from(text);
    let mut room = vec![0u16; 4096];
    // SAFETY: Windows writes at most the length of the slice.
    let long = unsafe { ExpandEnvironmentStringsW(&from, Some(&mut room)) } as usize;
    match room.get(..long.saturating_sub(1)) {
        Some(whole) if long > 0 => String::from_utf16_lossy(whole),
        _ => text.to_owned(),
    }
}

/// The program of a command: in the folders of the PATH, or among those that programs declare.
fn command(name: &str) -> Option<String> {
    let given = Path::new(name).extension().map(|e| e.to_ascii_lowercase());
    let given = given.is_some_and(|e| ENDS.iter().any(|x| e == *x));
    let names = || {
        let ends = ENDS.iter().filter(|_| !given);
        let whole = given.then(|| name.to_owned());
        whole.into_iter().chain(ends.map(|e| format!("{name}.{e}")))
    };
    let path = std::env::var_os("PATH")?;
    for folder in std::env::split_paths(&path).filter(|f| f.is_absolute()) {
        // The apps of the store are here as links, that can't be followed.
        let mut there = names().map(|n| folder.join(n));
        if let Some(found) = there.find(|p| p.symlink_metadata().is_ok_and(|a| !a.is_dir())) {
            return Some(found.to_string_lossy().into_owned());
        }
    }
    let place = "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths";
    names()
        .flat_map(|n| [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].map(|k| (k, n.clone())))
        .find_map(|(key, n)| registry(key, &format!("{place}\\{n}"), ""))
        .map(|p| p.trim_matches('"').to_owned())
        .filter(|p| Path::new(p).exists())
}

fn registry(key: HKEY, place: &str, name: &str) -> Option<String> {
    let mut room = [0u16; 1024];
    let mut size = size_of_val(&room) as u32;
    // SAFETY: `size` is that of `room`, and both live for the whole call.
    let done = unsafe {
        RegGetValueW(
            key,
            &HSTRING::from(place),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(room.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let end = room.iter().position(|c| *c == 0)?;
    done.is_ok().then(|| String::from_utf16_lossy(&room[..end]))
}

fn kind(path: &Path) -> Kind {
    if path.is_dir() {
        return Kind::Folder;
    }
    let end = path.extension().unwrap_or_default().to_ascii_lowercase();
    let stem = path.file_stem().unwrap_or_default().to_ascii_lowercase();
    if ["cmd", "powershell", "pwsh", "wsl"]
        .iter()
        .any(|s| stem == *s)
        && end == "exe"
    {
        // These stay open.
        Kind::Program
    } else if end == "exe" {
        if console(path).unwrap_or(false) {
            Kind::Console
        } else {
            Kind::Program
        }
    } else if end == "msc" || end == "cpl" {
        Kind::Program
    } else if ["com", "bat", "cmd"].iter().any(|e| end == *e) {
        Kind::Console
    } else {
        Kind::File
    }
}

/// It's written at the beginning of the program.
fn console(path: &Path) -> Option<bool> {
    use std::io::Read;
    let mut start = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(4096).read_to_end(&mut start).ok()?;
    let four = start.get(0x3c..0x40)?.try_into().ok()?;
    let at = usize::try_from(u32::from_le_bytes(four)).ok()? + 0x5c;
    Some(*start.get(at)? == 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_known() {
        let kind = |text: &str| known(text).map(|k| k.kind);
        assert_eq!(kind("cmd"), Some(Kind::Program));
        assert_eq!(kind("regedit"), Some(Kind::Program));
        assert_eq!(kind("services.msc"), Some(Kind::Program));
        assert_eq!(kind("ipconfig /all"), Some(Kind::Console));
        assert_eq!(kind("%windir%"), Some(Kind::Folder));
        assert_eq!(kind("C:\\Windows\\win.ini"), Some(Kind::File));
        assert_eq!(kind("\\\\server\\music"), Some(Kind::Folder));
        assert_eq!(
            known("\"\\\\server\\a b\"").map(|k| k.path),
            Some("\\\\server\\a b".into())
        );
        assert_eq!(kind("c:"), Some(Kind::Folder));
        assert_eq!(kind("https://example.com/a b"), Some(Kind::Address));
        assert_eq!(kind("shell:startup"), Some(Kind::Address));
        for text in ["", "note: milk", "no such command", "C:\\not there", "a/b"] {
            assert_eq!(kind(text), None, "{text}");
        }
    }

    #[test]
    fn a_path_may_have_spaces() {
        let there = |p: &str| ["C:\\My Files", "C:\\My Files\\a b.exe"].contains(&p);
        assert_eq!(split("C:\\My Files", there), ("C:\\My Files", ""));
        let both = split("C:\\My Files\\a b.exe /x y", there);
        assert_eq!(both, ("C:\\My Files\\a b.exe", "/x y"));
        assert_eq!(split("\"C:\\q r\" z", there), ("C:\\q r", "z"));
        assert_eq!(split("ping  a.b C:\\x", there), ("ping", "a.b C:\\x"));
    }
}
