//! The Win key pressed alone, and Ctrl+Esc and Win+S, that do the same; Win+R, for a command; Win+V,
//! for what was copied; Win+X, Win+A, Win+N, Win+T and Win+B, for what Windows has on its taskbar; Win+Q, for the selected text, and Win+Shift+Q, for a piece of the screen; Win+Shift+T and Win+Shift+C, for its text and its colors; Win+Tab, for the desktops; Win+1 to Win+9, for the apps on the bar; Alt+Tab. Other keys stay with Windows.

use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_A, VK_B,
    VK_C, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_INSERT, VK_LEFT, VK_LMENU, VK_LWIN, VK_MENU, VK_N,
    VK_Q, VK_R, VK_RIGHT, VK_RMENU, VK_RWIN, VK_S, VK_SHIFT, VK_T, VK_TAB, VK_UP, VK_V, VK_X,
};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Menu,
    /// Win+S.
    Search,
    /// Win+X: the menu of the Start button.
    Power,
    /// Win+A.
    Quick,
    /// Win+N.
    Notices,
    /// Win+T: the keyboard goes to the apps.
    Apps,
    /// Win+B: to the icons next to the clock.
    Icons,
    /// Win+R.
    Command,
    /// Win+V.
    Clips,
    /// Win+Q.
    Ask,
    /// Win+Shift+Q.
    Look,
    /// Win+Shift+T: the text of a piece of the screen.
    Text,
    /// Win+Shift+C: a color of the screen.
    Color,
    /// Win+Tab.
    Desks,
    /// Win+1 is 0.
    App(usize),
    /// Alt+Tab, and again while Alt is held.
    Switch {
        back: bool,
    },
    /// Alt was let go: that window.
    Switched,
    /// Esc in the meantime.
    Stay,
}

type Pressed = Box<dyn Fn(Wanted) -> bool + Send>;

static PRESSED: Mutex<Option<Pressed>> = Mutex::new(None);
static KEY: Mutex<Key> = Mutex::new(Key::new());
static THREAD: AtomicU32 = AtomicU32::new(0);

/// Marks the keys pressed by `press`.
pub(crate) const MINE: usize = 0x4E58_5553;

/// Whether the key went down and up with nothing in between.
struct Key {
    down: bool,
    alone: bool,
    since: u32,
}

impl Key {
    const fn new() -> Self {
        Self {
            down: false,
            alone: false,
            since: 0,
        }
    }

    /// `true` when it's released after being alone. `time` is in milliseconds.
    fn hear(&mut self, win: bool, down: bool, time: u32) -> bool {
        match (win, down) {
            (true, true) => {
                // Held down it repeats. After a longer pause it's a new press: with Win+L the
                // release ends up on the lock screen.
                if !self.down || time.wrapping_sub(self.since) > 1500 {
                    (self.down, self.alone) = (true, true);
                }
                self.since = time;
                false
            }
            (true, false) => std::mem::take(&mut self.down) && self.alone,
            (false, down) => {
                self.alone &= !down;
                false
            }
        }
    }
}

/// `pressed` says whether the bar takes care of it; otherwise it stays with Windows. It must be quick:
/// the whole keyboard waits for it.
pub fn start(pressed: impl Fn(Wanted) -> bool + Send + 'static) {
    if THREAD.load(Ordering::Relaxed) != 0 {
        return;
    }
    *PRESSED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(pressed));
    std::thread::spawn(|| {
        // SAFETY: `hear` lives as long as the program; Windows calls it on this thread, which
        // reads its messages below and removes it before ending.
        unsafe {
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hear), None, 0) {
                Ok(hook) => hook,
                Err(e) => return tracing::error!("the Win key stays with Windows: {e}"),
            };
            THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(hook);
        }
    });
}

pub fn stop() {
    let thread = THREAD.swap(0, Ordering::Relaxed);
    if thread != 0 {
        // SAFETY: a message without pointers; if the thread is gone it fails.
        let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn hear(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for this hook Windows passes this structure.
        let key = unsafe { &*(long.0 as *const KBDLLHOOKSTRUCT) };
        // Those of other programs count: they may be a key moved elsewhere with PowerToys or by the
        // keyboard's own software.
        if key.dwExtraInfo != MINE {
            let win = [VK_LWIN.0, VK_RWIN.0].contains(&(key.vkCode as u16));
            let down = matches!(wide.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let alone = KEY
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .hear(win, down, key.time);
            let pressed = PRESSED.lock().unwrap_or_else(PoisonError::into_inner);
            let is = |k: VIRTUAL_KEY| key.vkCode == u32::from(k.0);
            if switching(key.vkCode as u16, down, |w| {
                pressed.as_ref().is_some_and(|p| p(w))
            }) {
                return LRESULT(1);
            }
            let shifted = match VIRTUAL_KEY(key.vkCode as u16) {
                VK_Q => Some(Wanted::Look),
                VK_T => Some(Wanted::Text),
                VK_C => Some(Wanted::Color),
                _ => None,
            }
            .filter(|_| only(LOOK) && [WIN, SHIFT].into_iter().all(some));
            let with_win = shifted.or_else(|| with_win(key.vkCode));
            if with_win.is_some() || is(VK_ESCAPE) {
                static HELD: AtomicBool = AtomicBool::new(false);
                if !down {
                    HELD.store(false, Ordering::Relaxed);
                } else if HELD.load(Ordering::Relaxed) {
                    // Held down it repeats.
                    return LRESULT(1);
                } else if (shifted.is_some() || only(if with_win.is_some() { WIN } else { CTRL }))
                    && pressed
                        .as_ref()
                        .is_some_and(|p| p(with_win.unwrap_or(Wanted::Menu)))
                {
                    HELD.store(true, Ordering::Relaxed);
                    if with_win.is_some() {
                        // Windows doesn't see the letter: its menu would open.
                        blank();
                    }
                    return LRESULT(1);
                }
            }
            if alone && pressed.as_ref().is_some_and(|p| p(Wanted::Menu)) {
                blank();
            }
        }
    }
    // SAFETY: what arrived is passed on as it is.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

/// Alt+Tab, until Alt is let go. `true` if Windows must not see the key.
fn switching(key: u16, down: bool, wanted: impl Fn(Wanted) -> bool) -> bool {
    static ON: AtomicBool = AtomicBool::new(false);
    let on = ON.load(Ordering::Relaxed);
    // SAFETY: numbers only.
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    match VIRTUAL_KEY(key) {
        VK_TAB if down => {
            // With Ctrl it stays open, and AltGr is Ctrl and Alt.
            let alt = held(VK_MENU) && ![VK_CONTROL, VK_LWIN, VK_RWIN].into_iter().any(held);
            let back = held(VK_SHIFT);
            let mine = alt && wanted(Wanted::Switch { back });
            ON.store(mine, Ordering::Relaxed);
            mine
        }
        VK_LEFT | VK_UP if on && down => wanted(Wanted::Switch { back: true }),
        VK_RIGHT | VK_DOWN if on && down => wanted(Wanted::Switch { back: false }),
        VK_ESCAPE if on && down => {
            ON.store(false, Ordering::Relaxed);
            wanted(Wanted::Stay);
            blank();
            true
        }
        VK_MENU | VK_LMENU | VK_RMENU if on && !down => {
            ON.store(false, Ordering::Relaxed);
            // For the window in front Alt wasn't pressed alone, or its menu would open.
            blank();
            wanted(Wanted::Switched);
            false
        }
        _ => false,
    }
}

/// Whether Alt is held now.
pub fn alt() -> bool {
    // SAFETY: numbers only.
    unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) < 0 }
}

/// The tool of Windows for pictures and videos of the screen.
pub fn picture(film: bool) {
    press(&[VK_LWIN, VK_SHIFT, if film { VK_R } else { VK_S }]);
}

/// What a key does together with Win.
fn with_win(key: u32) -> Option<Wanted> {
    match VIRTUAL_KEY(key as u16) {
        VK_S => Some(Wanted::Search),
        VK_X => Some(Wanted::Power),
        VK_A => Some(Wanted::Quick),
        VK_N => Some(Wanted::Notices),
        VK_T => Some(Wanted::Apps),
        VK_B => Some(Wanted::Icons),
        VK_R => Some(Wanted::Command),
        VK_V => Some(Wanted::Clips),
        VK_Q => Some(Wanted::Ask),
        VK_TAB => Some(Wanted::Desks),
        VIRTUAL_KEY(n @ 0x31..=0x39) => Some(Wanted::App(usize::from(n - 0x31))),
        _ => None,
    }
}

const CTRL: &[VIRTUAL_KEY] = &[VK_CONTROL];
const WIN: &[VIRTUAL_KEY] = &[VK_LWIN, VK_RWIN];
const SHIFT: &[VIRTUAL_KEY] = &[VK_SHIFT];
const LOOK: &[VIRTUAL_KEY] = &[VK_LWIN, VK_RWIN, VK_SHIFT];

fn some(keys: &[VIRTUAL_KEY]) -> bool {
    // SAFETY: numbers only.
    let held = |key: &VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    keys.iter().any(held)
}

/// One of these is held and none of the others: Ctrl+Shift+Esc is the Task Manager, Win+Shift+S
/// takes a picture of the screen.
fn only(keys: &[VIRTUAL_KEY]) -> bool {
    let mut all = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].to_vec();
    all.retain(|k| !keys.contains(k));
    some(keys) && !some(&all)
}

/// Presses these keys together, for Windows or for the window in front.
pub(crate) fn press(keys: &[VIRTUAL_KEY]) {
    let key = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: match (up, matches!(key, VK_LWIN | VK_LEFT | VK_RIGHT | VK_INSERT)) {
                    (false, false) => KEYBD_EVENT_FLAGS(0),
                    (false, true) => KEYEVENTF_EXTENDEDKEY,
                    (true, false) => KEYEVENTF_KEYUP,
                    (true, true) => KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY,
                },
                dwExtraInfo: MINE,
                ..Default::default()
            },
        },
    };
    let mut all: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).collect();
    all.extend(keys.iter().rev().map(|k| key(*k, true)));
    // SAFETY: the list lives for the whole call and declares its size.
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

/// Writes a line in the window in front, whatever the keyboard.
pub(crate) fn write(text: &str) {
    let key = |unit: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: unit,
                dwFlags: match up {
                    true => KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    false => KEYEVENTF_UNICODE,
                },
                dwExtraInfo: MINE,
                ..Default::default()
            },
        },
    };
    let all: Vec<INPUT> = text
        .encode_utf16()
        .flat_map(|u| [key(u, false), key(u, true)])
        .collect();
    // All at once some apps lose a few.
    for part in all.chunks(40) {
        // SAFETY: the list lives for the whole call and declares its size.
        unsafe { SendInput(part, size_of::<INPUT>() as i32) };
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

/// A key that does nothing, in between: for Windows the Win key was no longer alone.
fn blank() {
    press(&[VIRTUAL_KEY(0xE8)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_win_key_alone() {
        let mut key = Key::new();
        assert!(!key.hear(true, true, 0));
        assert!(!key.hear(true, true, 500), "held down");
        assert!(key.hear(true, false, 600));
        // Win+E, with the E released after.
        key.hear(true, true, 1000);
        key.hear(false, true, 1100);
        assert!(!key.hear(true, false, 1200));
        assert!(!key.hear(false, false, 1300));
        // Win+L: the release never arrives.
        key.hear(true, true, 2000);
        key.hear(false, true, 2100);
        key.hear(true, true, 9000);
        assert!(key.hear(true, false, 9100));
        assert!(!key.hear(true, false, 9200));
    }
}
