//! Dictation with Windows' own voice typing, the one of Win+H, without showing its window. It types
//! by itself where the cursor is: the speech service Windows offers to other apps gives no text.

use nexus_text::tr;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Globalization::LCIDToLocaleName;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_InvokePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VK_H, VK_LWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos, WM_INPUTLANGCHANGEREQUEST,
};
use windows::core::{PCWSTR, PWSTR, w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// The microphone is open.
    Ready,
    Done,
    Failed(String),
}

pub type Tell = Box<dyn Fn(Heard) + Send>;

/// It listens until this is dropped: then the last words arrive, and `Done`.
pub struct Hearing {
    _held: Sender<()>,
}

/// `tongue`: such as `it-IT`. One at a time: a new one waits for the one before to end.
pub fn hear(tongue: &str, tell: Tell) -> Hearing {
    static BUSY: Mutex<()> = Mutex::new(());
    let (held, lifted) = channel();
    let tongue = tongue.to_owned();
    std::thread::spawn(move || {
        let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: COM is initialized once on this thread, which ends with the dictation.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        tell(match listen(&tongue, &lifted, &tell) {
            Ok(()) => Heard::Done,
            Err(why) => Heard::Failed(why),
        });
    });
    Hearing { _held: held }
}

/// Words said right before the finger lifts are still on their way.
const TAIL: Duration = Duration::from_millis(400);
/// How long Windows may take to open voice typing, or to close it.
const PATIENCE: Duration = Duration::from_secs(3);
const LAST_WORDS: Duration = Duration::from_millis(1200);
const LOOK: Duration = Duration::from_millis(15);
/// While it opens: the sooner it's moved, the less it shows.
const FAST: Duration = Duration::from_millis(2);

fn listen(tongue: &str, lifted: &Receiver<()>, tell: &Tell) -> Result<(), String> {
    let up = |wait| lifted.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected);
    if up(Duration::ZERO) {
        return Ok(());
    }
    let Some(language) = keyboard(tongue) else {
        return Err(tr!(
            "To dictate in this language, add its keyboard in the Windows settings: Time & language"
        )
        .to_owned());
    };
    let before = panels();
    if before.iter().any(|p| p.main) {
        return Err(tr!("Windows voice typing is already open on the PC").to_owned());
    }
    // From here on everything goes back as it was, however it ends.
    let _keyboard = Keyboard::change(language);
    let mut away = Away {
        before,
        moved: Vec::new(),
    };
    win_h();
    let start = Instant::now();
    while !away.look() {
        if start.elapsed() > PATIENCE {
            return Err(tr!("Windows voice typing doesn’t open here").to_owned());
        }
        std::thread::sleep(FAST);
    }
    tell(Heard::Ready);
    while !up(LOOK) {
        // It closes by itself when another window comes to the front.
        if !away.look() {
            return Ok(());
        }
    }
    let end = Instant::now();
    while end.elapsed() < TAIL {
        away.look();
        std::thread::sleep(LOOK);
    }
    // If it had closed in the meantime, the same keys would open it.
    if away.look() {
        win_h();
    }
    // The last words are written a moment after.
    let end = Instant::now();
    while away.look() && end.elapsed() < LAST_WORDS {
        std::thread::sleep(LOOK);
    }
    Ok(())
}

/// The windows of voice typing, kept off the screen. Win+H uses the same ones: at the end it's
/// closed, and they go back to their place.
struct Away {
    before: Vec<Panel>,
    /// Where they were.
    moved: Vec<(Panel, RECT)>,
}

/// No screen gets here.
const FAR: i32 = -32_000;

impl Away {
    /// Moves the ones that appeared. Whether voice typing is open.
    fn look(&mut self) -> bool {
        let mut open = false;
        for panel in panels() {
            if self.before.contains(&panel) {
                continue;
            }
            open |= panel.main;
            let mut place = RECT::default();
            // SAFETY: the variable outlives the call.
            let read = unsafe { GetWindowRect(HWND(panel.window as _), &mut place) };
            if read.is_err() || place.left == FAR {
                continue;
            }
            put(&panel, FAR, FAR);
            if !self.moved.iter().any(|m| m.0 == panel) {
                self.moved.push((panel, place));
            }
        }
        open
    }
}

impl Drop for Away {
    fn drop(&mut self) {
        if self.look() {
            for (panel, _) in self.moved.iter().filter(|m| m.0.main) {
                if let Err(e) = close(HWND(panel.window as _)) {
                    tracing::warn!("voice typing can't be closed: {e}");
                }
            }
            let start = Instant::now();
            while self.look() && start.elapsed() < PATIENCE {
                std::thread::sleep(LOOK);
            }
        }
        for (panel, place) in &self.moved {
            put(panel, place.left, place.top);
        }
    }
}

fn put(panel: &Panel, x: i32, y: i32) {
    let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: numbers only; a window closed in the meantime makes the call fail.
    if let Err(e) = unsafe { SetWindowPos(HWND(panel.window as _), None, x, y, 0, 0, how) } {
        tracing::warn!("the window of voice typing can't be moved: {e}");
    }
}

/// Presses its own button.
fn close(window: HWND) -> windows::core::Result<()> {
    // SAFETY: COM is initialized on this thread; the arguments outlive the calls.
    unsafe {
        let all: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let name = VARIANT::from("CloseButton");
        let is = all.CreatePropertyCondition(UIA_AutomationIdPropertyId, &name)?;
        let mut last = None;
        loop {
            let inside = FindWindowExW(Some(window), last, PCWSTR::null(), PCWSTR::null())?;
            let button = all
                .ElementFromHandle(inside)
                .and_then(|e| e.FindFirst(TreeScope_Descendants, &is));
            if let Ok(button) = button {
                let press: IUIAutomationInvokePattern =
                    button.GetCurrentPatternAs(UIA_InvokePatternId)?;
                return press.Invoke();
            }
            last = Some(inside);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Panel {
    window: isize,
    /// The one with the microphone, and not the hint next to it.
    main: bool,
}

/// The windows of voice typing on the screen, and the few others of the same kind.
fn panels() -> Vec<Panel> {
    let mut all = Vec::new();
    for (window, main) in windows() {
        let mut cloaked = 0_u32;
        // SAFETY: the variable outlives the call, which gets its size.
        let read = unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        };
        // SAFETY: a number only.
        if read.is_ok() && cloaked == 0 && unsafe { IsWindowVisible(window) }.as_bool() {
            let window = window.0 as isize;
            all.push(Panel { window, main });
        }
    }
    all
}

/// Windows lists these only when searched one by one, not with `EnumWindows`.
fn windows() -> Vec<(HWND, bool)> {
    let mut all = Vec::new();
    for (class, program, main) in [
        (w!("ApplicationFrameWindow"), "explorer.exe", true),
        (w!("Xaml_WindowedPopupClass"), "textinputhost.exe", false),
    ] {
        let mut last = None;
        // SAFETY: the class is a constant; a window closed in the meantime ends the search.
        while let Ok(window) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } {
            if program_of(window).is_some_and(|p| p.ends_with(program)) {
                all.push((window, main));
            }
            last = Some(window);
        }
    }
    all
}

fn program_of(window: HWND) -> Option<String> {
    let mut pid = 0;
    let mut path = [0_u16; 260];
    let mut long = path.len() as u32;
    // SAFETY: the variables outlive the calls; the handle is closed at the end.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let process = windows::core::Owned::new(process);
        let path = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, path, &mut long).ok()?;
    }
    Some(String::from_utf16_lossy(&path[..long as usize]).to_lowercase())
}

/// Voice typing listens in the language of the keyboard in use: this one is changed while it
/// listens, in the window in front only.
struct Keyboard(Option<(isize, u16)>);

impl Keyboard {
    fn change(language: u16) -> Self {
        let (window, now) = in_use();
        if now == language {
            return Self(None);
        }
        activate(window, language);
        let start = Instant::now();
        while in_use().1 != language && start.elapsed() < Duration::from_millis(600) {
            std::thread::sleep(LOOK);
        }
        // Voice typing notices it a moment later.
        std::thread::sleep(Duration::from_millis(150));
        Self(Some((window, now)))
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        if let Some((window, before)) = self.0 {
            activate(window, before);
        }
    }
}

/// The window with the cursor, and the language of its keyboard.
fn in_use() -> (isize, u16) {
    // SAFETY: the structure outlives the call, and declares its size.
    unsafe {
        let front = GetForegroundWindow();
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let read = GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut info);
        let window = if read.is_ok() && !info.hwndFocus.is_invalid() {
            info.hwndFocus
        } else {
            front
        };
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, None));
        (window.0 as isize, language_of(layout))
    }
}

fn language_of(layout: HKL) -> u16 {
    layout.0 as usize as u16
}

fn layouts() -> Vec<HKL> {
    let mut all = [HKL::default(); 32];
    // SAFETY: the list outlives the call, which gets its length.
    let count = unsafe { GetKeyboardLayoutList(Some(&mut all)) };
    all[..count.max(0) as usize].to_vec()
}

/// Windows asks a window to change in this way too.
fn activate(window: isize, language: u16) {
    let Some(layout) = layouts().into_iter().find(|l| language_of(*l) == language) else {
        return;
    };
    let (window, layout) = (HWND(window as _), LPARAM(layout.0 as isize));
    // SAFETY: numbers only.
    if let Err(e) =
        unsafe { PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), layout) }
    {
        tracing::warn!("the keyboard can't be changed: {e}");
    }
}

/// The language of the keyboard that fits this one best.
fn keyboard(tongue: &str) -> Option<u16> {
    let known: Vec<(u16, String)> = layouts()
        .into_iter()
        .map(|l| (language_of(l), name_of(language_of(l))))
        .collect();
    let names: Vec<String> = known.iter().map(|k| k.1.clone()).collect();
    let best = closest(tongue, &names)?;
    known.into_iter().find(|k| k.1 == best).map(|k| k.0)
}

fn name_of(language: u16) -> String {
    let mut name = [0; 85];
    // SAFETY: the list outlives the call, which gets its length.
    let long = unsafe { LCIDToLocaleName(u32::from(language), Some(&mut name), 0) };
    String::from_utf16_lossy(&name[..(long - 1).max(0) as usize])
}

/// The same, or the same language of another country.
fn closest(tongue: &str, known: &[String]) -> Option<String> {
    let first = |tag: &str| tag.split('-').next().unwrap_or_default().to_lowercase();
    known
        .iter()
        .find(|k| k.eq_ignore_ascii_case(tongue))
        .or_else(|| known.iter().find(|k| first(k) == first(tongue)))
        .cloned()
}

fn win_h() {
    let key = |key, up| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if key == VK_LWIN {
                    KEYEVENTF_EXTENDEDKEY | up
                } else {
                    up
                },
                // The mark of Nexus' own keys (`nexus-bar`, `win.rs`).
                dwExtraInfo: 0x4E58_5553,
                ..Default::default()
            },
        },
    };
    let (down, up) = (Default::default(), KEYEVENTF_KEYUP);
    let all = [
        key(VK_LWIN, down),
        key(VK_H, down),
        key(VK_H, up),
        key(VK_LWIN, up),
    ];
    // SAFETY: the list lives for the whole call and declares its size.
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::print_stdout)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_language() {
        let known = ["en-US", "it-IT", "en-GB"].map(String::from);
        let closest = |tongue| closest(tongue, &known);
        assert_eq!(closest("en-gb").unwrap(), "en-GB");
        assert_eq!(closest("it").unwrap(), "it-IT");
        assert_eq!(closest("it-CH").unwrap(), "it-IT");
        assert_eq!(closest("de-DE"), None);
    }

    #[test]
    fn the_keyboards_have_a_name() {
        let all = layouts();
        println!("{all:?}, in use {:#x}", in_use().1);
        assert!(all.iter().all(|l| name_of(language_of(*l)).contains('-')));
    }

    /// Dictates twice in the window called "Prova di Nexus", and nowhere else.
    #[test]
    #[ignore = "opens the microphone and types"]
    fn it_dictates() {
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        let start = Instant::now();
        let clock = move || start.elapsed().as_millis();
        // SAFETY: constants and numbers only.
        let ours = || unsafe {
            let front = GetForegroundWindow();
            FindWindowW(None, w!("Prova di Nexus")).is_ok_and(|w| w == front)
        };
        while !ours() {
            assert!(start.elapsed() < Duration::from_secs(45), "no window");
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_millis(700));
        for _ in 0..2 {
            assert!(ours());
            println!(
                "{} press, keyboard {:#x}, {:?}",
                clock(),
                in_use().1,
                panels()
            );
            let (to, heard) = channel();
            let hearing = hear("it-IT", Box::new(move |h| drop(to.send((clock(), h)))));
            let held = Instant::now();
            while held.elapsed() < Duration::from_secs(8) {
                if let Ok(h) = heard.recv_timeout(Duration::from_millis(50)) {
                    println!("{h:?}, keyboard {:#x}, {:?}", in_use().1, panels());
                }
            }
            println!("{} lift", clock());
            drop(hearing);
            while let Ok(h) = heard.recv_timeout(Duration::from_secs(6)) {
                println!("{h:?}");
            }
            std::thread::sleep(Duration::from_millis(1500));
            println!(
                "{} after: keyboard {:#x}, {:?}",
                clock(),
                in_use().1,
                panels()
            );
        }
    }
}
