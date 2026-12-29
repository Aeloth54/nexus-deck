//! What apps ask the taskbar to draw on their icon: how far a download is, and a small picture such as
//! the number of messages. They look for the taskbar of Windows: while the bar is in front of it they
//! find this window, and what they say goes on to the real one.

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Mark {
    /// From 0 to 100.
    pub done: u8,
    pub state: State,
    /// The small picture, ready for the page.
    pub image: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    None,
    /// Nobody knows how long.
    Busy,
    Going,
    Failed,
    Paused,
}

/// Window → what is on its icon.
pub type Marks = BTreeMap<i64, Mark>;

static MARKS: Mutex<Marks> = Mutex::new(BTreeMap::new());

const VALUE: u32 = WM_USER + 64;
const STATE: u32 = WM_USER + 65;
const PICTURE: u32 = WM_USER + 79;
/// The messages with a name are numbers from here on.
const NAMED: u32 = 0xC000;

fn hear(marks: &mut Marks, what: u32, window: i64, long: isize, draw: impl Fn(isize) -> String) {
    let mark = marks.entry(window).or_default();
    match what {
        VALUE => {
            mark.done = (long.clamp(0, 0xffff) as f32 / 655.35).round() as u8;
            // As with Windows: a number alone is enough.
            if matches!(mark.state, State::None | State::Busy) {
                mark.state = State::Going;
            }
        }
        STATE => {
            mark.state = match long {
                1 => State::Busy,
                2 => State::Going,
                4 => State::Failed,
                8 => State::Paused,
                _ => State::None,
            }
        }
        _ => mark.image = if long == 0 { String::new() } else { draw(long) },
    }
    if mark.state == State::None {
        mark.done = 0;
    }
    if *mark == Mark::default() {
        marks.remove(&window);
    }
}

/// Without those of the windows that are gone.
pub fn now() -> Marks {
    let mut all = MARKS.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: Windows also accepts windows already closed.
    all.retain(|w, _| unsafe { IsWindow(Some(HWND(*w as isize as _))) }.as_bool());
    all.clone()
}

/// The window that listens, on the thread of `tray`, that is the one apps look for.
pub(crate) fn make(tray: HWND) {
    let class = w!("NexusTaskBand");
    let kind = WNDCLASSW {
        lpfnWndProc: Some(told),
        lpszClassName: class,
        ..Default::default()
    };
    // SAFETY: constant texts, and `told` lives as long as the program. The window ends with its owner.
    unsafe {
        RegisterClassW(&kind);
        let none = WINDOW_EX_STYLE(0);
        let made = CreateWindowExW(
            none,
            class,
            w!(""),
            WS_CHILD,
            0,
            0,
            0,
            0,
            Some(tray),
            None,
            None,
            None,
        );
        match made {
            Ok(window) => {
                for what in [VALUE, STATE, PICTURE] {
                    let _ = ChangeWindowMessageFilterEx(window, what, MSGFLT_ALLOW, None);
                }
                let _ = SetPropW(tray, w!("TaskbandHWND"), Some(HANDLE(window.0)));
            }
            Err(e) => tracing::warn!("the apps can't say how far they are: {e}"),
        }
    }
}

/// The real one.
fn of_windows() -> Option<HWND> {
    // SAFETY: a constant text.
    let its = unsafe { GetPropW(crate::tray::of_windows()?, w!("TaskbandHWND")) };
    (!its.is_invalid()).then_some(HWND(its.0))
}

unsafe extern "system" fn told(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let mine = matches!(what, VALUE | STATE | PICTURE);
    if mine {
        let draw = |icon| crate::tray::draw(icon).unwrap_or_default();
        let mut all = MARKS.lock().unwrap_or_else(PoisonError::into_inner);
        hear(&mut all, what, wide.0 as i64, long.0, draw);
        drop(all);
        crate::tray::stale();
    }
    // The others carry pieces of memory made for this program: Windows couldn't open them.
    if (mine || what >= NAMED)
        && let Some(real) = of_windows()
    {
        // SAFETY: numbers and handles, that are the same for every program.
        unsafe {
            SendMessageTimeoutW(real, what, wide, long, SMTO_ABORTIFHUNG, 1000, None);
        }
        return LRESULT(0);
    }
    // SAFETY: what arrives here goes to Windows as it is.
    unsafe { DefWindowProcW(window, what, wide, long) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_says_how_far_it_is() {
        let mut marks = Marks::new();
        let mut say = |what, long| {
            hear(&mut marks, what, 7, long, |i| format!("icon {i}"));
            marks.get(&7).cloned()
        };
        let now = say(VALUE, 0x4ccc);
        assert_eq!(now.map(|m| (m.done, m.state)), Some((30, State::Going)));
        assert_eq!(say(STATE, 4).map(|m| m.state), Some(State::Failed));
        assert_eq!(say(VALUE, 0xffff).map(|m| m.done), Some(100));
        assert_eq!(say(PICTURE, 5).map(|m| m.image), Some("icon 5".into()));
        assert_eq!(say(STATE, 0).map(|m| m.done), Some(0));
        assert_eq!(say(PICTURE, 0), None);
    }
}
