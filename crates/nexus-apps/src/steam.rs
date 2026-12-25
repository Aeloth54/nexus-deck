//! Games installed with Steam: title, executable and the cover Steam already downloaded.

use crate::Library;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{PCWSTR, w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    /// The game's number on Steam.
    pub id: String,
    pub title: String,
    pub cover: Option<PathBuf>,
    /// Where it's installed: outside of there, a program with the same name is another one.
    pub folder: PathBuf,
}

/// Tools, anti-cheats and installers found in game folders.
const NOT_THE_GAME: &[&str] = &[
    "crash",
    "bugsplat",
    "prereq",
    "easyanticheat",
    "eac_launcher",
    "eaclauncher",
    "start_protected_game",
    "battleye",
    "beservice",
    "be_service",
    "belaunch",
    "bootstrapper",
    "vc_redist",
    "vcredist",
    "dxsetup",
    "dxwebsetup",
    "directx",
    "d3dcompiler",
    "dotnet",
    "ndp4",
    "netfx",
    "oalinst",
    "openal",
    "physx",
    "steamworks",
    "touchup",
    "steam_api",
    "unins",
    "installscript",
    "installer",
    "vulkan",
    "activation",
    "notification",
    "toast",
    "cefsub",
    "cef_",
    "subprocess",
    "web_helper",
    "webhelper",
    "python",
    "quickbms",
    "cleanup",
    "diagnostic",
    "reporter",
    "benchmark",
    "config_tool",
    "settings_editor",
    "elementviewer",
    "hlmv",
    "studiomdl",
    "qc_eyes",
    "glview",
    "height2normal",
    "hlfaceposer",
    "motionmapper",
    "sdklauncher",
    "vconfig",
    "captioncompiler",
    "shadercompile",
    "vbsp",
    "vvis",
    "vrad",
    "vconsole",
    "resourcecompiler",
    "resourceviewer",
    "meshsystemtest",
    "steamtours",
];
const GOOD_FOLDERS: &[&str] = &[
    "binaries\\win64",
    "binaries\\win32",
    "bin\\win64",
    "game\\bin",
];
const BAD_FOLDERS: &[&str] = &[
    "redist",
    "directx",
    "dotnet",
    "support",
    "tools",
    "toolkit",
    "editor",
    "sdk",
    "engine",
    "extras",
    "third-party",
    "thirdparty",
    "3rdparty",
    "crashreporter",
    "installers",
    "prerequisites",
    "dependencies",
];
/// The executable is never deeper, but there are thousands of files.
const DEPTH_MAX: usize = 5;
/// Steam things that aren't games, and often stay open all the time.
const NOT_GAMES: &[&str] = &[
    "228980",  // Steamworks Common Redistributables
    "250820",  // SteamVR
    "365670",  // Blender
    "431730",  // Aseprite
    "431960",  // Wallpaper Engine
    "629520",  // Soundpad
    "993090",  // Lossless Scaling
    "1905180", // OBS Studio
];

/// Remembers the games already read: folders are opened only after an update.
#[derive(Default)]
pub struct Scanner {
    known: BTreeMap<String, (String, Option<String>)>,
}

impl Scanner {
    pub fn scan(&mut self) -> Library {
        let mut library = Library::new();
        let Some(steam) = steam_path() else {
            return library;
        };
        for folder in libraries(&steam) {
            let apps = folder.join("steamapps");
            for entry in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
                let file = entry.file_name().to_string_lossy().into_owned();
                if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(entry.path()) else {
                    continue;
                };
                let value = |key| values(&text, key).next().unwrap_or_default();
                let (id, title, dir) = (value("appid"), value("name"), value("installdir"));
                if id.is_empty()
                    || title.is_empty()
                    || dir.is_empty()
                    || NOT_GAMES.contains(&id.as_str())
                {
                    continue;
                }
                let build = value("buildid");
                let folder = apps.join("common").join(&dir);
                let exe = match self.known.get(&id) {
                    Some((known, exe)) if *known == build => exe.clone(),
                    _ => main_exe(&folder, &title, &dir)
                        .and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase())),
                };
                self.known.insert(id.clone(), (build, exe.clone()));
                if let Some(exe) = exe {
                    library.insert(
                        exe,
                        Game {
                            title,
                            cover: cover(&steam, &id),
                            id,
                            folder: folder.canonicalize().unwrap_or(folder),
                        },
                    );
                }
            }
        }
        library
    }
}

fn steam_path() -> Option<PathBuf> {
    [
        (
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\WOW6432Node\\Valve\\Steam"),
            w!("InstallPath"),
        ),
    ]
    .into_iter()
    .filter_map(|(root, key, name)| registry(root, key, name))
    .map(|p| PathBuf::from(p.replace('/', "\\")))
    .find(|p| p.is_dir())
}

fn registry(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: `size` is the size of the buffer in bytes; Windows adds the final zero.
    unsafe {
        let data = Some(buffer.as_mut_ptr().cast());
        RegGetValueW(root, key, name, RRF_RT_REG_SZ, None, data, Some(&mut size))
    }
    .ok()
    .ok()?;
    let end = buffer.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buffer[..end]))
}

fn libraries(steam: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_to_string(steam.join("steamapps\\libraryfolders.vdf"));
    let mut all: Vec<PathBuf> = list
        .map(|t| values(&t, "path").map(PathBuf::from).collect())
        .unwrap_or_default();
    let same = |p: &PathBuf| {
        p.to_string_lossy()
            .eq_ignore_ascii_case(&steam.to_string_lossy())
    };
    if !all.iter().any(same) {
        all.push(steam.to_owned());
    }
    all
}

/// The values of the `"key"  "value"` lines of Steam's files.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let rest = line.trim().strip_prefix('"')?;
        let (found, rest) = rest.split_once('"')?;
        let value = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
        found
            .eq_ignore_ascii_case(key)
            .then(|| value.replace("\\\\", "\\"))
    })
}

fn cover(steam: &Path, id: &str) -> Option<PathBuf> {
    let cache = steam.join("appcache\\librarycache");
    let folder = cache.join(id);
    let inside = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path());
    // Recent versions of Steam put every picture in a subfolder.
    let folders: Vec<PathBuf> = [folder.clone()]
        .into_iter()
        .chain(inside.filter(|p| p.is_dir()))
        .collect();
    // The newest games only have `library_capsule`, which is smaller.
    let named = |name: &'static str| folders.iter().map(move |dir| dir.join(name));
    named("library_600x900.jpg")
        .chain([cache.join(format!("{id}_library_600x900.jpg"))])
        .chain(named("library_capsule.jpg"))
        .find(|p| p.is_file())
}

/// Only letters and digits.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// The most likely executable, lowercase.
/// The executable of an installed game, from its number. It reads its folder.
pub fn game_exe(id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    libraries(&steam_path()?).iter().find_map(|folder| {
        let apps = folder.join("steamapps");
        let text = std::fs::read_to_string(apps.join(format!("appmanifest_{id}.acf"))).ok()?;
        let value = |key| values(&text, key).next().unwrap_or_default();
        let (title, dir) = (value("name"), value("installdir"));
        // Without a folder it would look through every game.
        (!dir.is_empty()).then(|| main_exe(&apps.join("common").join(&dir), &title, &dir))?
    })
}

fn main_exe(folder: &Path, title: &str, dir: &str) -> Option<PathBuf> {
    let mut best: Option<(f64, PathBuf)> = None;
    let mut todo = vec![(folder.to_owned(), 0usize)];
    while let Some((path, depth)) = todo.pop() {
        for entry in std::fs::read_dir(&path).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if kind.is_dir() {
                if depth < DEPTH_MAX && !plain(&name).ends_with("redist") {
                    todo.push((entry.path(), depth + 1));
                }
            } else if name.ends_with(".exe") {
                let inside = path.strip_prefix(folder).unwrap_or(Path::new(""));
                let inside = inside.to_string_lossy().to_lowercase();
                let size = entry.metadata().map_or(0, |m| m.len());
                if let Some(score) = score(&name, &inside, depth, size, &plain(title), &plain(dir))
                    && best.as_ref().is_none_or(|(b, _)| score > *b)
                {
                    best = Some((score, entry.path()));
                }
            }
        }
    }
    best.map(|(_, path)| path)
}

fn score(name: &str, inside: &str, depth: usize, size: u64, title: &str, dir: &str) -> Option<f64> {
    // Under 40 KB it's a launcher, not the game.
    if size < 40_000 || NOT_THE_GAME.iter().any(|w| name.contains(w)) {
        return None;
    }
    let stem = plain(name.strip_suffix(".exe").unwrap_or(name));
    let alike = |key: &str| {
        !key.is_empty() && !stem.is_empty() && (key.contains(&stem) || stem.contains(key))
    };
    let mut score = if alike(title) {
        6.0
    } else if alike(dir) {
        4.0
    } else if title.len() >= 4 && stem.len() >= 4 && title.as_bytes()[..4] == stem.as_bytes()[..4] {
        3.0
    } else {
        0.0
    };
    score += match depth {
        0 => 3.0,
        1 => 0.0,
        _ => -1.0,
    };
    if GOOD_FOLDERS.iter().any(|w| inside.contains(w)) {
        score += 2.0;
    }
    if BAD_FOLDERS.iter().any(|w| inside.contains(w)) {
        score -= 6.0;
    }
    if name.contains("shipping") {
        score += 3.0;
    }
    // On a tie, the biggest.
    Some(score + size.min(400_000_000) as f64 / 400_000_000.0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn steam_files_can_be_read() {
        let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Giochi\"\n\t}\n\t\"Path\" \"E:\"\n}";
        assert_eq!(
            values(text, "path").collect::<Vec<_>>(),
            ["D:\\Giochi", "E:"]
        );
        assert_eq!(values(text, "name").count(), 0);
    }

    #[test]
    fn the_game_is_chosen_and_not_its_tools() {
        let mb = 1_000_000;
        let s = |name, inside, depth, size| {
            score(name, inside, depth, size, "helldivers2", "helldivers2")
        };
        let game = s("helldivers2.exe", "bin", 1, 40 * mb).unwrap();
        assert!(game > s("strumento.exe", "tools", 1, 300 * mb).unwrap());
        assert!(game > s("launcher.exe", "", 0, 2 * mb).unwrap());
        assert_eq!(s("unitycrashhandler64.exe", "", 0, 2 * mb), None);
        let unreal = s(
            "altro-win64-shipping.exe",
            "altro\\binaries\\win64",
            3,
            90 * mb,
        )
        .unwrap();
        assert!(unreal > s("altro.exe", "", 0, mb).unwrap());
    }

    #[test]
    fn the_cover_is_found_even_with_the_new_name() {
        let steam = std::env::temp_dir().join(format!("nexus-copertine-{}", std::process::id()));
        let cache = steam.join("appcache\\librarycache");
        let put = |path: &str| {
            let file = cache.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "x").unwrap();
            Some(file)
        };
        assert_eq!(cover(&steam, "1"), None);
        let new = put("1\\abc\\library_capsule.jpg");
        assert_eq!(cover(&steam, "1"), new);
        let big = put("1\\zzz\\library_600x900.jpg");
        assert_eq!(cover(&steam, "1"), big, "the big one wins");
        let old = put("2_library_600x900.jpg");
        assert_eq!(cover(&steam, "2"), old);
        std::fs::remove_dir_all(&steam).unwrap();
    }
}
