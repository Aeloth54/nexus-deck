//! Programs to put on a button: Start menu and Steam games, with their icon.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, ReleaseDC,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
    STGM_READ,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SIIGBF_ICONONLY, ShellLink,
};
use windows::core::{HSTRING, Interface};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Program {
    pub name: String,
    /// What to open.
    pub path: PathBuf,
    /// The executable, lowercase: needed to know whether it's running.
    pub exe: String,
}

/// The Start menu shortcuts that lead to a program. It blocks.
pub fn programs() -> Vec<Program> {
    com();
    let mut found = Vec::new();
    for root in ["ProgramData", "APPDATA"] {
        let Some(root) = std::env::var_os(root) else {
            continue;
        };
        walk(
            &PathBuf::from(root).join("Microsoft\\Windows\\Start Menu\\Programs"),
            0,
            &mut found,
        );
    }
    found.sort_by_key(|p| p.name.to_lowercase());
    // The same program may be in both menus, also under another name.
    let mut seen = std::collections::HashSet::new();
    found.retain(|p| {
        seen.insert(p.path.to_string_lossy().to_lowercase())
            && seen.insert(format!("{}\n{}", p.name.to_lowercase(), p.exe))
    });
    found
}

fn com() {
    // SAFETY: no pointers. If the thread is already set up another way that's fine too.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

fn walk(folder: &Path, depth: usize, found: &mut Vec<Program>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 4 {
                walk(&path, depth + 1, found);
            }
            continue;
        }
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            continue;
        }
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let low = name.to_lowercase();
        if ["uninstall", "disinstalla", "readme", "leggimi"]
            .iter()
            .any(|w| low.contains(w))
        {
            continue;
        }
        let Some((target, special)) = target(&path) else {
            continue;
        };
        if !target
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            || !target.is_file()
        {
            continue;
        }
        let exe = target
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        // With arguments or its own start folder the shortcut itself is opened, so as not to lose
        // them.
        found.push(Program {
            name,
            exe,
            path: if special { path } else { target },
        });
    }
}

/// Where a shortcut leads, and whether it has arguments or starts from another folder.
fn target(link: &Path) -> Option<(PathBuf, bool)> {
    let mut path = [0u16; 1024];
    let mut arguments = [0u16; 1024];
    let mut start = [0u16; 1024];
    // SAFETY: the buffers live for the whole call and Windows knows their length.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        shell
            .cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(link), STGM_READ)
            .ok()?;
        shell.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let _ = shell.GetArguments(&mut arguments);
        let _ = shell.GetWorkingDirectory(&mut start);
    }
    let text = |b: &[u16]| {
        let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
        String::from_utf16_lossy(&b[..end])
    };
    let (path, start) = (PathBuf::from(text(&path)), text(&start).to_lowercase());
    let own = path.parent()?.to_string_lossy().to_lowercase();
    let elsewhere = !start.is_empty() && start.trim_end_matches('\\') != own;
    Some((path, arguments[0] != 0 || elsewhere))
}

/// A file's icon: width, height and RGBA pixels. It blocks.
pub fn icon(file: &Path) -> Option<(u32, u32, Vec<u8>)> {
    com();
    let file = file.to_string_lossy();
    // Windows doesn't accept forward slashes here, except in the names of its own list of apps.
    let file = HSTRING::from(if file.starts_with("shell:") {
        file.into_owned()
    } else {
        file.replace('/', "\\")
    });
    const SIDE: i32 = 128;
    // SAFETY: the bitmap is ours and freed here; `points` has exactly the bytes asked for.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&file, None).ok()?;
        let bitmap = item
            .GetImage(SIZE { cx: SIDE, cy: SIDE }, SIIGBF_ICONONLY)
            .ok()?;
        let mut shape = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        GetObjectW(bitmap.into(), size, Some((&raw mut shape).cast::<c_void>()));
        let (w, h) = (shape.bmWidth.clamp(0, 512), shape.bmHeight.clamp(0, 512));
        let mut points = vec![0u8; (w * h * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative: from the top row.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let screen = GetDC(None);
        let data = Some(points.as_mut_ptr().cast());
        let lines = GetDIBits(screen, bitmap, 0, h as u32, data, &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        let _ = DeleteObject(bitmap.into());
        if lines != h || h == 0 {
            return None;
        }
        // Windows gives BGR already multiplied by the transparency.
        let clear = points.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
        for p in points.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            let a = u32::from(p[3]);
            if clear {
                p[3] = 255;
            } else {
                for c in &mut p[..3] {
                    let full = (u32::from(*c) * 255).checked_div(a);
                    *c = full.unwrap_or(0).min(255) as u8;
                }
            }
        }
        Some((w as u32, h as u32, points))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_a_name_and_an_icon() {
        for p in programs() {
            assert!(!p.name.is_empty() && p.exe.ends_with(".exe"));
        }
        let explorer = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
        let (w, h, points) = icon(&explorer).unwrap();
        assert_eq!(points.len(), (w * h * 4) as usize);
        assert!(
            points.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
            "not fully transparent"
        );
    }
}
