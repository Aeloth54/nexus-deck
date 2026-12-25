//! The virtual desktops of Windows: which there are, going from one to another, and moving a window.
//!
//! Windows only lets programs read them. Going there and moving windows use the same parts that its
//! taskbar uses, which change with its versions: they are asked for by their number, so with another
//! version they are simply not found, and then the keys of Windows do what they can.

use crate::reg::{Key, Turn, watch};
use serde::Serialize;
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    IServiceProvider,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_CONTROL, VK_D, VK_F4, VK_LEFT, VK_LWIN, VK_RIGHT,
};
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::core::{GUID, HRESULT, IUnknown, Interface};
use windows_core::interface;

const PLACE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops";
const SHELL: GUID = GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);
const MANAGER: GUID = GUID::from_u128(0xc5e0cdca_7b6e_41b2_9fc4_d93975cc467b);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Desks {
    /// Empty if it was never given one.
    pub names: Vec<String>,
    pub now: usize,
}

static TURN: Turn = Turn::new();

/// Calls `changed` with the desktops, now and every time they change.
pub fn start(mut changed: impl FnMut(Desks) + Send + 'static) {
    let Some(turn) = TURN.start() else { return };
    std::thread::spawn(move || {
        let mut sent = None;
        watch(PLACE, &TURN, turn, || {
            let now = look();
            if sent.as_ref() != Some(&now) && TURN.is(turn) {
                sent = Some(now.clone());
                changed(now);
            }
            false
        });
    });
}

pub fn stop() {
    TURN.stop();
}

pub fn look() -> Desks {
    let key = Key::open(PLACE);
    let read = |name| key.as_ref().and_then(|k| k.bytes(name)).unwrap_or_default();
    // Until there are two, Windows may write nothing.
    let (all, current) = (read("VirtualDesktopIDs"), read("CurrentVirtualDesktop"));
    let mut desks = arranged(&all, &current, |id| {
        let names = key.as_ref()?.inside("Desktops")?;
        names.inside(&format!("{{{id:?}}}"))?.text("Name")
    });
    if desks.names.is_empty() {
        desks.names.push(String::new());
    }
    desks
}

fn arranged(all: &[u8], current: &[u8], name: impl Fn(GUID) -> Option<String>) -> Desks {
    let ids = all.as_chunks::<16>().0;
    Desks {
        now: ids.iter().position(|id| id == current).unwrap_or(0),
        names: ids
            .iter()
            .map(|id| guid(id).and_then(&name).unwrap_or_default())
            .collect(),
    }
}

fn guid(b: &[u8]) -> Option<GUID> {
    Some(GUID::from_values(
        u32::from_le_bytes(b.get(..4)?.try_into().ok()?),
        u16::from_le_bytes(b.get(4..6)?.try_into().ok()?),
        u16::from_le_bytes(b.get(6..8)?.try_into().ok()?),
        b.get(8..16)?.try_into().ok()?,
    ))
}

/// Only its first parts, the same in every version with this number.
#[interface("53f5ca0b-158f-4124-900c-057158060b27")]
unsafe trait IManager: IUnknown {
    fn count(&self, count: *mut u32) -> HRESULT;
    fn move_view(&self, view: *mut core::ffi::c_void, desk: *mut core::ffi::c_void) -> HRESULT;
    fn can_move(&self, view: *mut core::ffi::c_void, can: *mut i32) -> HRESULT;
    fn current(&self, desk: *mut *mut core::ffi::c_void) -> HRESULT;
    fn all(&self, all: *mut *mut core::ffi::c_void) -> HRESULT;
    fn beside(
        &self,
        from: *mut core::ffi::c_void,
        way: i32,
        desk: *mut *mut core::ffi::c_void,
    ) -> HRESULT;
    fn switch(&self, desk: *mut core::ffi::c_void) -> HRESULT;
}

#[interface("3f07f4be-b107-441a-af0f-39d82529072c")]
unsafe trait IDesk: IUnknown {}

#[interface("1841c6d7-4f9d-42c0-af41-8747538f10e5")]
unsafe trait IViews: IUnknown {
    fn all(&self, all: *mut *mut core::ffi::c_void) -> HRESULT;
    fn by_order(&self, all: *mut *mut core::ffi::c_void) -> HRESULT;
    fn by_app(&self, app: *const u16, all: *mut *mut core::ffi::c_void) -> HRESULT;
    fn of(&self, window: HWND, view: *mut *mut core::ffi::c_void) -> HRESULT;
}

fn shell() -> windows::core::Result<IServiceProvider> {
    // SAFETY: a constant number; what Windows returns frees itself.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&SHELL, None, CLSCTX_LOCAL_SERVER)
    }
}

fn desk(manager: &IManager, at: usize) -> windows::core::Result<IDesk> {
    let mut all = std::ptr::null_mut();
    // SAFETY: Windows fills `all` with a list that belongs to whoever asks, and frees itself.
    unsafe {
        manager.all(&raw mut all).ok()?;
        IObjectArray::from_raw(all).GetAt(at as u32)
    }
}

fn switch(at: usize) -> windows::core::Result<()> {
    // SAFETY: the desktop lives for the whole call.
    unsafe {
        let manager: IManager = shell()?.QueryService(&MANAGER)?;
        manager.switch(desk(&manager, at)?.as_raw()).ok()
    }
}

/// It may wait a moment, like the others here.
pub fn go(at: usize) {
    let Desks { names, now } = look();
    if at >= names.len() || at == now {
        return;
    }
    if let Err(e) = switch(at) {
        tracing::info!("desktops with the keys: {e}");
        for _ in 0..at.abs_diff(now) {
            press(if at > now { VK_RIGHT } else { VK_LEFT });
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    settle();
}

/// A new one, and goes there.
pub fn add() {
    press(VK_D);
    settle();
}

/// Its windows go to the one next to it.
pub fn close(at: usize) {
    go(at);
    if look().now == at {
        press(VK_F4);
        settle();
    }
}

/// Moves a window to another desktop, without going there.
pub fn send(id: i64, at: usize) {
    let moved = || {
        let window = HWND(id as isize as *mut _);
        let shell = shell()?;
        let mut view = std::ptr::null_mut();
        // SAFETY: Windows also accepts windows already closed; the view it returns belongs to
        // whoever asks, and frees itself.
        unsafe {
            let views: IViews = shell.QueryService(&IViews::IID)?;
            let manager: IManager = shell.QueryService(&MANAGER)?;
            views.of(window, &raw mut view).ok()?;
            let view = IUnknown::from_raw(view);
            let desk = desk(&manager, at)?;
            manager.move_view(view.as_raw(), desk.as_raw()).ok()
        }
    };
    let moved: windows::core::Result<()> = moved();
    if let Err(e) = moved {
        tracing::warn!("window not moved to another desktop: {e}");
    }
    crate::tasks::rest();
}

/// Whether windows can be moved with this version of Windows.
pub fn can_send() -> bool {
    let there = || {
        // SAFETY: only asks whether they are there.
        unsafe {
            let shell = shell()?;
            let _: IViews = shell.QueryService(&IViews::IID)?;
            let _: IManager = shell.QueryService(&MANAGER)?;
        }
        windows::core::Result::Ok(())
    };
    there().is_ok()
}

fn press(key: VIRTUAL_KEY) {
    crate::win::press(&[VK_LWIN, VK_CONTROL, key]);
}

/// The keyboard to a window of the desktop now on the screen.
fn settle() {
    std::thread::sleep(Duration::from_millis(250));
    crate::tasks::rest();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_windows_writes_them() {
        let (a, b) = ([1u8; 16], [2u8; 16]);
        let all = [a, b].concat();
        let two = |id: GUID| {
            (id == GUID::from_u128(0x02020202_0202_0202_0202_020202020202)).then(|| "Work".into())
        };
        let desks = arranged(&all, &b, two);
        assert_eq!(
            (desks.names, desks.now),
            (vec![String::new(), "Work".into()], 1)
        );
        assert_eq!(arranged(&all, &[], |_| None).now, 0);
        assert!(!look().names.is_empty());
    }
}
