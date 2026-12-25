//! Every installed app, those of the store too: the same list as the Start menu of Windows.

use crate::tasks::{STORE, text};
use serde::Serialize;
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::Interface;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct App {
    pub name: String,
    /// What to open.
    pub path: String,
    /// The executable, lowercase; empty for the apps of the store.
    pub exe: String,
}

/// It blocks.
pub fn apps() -> Vec<App> {
    let mut found = list().unwrap_or_else(|e| {
        tracing::error!("list of apps: {e}");
        Vec::new()
    });
    found.sort_by_key(|a| a.name.to_lowercase());
    found.dedup_by(|a, b| a.name == b.name && a.exe == b.exe);
    found
}

fn list() -> windows::core::Result<Vec<App>> {
    let mut found = Vec::new();
    // SAFETY: the pointers live for the whole call; what Windows returns frees itself.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut one = [None];
            let mut count = 0;
            let _ = items.Next(&mut one, Some(&mut count));
            let [Some(item)] = one else { break };
            if count == 0 {
                break;
            }
            found.extend(app(&item));
        }
    }
    Ok(found)
}

fn app(item: &IShellItem) -> Option<App> {
    // SAFETY: as in `list`; the texts are copied and freed by `text`.
    let (name, id, target) = unsafe {
        let target = item.cast::<IShellItem2>().ok();
        (
            text(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)?,
            text(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok()?)?,
            target
                .and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath).ok())
                .and_then(|t| text(t)),
        )
    };
    let target = target.unwrap_or_default().to_lowercase();
    good(&name, &id, &target).then(|| App {
        name,
        path: format!("{STORE}{id}"),
        exe: target
            .rsplit('\\')
            .next()
            .filter(|f| f.ends_with(".exe"))
            .unwrap_or_default()
            .to_owned(),
    })
}

/// The program of an app of the store can't be opened by its file, and its folder changes at every
/// update: this is the place of the same app in the list. It blocks.
pub(crate) fn in_store(path: &str) -> Option<String> {
    let (family, file) = family(path)?;
    let start = format!("{STORE}{family}!").to_lowercase();
    let mut its: Vec<String> = list().ok()?.into_iter().map(|a| a.path).collect();
    its.retain(|p| p.to_lowercase().starts_with(&start));
    // Some packages have more than one app.
    let named = its
        .iter()
        .position(|p| p[start.len()..].eq_ignore_ascii_case(&file));
    (!its.is_empty()).then(|| its.swap_remove(named.unwrap_or(0)))
}

/// The package of a file of the store, without the version, and the name of the file.
fn family(path: &str) -> Option<(String, String)> {
    let mut parts = path
        .split('\\')
        .skip_while(|p| !p.eq_ignore_ascii_case("WindowsApps"));
    let package = parts.nth(1)?;
    let file = parts.last()?;
    // Name_version_architecture_resources_publisher
    let pieces: Vec<&str> = package.split('_').collect();
    let [name, _, _, _, publisher] = pieces[..] else {
        return None;
    };
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    Some((format!("{name}_{publisher}"), stem.to_owned()))
}

/// Without the manuals, the web pages and the uninstallers that programs leave there.
fn good(name: &str, id: &str, target: &str) -> bool {
    let name = name.to_lowercase();
    let noise = ["uninstall", "disinstalla", "readme", "leggimi"];
    let pages = [".txt", ".chm", ".html", ".htm", ".pdf", ".url", ".rtf"];
    !name.is_empty()
        && !noise.iter().any(|n| name.contains(n))
        && !pages.iter().any(|p| target.ends_with(p))
        && !id.starts_with("http")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_the_store_belongs_to_its_package() {
        let old = r"C:\Program Files\WindowsApps\Some.Music_1.2.3.0_x64__abc123\Music.exe";
        let its = ("Some.Music_abc123".to_owned(), "Music".to_owned());
        assert_eq!(family(old), Some(its));
        assert_eq!(family(r"C:\Program Files\App\app.exe"), None);
        // The links to these programs do open.
        let link = r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\python.exe";
        assert_eq!(family(link), None);
        assert_eq!(in_store(old), None, "not installed here");
    }

    #[test]
    #[ignore = "to try with an app of this PC: NEXUS_PATH"]
    fn the_real_one() {
        let path = std::env::var("NEXUS_PATH").expect("NEXUS_PATH");
        let found = in_store(&path);
        println!("{found:?} icon {}", crate::icon(&path).is_some());
    }

    #[test]
    fn the_start_menu_has_apps() {
        let apps = apps();
        assert!(apps.len() > 5, "{}", apps.len());
        assert!(apps.iter().all(|a| a.path.starts_with(STORE)));
        assert!(!good("Uninstall Thing", "x", "c:\\x\\unins000.exe"));
        assert!(!good("Manual", "x", "c:\\x\\help.chm"));
        assert!(good("Editor", "x", "c:\\x\\editor.exe"));
    }
}
