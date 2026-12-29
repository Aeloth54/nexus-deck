//! The menu that Windows itself has for a file or an app: with what other programs add to it. It lives in
//! a program of its own, that ends with the menu: what those programs load there, or break, stays out
//! of the bar.

use crate::menu::{Item, plain};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Ole::{OleFlushClipboard, OleInitialize};
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, CMF_CANRENAME, CMF_DEFAULTONLY, CMF_EXTENDEDVERBS, CMF_NORMAL,
    CMIC_MASK_PTINVOKE, CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, FOF_ALLOWUNDO, FileOperation,
    GCS_VERBW, IContextMenu, IContextMenu2, IContextMenu3, IFileOperation, IShellItem,
    SHCreateItemFromParsingName,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCSTR, PSTR, PWSTR, w};

/// The argument that makes this program the menu.
pub const ARGUMENT: &str = "shell-menu";
const DEEPEST: usize = 2;

struct Open {
    child: Child,
    ask: ChildStdin,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

/// The menu of a file, a folder or an app. `more`: also what Windows shows only with Shift. It blocks.
pub fn ask(path: &str, more: bool) -> Option<Vec<Item>> {
    close();
    let mut child = Command::new(std::env::current_exe().ok()?)
        .args([ARGUMENT, path, if more { "more" } else { "" }])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .inspect_err(|e| tracing::warn!("no menu of Windows: {e}"))
        .ok()?;
    let (ask, answer) = (child.stdin.take()?, child.stdout.take()?);
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(answer).read_line(&mut line);
        let _ = tell.send(line);
    });
    // Something on a disk of the network can take forever.
    let line = told.recv_timeout(Duration::from_secs(6));
    let items = line.ok().and_then(|l| serde_json::from_str(&l).ok());
    if items.is_none() {
        let _ = child.kill();
        tracing::warn!("no menu of Windows for this one");
        return None;
    }
    *OPEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Open { child, ask });
    items
}

/// What was chosen in the last menu: its place, from the outside in.
pub fn choose(path: &[usize]) -> bool {
    let Some(mut open) = OPEN.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return false;
    };
    // SAFETY: a number. What it opens can come to the front.
    let _ = unsafe { AllowSetForegroundWindow(open.child.id()) };
    let done = serde_json::to_string(path)
        .is_ok_and(|text| writeln!(open.ask, "{text}").is_ok() && open.ask.flush().is_ok());
    // It ends by itself, once nothing of its own is open.
    std::thread::spawn(move || open.child.wait());
    done
}

/// Nothing was chosen.
pub fn close() {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(mut open) = open {
        drop(open.ask);
        std::thread::spawn(move || {
            let _ = open.child.wait();
        });
    }
}

/// Gives another name to a file or folder, as Explorer does: it can be undone there. It blocks.
pub fn rename(path: &str, name: &str) -> bool {
    if name.trim().is_empty() || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return false;
    }
    let work = || -> windows::core::Result<()> {
        // SAFETY: the texts live for the whole call.
        unsafe {
            let _ = OleInitialize(None);
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let work: IFileOperation = windows::Win32::System::Com::CoCreateInstance(
                &FileOperation,
                None,
                windows::Win32::System::Com::CLSCTX_ALL,
            )?;
            work.SetOperationFlags(FOF_ALLOWUNDO)?;
            work.RenameItem(&item, &HSTRING::from(name.trim()), None)?;
            work.PerformOperations()
        }
    };
    work()
        .inspect_err(|e| tracing::warn!("not renamed: {e}"))
        .is_ok()
}

/// The program with the menu: it writes it, waits for what is chosen, and does it.
pub fn run(args: &[String]) {
    let Some(path) = args.first() else { return };
    let more = args.get(1).is_some_and(|a| a == "more");
    // SAFETY: this thread does nothing else, and reads its messages until the end.
    unsafe {
        let _ = OleInitialize(None);
        let Ok((menu, real)) = make(path, more) else {
            return;
        };
        let entries = read(&menu, real, 0);
        let items: Vec<&Item> = entries.iter().map(|e| &e.item).collect();
        let Ok(text) = serde_json::to_string(&items) else {
            return;
        };
        println!("{text}");
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = std::io::stdin().lock().read_line(&mut line);
            let _ = tell.send(line);
        });
        let line = loop {
            pump();
            match told.recv_timeout(Duration::from_millis(15)) {
                Ok(line) => break line,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        };
        let chosen: Vec<usize> = serde_json::from_str(&line).unwrap_or_default();
        if let Some(id) = find(&entries, &chosen) {
            invoke(&menu, id);
            stay();
            // What was copied must stay after this program.
            let _ = OleFlushClipboard();
        }
        let _ = DestroyMenu(real);
    }
}

/// Does what a double click does, and waits for the windows it opens in this program.
pub(crate) fn start(item: &IShellItem) -> bool {
    // SAFETY: the menu is of this program, and this thread reads its messages.
    unsafe {
        let Ok(menu) = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else {
            return false;
        };
        let Ok(real) = CreatePopupMenu() else {
            return false;
        };
        let read = menu.QueryContextMenu(real, 0, 1, 0x7fff, CMF_DEFAULTONLY);
        let first = match GetMenuDefaultItem(real, 0, GMDI_USEDISABLED) {
            u32::MAX => GetMenuItemID(real, 0),
            id => id,
        };
        let good = read.is_ok() && first != u32::MAX;
        if good {
            invoke(&menu, first);
            stay();
        }
        let _ = DestroyMenu(real);
        good
    }
}

/// Until nothing of this program can be seen, and a little more.
unsafe fn stay() {
    let mut last = Instant::now();
    while last.elapsed() < Duration::from_secs(5) {
        // SAFETY: this thread owns its messages.
        unsafe { pump() };
        if busy() {
            last = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

struct Entry {
    item: Item,
    id: u32,
    inside: Vec<Entry>,
}

fn find(entries: &[Entry], path: &[usize]) -> Option<u32> {
    let (at, rest) = path.split_first()?;
    let entry = entries.get(*at)?;
    if rest.is_empty() {
        let good = !entry.item.off && !entry.item.line && entry.inside.is_empty();
        good.then_some(entry.id)
    } else {
        find(&entry.inside, rest)
    }
}

unsafe fn make(path: &str, more: bool) -> windows::core::Result<(IContextMenu, HMENU)> {
    // SAFETY: the texts live for the whole call; what Windows returns frees itself.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
        let real = CreatePopupMenu()?;
        let mut how = CMF_NORMAL | CMF_CANRENAME;
        if more {
            how |= CMF_EXTENDEDVERBS;
        }
        menu.QueryContextMenu(real, 0, 1, 0x7fff, how).ok()?;
        Ok((menu, real))
    }
}

unsafe fn read(menu: &IContextMenu, real: HMENU, deep: usize) -> Vec<Entry> {
    // SAFETY: the menu is of this program, and every structure declares its size.
    unsafe {
        let mut all: Vec<Entry> = Vec::new();
        for at in 0..GetMenuItemCount(Some(real)).max(0) as u32 {
            let mut text = [0u16; 512];
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING | MIIM_ID,
                dwTypeData: PWSTR(text.as_mut_ptr()),
                cch: text.len() as u32 - 1,
                ..Default::default()
            };
            if GetMenuItemInfoW(real, at, true, &mut info).is_err() {
                continue;
            }
            if info.fType.contains(MFT_SEPARATOR) {
                // Never two in a row, nor at the beginning.
                if all.last().is_some_and(|e| !e.item.line) {
                    all.push(Entry {
                        item: Item {
                            line: true,
                            ..Item::default()
                        },
                        id: 0,
                        inside: Vec::new(),
                    });
                }
                continue;
            }
            let long = text.iter().position(|c| *c == 0).unwrap_or(0);
            let said = String::from_utf16_lossy(&text[..long]);
            let (name, keys) = said.split_once('\t').unwrap_or((&said, ""));
            let name = plain(name);
            if name.is_empty() {
                continue;
            }
            let inside = if info.hSubMenu.is_invalid() {
                Vec::new()
            } else if deep < DEEPEST {
                // Many are filled only when they open.
                let (wide, long) = (WPARAM(info.hSubMenu.0 as usize), LPARAM(at as isize));
                if let Ok(menu) = menu.cast::<IContextMenu3>() {
                    let _ = menu.HandleMenuMsg2(WM_INITMENUPOPUP, wide, long, None);
                } else if let Ok(menu) = menu.cast::<IContextMenu2>() {
                    let _ = menu.HandleMenuMsg(WM_INITMENUPOPUP, wide, long);
                }
                pump();
                read(menu, info.hSubMenu, deep + 1)
            } else {
                Vec::new()
            };
            if !info.hSubMenu.is_invalid() && inside.is_empty() {
                continue;
            }
            all.push(Entry {
                item: Item {
                    name,
                    keys: keys.trim().to_owned(),
                    line: false,
                    main: false,
                    on: info.fState.contains(MFS_CHECKED),
                    off: info.fState.0 & MFS_DISABLED.0 != 0,
                    items: inside.iter().map(|e| e.item.clone()).collect(),
                    verb: if inside.is_empty() {
                        verb(menu, info.wID)
                    } else {
                        String::new()
                    },
                },
                id: info.wID,
                inside,
            });
        }
        while all.last().is_some_and(|e| e.item.line) {
            all.pop();
        }
        all
    }
}

/// What the program calls it, whatever the language.
unsafe fn verb(menu: &IContextMenu, id: u32) -> String {
    let mut room = [0u16; 128];
    if !(1..=0x7fff).contains(&id) {
        return String::new();
    }
    // SAFETY: the room is that long, less the end.
    let done = unsafe {
        let to = PSTR(room.as_mut_ptr().cast());
        menu.GetCommandString(id as usize - 1, GCS_VERBW, None, to, room.len() as u32 - 1)
    };
    let long = room.iter().position(|c| *c == 0).unwrap_or(0);
    if done.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&room[..long]).to_lowercase()
}

unsafe fn invoke(menu: &IContextMenu, id: u32) {
    let mut at = POINT::default();
    // SAFETY: the structures live for the whole call and declare their size; the window is of this
    // thread, that reads its messages.
    unsafe {
        let _ = GetCursorPos(&mut at);
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            at.x,
            at.y,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .unwrap_or(HWND::default());
        let _ = SetForegroundWindow(owner);
        let what = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: CMIC_MASK_PTINVOKE,
            hwnd: owner,
            // A small number instead of a text: which one it is.
            lpVerb: PCSTR(id.saturating_sub(1) as usize as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: at,
            ..Default::default()
        };
        let _ = menu.InvokeCommand((&raw const what).cast::<CMINVOKECOMMANDINFO>());
    }
}

unsafe fn pump() {
    let mut message = MSG::default();
    // SAFETY: `message` lives for the whole loop.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Whether something of this program can be seen, such as the properties of a file.
fn busy() -> bool {
    let me = std::process::id();
    crate::tasks::windows_now().into_iter().any(|w| {
        // SAFETY: Windows also accepts windows already closed.
        crate::tasks::pid_of(w) == me && unsafe { IsWindowVisible(w) }.as_bool()
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_its_menu() {
        // SAFETY: as in `run`, but nothing is chosen.
        unsafe {
            let _ = OleInitialize(None);
            let (menu, real) = make("C:\\Windows", false).unwrap();
            let entries = read(&menu, real, 0);
            let with = |verb: &str| entries.iter().position(|e| e.item.verb == verb).unwrap();
            let at = with("properties");
            assert!(find(&entries, &[at]).is_some());
            assert!(with("copy") < at);
            assert_eq!(find(&entries, &[999]), None);
            assert!(!entries[0].item.line);
            DestroyMenu(real).unwrap();
        }
    }

    #[test]
    fn a_name_is_a_name() {
        for name in ["", " ", "a\\b", "c:d", "e?"] {
            assert!(!rename("C:\\not there", name));
        }
        assert!(!rename("C:\\not there\\at all", "good"));
    }
}
