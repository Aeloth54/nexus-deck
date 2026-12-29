//! The last files opened and the last apps installed, for the Start menu.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Lately {
    pub files: Vec<File>,
    /// The names of the apps installed in the last days.
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct File {
    pub name: String,
    pub path: String,
    /// Milliseconds since 1970.
    pub when: u64,
}

const NEW: Duration = Duration::from_secs(7 * 24 * 3600);

/// It blocks. If Windows is told not to remember the files, there are none.
pub fn look(most: usize) -> Lately {
    // SAFETY: no pointers. If the thread is already set up another way that's fine too.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let home = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let recent = home("APPDATA").map(|h| h.join("Microsoft\\Windows\\Recent"));
    let mut links = recent.map(|r| links(&r, false)).unwrap_or_default();
    links.sort_by_key(|(_, when, _)| std::cmp::Reverse(*when));
    let mut files: Vec<File> = Vec::new();
    for (link, when, _) in links.into_iter().take(most * 4) {
        if files.len() == most {
            break;
        }
        // Folders too are remembered, and files that are gone. A disk of the network may be off.
        let good = |p: &String| !p.starts_with("\\\\") && Path::new(p).is_file();
        let Some(path) = crate::jump::follow(&link).filter(good) else {
            continue;
        };
        if files.iter().all(|f| f.path != path) {
            files.push(File {
                name: name(Path::new(&path)),
                path,
                when: since(when),
            });
        }
    }
    let menus = ["APPDATA", "PROGRAMDATA"].into_iter().filter_map(home);
    let mut apps: Vec<_> = menus
        .flat_map(|h| links_of_menu(&h))
        .filter(|(_, _, born)| born.elapsed().is_ok_and(|e| e < NEW))
        .collect();
    apps.sort_by_key(|(_, _, born)| std::cmp::Reverse(*born));
    // A new PC, or a new version of Windows, has all of them at once.
    let apps = if apps.len() > 12 { Vec::new() } else { apps };
    Lately {
        files,
        apps: apps
            .iter()
            .filter_map(|(p, _, _)| Some(p.file_stem()?.to_string_lossy().into_owned()))
            .take(3)
            .collect(),
    }
}

fn links_of_menu(home: &Path) -> Vec<Link> {
    links(&home.join("Microsoft\\Windows\\Start Menu\\Programs"), true)
}

/// The link, when it changed and when it was made.
type Link = (PathBuf, SystemTime, SystemTime);

fn links(folder: &Path, deep: bool) -> Vec<Link> {
    let mut found = Vec::new();
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, Ok(about)) = (file.path(), file.metadata()) else {
            continue;
        };
        if about.is_dir() {
            if deep {
                found.extend(links(&path, false));
            }
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && let (Ok(changed), Ok(born)) = (about.modified(), about.created())
        {
            found.push((path, changed, born));
        }
    }
    found
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn since(when: SystemTime) -> u64 {
    let since = when.duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_more_than_asked() {
        let now = look(3);
        assert!(now.files.len() <= 3 && now.apps.len() <= 3);
        assert!(now.files.iter().all(|f| Path::new(&f.path).is_file()));
    }
}
