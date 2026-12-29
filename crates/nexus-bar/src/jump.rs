//! What Windows shows with the right click on an app of its taskbar: its last files, and what the app
//! says it can do. Some of it is only in files of Windows, with a shape that isn't documented.

use crate::tasks::{STORE, store_id, text};
use serde::Serialize;
use std::path::PathBuf;
use windows::Win32::Foundation::{HWND, PROPERTYKEY};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistStream,
    IStream, STREAM_SEEK_CUR, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    ADLT_RECENT, ApplicationDocumentLists, CMINVOKECOMMANDINFO, FOLDERID_ProgramFilesX64,
    FOLDERID_ProgramFilesX86, FOLDERID_System, FOLDERID_SystemX86, FOLDERID_Windows,
    IApplicationDocumentLists, IContextMenu, IShellItem, IShellLinkW, KF_FLAG_DEFAULT,
    SHCreateMemStream, SHGetKnownFolderPath, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY, SLGP_RAWPATH,
    ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, Interface, s};

/// So many for each list.
const MOST: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Jump {
    pub name: String,
    /// The list it's in, as the app calls it; empty for what the app can do.
    pub group: String,
    /// The file, or the program that does it.
    pub path: String,
    /// Whether it's one of the last files, to open with the app.
    pub file: bool,
}

/// It blocks.
pub fn list(path: &str, window: Option<i64>) -> Vec<Jump> {
    let ids = ids(path, window);
    let mut all: Vec<Jump> = ids
        .iter()
        .map(|id| custom(id).into_iter().map(|(j, _)| j).collect::<Vec<_>>())
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    // An app with lists of its own has already put its files there.
    if all.iter().all(|j| j.group.is_empty()) {
        let files = ids.iter().map(|id| files(id)).find(|l| !l.is_empty());
        all.splice(0..0, files.unwrap_or_default());
    }
    all
}

/// Opens one of them. It blocks.
pub fn open(path: &str, window: Option<i64>, jump: &Jumped) -> bool {
    if jump.file {
        let exe = path.to_lowercase().ends_with(".exe");
        return if exe {
            crate::run::open_with(path, &jump.path)
        } else {
            crate::launch(&jump.path);
            true
        };
    }
    let its = ids(path, window)
        .iter()
        .flat_map(|id| custom(id))
        .find(|(j, _)| j.name == jump.name && j.group == jump.group);
    let Some((_, link)) = its else { return false };
    // SAFETY: the structure lives for the whole call and declares its size.
    let done = unsafe {
        link.cast::<IContextMenu>().and_then(|menu| {
            use windows::Win32::UI::Shell::CMF_DEFAULTONLY;
            use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu};
            let real = CreatePopupMenu()?;
            let made = menu.QueryContextMenu(real, 0, 1, 0x7fff, CMF_DEFAULTONLY);
            let what = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                lpVerb: s!("open"),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let done = made.ok().and_then(|()| menu.InvokeCommand(&what));
            let _ = DestroyMenu(real);
            done
        })
    };
    done.inspect_err(|e| tracing::warn!("not opened: {e}"))
        .is_ok()
}

/// Which one was chosen.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Jumped {
    pub name: String,
    pub group: String,
    pub path: String,
    pub file: bool,
}

/// How Windows may call the app: what its window says, then its place.
fn ids(path: &str, window: Option<i64>) -> Vec<String> {
    // SAFETY: no pointers. If the thread is already set up another way that's fine too.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut all: Vec<String> = window
        .and_then(|w| store_id(HWND(w as isize as *mut _)))
        .into_iter()
        .collect();
    match path.strip_prefix(STORE) {
        Some(id) => all.push(id.to_owned()),
        None => {
            if path.to_lowercase().ends_with("\\explorer.exe") {
                all.push("Microsoft.Windows.Explorer".to_owned());
            }
            all.extend(placed(path));
            all.push(path.to_owned());
        }
    }
    all.dedup();
    all
}

/// Instead of the common folders Windows writes their number.
fn placed(path: &str) -> Option<String> {
    let known: [&GUID; 5] = [
        &FOLDERID_System,
        &FOLDERID_SystemX86,
        &FOLDERID_ProgramFilesX64,
        &FOLDERID_ProgramFilesX86,
        &FOLDERID_Windows,
    ];
    known.into_iter().find_map(|id| {
        // SAFETY: the text is copied and freed by `text`.
        let folder = unsafe { text(SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?) }? + "\\";
        let start = path.get(..folder.len())?;
        start
            .eq_ignore_ascii_case(&folder)
            .then(|| format!("{{{id:?}}}\\{}", &path[folder.len()..]))
    })
}

fn files(id: &str) -> Vec<Jump> {
    // SAFETY: the texts live for the whole call; what Windows returns frees itself.
    let found = || unsafe {
        let lists: IApplicationDocumentLists =
            CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_ALL)?;
        lists.SetAppID(&windows::core::HSTRING::from(id))?;
        let all: IObjectArray = lists.GetList(ADLT_RECENT, MOST as u32)?;
        let mut found = Vec::new();
        for at in 0..all.GetCount()? {
            let (name, path) = if let Ok(item) = all.GetAt::<IShellItem>(at) {
                let get = |how| item.GetDisplayName(how).ok().and_then(|t| text(t));
                (get(SIGDN_NORMALDISPLAY), get(SIGDN_FILESYSPATH))
            } else if let Ok(link) = all.GetAt::<IShellLinkW>(at) {
                let path = target(&link);
                (path.as_deref().map(last), path)
            } else {
                continue;
            };
            if let (Some(name), Some(path)) = (name, path) {
                found.push(Jump {
                    name,
                    path,
                    file: true,
                    group: String::new(),
                });
            }
        }
        windows::core::Result::Ok(found)
    };
    found().unwrap_or_default()
}

fn last(path: &str) -> String {
    let name = path.trim_end_matches('\\').rsplit('\\').next();
    name.unwrap_or(path).to_owned()
}

pub(crate) fn target(link: &IShellLinkW) -> Option<String> {
    let mut room = [0u16; 1024];
    // SAFETY: the room says how long it is.
    unsafe {
        link.GetPath(&mut room, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
    }
    let long = room.iter().position(|c| *c == 0)?;
    let path = String::from_utf16_lossy(&room[..long]);
    (!path.is_empty()).then(|| crate::run::expand(&path))
}

/// The file is called like the app, in numbers.
fn file_of(id: &str) -> Option<PathBuf> {
    let home = std::env::var_os("APPDATA")?;
    let folder = PathBuf::from(home).join("Microsoft\\Windows\\Recent\\CustomDestinations");
    Some(folder.join(format!("{:x}.customDestinations-ms", hash(id))))
}

fn hash(id: &str) -> u64 {
    let wide = id.to_uppercase();
    let bytes = wide.encode_utf16().flat_map(u16::to_le_bytes);
    bytes.fold(u64::MAX, |crc, byte| {
        (0..8).fold(crc ^ u64::from(byte), |c, _| {
            (c >> 1) ^ if c & 1 == 1 { 0x92C6_4265_D321_39A4 } else { 0 }
        })
    })
}

/// The lists an app made, and what it can do.
fn custom(id: &str) -> Vec<(Jump, IShellLinkW)> {
    let data = file_of(id).and_then(|f| std::fs::read(f).ok());
    data.and_then(|d| parse(&d)).unwrap_or_default()
}

/// Version, how many lists, and for each: its kind, its name, and the links one after the other.
fn parse(data: &[u8]) -> Option<Vec<(Jump, IShellLinkW)>> {
    const LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    let mut found = Vec::new();
    // SAFETY: the memory is copied by Windows; every read says how much it wants.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let stream = SHCreateMemStream(Some(data))?;
        let take = |room: &mut [u8]| {
            let mut got = 0;
            let long = room.len() as u32;
            let done = stream.Read(room.as_mut_ptr().cast(), long, Some(&raw mut got));
            (done.is_ok() && got == long).then_some(())
        };
        let four = || {
            let mut room = [0; 4];
            take(&mut room).map(|()| u32::from_le_bytes(room))
        };
        let (version, lists) = (four()?, four()?);
        if version != 2 || lists > 32 {
            return None;
        }
        four()?;
        for _ in 0..lists {
            let group = match four()? {
                0 => {
                    let mut long = [0; 2];
                    take(&mut long)?;
                    let mut name = vec![0; usize::from(u16::from_le_bytes(long)) * 2];
                    take(&mut name)?;
                    let wide = name.as_chunks::<2>().0.iter();
                    let wide: Vec<u16> = wide.map(|b| u16::from_le_bytes(*b)).collect();
                    crate::settings::said(&String::from_utf16_lossy(&wide))
                }
                1 => {
                    // One of those that Windows keeps by itself.
                    four()?;
                    four()?;
                    continue;
                }
                _ => String::new(),
            };
            let before = found.len();
            for _ in 0..four()? {
                let mut kind = [0; 16];
                take(&mut kind)?;
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).ok()?;
                if kind != bytes_of(&LINK) {
                    return Some(found);
                }
                load(&link, &stream)?;
                if let Some(jump) = described(&link, &group)
                    && found.len() - before < MOST
                {
                    found.push((jump, link));
                }
            }
            // The mark at the end of each list.
            four()?;
        }
    }
    Some(found)
}

fn bytes_of(id: &GUID) -> [u8; 16] {
    let mut all = [0; 16];
    all[..4].copy_from_slice(&id.data1.to_le_bytes());
    all[4..6].copy_from_slice(&id.data2.to_le_bytes());
    all[6..8].copy_from_slice(&id.data3.to_le_bytes());
    all[8..].copy_from_slice(&id.data4);
    all
}

unsafe fn load(link: &IShellLinkW, stream: &IStream) -> Option<()> {
    // SAFETY: the stream is on the first byte of a link, and stays after the last one.
    unsafe {
        let mut at = 0;
        let _ = stream.Seek(0, STREAM_SEEK_CUR, Some(&raw mut at));
        let done = link.cast::<IPersistStream>().ok()?.Load(stream);
        if done.is_err() {
            let _ = stream.Seek(at as i64, STREAM_SEEK_SET, None);
        }
        done.ok()
    }
}

unsafe fn described(link: &IShellLinkW, group: &str) -> Option<Jump> {
    // SAFETY: the texts are copied; the value frees itself.
    unsafe {
        let key: PROPERTYKEY = PKEY_Title;
        let title = link
            .cast::<IPropertyStore>()
            .and_then(|store| store.GetValue(&key))
            .map(|v| v.to_string())
            .unwrap_or_default();
        let path = target(link).unwrap_or_default();
        let name = if title.is_empty() {
            let mut room = [0u16; 512];
            let _ = link.GetDescription(&mut room);
            let long = room.iter().position(|c| *c == 0).unwrap_or(0);
            match String::from_utf16_lossy(&room[..long]) {
                said if said.is_empty() => last(&path),
                said => said,
            }
        } else {
            crate::settings::said(&title)
        };
        (!name.is_empty()).then(|| Jump {
            name,
            path,
            group: group.to_owned(),
            file: false,
        })
    }
}

/// Where a link goes, without looking for it if it moved.
pub(crate) fn follow(file: &std::path::Path) -> Option<String> {
    use windows::Win32::System::Com::{IPersistFile, STGM_READ};
    // SAFETY: the texts live for the whole call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).ok()?;
        let disk: IPersistFile = link.cast().ok()?;
        disk.Load(&windows::core::HSTRING::from(file), STGM_READ)
            .ok()?;
        target(&link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_an_app() {
        assert_eq!(hash("Microsoft.Windows.Explorer"), 0xf01b_4d95_cf55_d32a);
        assert_eq!(bytes_of(&GUID::from_u128(0x0102))[14..], [1, 2]);
    }

    #[test]
    fn files_that_are_not_so_are_left_alone() {
        assert!(parse(&[]).is_none());
        assert!(parse(&[1; 40]).is_none());
        let none = [2u32, 0, 0].map(u32::to_le_bytes).concat();
        assert_eq!(parse(&none).map(|l| l.len()), Some(0));
    }

    #[test]
    fn folders_have_a_number() {
        let windows = std::env::var("WINDIR").unwrap_or_default();
        let its = placed(&format!("{windows}\\System32\\notepad.exe"));
        let wanted = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\notepad.exe";
        assert_eq!(its.as_deref(), Some(wanted));
        assert_eq!(placed("D:\\x.exe"), None);
    }
}
