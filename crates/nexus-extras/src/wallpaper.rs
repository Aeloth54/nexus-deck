//! Windows wallpaper: shows the one in use and moves to the next in the folder.

use crate::Images;
use nexus_text::tr;
use std::cmp::Ordering;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::HSTRING;

const SIDE: u32 = 480;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wallpaper {
    /// How many pictures are in the folder.
    pub total: usize,
    /// From 1; 0 if the wallpaper in use doesn't come from here.
    pub index: usize,
    /// The wallpaper in use, even if it comes from somewhere else.
    pub image: Option<String>,
    file: Option<PathBuf>,
}

pub fn state(folder: &Path, old: Option<&Wallpaper>, images: &Images) -> Wallpaper {
    let files = list(folder);
    let file = current();
    let at = position(&files, file.as_deref());
    let image = match old {
        Some(old) if old.file == file => old.image.clone(),
        _ => file
            .as_ref()
            .and_then(|f| images.put(&image::open(f).ok()?, SIDE)),
    };
    Wallpaper {
        total: files.len(),
        index: at.map_or(0, |i| i + 1),
        image,
        file,
    }
}

pub fn next(folder: &Path) -> std::io::Result<()> {
    let files = list(folder);
    let at = position(&files, current().as_deref());
    let next = at.map_or(0, |i| (i + 1) % files.len());
    let file = files
        .get(next)
        .ok_or_else(|| Error::new(ErrorKind::NotFound, tr!("empty folder")))?;
    set(file)
}

/// The pictures in the folder, to choose from: name and thumbnail.
pub fn gallery(folder: &Path, known: &mut Known, images: &Images) -> Vec<(String, String)> {
    const SHOWN: usize = 60;
    let files: Vec<PathBuf> = list(folder).into_iter().take(SHOWN).collect();
    prepare(&files, known, images);
    let shown = files.iter().filter_map(|f| {
        Some((
            f.file_name()?.to_string_lossy().into_owned(),
            known.get(f)?.1.clone(),
        ))
    });
    shown.collect()
}

/// Makes the missing thumbnails.
pub fn prepare(files: &[PathBuf], known: &mut Known, images: &Images) {
    const THREADS: usize = 4;
    let date = |f: &PathBuf| f.metadata().and_then(|m| m.modified()).ok();
    let missing: Vec<&PathBuf> = files
        .iter()
        .filter(|f| {
            !known
                .get(*f)
                .is_some_and(|(d, id)| *d == date(f) && images.get(id).is_some())
        })
        .collect();
    // Opening a 4K photo takes tens of milliseconds: it's done in parallel and only once.
    let part = missing.len().div_ceil(THREADS).max(1);
    let made: Vec<_> = std::thread::scope(|scope| {
        let work = missing.chunks(part).map(|files| {
            scope.spawn(move || {
                let one =
                    |f: &&PathBuf| Some(((*f).clone(), images.put(&image::open(f).ok()?, 240)?));
                files.iter().filter_map(one).collect::<Vec<_>>()
            })
        });
        let work: Vec<_> = work.collect();
        work.into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    for (file, id) in made {
        let date = date(&file);
        known.insert(file, (date, id));
    }
}

pub type Known = std::collections::HashMap<PathBuf, (Option<std::time::SystemTime>, String)>;

/// Only a picture that is really in the folder.
pub fn choose(folder: &Path, name: &str) -> std::io::Result<()> {
    let file = list(folder)
        .into_iter()
        .find(|f| f.file_name().is_some_and(|n| n == name));
    set(&file.ok_or_else(|| Error::new(ErrorKind::NotFound, tr!("image not found")))?)
}

fn position(files: &[PathBuf], current: Option<&Path>) -> Option<usize> {
    let key = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let current = key(current?);
    files.iter().position(|f| key(f) == current)
}

/// The pictures of a folder, in File Explorer's order.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            let extension = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_lowercase();
            ["jpg", "jpeg", "png", "bmp"].contains(&extension.as_str())
        })
        .collect();
    files.sort_by(|a, b| natural(&a.to_string_lossy(), &b.to_string_lossy()));
    files
}

/// Like File Explorer: "img2" comes before "img10".
fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut a, mut b) = (a.as_str(), b.as_str());
    loop {
        let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (x, y) = (digits(a), digits(b));
        let order = if x > 0 && y > 0 {
            let (m, n) = (
                a[..x].trim_start_matches('0'),
                b[..y].trim_start_matches('0'),
            );
            (a, b) = (&a[x..], &b[y..]);
            m.len().cmp(&n.len()).then_with(|| m.cmp(n))
        } else {
            let (mut p, mut q) = (a.chars(), b.chars());
            let order = match (p.next(), q.next()) {
                (None, None) => return Ordering::Equal,
                (m, n) => m.cmp(&n),
            };
            (a, b) = (p.as_str(), q.as_str());
            order
        };
        if order.is_ne() {
            return order;
        }
    }
}

/// The picture Windows says it shows.
pub fn current() -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    // SAFETY: the size passed is that of the buffer, in characters.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buffer.len() as u32,
            Some(buffer.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    let length = buffer.iter().position(|c| *c == 0)?;
    (length > 0).then(|| String::from_utf16_lossy(&buffer[..length]).into())
}

fn set(file: &Path) -> std::io::Result<()> {
    let file = HSTRING::from(file);
    // SAFETY: Windows reads the string and doesn't modify it; it lives for the whole call.
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(file.as_ptr().cast_mut().cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(Error::other)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_order_is_that_of_file_explorer() {
        let mut names = [
            "img10.png",
            "Img2.png",
            "alba.jpg",
            "img2b.png",
            "img002.png",
        ];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(
            names,
            [
                "alba.jpg",
                "Img2.png",
                "img002.png",
                "img2b.png",
                "img10.png"
            ]
        );
    }

    #[test]
    fn the_wallpaper_in_use_is_found_despite_different_case() {
        let files = [
            PathBuf::from("C:\\Foto\\a.jpg"),
            PathBuf::from("C:\\Foto\\B.jpg"),
        ];
        assert_eq!(position(&files, Some(Path::new("c:/foto/b.JPG"))), Some(1));
        assert_eq!(position(&files, Some(Path::new("C:\\Altro\\a.jpg"))), None);
    }

    /// Sets the wallpaper that is already there.
    #[test]
    #[ignore = "uses the PC's real wallpaper"]
    fn the_wallpaper_can_be_set() {
        let before = current().unwrap();
        set(&before).unwrap();
        assert_eq!(current().unwrap(), before);
    }
}
