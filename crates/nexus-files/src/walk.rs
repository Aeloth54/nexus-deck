//! Reading what is on a disk, and hearing what changes.

use crate::kind::{MINE, NOISE, fold, of, skipped};
use crate::list::Writer;
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows::core::{HSTRING, PCWSTR};

struct Entry {
    name: String,
    folder: bool,
    /// It leads somewhere else, that is read there.
    link: bool,
}

/// What is in a folder.
fn inside(folder: &str) -> io::Result<Vec<Entry>> {
    let mut found = Vec::new();
    let mut data = WIN32_FIND_DATAW::default();
    let all = HSTRING::from(format!("\\\\?\\{folder}\\*"));
    // SAFETY: `data` lives for the whole reading, and the handle is closed here.
    unsafe {
        let next = FindFirstFileExW(
            &all,
            FindExInfoBasic,
            (&raw mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
        .map_err(io::Error::from)?;
        loop {
            let long = data.cFileName.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&data.cFileName[..long]);
            if name != "." && name != ".." && !name.is_empty() {
                let has = |what: FILE_FLAGS_AND_ATTRIBUTES| data.dwFileAttributes & what.0 != 0;
                // The files kept on a cloud have a mark too, but they are here.
                const JUNCTION: u32 = 0xA000_0003;
                const SYMLINK: u32 = 0xA000_000C;
                found.push(Entry {
                    folder: has(FILE_ATTRIBUTE_DIRECTORY),
                    link: has(FILE_ATTRIBUTE_REPARSE_POINT)
                        && [JUNCTION, SYMLINK].contains(&data.dwReserved0),
                    name,
                });
            }
            if FindNextFileW(next, &mut data).is_err() {
                break;
            }
        }
        let _ = FindClose(next);
    }
    Ok(found)
}

/// Lists a whole disk, such as `C:`. Folders that can't be opened stay empty.
pub fn list(root: &str, dir: &Path, stop: impl Fn() -> bool) -> io::Result<PathBuf> {
    let mut new = Writer::new(dir, root)?;
    let mut first = Some(inside(root)?);
    let mut left = vec![(0, root.to_owned(), MINE)];
    while let Some((number, path, kind)) = left.pop() {
        if stop() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let top = first.is_some();
        for e in first
            .take()
            .map_or_else(|| inside(&path), Ok)
            .unwrap_or_default()
        {
            if !e.folder {
                new.add(&e.name, number, None)?;
                continue;
            }
            let low = fold(&e.name);
            if skipped(&low) {
                continue;
            }
            let kind = of(kind, &low, top);
            let number = new.add(&e.name, number, Some(kind))?;
            if !e.link {
                left.push((number, format!("{path}\\{}", e.name), kind));
            }
        }
    }
    new.finish()
}

/// The kind of the folder that holds this path; nothing if it's not to be listed.
pub fn place(path: &str) -> Option<u8> {
    let low = fold(path);
    let parts: Vec<&str> = low.split('\\').skip(1).collect();
    let (_, folders) = parts.split_last()?;
    let mut kind = MINE;
    for (i, part) in folders.iter().enumerate() {
        if skipped(part) {
            return None;
        }
        kind = of(kind, part, i == 0);
    }
    Some(kind)
}

/// Everything in a folder that has just arrived, up to `most`.
pub fn arrived(path: &str, most: usize) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    let mut left = vec![path.to_owned()];
    while let Some(folder) = left.pop() {
        for e in inside(&folder).unwrap_or_default() {
            if found.len() >= most {
                return found;
            }
            let low = fold(&e.name);
            if e.folder && (skipped(&low) || of(MINE, &low, false) == NOISE) {
                continue;
            }
            let path = format!("{folder}\\{}", e.name);
            if e.folder && !e.link {
                left.push(path.clone());
            }
            found.push((path, e.folder));
        }
    }
    found
}

/// The disks inside the PC, such as `C:`. Those on USB would no longer let themselves be removed.
pub fn disks() -> Vec<String> {
    // SAFETY: no arguments.
    let all = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| all & (1 << i) != 0)
        .map(|i| format!("{}:", char::from(b'A' + i)))
        .filter(|d| {
            let root = HSTRING::from(format!("{d}\\"));
            // SAFETY: a text that lives for the whole call.
            unsafe { GetDriveTypeW(&root) == DRIVE_FIXED && !usb(d) }
        })
        .collect()
}

fn usb(disk: &str) -> bool {
    let name = HSTRING::from(format!("\\\\.\\{disk}"));
    let ask = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut about = STORAGE_DEVICE_DESCRIPTOR::default();
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    // SAFETY: both structures live for the whole call with their size; the handle is closed here.
    // It asks for no access to the disk.
    unsafe {
        let Ok(handle) = CreateFileW(
            &name,
            0,
            share,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        ) else {
            return false;
        };
        let done = DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const ask).cast()),
            size_of_val(&ask) as u32,
            Some((&raw mut about).cast()),
            size_of_val(&about) as u32,
            None,
            None,
        );
        let _ = CloseHandle(handle);
        done.is_ok() && about.BusType == BusTypeUsb
    }
}

/// Tells of every name that appears on the disk, until `heard` returns `false`. `None`: too many
/// at once, and some were lost.
pub fn watch(root: &str, mut heard: impl FnMut(Option<String>) -> bool) {
    let name = HSTRING::from(format!("{root}\\"));
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: the handle is closed at the end.
    let opened = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            share,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    };
    let handle = match opened {
        Ok(handle) => handle,
        Err(e) => return tracing::warn!("changes on {root} not heard: {e}"),
    };
    // In numbers of 32 bits: Windows wants it aligned.
    let mut room = vec![0u32; 16 * 1024];
    while let Some(long) = changes(handle, &mut room) {
        if long == 0 {
            if !heard(None) {
                break;
            }
            continue;
        }
        let mut at = 0;
        let mut on = true;
        while on {
            let next = room[at / 4] as usize;
            let action = room[at / 4 + 1];
            let units = room[at / 4 + 2] as usize / 2;
            let text = &room[at / 4 + 3..];
            if [FILE_ACTION_ADDED.0, FILE_ACTION_RENAMED_NEW_NAME.0].contains(&action) {
                let unit = |i: usize| (text[i / 2] >> (16 * (i % 2))) as u16;
                let name: Vec<u16> = (0..units).map(unit).collect();
                if !heard(Some(format!("{root}\\{}", String::from_utf16_lossy(&name)))) {
                    // SAFETY: ours, and no longer used.
                    let _ = unsafe { CloseHandle(handle) };
                    return;
                }
            }
            at += next;
            on = next != 0;
        }
    }
    // SAFETY: as above.
    let _ = unsafe { CloseHandle(handle) };
}

fn changes(handle: HANDLE, room: &mut [u32]) -> Option<u32> {
    let mut long = 0;
    let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
    // SAFETY: Windows writes at most the size given, before the call ends.
    let done = unsafe {
        let size = size_of_val(room) as u32;
        let room = room.as_mut_ptr().cast();
        ReadDirectoryChangesW(handle, room, size, true, what, Some(&mut long), None, None)
    };
    done.ok().map(|()| long)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::list::List;

    #[test]
    fn a_folder_is_listed_and_watched() {
        let root = std::env::temp_dir().join(format!("nexus-walk-{}", std::process::id()));
        let (disk, out) = (root.join("disk"), root.join("out"));
        std::fs::create_dir_all(disk.join("One").join("node_modules")).unwrap();
        std::fs::write(disk.join("One").join("Hello.txt"), "").unwrap();
        std::fs::write(disk.join("One").join("node_modules").join("hello.js"), "").unwrap();
        let name = disk.to_str().unwrap().to_owned();
        list(&name, &out, || false).unwrap();
        let hits = List::open(&out)
            .unwrap()
            .search(&["hello".into()], 9, || false);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, format!("{name}\\One\\Hello.txt"));
        assert!(list("Q:\\not there", &root.join("no"), || false).is_err());

        let (say, hear) = std::sync::mpsc::channel();
        let watched = name.clone();
        let thread = std::thread::spawn(move || {
            watch(&watched, |path| {
                say.send(path).unwrap();
                false
            });
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(disk.join("New.txt"), "").unwrap();
        assert_eq!(hear.recv().unwrap(), Some(format!("{name}\\New.txt")));
        thread.join().unwrap();
        assert_eq!(arrived(&name, 9).len(), 3, "One, its file and New.txt");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn noise_stays_out() {
        assert_eq!(place("C:\\Users\\me\\a.txt"), Some(MINE));
        assert_eq!(place("C:\\Users\\me\\AppData\\a.txt"), Some(NOISE));
        assert_eq!(place("D:\\x\\node_modules\\a.js"), None);
        assert!(disks().contains(&"C:".to_owned()));
    }
}
