//! The windows a taskbar shows, and what is done with them.

use crate::desks;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, FILETIME, HWND, LPARAM, LRESULT, POINT, PROPERTYKEY, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DWM_CLOAKED_SHELL, DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

/// Where Windows keeps the apps of its store.
pub(crate) const STORE: &str = "shell:AppsFolder\\";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Task {
    /// The window.
    pub id: i64,
    pub title: String,
    /// The app: its executable, or its place among those of the store.
    pub path: String,
    /// The name of its executable, lowercase.
    pub exe: String,
    /// The name of the app.
    pub name: String,
    /// It asks to be looked at.
    pub calls: bool,
    pub active: bool,
    /// Minimized.
    pub away: bool,
    /// The middle of the window, minimized or not, to know which screen it's on.
    #[serde(skip)]
    pub at: (i32, i32),
    /// Only from `every`: its desktop, if it's on one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desk: Option<usize>,
}

static DIRTY: AtomicBool = AtomicBool::new(true);

unsafe extern "system" fn heard(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // Only windows, not what is inside them.
    if object == OBJID_WINDOW.0 && child == 0 && !window.is_invalid() {
        DIRTY.store(true, Ordering::Relaxed);
    }
}

/// The windows that blink.
static CALLS: Mutex<BTreeSet<isize>> = Mutex::new(BTreeSet::new());

/// Windows tells the taskbars here that a window blinks.
unsafe extern "system" fn told(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    const FLASH: usize = 0x8006;
    // SAFETY: a constant name; what isn't for this goes to Windows as it is.
    unsafe {
        if what == RegisterWindowMessageW(w!("SHELLHOOK")) {
            if wide.0 == FLASH {
                let mut calls = CALLS.lock().unwrap_or_else(PoisonError::into_inner);
                calls.insert(long.0);
                DIRTY.store(true, Ordering::Relaxed);
            }
            return LRESULT(0);
        }
        DefWindowProcW(window, what, wide, long)
    }
}

/// A window never shown, on the thread that calls: only windows can hear about the blinking.
fn listen() -> windows::core::Result<()> {
    let class = w!("NexusBarWatch");
    let kind = WNDCLASSW {
        lpfnWndProc: Some(told),
        lpszClassName: class,
        ..Default::default()
    };
    let (none, hidden) = (WINDOW_EX_STYLE(0), WS_POPUP);
    // SAFETY: constant texts, and `told` lives as long as the program.
    unsafe {
        RegisterClassW(&kind);
        let window = CreateWindowExW(
            none,
            class,
            w!(""),
            hidden,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        RegisterShellHookWindow(window).ok()
    }
}

/// Calls `changed` with the open windows, now and every time they change. It stays on its thread.
pub fn watch(mut changed: impl FnMut(Vec<Task>) + Send + 'static) {
    std::thread::spawn(move || {
        // Moving a window makes hundreds of events a second: those are left out.
        let kinds = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        // SAFETY: `heard` carries nothing; the events arrive on this thread, which reads them below.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            for (from, to) in kinds {
                let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                let _ = SetWinEventHook(from, to, None, Some(heard), 0, 0, flags);
            }
        }
        if let Err(e) = listen() {
            tracing::warn!("blinking windows won't be seen: {e}");
        }
        let mut known = Known::default();
        let mut sent = None;
        loop {
            // The first of many events waits for the others.
            let wait = if DIRTY.load(Ordering::Relaxed) {
                40
            } else {
                1500
            };
            // SAFETY: an empty list of handles; `message` lives for the whole loop.
            unsafe {
                MsgWaitForMultipleObjects(None, false, wait, QS_ALLINPUT);
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            if wait == 40 {
                std::thread::sleep(Duration::from_millis(40));
            }
            DIRTY.store(false, Ordering::Relaxed);
            let now = known.look(here());
            if sent.as_ref() != Some(&now) {
                sent = Some(now.clone());
                changed(now);
            }
        }
    });
}

/// Shows a window of Nexus above the others, without taking the keyboard from who has it. `at`: x, y,
/// width and height.
pub fn show_above(window: isize, [x, y, w, h]: [i32; 4]) {
    // SAFETY: no pointers; Windows also accepts windows already closed.
    let _ = unsafe {
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(
            HWND(window as *mut _),
            Some(HWND_TOPMOST),
            x,
            y,
            w,
            h,
            flags,
        )
    };
}

/// Puts a window of Nexus above everything, there. Windows doesn't count it among those of the apps, so
/// it's on every desktop. `seen`: it also shows it.
pub fn cover(window: isize, [x, y, w, h]: [i32; 4], seen: bool) {
    let window = HWND(window as *mut _);
    let flags = SWP_NOACTIVATE | if seen { SWP_SHOWWINDOW } else { SWP_NOZORDER };
    // SAFETY: no pointers; Windows also accepts windows already closed.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize;
        SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_APPWINDOW.0 as isize));
        // On a screen with other points per pixel it would change its size by itself: it's asked again.
        for _ in 0..2 {
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), x, y, w, h, flags);
        }
    }
}

/// The open windows now, for who doesn't follow them. It blocks.
pub fn list() -> Vec<Task> {
    // SAFETY: no pointers. If the thread is already set up another way that's fine too.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    Known::default().look(here())
}

/// Those on the other desktops too, each with its own.
pub fn every() -> Vec<Task> {
    let map = desks::Map::read();
    let mut all = windows_now();
    all.retain(|w| match hidden(*w) {
        0 => is_task(*w),
        // Asleep, an app of the store is hidden in the same way, but it's on the desktop of now or on none.
        DWM_CLOAKED_SHELL => {
            pid_of(*w) != std::process::id()
                && shows(*w)
                && map.of(*w).is_some_and(|at| at != map.now)
        }
        _ => false,
    });
    let mut tasks = Known::default().look(all);
    for task in &mut tasks {
        task.desk = map.of(handle(task.id));
    }
    tasks
}

fn here() -> Vec<HWND> {
    let mut all = windows_now();
    all.retain(|w| is_task(*w));
    all
}

#[derive(Clone)]
struct App {
    path: String,
    name: String,
    exe: String,
}

/// What was learned about the windows: asking every time would be slow.
#[derive(Default)]
struct Known {
    apps: HashMap<isize, App>,
    /// The last window used that isn't the bar.
    front: isize,
    /// In the order they were opened.
    order: Vec<isize>,
}

impl Known {
    fn look(&mut self, mut all: Vec<HWND>) -> Vec<Task> {
        // The first time the order is that of the programs, or it would change with every start.
        if self.order.is_empty() {
            all.sort_by_key(|w| std::cmp::Reverse((started(pid_of(*w)), w.0 as isize)));
        }
        let is = |w: isize| all.iter().any(|a| a.0 as isize == w);
        self.order.retain(|w| is(*w));
        self.apps.retain(|w, _| is(*w));
        for window in all.iter().rev() {
            if !self.order.contains(&(window.0 as isize)) {
                self.order.push(window.0 as isize);
            }
        }
        // A question of an app counts as its window.
        // SAFETY: no pointers.
        let front = unsafe {
            let front = GetForegroundWindow();
            let main = GetAncestor(front, GA_ROOTOWNER);
            if main.is_invalid() { front } else { main }
        };
        self.front = in_front(self.front, front.0 as isize, is, pid_of(front));
        if self.front != 0 {
            used(self.front as i64);
        }
        let calls = {
            let mut calls = CALLS.lock().unwrap_or_else(PoisonError::into_inner);
            calls.retain(|w| *w != front.0 as isize && self.order.contains(w));
            calls.clone()
        };
        let order = self.order.clone();
        order
            .into_iter()
            .filter_map(|window| {
                let App { path, name, exe } = self.app(window)?;
                let handle = HWND(window as *mut _);
                Some(Task {
                    id: window as i64,
                    title: title(handle),
                    path,
                    exe,
                    name,
                    calls: calls.contains(&window),
                    // SAFETY: Windows also accepts windows already closed.
                    active: self.front == window && !unsafe { IsIconic(handle) }.as_bool(),
                    // SAFETY: as above.
                    away: unsafe { IsIconic(handle) }.as_bool(),
                    at: middle(handle),
                    desk: None,
                })
            })
            .collect()
    }

    fn app(&mut self, window: isize) -> Option<App> {
        if let Some(app) = self.apps.get(&window) {
            return Some(app.clone());
        }
        let handle = HWND(window as *mut _);
        let pid = pid_of(handle);
        let exe = nexus_apps::exe_of(pid)?;
        let file = exe.file_name()?.to_string_lossy().to_lowercase();
        // Some apps of the store live inside a window that isn't theirs, the others know who they are.
        let guest = file == "applicationframehost.exe";
        let id = if guest {
            store_id(handle)
        } else {
            package_id(pid)
        };
        let store = id.map(|id| format!("{STORE}{id}")).and_then(|path| {
            let name = shell_name(&path).or_else(|| guest.then(|| title(handle)))?;
            Some((path, name))
        });
        let (path, name) = match store {
            Some(app) => app,
            None => {
                let path = exe.to_string_lossy().into_owned();
                let name = described(&path).unwrap_or_else(|| {
                    exe.file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                });
                (path, name)
            }
        };
        let app = App {
            path,
            name,
            exe: if guest { String::new() } else { file },
        };
        self.apps.insert(window, app.clone());
        Some(app)
    }
}

/// The windows in the order they were used, from the last.
static USED: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// That window is now the last one used.
pub fn used(id: i64) {
    let mut all = USED.lock().unwrap_or_else(PoisonError::into_inner);
    if all.first() != Some(&(id as isize)) {
        all.retain(|w| *w != id as isize);
        all.insert(0, id as isize);
        all.truncate(200);
    }
}

/// The open windows, from the last one used. The first is the one in front, if there is one.
pub fn recent() -> (Vec<i64>, bool) {
    let mut all = here();
    // SAFETY: no arguments; Windows also accepts windows already closed.
    let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
    let used = USED.lock().unwrap_or_else(PoisonError::into_inner);
    let place = |w: &HWND| used.iter().position(|u| *u == w.0 as isize);
    // Those never used keep the order they have on the screen.
    all.sort_by_key(|w| (*w != front, place(w).unwrap_or(usize::MAX)));
    let first = all.first() == Some(&front);
    (all.iter().map(|w| w.0 as i64).collect(), first)
}

/// Whether a game or a video covers the whole screen now.
pub fn full_screen() -> bool {
    // SAFETY: the structures live for the whole calls and declare their size.
    unsafe {
        let window = GetForegroundWindow();
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        // A maximized window can cover the screen too.
        if window.is_invalid()
            || style & WS_CAPTION.0 == WS_CAPTION.0
            || ["Progman", "WorkerW"].contains(&class_of(window).as_str())
        {
            return false;
        }
        let mut at = RECT::default();
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let known = GetWindowRect(window, &mut at).is_ok()
            && GetMonitorInfoW(monitor, &mut screen).as_bool();
        let all = screen.rcMonitor;
        known
            && at.left <= all.left
            && at.top <= all.top
            && at.right >= all.right
            && at.bottom >= all.bottom
    }
}

/// Every window, from the front to the back.
pub(crate) fn windows_now() -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, alive for the whole enumeration.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: see `each`.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all
}

/// The window in use, now that `front` is the one in front. Touching the bar doesn't change it, or
/// a click on the app in use would never minimize it.
fn in_front(before: isize, front: isize, is_task: impl Fn(isize) -> bool, pid: u32) -> isize {
    // While going from one window to another there is none.
    if front == 0 || pid == std::process::id() {
        before
    } else if is_task(front) {
        front
    } else {
        // The desktop, or a window that isn't here.
        0
    }
}

pub(crate) fn is_task(window: HWND) -> bool {
    // The bars themselves.
    pid_of(window) != std::process::id() && is_app(window)
}

/// The same, for the windows of this program too.
pub(crate) fn is_app(window: HWND) -> bool {
    hidden(window) == 0 && shows(window)
}

/// How Windows hides it: on another desktop, or an app of the store asleep.
fn hidden(window: HWND) -> u32 {
    let mut cloaked = 0u32;
    let size = size_of::<u32>() as u32;
    // SAFETY: `cloaked` declares its size.
    let _ =
        unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size) };
    cloaked
}

/// Whether a taskbar would show it, if it weren't hidden.
fn shows(window: HWND) -> bool {
    // SAFETY: Windows also accepts windows already closed and answers no.
    unsafe {
        if !IsWindowVisible(window).as_bool() || GetWindowTextLengthW(window) == 0 {
            return false;
        }
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        let tool = style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
        if style & WS_EX_APPWINDOW.0 == 0 && (owned || tool) {
            return false;
        }
        class_of(window) != "Progman"
    }
}

pub(crate) fn class_of(window: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: a buffer valid for the call, that knows its length.
    let n = unsafe { GetClassNameW(window, &mut class) } as usize;
    String::from_utf16_lossy(&class[..n])
}

pub(crate) fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` is valid for the duration of the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// When a program started; 0 if Windows doesn't say.
fn started(pid: u32) -> u64 {
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the four times live for the whole call and the handle is closed here.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0;
        };
        let _ = GetProcessTimes(process, &mut start, &mut end, &mut kernel, &mut user);
        let _ = CloseHandle(process);
    }
    u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime)
}

/// The name in the store of a program that came from there.
fn package_id(pid: u32) -> Option<String> {
    let mut id = [0u16; 256];
    let mut size = id.len() as u32;
    // SAFETY: `size` says how long the buffer is, and the handle is closed here.
    let done = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let done = GetApplicationUserModelId(process, &mut size, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        done
    };
    // The size counts the zero at the end.
    (done == ERROR_SUCCESS && size > 1).then(|| String::from_utf16_lossy(&id[..size as usize - 1]))
}

fn title(window: HWND) -> String {
    let mut text = [0u16; 256];
    // SAFETY: Windows knows how long the buffer is.
    let n = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..n.max(0) as usize])
}

fn middle(window: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    let mut place = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: both structures live for the whole call and the second declares its size.
    unsafe {
        // Minimized, it's far away from every screen: what counts is where it goes back to.
        if IsIconic(window).as_bool() && GetWindowPlacement(window, &mut place).is_ok() {
            r = place.rcNormalPosition;
        } else {
            let _ = GetWindowRect(window, &mut r);
        }
    }
    let p = POINT {
        x: (r.left + r.right) / 2,
        y: (r.top + r.bottom) / 2,
    };
    (p.x, p.y)
}

pub(crate) fn store_id(window: HWND) -> Option<String> {
    let key: PROPERTYKEY = PKEY_AppUserModel_ID;
    // SAFETY: the key lives for the whole call; the value frees itself.
    let id = unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        store.GetValue(&key).ok()?.to_string()
    };
    (!id.is_empty()).then_some(id)
}

fn shell_name(path: &str) -> Option<String> {
    // SAFETY: the path lives for the whole call; `text` frees the name.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        text(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)
    }
}

/// Copies a text returned by the shell of Windows and frees it.
pub(crate) unsafe fn text(from: PWSTR) -> Option<String> {
    // SAFETY: whoever calls has just received it and doesn't use it again.
    unsafe {
        let text = from.to_string().ok();
        CoTaskMemFree(Some(from.0.cast()));
        text
    }
}

/// What the program says it is, such as "Firefox".
pub fn described(exe: &str) -> Option<String> {
    // SAFETY: as above.
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(exe), None).ok()?;
        let text = text(item.GetString(&PKEY_FileDescription).ok()?);
        text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
    }
}

/// The icon of an app, ready for the page. It blocks.
pub fn icon(path: &str) -> Option<String> {
    icon_file(path).map(|png| address(&png))
}

/// The same, as a PNG file. For a Steam game, that of its program. It blocks.
pub fn icon_file(path: &str) -> Option<Vec<u8>> {
    match crate::helper::icon(path) {
        Some(png) => (!png.is_empty()).then_some(png),
        None => draw(path),
    }
}

/// Reads it in this program.
pub(crate) fn draw(path: &str) -> Option<Vec<u8>> {
    let game = path
        .strip_prefix("steam://rungameid/")
        .and_then(nexus_apps::game_exe)
        .map(|p| p.to_string_lossy().into_owned());
    let path = game.as_deref().unwrap_or(path);
    // One at a time: asked all together at the start, Windows answers only the first.
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let store = crate::start::in_store(path);
    let drawn = nexus_apps::menu::icon(Path::new(store.as_deref().unwrap_or(path)));
    drop(turn);
    if drawn.is_none() {
        tracing::warn!("no icon for {path}");
    }
    let (w, h, points) = drawn?;
    png_file(w, h, points, 48)
}

/// RGBA pixels, no bigger than `side`, as an address the page can show.
pub(crate) fn png(w: u32, h: u32, points: Vec<u8>, side: u32) -> Option<String> {
    png_file(w, h, points, side).map(|png| address(&png))
}

fn address(png: &[u8]) -> String {
    use base64::Engine;
    let text = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{text}")
}

fn png_file(w: u32, h: u32, points: Vec<u8>, side: u32) -> Option<Vec<u8>> {
    let mut small = image::RgbaImage::from_raw(w, h, points)?;
    if w > side || h > side {
        // Without changing its shape.
        let less = |n: u32| (n * side / w.max(h)).max(1);
        small = image::imageops::thumbnail(&small, less(w), less(h));
    }
    let mut png = std::io::Cursor::new(Vec::new());
    small.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// What the menu of a window does.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Move {
    Restore,
    Move,
    Size,
    Minimize,
    Maximize,
}

pub fn system(id: i64, what: Move) {
    let command = match what {
        Move::Restore => SC_RESTORE,
        Move::Move => SC_MOVE,
        Move::Size => SC_SIZE,
        Move::Minimize => SC_MINIMIZE,
        Move::Maximize => SC_MAXIMIZE,
    };
    // To move it with the arrows it needs the keyboard.
    if !matches!(what, Move::Minimize) {
        focus(id);
    }
    // SAFETY: the message carries only numbers.
    let _ = unsafe {
        let command = WPARAM(command as usize);
        PostMessageW(Some(handle(id)), WM_SYSCOMMAND, command, LPARAM(0))
    };
}

/// Ends the program of a window that doesn't answer any more: what wasn't saved is lost. Windows itself
/// and Nexus are left alone.
pub fn kill(id: i64) -> bool {
    use windows::Win32::System::Threading::{PROCESS_TERMINATE, TerminateProcess};
    let pid = pid_of(handle(id));
    let file =
        nexus_apps::exe_of(pid).and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase()));
    let safe = file.is_some_and(|f| !["explorer.exe", "applicationframehost.exe"].contains(&&*f));
    if !safe || pid == std::process::id() {
        return false;
    }
    // SAFETY: the handle is closed here.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, pid) else {
            return false;
        };
        let done = TerminateProcess(process, 1).is_ok();
        let _ = CloseHandle(process);
        done
    }
}

fn handle(id: i64) -> HWND {
    HWND(id as isize as *mut _)
}

/// Whether the keyboard is there.
pub fn has_keyboard(window: isize) -> bool {
    // SAFETY: no arguments.
    unsafe { GetForegroundWindow() }.0 as isize == window
}

/// Brings a window to the front. It works because the bar, just touched, is the one in front.
/// It may wait a moment.
pub fn focus(id: i64) {
    // SAFETY: no pointers; a window closed in the meantime only makes the calls fail.
    unsafe {
        let window = handle(id);
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
            // Brought to the front before it's open, it would stay behind.
            for _ in 0..25 {
                if !IsIconic(window).as_bool() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // A question left open by the window comes first.
        let last = GetLastActivePopup(window);
        let last = if IsWindowVisible(last).as_bool() {
            last
        } else {
            window
        };
        if !SetForegroundWindow(last).as_bool() {
            tracing::info!("Windows won't bring that window to the front");
        }
    }
}

/// A click on an app: it always does something that can be seen. The window in front goes away,
/// the others come to the front.
pub fn toggle(id: i64) {
    // SAFETY: no pointers.
    let away = unsafe { IsIconic(handle(id)) }.as_bool();
    if !away && in_view(id) {
        minimize(id);
    } else {
        focus(id);
    }
}

/// The open windows on the same screen as that one, from the front to the back.
fn beside(id: i64) -> Vec<HWND> {
    // SAFETY: Windows also accepts windows already closed.
    unsafe {
        let screen = |w| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        let here = screen(handle(id));
        let mut all = windows_now();
        all.retain(|w| is_task(*w) && !IsIconic(*w).as_bool() && screen(*w) == here);
        all
    }
}

/// Whether it's the first one on its screen, even if the keyboard is on another.
fn in_view(id: i64) -> bool {
    // SAFETY: as above.
    let always =
        |w: &HWND| unsafe { GetWindowLongW(*w, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    let window = handle(id);
    // Those always on top, such as a small video, are in front of everything without hiding it.
    let first = beside(id).into_iter().find(|w| *w == window || !always(w));
    first == Some(window)
}

pub fn minimize(id: i64) {
    let window = handle(id);
    let next = beside(id).into_iter().find(|w| *w != window);
    // SAFETY: as in `focus`.
    unsafe {
        let _ = ShowWindowAsync(window, SW_MINIMIZE);
        // The keyboard goes to the window now in view, or to the desktop: not to the bar.
        let _ = SetForegroundWindow(next.unwrap_or_else(|| GetShellWindow()));
    }
}

/// Like the X: the app can ask to save.
pub fn close(id: i64) {
    // SAFETY: the message carries no pointers.
    let _ = unsafe { PostMessageW(Some(handle(id)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/// Gives the keyboard to the desktop.
pub fn desktop() {
    // SAFETY: no pointers.
    let _ = unsafe { SetForegroundWindow(GetShellWindow()) };
}

/// If the keyboard is on the bar, it goes to the window in front, or to the desktop.
pub fn leave() {
    // SAFETY: no pointers.
    let front = unsafe { GetForegroundWindow() };
    if pid_of(front) != std::process::id() {
        return;
    }
    // SAFETY: as above.
    let open = |w: &HWND| is_task(*w) && !unsafe { IsIconic(*w) }.as_bool();
    let next = windows_now().into_iter().find(open);
    // SAFETY: as above.
    let _ = unsafe { SetForegroundWindow(next.unwrap_or_else(|| GetShellWindow())) };
}

/// If the keyboard is on the bar, that window gets it again. Whether another program has it.
/// It may wait a moment.
pub fn give_back(id: Option<i64>) -> bool {
    // SAFETY: no arguments.
    let ours = || pid_of(unsafe { GetForegroundWindow() }) == std::process::id();
    if !ours() {
        return true;
    }
    let Some(id) = id else { return false };
    focus(id);
    for _ in 0..40 {
        if !ours() {
            // The window still has to put the cursor back.
            std::thread::sleep(Duration::from_millis(60));
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    false
}

/// If the keyboard isn't on a window that can be seen, it goes to the one in front.
pub(crate) fn rest() {
    // SAFETY: no pointers.
    let front = unsafe { GetForegroundWindow() };
    let seen = |w: HWND| is_task(w) && !unsafe { IsIconic(w) }.as_bool();
    if seen(front) {
        return;
    }
    let next = windows_now().into_iter().find(|w| seen(*w));
    // SAFETY: as above.
    let _ = unsafe { SetForegroundWindow(next.unwrap_or_else(|| GetShellWindow())) };
}

/// Opens the folder of a file, with the file selected.
pub fn reveal(path: &str) {
    use std::os::windows::process::CommandExt;
    let mut explorer = std::process::Command::new("explorer.exe");
    explorer.raw_arg(format!("/select,\"{path}\""));
    if let Err(e) = explorer.spawn() {
        tracing::warn!("folder not opened: {e}");
    }
}

pub fn launch(path: &str) -> bool {
    if crate::settings::is_task(path) {
        return crate::settings::open(path);
    }
    // The games of Steam are in the list of apps under their address.
    let address = path.strip_prefix(STORE).filter(|p| p.contains("://"));
    let store = crate::start::in_store(path);
    let path = address.or(store.as_deref()).unwrap_or(path);
    let folder = Path::new(path)
        .parent()
        .filter(|p| p.is_dir())
        .map(|p| HSTRING::from(p.as_os_str()));
    let folder = folder
        .as_ref()
        .map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    // SAFETY: the texts live for the whole call.
    let done = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path),
            None,
            folder,
            SW_SHOWNORMAL,
        )
    };
    // Up to 32 it's an error code.
    let done = done.0 as usize > 32;
    if !done {
        tracing::warn!("not opened: {path}");
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_the_bar_keeps_the_app_in_use() {
        let (all, me) = (|w| w == 1 || w == 2 || w == 9, std::process::id());
        assert_eq!(in_front(1, 2, all, me + 1), 2);
        assert_eq!(
            in_front(1, 9, all, me),
            1,
            "the bar, even if it looks like an app"
        );
        assert_eq!(in_front(1, 0, all, 0), 1, "between two windows");
        assert_eq!(in_front(1, 7, all, me + 1), 0, "the desktop");
    }

    #[test]
    fn open_windows_have_an_app() {
        for task in Known::default().look(here()) {
            assert!(!task.title.is_empty() && !task.path.is_empty() && !task.name.is_empty());
        }
    }

    #[test]
    fn icons_become_pictures() {
        let explorer = std::env::var("SystemRoot").unwrap_or_default() + "\\explorer.exe";
        assert!(icon(&explorer).is_some_and(|i| i.starts_with("data:image/png;base64,")));
        assert_eq!(icon("C:\\nothing\\here.exe"), None);
    }
}
