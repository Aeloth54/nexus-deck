//! What an app opens when its icon next to the clock is clicked. The bar shows a menu its own way: it's
//! read and closed right away, and what is chosen is then chosen in the real one, opened again.
//! Those that an app draws by itself can't be read: they stay as they are.

use crate::tasks::{class_of, is_task, pid_of, windows_now};
use crate::tray::Touch;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_MOUSE, SendInput, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PWSTR};

#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct Item {
    pub name: String,
    /// Its shortcut.
    pub keys: String,
    pub line: bool,
    pub main: bool,
    pub on: bool,
    pub off: bool,
    pub items: Vec<Item>,
    /// What a program calls it, whatever the language. Only in the menus of Windows.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub verb: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Answer {
    /// Nothing if the app showed its own.
    pub items: Option<Vec<Item>>,
    /// Whether the user is still on the bar.
    pub stay: bool,
}

/// The class of every ordinary menu.
const MENU: &str = "#32768";
const GET_MENU: u32 = 0x01E1;
const SELECT_ITEM: u32 = 0x01E5;
/// How long an app may take to open it.
const SOON: Duration = Duration::from_millis(1500);
const DEEPEST: usize = 6;

/// Only the last one asked for counts.
static TURN: AtomicU32 = AtomicU32::new(0);

/// Clicks on the icon. If the app shows something of its own, it comes back once that is closed.
pub fn ask(id: u32, touch: Touch, bar: isize) -> Answer {
    let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
    let before = seen();
    let Some(app) = crate::tray::press(id, touch) else {
        return Answer::default();
    };
    let app = pid_of(HWND(app as _));
    let start = Instant::now();
    let mut theirs: Option<Instant> = None;
    while start.elapsed() < SOON && TURN.load(Ordering::Relaxed) == turn {
        if let Some(menu) = ordinary(app, &[]) {
            let Some(items) = content(menu).and_then(|m| read(m, Some(menu), 0)) else {
                break;
            };
            hide(menu);
            close(menu);
            come_back(bar);
            return Answer {
                items: Some(items),
                stay: true,
            };
        }
        // A window came to the front: the user goes there.
        // SAFETY: no arguments.
        if is_task(unsafe { GetForegroundWindow() }) {
            return Answer::default();
        }
        // An ordinary one may still come, after something else of the app.
        if theirs.is_some_and(|t| t.elapsed() > Duration::from_millis(80)) {
            break;
        }
        if theirs.is_none() && !fresh(&before).is_empty() {
            theirs = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    Answer {
        items: None,
        stay: wait(turn, app, &before, bar),
    }
}

/// The keyboard to the bar. Windows only gives it to whoever had the last touch, and that was the
/// app: a movement of the mouse of nothing at all is enough.
pub fn come_back(bar: isize) {
    touch();
    // SAFETY: no pointers.
    let _ = unsafe { SetForegroundWindow(HWND(bar as _)) };
}

/// Makes this program the one with the last touch.
pub fn touch() {
    let touch = INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    };
    // SAFETY: the structure declares its size.
    unsafe { SendInput(&[touch], size_of::<INPUT>() as i32) };
}

/// Until the menu of the app is closed. Then the keyboard comes back to the bar, unless the user
/// went somewhere else.
fn wait(turn: u32, app: u32, before: &[isize], bar: isize) -> bool {
    let mut owners = vec![app, std::process::id()];
    loop {
        if TURN.load(Ordering::Relaxed) != turn {
            return true;
        }
        let there = fresh(before);
        owners.extend(there.iter().map(|w| pid_of(*w)));
        owners.sort_unstable();
        owners.dedup();
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        let gone = !front.is_invalid() && (is_task(front) || !owners.contains(&pid_of(front)));
        if gone {
            return false;
        }
        if there.is_empty() {
            if pid_of(front) != std::process::id() {
                come_back(bar);
            }
            return true;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Chooses in the menu of the app: the places and the names of the item and of those above it.
/// `false` if it's no longer there.
pub fn choose(id: u32, touch: Touch, path: &[(usize, String)]) -> bool {
    TURN.fetch_add(1, Ordering::Relaxed);
    let Some(app) = crate::tray::press(id, touch) else {
        return false;
    };
    let app = pid_of(HWND(app as _));
    let mut opened: Vec<isize> = Vec::new();
    for (at, name) in path {
        let start = Instant::now();
        let menu = loop {
            if let Some(menu) = ordinary(app, &opened) {
                break menu;
            }
            if start.elapsed() > SOON {
                return undo(&opened);
            }
            std::thread::sleep(Duration::from_millis(3));
        };
        hide(menu);
        opened.push(menu.0 as isize);
        let items = content(menu).and_then(|m| read(m, Some(menu), 0));
        let Some(at) = items.and_then(|items| place(&items, *at, name)) else {
            return undo(&opened);
        };
        send(menu, SELECT_ITEM, at);
        press(menu, VK_RETURN.0);
    }
    true
}

/// Closes what was opened in vain.
fn undo(opened: &[isize]) -> bool {
    for menu in opened.iter().rev() {
        close(HWND(*menu as _));
    }
    false
}

/// Where the item is now: some menus change every time.
fn place(items: &[Item], at: usize, name: &str) -> Option<usize> {
    let is = |i: &Item| i.name == name && !i.line && !i.off;
    if items.get(at).is_some_and(is) {
        return Some(at);
    }
    items.iter().position(is)
}

/// The windows there are, those of the bar apart.
fn seen() -> Vec<isize> {
    let me = std::process::id();
    let shown = windows_now().into_iter().filter(|w| {
        // SAFETY: a window already closed only gives a no.
        unsafe { IsWindowVisible(*w) }.as_bool() && pid_of(*w) != me
    });
    shown.map(|w| w.0 as isize).collect()
}

/// Those that opened since then, without shadows and hints.
fn fresh(before: &[isize]) -> Vec<HWND> {
    let new = seen().into_iter().filter(|w| !before.contains(w));
    new.map(|w| HWND(w as _))
        .filter(|w| {
            let class = class_of(*w);
            let mut r = RECT::default();
            // SAFETY: a pointer valid for the call.
            let _ = unsafe { GetWindowRect(*w, &mut r) };
            let empty = r.right - r.left < 8 || r.bottom - r.top < 8;
            !empty && class != "SysShadow" && !class.starts_with("tooltips_class")
        })
        .collect()
}

/// An ordinary menu open in that app, not one of those already known.
fn ordinary(app: u32, known: &[isize]) -> Option<HWND> {
    windows_now().into_iter().find(|w| {
        // SAFETY: as in `seen`.
        pid_of(*w) == app
            && !known.contains(&(w.0 as isize))
            && unsafe { IsWindowVisible(*w) }.as_bool()
            && class_of(*w) == MENU
    })
}

fn send(menu: HWND, what: u32, wide: usize) -> Option<usize> {
    let mut answer = 0usize;
    // SAFETY: numbers only, and `answer` lives for the whole call.
    let done = unsafe {
        let how = SMTO_ABORTIFHUNG;
        let answer = Some(&raw mut answer);
        SendMessageTimeoutW(menu, what, WPARAM(wide), LPARAM(0), how, 500, answer)
    };
    (done.0 != 0).then_some(answer)
}

fn content(menu: HWND) -> Option<HMENU> {
    let menu = send(menu, GET_MENU, 0)?;
    (menu != 0).then_some(HMENU(menu as _))
}

fn press(menu: HWND, key: u16) {
    // SAFETY: numbers only.
    let _ = unsafe { PostMessageW(Some(menu), WM_KEYDOWN, WPARAM(key.into()), LPARAM(1)) };
}

/// Out of the screens: it works there too.
fn hide(menu: HWND) {
    let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: no pointers.
    let _ = unsafe { SetWindowPos(menu, None, -32000, -32000, 0, 0, how) };
}

fn close(menu: HWND) {
    // SAFETY: a window already closed only gives a no; `info` declares its size.
    let open = || unsafe { IsWindowVisible(menu) }.as_bool();
    let until = |open: &dyn Fn() -> bool| {
        for _ in 0..60 {
            if !open() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    press(menu, VK_ESCAPE.0);
    until(&open);
    if open() {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: as above.
        unsafe {
            let thread = GetWindowThreadProcessId(menu, None);
            if GetGUIThreadInfo(thread, &mut info).is_ok() {
                let owner = Some(info.hwndMenuOwner);
                let _ = PostMessageW(owner, WM_CANCELMODE, WPARAM(0), LPARAM(0));
            }
        }
        until(&open);
    }
}

/// Nothing if some of it can't be read: better the real one than one with holes. `window`: where
/// it's open, for the names of the items that the app draws by itself.
fn read(menu: HMENU, window: Option<HWND>, deep: usize) -> Option<Vec<Item>> {
    // SAFETY: Windows checks the handle.
    let count = unsafe { GetMenuItemCount(Some(menu)) };
    // An empty one is filled only when it opens.
    if count <= 0 || deep > DEEPEST {
        return None;
    }
    let one = |at: u32| {
        let mut text = [0u16; 512];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: text.len() as u32 - 1,
            ..Default::default()
        };
        // SAFETY: the structure declares its size, and `text` the room it has.
        unsafe { GetMenuItemInfoW(menu, at, true, &mut info) }.ok()?;
        if info.fType.contains(MFT_SEPARATOR) {
            return Some(Item {
                line: true,
                ..Item::default()
            });
        }
        let length = text.iter().position(|c| *c == 0).unwrap_or(0);
        let mut said = String::from_utf16_lossy(&text[..length]);
        if said.is_empty() {
            said = drawn(window?, at)?;
        }
        let (name, keys) = said.split_once('\t').unwrap_or((&said, ""));
        let items = if info.hSubMenu.is_invalid() {
            Vec::new()
        } else {
            read(info.hSubMenu, None, deep + 1)?
        };
        Some(Item {
            name: plain(name),
            keys: keys.trim().to_owned(),
            line: false,
            main: info.fState.contains(MFS_DEFAULT),
            on: info.fState.contains(MFS_CHECKED),
            off: info.fState.0 & MFS_DISABLED.0 != 0,
            items,
            verb: String::new(),
        })
    };
    (0..count as u32).map(one).collect()
}

/// The name that an app gives to an item it draws by itself.
fn drawn(menu: HWND, at: u32) -> Option<String> {
    // SAFETY: `object` receives an interface of the type asked for, which frees itself.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut object = std::ptr::null_mut();
        let kind = &IAccessible::IID;
        AccessibleObjectFromWindow(menu, OBJID_CLIENT.0 as u32, kind, &mut object).ok()?;
        let object = IAccessible::from_raw(object);
        let name = object.get_accName(&VARIANT::from(at as i32 + 1)).ok()?;
        let name = String::from_utf16_lossy(&name);
        (!name.trim().is_empty()).then_some(name)
    }
}

/// Without the marks of the keys: `&Open` is Open, and `&&` a real &.
pub(crate) fn plain(name: &str) -> String {
    let mut out = String::new();
    let mut all = name.trim().chars();
    while let Some(c) = all.next() {
        match c {
            '&' => out.extend(all.next()),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use windows::core::w;

    #[test]
    fn a_menu_is_read_with_everything_inside() {
        // SAFETY: menus made and freed here.
        unsafe {
            let (menu, more) = (CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
            AppendMenuW(more, MF_STRING, 5, w!("Deep")).unwrap();
            AppendMenuW(menu, MF_STRING, 1, w!("&Open\tCtrl+O")).unwrap();
            AppendMenuW(menu, MF_SEPARATOR, 0, None).unwrap();
            AppendMenuW(menu, MF_STRING | MF_CHECKED | MF_GRAYED, 2, w!("A && B")).unwrap();
            AppendMenuW(menu, MF_POPUP, more.0 as usize, w!("More")).unwrap();
            SetMenuDefaultItem(menu, 0, 1).unwrap();
            let items = read(menu, None, 0).unwrap();
            assert_eq!((&*items[0].name, &*items[0].keys), ("Open", "Ctrl+O"));
            assert!(items[0].main && !items[0].off && items[1].line);
            assert_eq!(items[2].name, "A & B");
            assert!(items[2].on && items[2].off);
            assert_eq!(items[3].items[0].name, "Deep");
            assert_eq!(place(&items, 1, "Open"), Some(0), "moved");
            assert_eq!(place(&items, 2, "A & B"), None, "disabled");
            // One filled only when it opens can't be shown.
            let empty = CreatePopupMenu().unwrap();
            AppendMenuW(menu, MF_POPUP, empty.0 as usize, w!("Later")).unwrap();
            assert_eq!(read(menu, None, 0), None);
            DestroyMenu(menu).unwrap();
        }
    }
}
