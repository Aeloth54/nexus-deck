//! A window on the desktop: above the wallpaper, below the icons and every other window. There the
//! mouse belongs to the desktop: a click on a part that wants it brings the window up, until the
//! next click elsewhere.

use crate::tasks::{class_of, pid_of};
use std::cell::Cell;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, CombineRgn, CreateRectRgn, DeleteObject, FillRect, GetStockObject, HBRUSH, HDC,
    PtInRect, RGN_OR, ScreenToClient, SetWindowRgn,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::LVM_GETSELECTEDCOUNT;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Shell::{DefSubclassProc, GetWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Lives inside the window, which frees it when it closes.
pub struct Ground {
    window: HWND,
    screen: RECT,
    scale: f64,
    /// In pixels, inside the window.
    shapes: Vec<RECT>,
    /// Inside the desktop, behind this window: the one with the icons.
    icons: Option<HWND>,
    changed: Box<dyn Fn()>,
    /// A click on one of its parts, in points inside the page. The last one: with the right button.
    touched: Box<dyn Fn(f64, f64, bool)>,
}

/// The open ones.
static ALL: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn all() -> Vec<isize> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

impl Ground {
    /// To call on the thread of the window. `changed`: the screens or the desktop are no longer the
    /// same.
    pub fn attach(
        window: isize,
        changed: impl Fn() + 'static,
        touched: impl Fn(f64, f64, bool) + 'static,
    ) -> bool {
        let window = HWND(window as *mut _);
        let ground = Box::into_raw(Box::new(Self {
            window,
            screen: RECT::default(),
            scale: 1.0,
            shapes: Vec::new(),
            icons: None,
            changed: Box::new(changed),
            touched: Box::new(touched),
        }));
        // SAFETY: the window is of this thread; the box is freed only when it's destroyed.
        let done = unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize;
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_APPWINDOW.0 as isize));
            let done = SetWindowSubclass(window, Some(hear), 1, ground as usize).as_bool();
            if !done {
                drop(Box::from_raw(ground));
            }
            done
        };
        if done {
            ALL.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(window.0 as isize);
        }
        done
    }

    /// `screen`: x, y, width and height in pixels.
    pub fn place(window: isize, screen: [i32; 4]) {
        with(window, |ground| {
            let [x, y, w, h] = screen;
            // SAFETY: the box is alive, and what happens in the call reads it again.
            unsafe {
                (*ground).scale = crate::scale(x + w / 2, y + h / 2);
                (*ground).screen = RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    // Not the whole screen, or Windows would take it for a game.
                    bottom: y + h - 2,
                };
            }
            sink(ground);
            mark(ground);
        });
    }

    /// Where the widgets are, in points inside the page.
    pub fn shape(window: isize, shapes: &[[f64; 4]]) {
        with(window, |ground| {
            // SAFETY: as above; the regions are ours, and the last one passes to the window.
            unsafe {
                let scale = (*ground).scale;
                let pixels = |[x, y, w, h]: &[f64; 4]| RECT {
                    left: (x * scale).floor() as i32,
                    top: (y * scale).floor() as i32,
                    right: ((x + w) * scale).ceil() as i32,
                    bottom: ((y + h) * scale).ceil() as i32,
                };
                (*ground).shapes = shapes.iter().map(pixels).collect();
                let region = CreateRectRgn(0, 0, 0, 0);
                for r in &(*ground).shapes {
                    let more = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                    CombineRgn(Some(region), Some(region), Some(more), RGN_OR);
                    let _ = DeleteObject(more.into());
                }
                SetWindowRgn((*ground).window, Some(region), true);
            }
            mark(ground);
        });
    }

    /// Above the icons and with the keyboard, until something else is touched.
    pub fn lift(window: isize) {
        with(window, |ground| {
            // SAFETY: the window is of this thread and the box is alive.
            unsafe {
                if (*ground).icons.take().is_none() {
                    return;
                }
                let (window, r) = ((*ground).window, (*ground).screen);
                let _ = SetParent(window, None);
                restyle(window);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                // Just above the desktop: the other windows stay where they are.
                let place = Some(HWND_BOTTOM);
                let flags = SWP_FRAMECHANGED | SWP_SHOWWINDOW;
                let _ = SetWindowPos(window, place, r.left, r.top, w, h, flags);
                crate::menu::touch();
                let _ = SetForegroundWindow(window);
            }
        });
    }
}

/// `false` if Explorer closed and took the window with it.
pub fn alive(window: isize) -> bool {
    // SAFETY: no pointers.
    unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool()
}

/// Whether any of these parts of the screen, in pixels, can be seen: nothing is above it.
pub fn seen(window: isize, parts: &[[i32; 4]]) -> bool {
    let window = HWND(window as *mut _);
    parts.iter().any(|[x, y, w, h]| {
        // The middle, and close to the corners.
        let points = [(2, 2), (1, 1), (3, 1), (1, 3), (3, 3)];
        points.iter().any(|(a, b)| {
            let at = POINT {
                x: x + w * a / 4,
                y: y + h * b / 4,
            };
            // SAFETY: no pointers.
            let there = unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) };
            there == window || is_desktop(there)
        })
    })
}

/// Where a right click is for a widget.
fn mark(ground: *mut Ground) {
    // SAFETY: the box is alive, and nothing here calls back into it.
    let (window, screen, shapes) = unsafe {
        let g = &*ground;
        (g.window, g.screen, g.shapes.clone())
    };
    let place = |r: RECT| RECT {
        left: r.left + screen.left,
        top: r.top + screen.top,
        right: r.right + screen.left,
        bottom: r.bottom + screen.top,
    };
    crate::over::mark(window.0 as isize, shapes.into_iter().map(place).collect());
}

fn with(window: isize, work: impl FnOnce(*mut Ground)) {
    let mut ground = 0usize;
    // SAFETY: the value is the one passed to `SetWindowSubclass`, alive as long as the window.
    let there =
        unsafe { GetWindowSubclass(HWND(window as *mut _), Some(hear), 1, Some(&raw mut ground)) };
    if there.as_bool() && ground != 0 {
        work(ground as *mut Ground);
    }
}

fn is_desktop(window: HWND) -> bool {
    ["Progman", "WorkerW"].contains(&class_of(window).as_str())
}

/// The window to live in and the one to stay below: `None` while Explorer isn't there.
fn desktop() -> Option<(HWND, HWND)> {
    const ICONS: windows::core::PCWSTR = w!("SHELLDLL_DefView");
    // SAFETY: the names are static texts, and the destinations live as long as the calls.
    unsafe {
        let shell = FindWindowW(w!("Progman"), None).ok()?;
        // The wallpaper moves to a window of its own: until then it's painted with the icons.
        if FindWindowExW(Some(shell), None, w!("WorkerW"), None).is_err() {
            let (wide, long) = (WPARAM(0xD), LPARAM(1));
            SendMessageTimeoutW(shell, 0x052C, wide, long, SMTO_ABORTIFHUNG, 1000, None);
        }
        if let Ok(icons) = FindWindowExW(Some(shell), None, ICONS, None) {
            return Some((shell, icons));
        }
        // Before Windows 11 24H2 the icons move instead, to a window above the others.
        let mut above = None;
        while let Ok(next) = FindWindowExW(None, above, w!("WorkerW"), None) {
            if let Ok(icons) = FindWindowExW(Some(next), None, ICONS, None) {
                let paper = FindWindowExW(None, Some(next), w!("WorkerW"), None).ok()?;
                return Some((paper, icons));
            }
            above = Some(next);
        }
        None
    }
}

/// Between the wallpaper and the icons; without a desktop, below every other window.
fn sink(ground: *mut Ground) {
    let desktop = desktop();
    // SAFETY: the box is alive, and only this thread uses it; the window is of this thread.
    unsafe {
        let (window, r) = ((*ground).window, (*ground).screen);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let mut at = POINT {
            x: r.left,
            y: r.top,
        };
        let mut place = HWND_BOTTOM;
        (*ground).icons = desktop.map(|(_, icons)| icons);
        if let Some((parent, icons)) = desktop {
            watch(parent, icons);
            restyle(window);
            if GetAncestor(window, GA_PARENT) != parent {
                if let Err(e) = SetParent(window, Some(parent)) {
                    tracing::warn!("widgets above the icons: {e}");
                    (*ground).icons = None;
                }
                // Windows wants it said again inside the new parent.
                restyle(window);
            }
            if (*ground).icons.is_some() {
                let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
                let _ = ScreenToClient(parent, &mut at);
                place = above(parent, icons);
            }
        }
        if (*ground).icons.is_none() {
            restyle(window);
        }
        let flags = SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(window, Some(place), at.x, at.y, w, h, flags);
    }
}

/// What the window goes below, among those of the same parent. Hidden icons would only keep the
/// mouse for themselves.
fn above(parent: HWND, icons: HWND) -> HWND {
    // SAFETY: the name is a static text.
    let hidden = unsafe {
        let list = FindWindowExW(Some(icons), None, w!("SysListView32"), None);
        list.is_ok_and(|list| !IsWindowVisible(list).as_bool())
    };
    // SAFETY: no pointers.
    if !hidden && unsafe { GetAncestor(icons, GA_PARENT) } == parent {
        icons
    } else {
        HWND_TOP
    }
}

/// Written again as they are: `hear` puts right those that depend on where the window is.
fn restyle(window: HWND) {
    // SAFETY: the window is of this thread.
    unsafe {
        for which in [GWL_STYLE, GWL_EXSTYLE] {
            SetWindowLongPtrW(window, which, GetWindowLongPtrW(window, which));
        }
    }
}

thread_local! {
    /// The desktop being listened to, and how.
    static DESK: Cell<(isize, [isize; 3])> = const { Cell::new((0, [0; 3])) };
    /// Where the mouse was pressed on the desktop.
    static PRESSED: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

/// Hears the clicks on the desktop and what comes to the front.
fn watch(desk: HWND, icons: HWND) {
    let (known, old) = DESK.get();
    if known == desk.0 as isize {
        return;
    }
    let explorer = pid_of(icons);
    let flags = WINEVENT_OUTOFCONTEXT;
    // SAFETY: the functions live as long as the program and are called on this thread, the one that
    // also takes them away.
    unsafe {
        for hook in old.into_iter().filter(|h| *h != 0) {
            let _ = UnhookWinEvent(HWINEVENTHOOK(hook as *mut _));
        }
        let (from, to) = (EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND);
        let clicks = SetWinEventHook(from, to, None, Some(press), explorer, 0, flags);
        let (from, to) = (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE);
        let icons = SetWinEventHook(from, to, None, Some(toggled), explorer, 0, flags);
        let event = EVENT_SYSTEM_FOREGROUND;
        let fronts = SetWinEventHook(event, event, None, Some(front), 0, 0, flags);
        DESK.set((
            desk.0 as isize,
            [clicks, icons, fronts].map(|hook| hook.0 as isize),
        ));
    }
}

/// The icons of the desktop were shown or hidden.
unsafe extern "system" fn toggled(
    _: HWINEVENTHOOK,
    _: u32,
    list: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || class_of(list) != "SysListView32" {
        return;
    }
    for id in all() {
        with(id, |ground| {
            // SAFETY: the box is alive.
            if unsafe { (*ground).icons.is_some() } {
                sink(ground);
            }
        });
    }
}

/// The list of the icons holds the mouse while it's pressed.
unsafe extern "system" fn press(
    _: HWINEVENTHOOK,
    event: u32,
    list: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let mut at = POINT::default();
    // SAFETY: the destination lives as long as the call.
    let known = unsafe { GetCursorPos(&mut at) }.is_ok();
    if !known || class_of(list) != "SysListView32" {
        return;
    }
    if event == EVENT_SYSTEM_CAPTURESTART {
        let right = right_button();
        // The right one, on a widget, never gets here: `over.rs`.
        PRESSED.set((!right).then_some((at.x, at.y)));
        return;
    }
    // Told apart when it's pressed: here it may already be up.
    let still = |(x, y): (i32, i32)| x.abs_diff(at.x) + y.abs_diff(at.y) < 6;
    if !PRESSED.take().is_some_and(still) {
        return;
    }
    if !selected(list) {
        touch(at, false);
    }
}

/// Which one is down. A quick click may be over by now: then it's the one pressed last.
fn right_button() -> bool {
    // SAFETY: numbers only.
    let (left, right) = unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let (a, b) = (GetAsyncKeyState(1), GetAsyncKeyState(2));
        if swapped { (b, a) } else { (a, b) }
    };
    match (left < 0, right < 0) {
        (false, false) => right & 1 != 0 && left & 1 == 0,
        (left, right) => right && !left,
    }
}

/// Whether the click was for an icon.
fn selected(list: HWND) -> bool {
    let mut picked = 0;
    // SAFETY: the message carries no pointers, and the destination lives as long as the call.
    unsafe {
        let (none, answer) = ((WPARAM(0), LPARAM(0)), Some(&raw mut picked));
        SendMessageTimeoutW(
            list,
            LVM_GETSELECTEDCOUNT,
            none.0,
            none.1,
            SMTO_ABORTIFHUNG,
            300,
            answer,
        );
    }
    picked != 0
}

/// Tells the window with something there, if there is one.
fn touch(at: POINT, right: bool) {
    for id in all() {
        with(id, |ground| {
            // SAFETY: the box is alive, and what happens in the call reads it again.
            unsafe {
                let here = POINT {
                    x: at.x - (*ground).screen.left,
                    y: at.y - (*ground).screen.top,
                };
                let shapes = &(*ground).shapes;
                if (*ground).icons.is_some() && shapes.iter().any(|r| PtInRect(r, here).as_bool()) {
                    let scale = (*ground).scale;
                    let (x, y) = (f64::from(here.x) / scale, f64::from(here.y) / scale);
                    ((*ground).touched)(x, y, right);
                }
            }
        });
    }
}

/// Another window came to the front: those that were up go back.
unsafe extern "system" fn front(
    _: HWINEVENTHOOK,
    _: u32,
    now: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    for id in all().into_iter().filter(|id| *id != now.0 as isize) {
        with(id, |ground| {
            // SAFETY: the box is alive.
            if unsafe { (*ground).icons.is_none() } {
                sink(ground);
            }
        });
    }
}

unsafe extern "system" fn hear(
    window: HWND,
    what: u32,
    wide: WPARAM,
    long: LPARAM,
    _: usize,
    ground: usize,
) -> LRESULT {
    let ground = ground as *mut Ground;
    // Calls into Windows can come back here before they end: the box is read again every time and
    // never held.
    // SAFETY: `ground` lives until WM_NCDESTROY, and only this thread uses it.
    unsafe {
        match what {
            // Nothing else decides what it's above of.
            WM_WINDOWPOSCHANGING => {
                let place = long.0 as *mut WINDOWPOS;
                let parent = GetAncestor(window, GA_PARENT);
                (*place).hwndInsertAfter = (*ground)
                    .icons
                    .map_or(HWND_BOTTOM, |icons| above(parent, icons));
                (*place).flags &= !SWP_NOZORDER;
            }
            // Showing the window would make it an app like the others, also for Alt+Tab.
            WM_STYLECHANGING => {
                let styles = long.0 as *mut STYLESTRUCT;
                let inside = (*ground).icons.is_some();
                let put = |on: bool, style: u32| {
                    if on {
                        (*styles).styleNew |= style;
                    } else {
                        (*styles).styleNew &= !style;
                    }
                };
                if wide.0 as i32 == GWL_EXSTYLE.0 {
                    put(true, WS_EX_TOOLWINDOW.0);
                    put(false, WS_EX_APPWINDOW.0 | WS_EX_TOPMOST.0);
                    put(inside, WS_EX_LAYERED.0);
                } else {
                    put(inside, WS_CHILD.0);
                    put(!inside, WS_POPUP.0);
                }
            }
            // On a window cut to a shape Windows paints a title and a background.
            WM_NCPAINT => return LRESULT(0),
            WM_NCACTIVATE => return DefSubclassProc(window, what, wide, LPARAM(-1)),
            WM_ERASEBKGND => {
                let mut all = RECT::default();
                let _ = GetClientRect(window, &mut all);
                let clear = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                FillRect(HDC(wide.0 as *mut _), &all, clear);
                return LRESULT(1);
            }
            crate::over::RIGHT => {
                touch(crate::over::point(long), true);
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE => ((*ground).changed)(),
            // The size is decided here, in pixels of the screen it's on.
            WM_DPICHANGED => {
                ((*ground).changed)();
                return LRESULT(0);
            }
            // Nobody closes it with Alt+F4 while writing a note.
            WM_CLOSE => return LRESULT(0),
            WM_NCDESTROY => {
                let id = window.0 as isize;
                let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
                all.retain(|w| *w != id);
                drop(all);
                crate::over::mark(id, Vec::new());
                // If Explorer closed, it took this window with it.
                ((*ground).changed)();
                drop(Box::from_raw(ground));
            }
            _ => {}
        }
        DefSubclassProc(window, what, wide, long)
    }
}
