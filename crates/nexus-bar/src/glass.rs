//! Windows blurs what is behind a window, but always the whole of it: a bar cut to a shape gets a
//! plate of glass of its own behind each part.

use std::ffi::c_void;
use std::mem::{size_of, size_of_val, transmute};
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, s, w};

/// `0xaabbggrr`. Its color decides how bright the glass gets: this one stops at 84 of 255 on a white
/// window, and white can be read on it. A thin one lets the colors behind through.
const TINT: u32 = 0x303c_2a1e;
/// The title of a window of glass.
const TITLE: u32 = 0x003c_2a1e;

/// `ACCENT_POLICY`: the documented blur turns gray when the window isn't the active one, and the
/// bar never is.
#[repr(C)]
struct Accent {
    state: i32,
    flags: i32,
    tint: u32,
    animation: i32,
}
const OFF: i32 = 0;
const ACRYLIC: i32 = 4;

/// `WINDOWCOMPOSITIONATTRIBDATA`
#[repr(C)]
struct Attribute {
    what: i32,
    value: *mut c_void,
    size: usize,
}
const ACCENT_POLICY: i32 = 19;

type SetAttribute = unsafe extern "system" fn(HWND, *mut Attribute) -> BOOL;

/// Not in the headers of Windows: without it there is simply no blur.
fn set_attribute() -> Option<SetAttribute> {
    static FOUND: OnceLock<Option<SetAttribute>> = OnceLock::new();
    // SAFETY: constant names; the type is the one every version of Windows 10 and 11 has.
    *FOUND.get_or_init(|| unsafe {
        let user = GetModuleHandleW(w!("user32.dll")).ok()?;
        let found = GetProcAddress(user, s!("SetWindowCompositionAttribute"))?;
        Some(transmute::<
            unsafe extern "system" fn() -> isize,
            SetAttribute,
        >(found))
    })
}

fn blur(window: HWND, on: bool) {
    let mut accent = Accent {
        state: if on { ACRYLIC } else { OFF },
        flags: 2,
        tint: TINT,
        animation: 0,
    };
    let mut data = Attribute {
        what: ACCENT_POLICY,
        value: (&raw mut accent).cast(),
        size: size_of::<Accent>(),
    };
    if let Some(set) = set_attribute() {
        // SAFETY: both structures live for the whole call.
        let _ = unsafe { set(window, &mut data) };
    }
}

/// A whole window of glass, where its page is clear.
pub fn behind(window: isize, on: bool) {
    let window = HWND(window as _);
    blur(window, on);
    let title = if on { TITLE } else { DWMWA_COLOR_DEFAULT };
    let size = size_of_val(&title) as u32;
    // SAFETY: a pointer valid for the call.
    let _ = unsafe {
        DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&raw const title).cast(), size)
    };
}

unsafe extern "system" fn plain(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    match what {
        // The bar is just above, and answers for it.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: the same arguments, passed on.
        _ => unsafe { DefWindowProcW(window, what, wide, long) },
    }
}

fn plate() -> Option<HWND> {
    static CLASS: OnceLock<u16> = OnceLock::new();
    let class = w!("NexusGlass");
    // SAFETY: constant texts, and `plain` lives as long as the program.
    unsafe {
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(plain),
                lpszClassName: class,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                ..Default::default()
            })
        });
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let made = CreateWindowExW(
            style,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        );
        let window = made
            .inspect_err(|e| tracing::warn!("no glass behind the bar: {e}"))
            .ok()?;
        let line = DWMWA_COLOR_NONE;
        let size = size_of_val(&line) as u32;
        let _ = DwmSetWindowAttribute(window, DWMWA_BORDER_COLOR, (&raw const line).cast(), size);
        blur(window, true);
        Some(window)
    }
}

/// The plates of one bar. All on the thread of its window.
#[derive(Default)]
pub(crate) struct Plates(Vec<HWND>);

impl Plates {
    /// One for each place, in pixels of the screen, right behind `bar`. The flag: round corners.
    pub fn put(&mut self, bar: HWND, places: &[(RECT, bool)]) {
        while self.0.len() > places.len() {
            if let Some(window) = self.0.pop() {
                destroy(window);
            }
        }
        while self.0.len() < places.len() {
            let Some(window) = plate() else { return };
            self.0.push(window);
        }
        for (window, (r, round)) in self.0.iter().zip(places) {
            let corner = if *round {
                DWMWCP_ROUND
            } else {
                DWMWCP_DONOTROUND
            };
            let size = size_of_val(&corner) as u32;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            // SAFETY: windows of this thread and a pointer valid for the call.
            unsafe {
                let what = DWMWA_WINDOW_CORNER_PREFERENCE;
                let _ = DwmSetWindowAttribute(*window, what, (&raw const corner).cast(), size);
                let _ = SetWindowPos(*window, Some(bar), r.left, r.top, w, h, how);
            }
        }
    }

    /// The bar went above or below other windows.
    pub fn follow(&self, bar: HWND) {
        let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        for window in &self.0 {
            // SAFETY: no pointers.
            let _ = unsafe { SetWindowPos(*window, Some(bar), 0, 0, 0, 0, still) };
        }
    }
}

impl Drop for Plates {
    fn drop(&mut self) {
        self.0.drain(..).for_each(destroy);
    }
}

fn destroy(window: HWND) {
    // SAFETY: a window made here, on this thread.
    let _ = unsafe { DestroyWindow(window) };
}
