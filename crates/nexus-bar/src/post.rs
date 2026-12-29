//! What a phone gives to this PC and takes from it: the folder, the notice of Windows, what is on
//! the clipboard and the entry in "Send to" of Explorer.

use crate::clips::{Open, picture, said};
use std::path::{Path, PathBuf};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{
    DragQueryFileW, FOLDERID_Downloads, FOLDERID_SendTo, HDROP, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};

/// As the installer calls it (`tauri.conf.json`): Windows shows notices only of apps it knows.
const APP: &str = "it.nexus.deck";

pub enum Copied {
    Text(String),
    Files(Vec<PathBuf>),
    /// As PNG.
    Picture(Vec<u8>),
}

fn known(folder: &GUID) -> Option<PathBuf> {
    // SAFETY: the text belongs to us and is freed after being copied.
    unsafe {
        let text = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        path.map(PathBuf::from)
    }
}

/// Where what comes from a phone goes.
pub fn folder() -> Option<PathBuf> {
    Some(known(&FOLDERID_Downloads)?.join("Nexus"))
}

/// Windows treats it with the same care as what comes from the Internet.
pub fn mark(file: &Path) {
    let mut stream = file.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    // Disks without this kind of note exist: the file is good all the same.
    if let Err(e) = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n") {
        tracing::debug!("file not marked: {e}");
    }
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// The address of a folder, as a browser would write it.
fn address(folder: &Path) -> String {
    let mut out = String::from("file:///");
    for byte in folder.to_string_lossy().replace('\\', "/").bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' => {
                out.push(byte as char);
            }
            byte => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A notice of Windows, that also goes among the others. With `open`, a click opens that folder.
pub fn tell(title: &str, text: &str, open: Option<&Path>) {
    let click = open.map(|f| {
        let to = plain(&address(f));
        format!(" activationType=\"protocol\" launch=\"{to}\"")
    });
    let xml = format!(
        "<toast{}><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        click.unwrap_or_default(),
        plain(title),
        plain(text)
    );
    let show = || {
        // SAFETY: on a thread of ours; the second time it changes nothing.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let page = XmlDocument::new()?;
        page.LoadXml(&HSTRING::from(xml))?;
        let notice = ToastNotification::CreateToastNotification(&page)?;
        // Ten photos in a row leave one notice, not ten; a text doesn't take their place.
        let kind: String = title.chars().take(60).collect();
        notice.SetTag(&HSTRING::from(kind))?;
        let teller = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?;
        teller.Show(&notice)
    };
    std::thread::scope(|s| {
        if let Ok(Err(e)) = s.spawn(show).join() {
            tracing::warn!("notice not shown: {e}");
        }
    });
}

/// What was copied last, if it can be sent.
pub fn copied() -> Option<Copied> {
    let open = Open::new(None)?;
    if let Some(files) = files(&open) {
        return Some(Copied::Files(files));
    }
    let text = open.get(u32::from(CF_UNICODETEXT.0)).map(|b| said(&b));
    if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
        return Some(Copied::Text(text));
    }
    picture(open).map(Copied::Picture)
}

fn files(open: &Open) -> Option<Vec<PathBuf>> {
    let bytes = open.get(u32::from(CF_HDROP.0))?;
    // Aligned as the structure at its beginning wants.
    let mut whole = vec![0u64; bytes.len().div_ceil(8)];
    for (to, from) in whole.iter_mut().zip(bytes.chunks(8)) {
        let mut eight = [0; 8];
        eight[..from.len()].copy_from_slice(from);
        *to = u64::from_ne_bytes(eight);
    }
    let list = HDROP(whole.as_ptr() as *mut _);
    // SAFETY: `whole` is a copy of what Windows had there, and stays until the end.
    let all = unsafe {
        let count = DragQueryFileW(list, u32::MAX, None);
        (0..count).map(|i| {
            let mut name = vec![0u16; DragQueryFileW(list, i, None) as usize + 1];
            let long = DragQueryFileW(list, i, Some(&mut name)) as usize;
            PathBuf::from(String::from_utf16_lossy(&name[..long]))
        })
    };
    let all: Vec<_> = all.collect();
    (!all.is_empty()).then_some(all)
}

/// Its name in "Send to", in any language it may have been made in.
const NAMES: [&str; 2] = ["Phone (Nexus).lnk", "Telefono (Nexus).lnk"];

/// Puts the phone in "Send to" of Explorer, or takes it away.
pub fn send_to(on: bool) {
    let Some(folder) = known(&FOLDERID_SendTo) else {
        return;
    };
    let mine = NAMES[usize::from(nexus_text::language() == "it")];
    for name in NAMES.into_iter().filter(|n| !on || *n != mine) {
        let _ = std::fs::remove_file(folder.join(name));
    }
    if !on {
        return;
    }
    let make = || {
        let exe = std::env::current_exe().map_err(|_| windows::core::Error::from_thread())?;
        // SAFETY: all on this thread, that ends right after.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetArguments(&HSTRING::from("send"))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(folder.join(mine).as_os_str()), true)
        }
    };
    std::thread::scope(|s| {
        if let Ok(Err(e)) = s.spawn(make).join() {
            tracing::warn!("\"Send to\" not changed: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_can_t_change_the_notice() {
        assert_eq!(plain("a\n<b> & \"c\""), "a&lt;b&gt; &amp; &quot;c&quot;");
        assert_eq!(
            address(Path::new("C:\\Users\\Zoë\\My #1")),
            "file:///C:/Users/Zo%C3%AB/My%20%231"
        );
    }
}
