//! The colors of what is drawn here and not in a page. They follow the theme of Nexus.

use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::COLORREF;

#[derive(Clone, Copy)]
pub(crate) enum Part {
    Back,
    Line,
    Zone,
    Main,
}

static NOW: [AtomicU32; 4] = [
    AtomicU32::new(0x13161c),
    AtomicU32::new(0x262b35),
    AtomicU32::new(0x3b4250),
    AtomicU32::new(0xdcb86f),
];

/// Back, edge, zone and main color, as `0xrrggbb`.
pub fn set(colors: [u32; 4]) {
    for (slot, color) in NOW.iter().zip(colors) {
        slot.store(color, Ordering::Relaxed);
    }
}

pub(crate) fn of(part: Part) -> u32 {
    NOW[part as usize].load(Ordering::Relaxed)
}

/// Windows wants blue first.
pub(crate) fn reversed(color: u32) -> COLORREF {
    COLORREF(color.swap_bytes() >> 8)
}

/// Black or white, whichever is read on it.
pub(crate) fn text_on(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes().map(u32::from);
    if r * 3 + g * 6 + b > 1300 {
        0x17202b
    } else {
        0xeaedf2
    }
}
