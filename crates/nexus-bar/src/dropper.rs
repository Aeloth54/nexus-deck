//! Takes a color from the screen: a lens follows the mouse, a click copies the code of the point.

use crate::paint::{self, Part};
use std::cell::Cell;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Points of the screen in the lens, on each side, and how big each one is.
const POINTS: i32 = 13;
const BIG: i32 = 11;
const LENS: i32 = POINTS * BIG;
/// Room for the code, below.
const FOOT: i32 = 34;
/// From the mouse: the lens must not see itself.
const AWAY: i32 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    None,
    Taken,
    GaveUp,
}

thread_local! {
    static CHOICE: Cell<Choice> = const { Cell::new(Choice::None) };
}

/// The code of the color, now on the clipboard: `#1A2B3C`. Nothing if they gave up, with Esc or the
/// right button. It waits for them.
pub fn color() -> Option<String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) {
        return None;
    }
    // A thread of its own: the lens belongs to it, and Windows calls it for the mouse.
    let taken = std::thread::spawn(choose).join().ok().flatten();
    BUSY.store(false, Ordering::Relaxed);
    let code = code(taken?);
    if !crate::pick::copy(&code) {
        tracing::warn!("the clipboard is busy");
    }
    Some(code)
}

fn code(color: COLORREF) -> String {
    let [r, g, b, _] = color.0.to_le_bytes();
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn choose() -> Option<COLORREF> {
    // SAFETY: everything is made, used and closed on this thread, that reads its messages.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let lens = lens()
            .inspect_err(|e| tracing::error!("no lens: {e}"))
            .ok()?;
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0);
        let mut taken = None;
        // Without the hooks it could never end.
        if mouse.is_ok() && keys.is_ok() {
            SetTimer(Some(lens), 1, 15, None);
            let mut message = MSG::default();
            while CHOICE.get() == Choice::None && GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_TIMER {
                    taken = follow(lens);
                }
                DispatchMessageW(&message);
            }
        }
        for hook in [mouse, keys].into_iter().flatten() {
            let _ = UnhookWindowsHookEx(hook);
        }
        let _ = DestroyWindow(lens);
        taken.filter(|_| CHOICE.get() == Choice::Taken)
    }
}

unsafe fn lens() -> windows::core::Result<HWND> {
    static CLASS: Once = Once::new();
    let class = w!("NexusLens");
    // SAFETY: constant texts; Windows itself takes care of the messages.
    unsafe {
        CLASS.call_once(|| {
            let kind = WNDCLASSW {
                lpfnWndProc: Some(plain),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&kind);
        });
        // The mouse passes through it.
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (w, h) = (LENS, LENS + FOOT);
        let title = w!("");
        let window = CreateWindowExW(
            style, class, title, WS_POPUP, 0, 0, w, h, None, None, None, None,
        )?;
        SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
        // From here on it's the window that owns the shape.
        SetWindowRgn(
            window,
            Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, 16, 16)),
            false,
        );
        Ok(window)
    }
}

unsafe extern "system" fn plain(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // SAFETY: goes to Windows as it is.
    unsafe { DefWindowProcW(window, what, wide, long) }
}

/// Next to the mouse, on the side with room.
fn place(at: POINT, screen: RECT) -> (i32, i32) {
    let (w, h) = (LENS, LENS + FOOT);
    let side = |at: i32, size: i32, end: i32| match at + AWAY + size > end {
        true => at - AWAY - size,
        false => at + AWAY,
    };
    (side(at.x, w, screen.right), side(at.y, h, screen.bottom))
}

/// Draws what is around the mouse. The color under it.
unsafe fn follow(lens: HWND) -> Option<COLORREF> {
    // SAFETY: each thing made here is freed here; the variables outlive the calls.
    unsafe {
        let mut at = POINT::default();
        GetCursorPos(&mut at).ok()?;
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
        let (x, y) = place(at, info.rcMonitor);
        let all = GetDC(None);
        let color = GetPixel(all, at.x, at.y);
        let window = GetDC(Some(lens));
        let page = CreateCompatibleDC(Some(window));
        let paper = CreateCompatibleBitmap(window, LENS, LENS + FOOT);
        let before = SelectObject(page, paper.into());
        let (from, half) = (POINTS, POINTS / 2);
        SetStretchBltMode(page, COLORONCOLOR);
        let _ = StretchBlt(
            page,
            0,
            0,
            LENS,
            LENS,
            Some(all),
            at.x - half,
            at.y - half,
            from,
            from,
            SRCCOPY,
        );
        let fill = |area: RECT, color: u32| {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(page, &area, brush);
            let _ = DeleteObject(brush.into());
        };
        let area = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        // The point in the middle, that can be seen on any color.
        let c = half * BIG;
        for (out, color) in [(2, 0x0000_0000), (1, 0x00FF_FFFF)] {
            let brush = CreateSolidBrush(COLORREF(color));
            FrameRect(
                page,
                &area(c - out, c - out, c + BIG + out, c + BIG + out),
                brush,
            );
            let _ = DeleteObject(brush.into());
        }
        let back = paint::of(Part::Back);
        fill(area(0, LENS, LENS, LENS + FOOT), paint::reversed(back).0);
        fill(area(10, LENS + 9, 26, LENS + 25), color.0);
        let font = CreateFontW(
            17,
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(page, font.into());
        SetBkMode(page, TRANSPARENT);
        SetTextColor(page, paint::reversed(paint::text_on(back)));
        let text: Vec<u16> = code(color).encode_utf16().collect();
        let _ = TextOutW(page, 36, LENS + 8, &text);
        SelectObject(page, old);
        let _ = DeleteObject(font.into());

        let how = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // Or on its own color the lens would have no edge.
        let gray = CreateSolidBrush(paint::reversed(paint::of(Part::Zone)));
        let (w, h) = (LENS + 1, LENS + FOOT + 1);
        let edge = CreateRoundRectRgn(0, 0, w, h, 16, 16);
        let _ = FrameRgn(page, edge, gray, 2, 2);
        let _ = DeleteObject(edge.into());
        let _ = DeleteObject(gray.into());
        let _ = SetWindowPos(lens, Some(HWND_TOPMOST), x, y, 0, 0, how);
        let _ = BitBlt(window, 0, 0, LENS, LENS + FOOT, Some(page), 0, 0, SRCCOPY);
        SelectObject(page, before);
        let _ = DeleteObject(paper.into());
        let _ = DeleteDC(page);
        ReleaseDC(Some(lens), window);
        ReleaseDC(None, all);
        (color.0 != CLR_INVALID).then_some(color)
    }
}

unsafe extern "system" fn mouse(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    if code >= 0 {
        match wide.0 as u32 {
            // The app below must not see it. It ends when the button is let go.
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => return LRESULT(1),
            what @ (WM_LBUTTONUP | WM_RBUTTONUP) => {
                CHOICE.set(match what {
                    WM_LBUTTONUP => Choice::Taken,
                    _ => Choice::GaveUp,
                });
                return LRESULT(1);
            }
            _ => {}
        }
    }
    // SAFETY: the same arguments received from Windows.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

unsafe extern "system" fn key(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // SAFETY: for this hook Windows passes this structure.
    if code >= 0
        && unsafe { (*(long.0 as *const KBDLLHOOKSTRUCT)).vkCode } == u32::from(VK_ESCAPE.0)
    {
        if wide.0 as u32 == WM_KEYUP {
            CHOICE.set(Choice::GaveUp);
        }
        return LRESULT(1);
    }
    // SAFETY: the same arguments received from Windows.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_as_everywhere() {
        // Windows keeps blue first.
        assert_eq!(code(COLORREF(0x003C_2B1A)), "#1A2B3C");
    }

    #[test]
    fn the_lens_stays_on_the_screen_and_off_the_mouse() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        for at in [(0, 0), (1919, 0), (0, 1079), (1919, 1079), (960, 540)] {
            let (x, y) = place(POINT { x: at.0, y: at.1 }, screen);
            assert!(x >= 0 && y >= 0 && x + LENS <= 1920 && y + LENS + FOOT <= 1080);
            let seen = POINTS / 2;
            assert!(x > at.0 + seen || x + LENS < at.0 - seen);
        }
    }
}
