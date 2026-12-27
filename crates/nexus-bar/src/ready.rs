//! Ready texts: a short word such as `;mail` becomes a longer text, in any app. Only the last letters
//! typed are looked at, in memory: they are never written anywhere.

use nexus_config::Ready;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// After this long a word begun is forgotten.
const PAUSE: Duration = Duration::from_secs(4);

static TEXTS: Mutex<Vec<Ready>> = Mutex::new(Vec::new());
static THREAD: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static TYPED: RefCell<Typed> = const { RefCell::new(Typed::new()) };
}

/// Without texts nothing is listened to.
pub fn set(texts: Vec<Ready>) {
    let any = !texts.is_empty();
    *TEXTS.lock().unwrap_or_else(PoisonError::into_inner) = texts;
    if !any {
        let thread = THREAD.swap(0, Ordering::Relaxed);
        if thread != 0 {
            // SAFETY: a message without pointers; if the thread is gone it fails.
            let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
        return;
    }
    if THREAD.load(Ordering::Relaxed) != 0 {
        return;
    }
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: `hear` lives as long as the program; Windows calls it on this thread, which reads
        // its messages and removes it before ending. The first call makes the queue for `set`.
        unsafe {
            let mut message = MSG::default();
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
            let _ = ready.send(());
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hear), None, 0) {
                Ok(hook) => hook,
                Err(e) => {
                    THREAD.store(0, Ordering::Relaxed);
                    return tracing::error!("the ready texts can't listen: {e}");
                }
            };
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    let _ = wait.recv();
}

/// The last letters, in the same window and without a pause.
struct Typed {
    letters: String,
    window: isize,
    last: Option<Instant>,
}

impl Typed {
    const fn new() -> Self {
        Self {
            letters: String::new(),
            window: 0,
            last: None,
        }
    }

    /// A letter. The text to write, and how many letters to take away before: this one still has to
    /// be written, and won't be.
    fn add(&mut self, new: &str, window: isize, texts: &[Ready]) -> Option<(usize, String)> {
        let old = self.last.is_none_or(|l| l.elapsed() > PAUSE);
        if old || self.window != window {
            self.letters.clear();
        }
        (self.window, self.last) = (window, Some(Instant::now()));
        self.letters.push_str(new);
        let extra = self.letters.chars().count().saturating_sub(Ready::LONG);
        self.letters = self.letters.chars().skip(extra).collect();
        // The longest: `;mail2` ends like `2`.
        let found = texts
            .iter()
            .filter(|t| self.letters.ends_with(&t.key))
            .max_by_key(|t| t.key.len())?;
        self.letters.clear();
        let before = found
            .key
            .chars()
            .count()
            .saturating_sub(new.chars().count());
        Some((before, found.text.clone()))
    }
}

unsafe extern "system" fn hear(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wide.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: for this hook Windows passes this structure.
        let key = unsafe { &*(long.0 as *const KBDLLHOOKSTRUCT) };
        if key.dwExtraInfo != crate::win::MINE && typed(key) {
            return LRESULT(1);
        }
    }
    // SAFETY: the same arguments received from Windows.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

/// Whether a text takes the place of this letter.
fn typed(key: &KBDLLHOOKSTRUCT) -> bool {
    TYPED.with_borrow_mut(|typed| {
        let code = VIRTUAL_KEY(key.vkCode as u16);
        if matches!(
            code,
            VK_SHIFT
                | VK_LSHIFT
                | VK_RSHIFT
                | VK_CAPITAL
                | VK_CONTROL
                | VK_LCONTROL
                | VK_RCONTROL
                | VK_MENU
                | VK_LMENU
                | VK_RMENU
        ) {
            return false;
        }
        if code == VK_BACK {
            typed.letters.pop();
            return false;
        }
        // With a click the cursor may be somewhere else.
        // SAFETY: numbers only.
        let clicked = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } & 1 != 0;
        if clicked {
            typed.letters.clear();
        }
        let (Some(letter), window) = letter(key) else {
            typed.letters.clear();
            return false;
        };
        let texts = TEXTS.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((before, text)) = typed.add(&letter, window, &texts) else {
            return false;
        };
        // The keyboard waits for this function.
        std::thread::spawn(move || {
            // There it might be part of the password.
            if in_password() {
                crate::win::write(&letter);
            } else {
                write(before, &text);
            }
        });
        true
    })
}

/// What that key writes in the window in front. Nothing for arrows, Enter, shortcuts.
fn letter(key: &KBDLLHOOKSTRUCT) -> (Option<String>, isize) {
    // SAFETY: the lists live for the whole call and declare their size.
    unsafe {
        let front = GetForegroundWindow();
        let held = |k: VIRTUAL_KEY| GetAsyncKeyState(i32::from(k.0)) < 0;
        let (ctrl, alt) = (held(VK_CONTROL), held(VK_MENU));
        // Together they are AltGr.
        if ctrl != alt || held(VK_LWIN) || held(VK_RWIN) {
            return (None, front.0 as isize);
        }
        let mut keys = [0_u8; 256];
        for k in [VK_SHIFT, VK_CONTROL, VK_MENU] {
            keys[usize::from(k.0)] = if held(k) { 0x80 } else { 0 };
        }
        keys[usize::from(VK_CAPITAL.0)] = (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) as u8;
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(front, None));
        let mut text = [0_u16; 8];
        // 4: an accent already typed stays there for the app.
        let long = ToUnicodeEx(key.vkCode, key.scanCode, &keys, &mut text, 4, Some(layout));
        let text = usize::try_from(long)
            .ok()
            .map(|n| String::from_utf16_lossy(&text[..n]));
        let good = text.filter(|t| !t.is_empty() && !t.contains(char::is_control));
        (good, front.0 as isize)
    }
}

/// Whether what is typed can't be seen.
fn in_password() -> bool {
    // SAFETY: on a thread of ours; the second time it changes nothing.
    let known = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .and_then(|all| all.GetFocusedElement())
            .and_then(|field| field.CurrentIsPassword())
    };
    known.is_ok_and(|yes| yes.as_bool())
}

fn write(before: usize, text: &str) {
    for _ in 0..before {
        crate::win::press(&[VK_BACK]);
    }
    // In a chat Enter would send it: more lines are pasted.
    if text.contains('\n') {
        return crate::pick::insert(text);
    }
    crate::win::write(text);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn type_all(typed: &mut Typed, text: &str, texts: &[Ready]) -> Option<(usize, String)> {
        let mut done = None;
        for c in text.chars() {
            done = typed.add(&c.to_string(), 1, texts);
        }
        done
    }

    #[test]
    fn a_word_becomes_its_text() {
        let texts = [(";mail", "a@b.c"), (";s", "Regards")].map(|(key, text)| Ready {
            key: key.into(),
            text: text.into(),
        });
        let mut typed = Typed::new();
        let done = type_all(&mut typed, "to ;mail", &texts);
        assert_eq!(done.unwrap(), (4, "a@b.c".into()));
        // Used once.
        assert_eq!(type_all(&mut typed, "ail", &texts), None);
        assert_eq!(type_all(&mut typed, ";s", &texts).unwrap().0, 1);
        // Begun in another window.
        type_all(&mut typed, ";mai", &texts);
        assert_eq!(typed.add("l", 2, &texts), None);
        // Longer than any word: only the end is kept.
        type_all(&mut typed, &"x".repeat(500), &texts);
        assert!(typed.letters.len() <= Ready::LONG);
    }
}
