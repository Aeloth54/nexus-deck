//! Windows drawn small and alive inside the bar, by Windows itself: Nexus never sees them.

use crate::strip::Strip;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{HWND, RECT, SIZE};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;

struct Small {
    bar: isize,
    id: i64,
    /// The number Windows gave it.
    thumb: isize,
}

static ALL: Mutex<Vec<Small>> = Mutex::new(Vec::new());

/// The windows to draw on this bar and where, in points inside the page. Those no longer in the list
/// go away. To call on the thread of the bar.
pub fn show(bar: isize, views: &[(i64, [f64; 4])]) {
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|s| {
        let stays = s.bar != bar || views.iter().any(|(id, _)| *id == s.id);
        if !stays {
            // SAFETY: a number that Windows gave and wasn't given back yet.
            let _ = unsafe { DwmUnregisterThumbnail(s.thumb) };
        }
        stays
    });
    for (id, place) in views {
        let there = all.iter().find(|s| s.bar == bar && s.id == *id);
        let thumb = there.map(|s| s.thumb).or_else(|| {
            let (to, from) = (HWND(bar as _), HWND(*id as isize as _));
            // SAFETY: Windows checks both windows; a closed one only makes it fail.
            let thumb = unsafe { DwmRegisterThumbnail(to, from) }.ok()?;
            all.push(Small {
                bar,
                id: *id,
                thumb,
            });
            Some(thumb)
        });
        let Some(thumb) = thumb else { continue };
        let room = Strip::inside(bar, *place).unwrap_or_else(|| pixels(bar, *place));
        // SAFETY: the structure lives for the whole call and says which parts of it count.
        unsafe {
            let size = DwmQueryThumbnailSourceSize(thumb).unwrap_or_default();
            let look = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                rcDestination: fit(size, room),
                fVisible: true.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(thumb, &look);
        }
    }
}

/// The same, in a window that isn't a strip.
fn pixels(window: isize, [x, y, w, h]: [f64; 4]) -> RECT {
    // SAFETY: no pointers; Windows also accepts windows already closed.
    let dpi = unsafe { GetDpiForWindow(HWND(window as _)) }.max(96);
    let n = |v: f64| (v * f64::from(dpi) / 96.0).round() as i32;
    RECT {
        left: n(x),
        top: n(y),
        right: n(x + w),
        bottom: n(y + h),
    }
}

/// As big as it can be in that room without changing shape, in the middle. Never bigger than it is.
fn fit(size: SIZE, room: RECT) -> RECT {
    let (w, h) = (room.right - room.left, room.bottom - room.top);
    if size.cx <= 0 || size.cy <= 0 {
        return room;
    }
    let by = (f64::from(w) / f64::from(size.cx))
        .min(f64::from(h) / f64::from(size.cy))
        .min(1.0);
    let (fw, fh) = (
        (f64::from(size.cx) * by) as i32,
        (f64::from(size.cy) * by) as i32,
    );
    let (left, top) = (room.left + (w - fw) / 2, room.top + (h - fh) / 2);
    RECT {
        left,
        top,
        right: left + fw,
        bottom: top + fh,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_its_shape() {
        let room = RECT {
            left: 10,
            top: 10,
            right: 210,
            bottom: 110,
        };
        let r = fit(SIZE { cx: 1000, cy: 1000 }, room);
        assert_eq!((r.left, r.top, r.right, r.bottom), (60, 10, 160, 110));
        let small = fit(SIZE { cx: 20, cy: 20 }, room);
        assert_eq!((small.left, small.right), (100, 120));
    }
}
