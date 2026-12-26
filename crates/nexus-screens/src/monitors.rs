//! The connected screens: position in pixels from Windows, measures in millimeters from the monitor
//! itself.

use nexus_config::{Panel, Place, Screens};
use nexus_text::tr;
use std::collections::BTreeMap;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

/// Windows pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Monitor {
    /// It stays the same after a restart too: monitor and output it's connected to.
    pub id: String,
    pub name: String,
    pub primary: bool,
    pub area: Area,
    /// Pixels for each point, as chosen in Windows.
    pub scale: f64,
    /// Where it is on the desk: as the user corrected it, or as worked out from Windows.
    pub place: Place,
    pub guessed: Place,
    pub panel: Panel,
}

/// A screen by the name Windows knows it now.
pub(crate) struct Handle {
    /// What Windows gives to point at it, as a number.
    pub handle: isize,
    pub id: String,
    pub name: String,
}

pub(crate) fn handles() -> Vec<Handle> {
    let all = found().into_iter().map(|(handle, m)| Handle {
        handle: handle.0 as isize,
        id: m.id,
        name: m.name,
    });
    all.collect()
}

pub fn list(wanted: &Screens) -> Vec<Monitor> {
    let mut found: Vec<Monitor> = found().into_iter().map(|(_, m)| m).collect();
    measure(&mut found, &wanted.places, &wanted.panels);
    found
}

/// From left to right.
fn found() -> Vec<(HMONITOR, Monitor)> {
    let mut found: Vec<(HMONITOR, Monitor)> = Vec::new();
    // SAFETY: Windows calls `each` only during this call, with the pointer to `found`.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(each),
            LPARAM(std::ptr::from_mut(&mut found) as isize),
        )
    };
    found.sort_by_key(|(_, m)| (m.area.x, m.area.y));
    found
}

/// Measures from inches, resolution and aspect ratio; positions as the user set them, or as in
/// Windows.
fn measure(
    found: &mut [Monitor],
    places: &BTreeMap<String, Place>,
    panels: &BTreeMap<String, Panel>,
) {
    let size = |m: &mut Monitor| {
        let pixels = (f64::from(m.area.w), f64::from(m.area.h));
        (m.place.w, m.place.h) = m.panel.size(pixels);
    };
    for monitor in &mut *found {
        monitor.panel = Panel {
            inches: monitor.place.inches(),
            ratio: String::new(),
        };
        size(monitor);
    }
    arrange(found);
    // Positions set by hand hold all together: mixed with the worked-out ones they would make the
    // screens overlap.
    let fixed: Option<Vec<Place>> = found
        .iter()
        .map(|m| places.get(&m.id).copied().filter(Place::is_sane))
        .collect();
    let guessed: Vec<Place> = found.iter().map(|m| m.guessed).collect();
    for (i, monitor) in found.iter_mut().enumerate() {
        if let Some(panel) = panels.get(&monitor.id).filter(|p| p.is_sane()) {
            monitor.panel = panel.clone();
        } else if let Some(fixed) = &fixed {
            // Measures corrected by hand before inches existed.
            monitor.panel.inches = fixed[i].inches();
        }
        size(monitor);
    }
    if let Some(mut fixed) = fixed {
        for (i, monitor) in found.iter().enumerate() {
            resize(&mut fixed, i, monitor.place.w, monitor.place.h);
        }
        for (monitor, place) in found.iter_mut().zip(fixed) {
            monitor.place = place;
        }
    } else {
        arrange(found);
    }
    for (monitor, guessed) in found.iter_mut().zip(guessed) {
        monitor.guessed = guessed;
    }
}

/// A screen changes size: those next to it move with it, and those aligned at the bottom stay
/// aligned at the bottom.
fn resize(places: &mut [Place], i: usize, w: f64, h: f64) {
    let old = places[i];
    let (dw, dh) = (w - old.w, h - old.h);
    let others = || places.iter().enumerate().filter(|(j, _)| *j != i);
    let near = |a: f64, b: f64| (a - b).abs() < 1.0;
    let from_bottom = others().any(|(_, p)| near(p.bottom(), old.bottom()))
        && !others().any(|(_, p)| near(p.y, old.y));
    for (j, place) in places.iter_mut().enumerate() {
        if j == i {
            (place.w, place.h) = (w, h);
            place.y -= if from_bottom { dh } else { 0.0 };
            continue;
        }
        if place.x > old.right() - 1.0 {
            place.x += dw;
        }
        if from_bottom && place.bottom() < old.y + 1.0 {
            place.y -= dh;
        } else if !from_bottom && place.y > old.bottom() - 1.0 {
            place.y += dh;
        }
    }
}

unsafe extern "system" fn each(handle: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
    // SAFETY: it's the pointer passed by `found`, alive and not used by others during the listing.
    let found = unsafe { &mut *(found.0 as *mut Vec<(HMONITOR, Monitor)>) };
    if let Some(monitor) = read(handle) {
        found.push((handle, monitor));
    }
    true.into()
}

fn read(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the extended structure begins with the simple one and declares its size.
    unsafe { GetMonitorInfoW(handle, std::ptr::from_mut(&mut info).cast::<MONITORINFO>()) }
        .ok()
        .ok()?;
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: the name comes from Windows and ends with a zero; the structure declares its size.
    let _ = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(info.szDevice.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
    };
    let text = |s: &[u16]| {
        let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
        String::from_utf16_lossy(&s[..end])
    };
    let r = info.monitorInfo.rcMonitor;
    let area = Area {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    };
    if area.w <= 0 || area.h <= 0 {
        return None;
    }
    let id = text(&device.DeviceID);
    let edid = edid(&id);
    // Without measures a common 96 dots per inch is assumed.
    let guess = |pixels: i32| f64::from(pixels) * 25.4 / 96.0;
    let (w, h) = edid
        .as_deref()
        .and_then(size)
        .unwrap_or((guess(area.w), guess(area.h)));
    // A screen rotated to portrait still declares its measures in landscape.
    let (w, h) = if (area.w < area.h) == (w < h) {
        (w, h)
    } else {
        (h, w)
    };
    let place = Place {
        x: 0.0,
        y: 0.0,
        w,
        h,
    };
    Some(Monitor {
        name: edid
            .as_deref()
            .and_then(name)
            .unwrap_or_else(|| tr!("Screen").into()),
        id: if id.is_empty() {
            text(&info.szDevice)
        } else {
            id
        },
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        area,
        scale: scale(handle),
        place,
        ..Default::default()
    })
}

fn scale(handle: HMONITOR) -> f64 {
    let (mut x, mut y) = (0, 0);
    // SAFETY: Windows writes only the two numbers.
    match unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y) } {
        Ok(()) if x > 0 => f64::from(x) / 96.0,
        _ => 1.0,
    }
}

/// The monitor's identity card. `id`: `\\?\DISPLAY#model#connection#{...}`.
fn edid(id: &str) -> Option<Vec<u8>> {
    let mut parts = id.split('#').skip(1);
    let (model, instance) = (parts.next()?, parts.next()?);
    let key = HSTRING::from(format!(
        "SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{model}\\{instance}\\Device Parameters"
    ));
    let mut data = vec![0u8; 1024];
    let mut length = data.len() as u32;
    // SAFETY: `length` is the size of the buffer; Windows replaces it with how much it wrote.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            w!("EDID"),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut length),
        )
    }
    .ok()
    .ok()?;
    data.truncate(length as usize);
    (data.len() >= 128).then_some(data)
}

/// Millimeters: exact from the first declared resolution, otherwise rounded to the centimeter.
fn size(edid: &[u8]) -> Option<(f64, f64)> {
    let timing = &edid[54..72];
    let (w, h) = (
        u32::from(timing[12]) | u32::from(timing[14] >> 4) << 8,
        u32::from(timing[13]) | u32::from(timing[14] & 15) << 8,
    );
    let round = (u32::from(edid[21]) * 10, u32::from(edid[22]) * 10);
    // Some monitors write the aspect ratio here (16×9 mm) instead of the measures.
    let precise = timing[..2] != [0, 0] && w.abs_diff(round.0) < 20 && h.abs_diff(round.1) < 20;
    let (w, h) = if precise { (w, h) } else { round };
    (w >= 50 && h >= 50).then_some((f64::from(w), f64::from(h)))
}

fn name(edid: &[u8]) -> Option<String> {
    let text = (54..126)
        .step_by(18)
        .map(|at| &edid[at..at + 18])
        .find(|d| d[..4] == [0, 0, 0, 0xFC])?;
    let name: String = text[5..]
        .iter()
        .take_while(|b| **b != b'\n' && **b != 0)
        .map(|b| char::from(*b))
        .collect();
    Some(name.trim().to_owned()).filter(|n| !n.is_empty())
}

/// Lines up the screens as in Windows, but with the real measures: starting from the primary one,
/// each touches its neighbor and keeps the same alignment.
pub fn arrange(monitors: &mut [Monitor]) {
    let Some(first) = monitors.iter().position(|m| m.primary).or(
        // It shouldn't happen, but a primary screen can always be chosen.
        (!monitors.is_empty()).then_some(0),
    ) else {
        return;
    };
    let mut placed = vec![first];
    let mut at = 0;
    while placed.len() < monitors.len() {
        let near = placed.get(at).copied();
        for i in 0..monitors.len() {
            if placed.contains(&i) {
                continue;
            }
            // Once the neighbors are done, those touching nobody are placed in proportion to the
            // primary.
            let from = near.unwrap_or(first);
            let (a, b) = (monitors[from].clone(), monitors[i].clone());
            let Some((x, y)) = beside(&a, &b).or_else(|| near.is_none().then(|| scaled(&a, &b)))
            else {
                continue;
            };
            (monitors[i].place.x, monitors[i].place.y) = (x, y);
            placed.push(i);
        }
        at += 1;
    }
    for monitor in monitors {
        monitor.guessed = monitor.place;
    }
}

fn beside(a: &Monitor, b: &Monitor) -> Option<(f64, f64)> {
    let (p, q) = (a.area, b.area);
    let align = |a0: i32, a1: i32, b0: i32, b1: i32, mm: f64, size: f64, other: f64| {
        if a0 == b0 {
            mm
        } else if a1 == b1 {
            mm + size - other
        } else {
            let middle = f64::from(b0 + b1) / 2.0 - f64::from(a0);
            mm + middle * size / f64::from(a1 - a0) - other / 2.0
        }
    };
    let (sa, sb) = (a.place, b.place);
    let y = || align(p.y, p.bottom(), q.y, q.bottom(), sa.y, sa.h, sb.h);
    let x = || align(p.x, p.right(), q.x, q.right(), sa.x, sa.w, sb.w);
    let rows = p.y < q.bottom() && q.y < p.bottom();
    let columns = p.x < q.right() && q.x < p.right();
    if rows && q.x == p.right() {
        Some((sa.right(), y()))
    } else if rows && q.right() == p.x {
        Some((sa.x - sb.w, y()))
    } else if columns && q.y == p.bottom() {
        Some((x(), sa.bottom()))
    } else if columns && q.bottom() == p.y {
        Some((x(), sa.y - sb.h))
    } else {
        None
    }
}

fn scaled(a: &Monitor, b: &Monitor) -> (f64, f64) {
    let scale = a.place.w / f64::from(a.area.w);
    (
        a.place.x + f64::from(b.area.x - a.area.x) * scale,
        a.place.y + f64::from(b.area.y - a.area.y) * scale,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    pub fn monitor(id: &str, area: [i32; 4], w: f64, h: f64) -> Monitor {
        let [x, y, pw, ph] = area;
        let place = Place {
            x: 0.0,
            y: 0.0,
            w,
            h,
        };
        Monitor {
            id: id.into(),
            name: id.into(),
            primary: (x, y) == (0, 0),
            area: Area { x, y, w: pw, h: ph },
            place,
            ..Default::default()
        }
    }

    /// A 34-inch between two 24s, aligned at the bottom.
    pub fn desk() -> Vec<Monitor> {
        let mut all = vec![
            monitor("sinistra", [-1920, 360, 1920, 1080], 530.0, 290.0),
            monitor("centro", [0, 0, 3440, 1440], 800.0, 340.0),
            monitor("destra", [3440, 360, 1920, 1080], 530.0, 290.0),
        ];
        arrange(&mut all);
        all
    }

    #[test]
    fn screens_are_lined_up_with_their_real_measures() {
        let places: Vec<_> = desk().iter().map(|m| (m.place.x, m.place.y)).collect();
        assert_eq!(places, [(-530.0, 50.0), (0.0, 0.0), (800.0, 50.0)]);
    }

    #[test]
    fn a_detached_or_higher_screen_still_finds_a_place() {
        let mut all = vec![
            monitor("centro", [0, 0, 1000, 1000], 500.0, 500.0),
            monitor("sopra", [0, -500, 500, 500], 100.0, 100.0),
            monitor("lontano", [5000, 0, 1000, 1000], 500.0, 500.0),
        ];
        arrange(&mut all);
        let places: Vec<_> = all.iter().map(|m| (m.place.x, m.place.y)).collect();
        assert_eq!(places, [(0.0, 0.0), (0.0, -100.0), (2500.0, 0.0)]);
    }

    fn measured(places: &[(&str, Place)], panels: &[(&str, f64)]) -> Vec<Place> {
        let mut all = desk();
        let places = places.iter().map(|(id, p)| ((*id).to_owned(), *p));
        let panels = panels.iter().map(|(id, inches)| {
            let panel = Panel {
                inches: *inches,
                ..Default::default()
            };
            ((*id).to_owned(), panel)
        });
        measure(&mut all, &places.collect(), &panels.collect());
        all.iter()
            .map(|m| Place {
                x: m.place.x.round(),
                y: m.place.y.round(),
                w: m.place.w.round(),
                h: m.place.h.round(),
            })
            .collect()
    }

    #[test]
    fn changing_the_inches_keeps_the_screens_side_by_side() {
        let auto = measured(&[], &[]);
        assert_eq!(
            (auto[1].w, auto[1].h),
            (801.0, 335.0),
            "34,2 pollici in 21:9"
        );
        assert_eq!(auto[0].right(), 0.0);
        let bigger = measured(&[], &[("sinistra", 27.0)]);
        assert_eq!((bigger[0].x, bigger[0].w), (-598.0, 598.0));
        assert_eq!(bigger[0].bottom(), bigger[1].bottom());

        // Moved by hand: the 34 grows and the one on the right stays attached to it, level at the
        // bottom.
        let place = |x, y, w, h| Place { x, y, w, h };
        let fixed = [
            ("sinistra", place(-600.0, 0.0, 531.0, 299.0)),
            ("centro", place(0.0, 0.0, 797.0, 334.0)),
            ("destra", place(797.0, 35.0, 531.0, 299.0)),
        ];
        let same = measured(&fixed, &[]);
        assert_eq!((same[0].x, same[2].x), (-600.0, 797.0));
        let wide = measured(&fixed, &[("destra", 27.0)]);
        assert_eq!((wide[2].x, wide[2].w), (797.0, 598.0));
        assert!((wide[2].bottom() - 334.0).abs() <= 1.0);
        let middle = measured(&fixed, &[("centro", 40.0)]);
        assert!((middle[2].x - middle[1].right()).abs() <= 1.0);
    }

    #[test]
    fn measures_are_read_from_the_monitor() {
        let mut edid = vec![0u8; 128];
        (edid[21], edid[22]) = (80, 34);
        assert_eq!(size(&edid), Some((800.0, 340.0)));
        // 797 × 334 mm in the first resolution.
        edid[54] = 1;
        (edid[66], edid[67], edid[68]) = (0x1D, 0x4E, 0x31);
        assert_eq!(size(&edid), Some((797.0, 334.0)));
        // Only the aspect ratio: the centimeters count.
        (edid[66], edid[67], edid[68]) = (16, 9, 0);
        assert_eq!(size(&edid), Some((800.0, 340.0)));
        edid[72..90].copy_from_slice(b"\0\0\0\xFC\0Odyssey G5\n  ");
        assert_eq!(name(&edid).unwrap(), "Odyssey G5");
    }

    #[test]
    #[ignore = "reads the real screens"]
    fn real_screens() {
        for m in list(&Screens::default()) {
            println!("{} {} {:?} {:?}", m.id, m.name, m.area, m.place);
        }
    }
}
