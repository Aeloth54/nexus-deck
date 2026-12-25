//! The uninstaller of an app of the Start menu.

use crate::reg::Key;
use crate::tasks::{STORE, text};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::HSTRING;

/// A program that Windows knows how to uninstall.
#[derive(Debug, Clone, PartialEq, Default)]
struct Entry {
    name: String,
    command: String,
    /// Its folder, lowercase and without the last `\`. Empty if it doesn't say.
    place: String,
}

/// The name of what `run` would uninstall. Nothing: it only opens the settings of Windows. It blocks.
pub fn name(path: &str) -> Option<String> {
    find(path).map(|e| e.name)
}

/// Starts the uninstaller, or opens the page of Windows where the app can be removed. It blocks.
pub fn run(path: &str) {
    let command = match find(path) {
        Some(entry) => entry.command,
        None => page(path),
    };
    crate::run::run(&command, false);
}

fn page(path: &str) -> String {
    let id = path.strip_prefix(STORE).unwrap_or(path);
    match id.split_once('!') {
        Some((family, _)) => format!("ms-settings:appsfeatures-app?{family}"),
        None => "ms-settings:appsfeatures".to_owned(),
    }
}

fn find(path: &str) -> Option<Entry> {
    // SAFETY: the texts live for the whole call; those of Windows are copied and freed by `text`.
    let (name, target) = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let target = item.GetString(&PKEY_Link_TargetParsingPath).ok();
        (
            text(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)?,
            target.and_then(|t| text(t)).unwrap_or_default(),
        )
    };
    if let Some((_, game)) = path.split_once("steam://rungameid/") {
        let good = !game.is_empty() && game.chars().all(|c| c.is_ascii_digit());
        return good.then(|| Entry {
            command: format!("steam://uninstall/{game}"),
            name,
            ..Entry::default()
        });
    }
    pick(&entries(), &name, &target).cloned()
}

fn entries() -> Vec<Entry> {
    const PLACE: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let lists = [
        Key::open(&format!("Software\\{PLACE}")),
        Key::of_all(&format!("SOFTWARE\\{PLACE}")),
        Key::of_all(&format!("SOFTWARE\\WOW6432Node\\{PLACE}")),
    ];
    let mut all: Vec<Entry> = Vec::new();
    for list in lists.into_iter().flatten() {
        for key in list.names().iter().filter_map(|n| list.inside(n)) {
            let get = |name| key.text(name).unwrap_or_default().trim().to_owned();
            // Pieces and updates of other programs.
            let part = key.whole("SystemComponent") == Some(1) || !get("ParentKeyName").is_empty();
            let entry = Entry {
                name: get("DisplayName"),
                command: uninstall(&get("UninstallString")),
                place: place(&get("InstallLocation"), &get("DisplayIcon")),
            };
            let known = all.iter().any(|e| e.command == entry.command);
            if !part && !known && !entry.name.is_empty() && !entry.command.is_empty() {
                all.push(entry);
            }
        }
    }
    all
}

/// Windows Installer is often asked to change a program, not to remove it.
fn uninstall(command: &str) -> String {
    if command.to_lowercase().starts_with("msiexec") {
        command.replace("/I{", "/X{").replace("/i{", "/X{")
    } else {
        command.to_owned()
    }
}

fn place(folder: &str, icon: &str) -> String {
    let clean = |t: &str| t.trim_matches('"').trim_end_matches('\\').to_lowercase();
    let folder = clean(folder);
    if !folder.is_empty() {
        return folder;
    }
    // `"C:\App\app.exe",0`
    let file = icon.rsplit_once(',').map_or(icon, |(f, n)| {
        if n.trim().trim_start_matches('-').parse::<u32>().is_ok() {
            f
        } else {
            icon
        }
    });
    let file = clean(file.trim());
    file.rsplit_once('\\')
        .map_or_else(String::new, |(f, _)| f.to_owned())
}

/// Only when there is no doubt about which one it is.
fn pick<'a>(all: &'a [Entry], name: &str, target: &str) -> Option<&'a Entry> {
    let (name, target) = (name.to_lowercase(), target.to_lowercase());
    let named = |e: &&Entry| {
        let full = e.name.to_lowercase();
        // `Editor 2.1`, `Editor (64-bit)`
        full.strip_prefix(&name).is_some_and(|rest| {
            let rest = rest.strip_prefix(' ');
            full == name
                || rest.is_some_and(|r| {
                    r.starts_with(|c: char| c.is_ascii_digit() || c == '(')
                        || r.starts_with("version")
                })
        })
    };
    let one = |mut found: Vec<&'a Entry>| (found.len() == 1).then(|| found.remove(0));
    // How many folders the app is below that one.
    let deep = |e: &Entry| {
        let own = e.place.split('\\').count() > 2
            && !e.place.contains("\\windows")
            && !e.place.ends_with("\\common files");
        let rest = target.strip_prefix(&e.place).filter(|_| own)?;
        Some(rest.strip_prefix('\\')?.split('\\').count() - 1)
    };
    let least = all.iter().filter_map(deep).min();
    let near: Vec<&Entry> = all
        .iter()
        .filter(|e| least.is_some() && deep(e) == least)
        .collect();
    // Further down it's something else: Steam has the games inside its folder.
    if near.len() == 1 && least.is_some_and(|d| d <= 2) {
        return near.first().copied();
    }
    one(near.into_iter().filter(named).collect())
        .or_else(|| one(all.iter().filter(named).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, place: &str) -> Entry {
        Entry {
            name: name.into(),
            command: name.into(),
            place: place.into(),
        }
    }

    #[test]
    fn only_the_right_one() {
        let all = [
            entry("Steam", r"c:\program files\steam"),
            entry("Portal", r"c:\program files\steam\steamapps\common\portal"),
            entry("Editor 2.1", ""),
            entry("Editor Tools", ""),
            entry("Suite Write", r"c:\program files\suite"),
            entry("Suite Draw", r"c:\program files\suite"),
            entry("Odd", r"c:\program files"),
            entry("Driver", r"c:\windows\system32"),
        ];
        let is = |name, target: &str| pick(&all, name, target).map(|e| e.name.as_str());
        assert_eq!(is("x", r"C:\Program Files\Steam\steam.exe"), Some("Steam"));
        let game = |g| format!(r"C:\Program Files\Steam\steamapps\common\{g}\bin\{g}.exe");
        assert_eq!(is("Portal", &game("Portal")), Some("Portal"));
        assert_eq!(is("Other", &game("Other")), None, "not Steam itself");
        assert_eq!(is("editor", r"D:\editor.exe"), Some("Editor 2.1"));
        let draw = r"c:\program files\suite\draw.exe";
        assert_eq!(is("Suite Draw", draw), Some("Suite Draw"));
        assert_eq!(is("Suite", draw), None);
        assert_eq!(is("Command", r"c:\windows\system32\cmd.exe"), None);
        assert_eq!(is("New", r"c:\program files\new\new.exe"), None);
    }

    #[test]
    fn places_and_commands() {
        assert_eq!(place("\"C:\\App\\\"", ""), r"c:\app");
        assert_eq!(place("", "\"C:\\App\\a,b.exe\",-3"), r"c:\app");
        assert_eq!(place("", "C:\\App\\a.ico"), r"c:\app");
        assert_eq!(uninstall("MsiExec.exe /I{A-1}"), "MsiExec.exe /X{A-1}");
        assert_eq!(
            page("shell:AppsFolder\\Some.App_abc!App"),
            "ms-settings:appsfeatures-app?Some.App_abc"
        );
        assert_eq!(page("shell:AppsFolder\\x.exe"), "ms-settings:appsfeatures");
    }

    #[test]
    #[ignore = "reads the apps of this PC"]
    fn the_real_ones() {
        let all = crate::start::apps();
        for app in &all {
            println!("{} -> {:?}", app.name, name(&app.path));
        }
    }
}
