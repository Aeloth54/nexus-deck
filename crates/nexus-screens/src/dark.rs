//! Turning off one screen at a time: its windows stay where they are. A monitor that doesn't take
//! the command is covered in black.

use crate::lights::{self, POWER};
use crate::monitors::{self, Handle};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_TOPMOST, MSG, PM_REMOVE,
    PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetCursor, SetWindowPos,
    ShowWindow, WM_LBUTTONUP, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const ON: u32 = 1;
/// Off, but still listening to its cable.
const OFF: u32 = 4;
const TRIES: usize = 3;
/// How often the black windows look at the mouse.
const TICK: Duration = Duration::from_millis(50);
/// How often they check that the screens are still those.
const LOOK: Duration = Duration::from_secs(1);

enum Ask {
    /// `black`: only covered, without asking the monitor.
    Off {
        id: String,
        black: bool,
    },
    On(String),
    /// Reads which ones are off.
    Look,
}

#[derive(Clone)]
pub struct Dark {
    asks: Sender<Ask>,
    /// The screens that are off now.
    state: Arc<watch::Sender<BTreeSet<String>>>,
}

impl Dark {
    pub(crate) fn start() -> Self {
        let (dark, inbox) = Self::parts();
        let state = dark.state.clone();
        let run = move || Worker::new(state).run(&inbox);
        if let Err(e) = std::thread::Builder::new().name("dark".into()).spawn(run) {
            tracing::error!("the screens can't be turned off one by one: {e}");
        }
        dark
    }

    /// Nothing reaches the monitors.
    pub(crate) fn fake() -> Self {
        Self::parts().0
    }

    fn parts() -> (Self, mpsc::Receiver<Ask>) {
        let (asks, inbox) = mpsc::channel();
        let state = Arc::default();
        (Self { asks, state }, inbox)
    }

    pub fn subscribe(&self) -> watch::Receiver<BTreeSet<String>> {
        self.state.subscribe()
    }

    pub fn off(&self, id: &str, black: bool) {
        self.mark(id, true);
        let id = id.to_owned();
        let _ = self.asks.send(Ask::Off { id, black });
    }

    pub fn on(&self, id: &str) {
        self.mark(id, false);
        let _ = self.asks.send(Ask::On(id.to_owned()));
    }

    /// Someone is looking at the list: a monitor may have been turned on with its own key.
    pub fn look(&self) {
        let _ = self.asks.send(Ask::Look);
    }

    /// Shown at once: the monitor takes its time.
    fn mark(&self, id: &str, off: bool) {
        mark(&self.state, id, off);
    }
}

fn mark(state: &watch::Sender<BTreeSet<String>>, id: &str, off: bool) {
    state.send_if_modified(|all| match off {
        true => all.insert(id.to_owned()),
        false => all.remove(id),
    });
}

struct Worker {
    state: Arc<watch::Sender<BTreeSet<String>>>,
    /// Screen → its black window.
    covers: BTreeMap<String, HWND>,
}

impl Worker {
    fn new(state: Arc<watch::Sender<BTreeSet<String>>>) -> Self {
        // SAFETY: it concerns only this thread: positions must be in real pixels.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Self {
            state,
            covers: BTreeMap::new(),
        }
    }

    fn run(mut self, inbox: &mpsc::Receiver<Ask>) {
        let mut looked = Instant::now();
        loop {
            let ask = if self.covers.is_empty() {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                inbox.recv_timeout(TICK)
            };
            match ask {
                Ok(Ask::Off { id, black }) => self.off(&id, black),
                Ok(Ask::On(id)) => self.on(&id),
                Ok(Ask::Look) => self.look(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.listen();
            if !self.covers.is_empty() && looked.elapsed() > LOOK {
                looked = Instant::now();
                self.follow();
            }
        }
    }

    fn off(&mut self, id: &str, black: bool) {
        let Some(screen) = monitors::handles().into_iter().find(|s| s.id == id) else {
            return mark(&self.state, id, false);
        };
        if black || !turn(&screen, OFF) {
            self.cover(&screen);
        }
        tracing::info!("{} turned off", screen.name);
    }

    fn on(&mut self, id: &str) {
        if let Some(cover) = self.covers.remove(id) {
            // SAFETY: a window of this thread.
            let _ = unsafe { DestroyWindow(cover) };
            return;
        }
        let screen = monitors::handles().into_iter().find(|s| s.id == id);
        if screen.is_none_or(|s| !turn(&s, ON)) {
            tracing::warn!("{id} doesn't turn on: it has its own key");
        }
    }

    fn look(&mut self) {
        let screens = monitors::handles();
        let found = lights::together(&screens, |_, screen| lights::value(screen, POWER));
        let mut off: BTreeSet<String> = self.covers.keys().cloned().collect();
        for (screen, value) in screens.iter().zip(found) {
            if value.is_some_and(|v| (2..=5).contains(&v)) {
                off.insert(screen.id.clone());
            }
        }
        self.state
            .send_if_modified(|old| std::mem::replace(old, off.clone()) != off);
    }

    /// The black windows go with their screens.
    fn follow(&mut self) {
        let screens = monitors::list(&nexus_config::Screens::default());
        self.covers.retain(|id, cover| {
            let Some(screen) = screens.iter().find(|s| s.id == *id) else {
                // SAFETY: a window of this thread.
                let _ = unsafe { DestroyWindow(*cover) };
                mark(&self.state, id, false);
                return false;
            };
            place(*cover, screen.area);
            true
        });
    }

    fn cover(&mut self, screen: &Handle) {
        let screens = monitors::list(&nexus_config::Screens::default());
        let Some(area) = screens.iter().find(|s| s.id == screen.id).map(|s| s.area) else {
            return;
        };
        if self.covers.contains_key(&screen.id) {
            return;
        }
        match window() {
            Ok(cover) => {
                place(cover, area);
                // SAFETY: a window of this thread.
                let _ = unsafe { ShowWindow(cover, SW_SHOWNOACTIVATE) };
                self.covers.insert(screen.id.clone(), cover);
            }
            Err(e) => {
                tracing::error!("{} can't be covered: {e}", screen.name);
                mark(&self.state, &screen.id, false);
            }
        }
    }

    /// A click on the black turns that screen on.
    fn listen(&mut self) {
        let mut message = MSG::default();
        let mut touched = Vec::new();
        // SAFETY: Windows writes only the message, valid for the time of the loop.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if matches!(message.message, WM_LBUTTONUP | WM_RBUTTONUP) {
                touched.push(message.hwnd);
            }
            // SAFETY: as above.
            unsafe { DispatchMessageW(&message) };
        }
        let hit = |(id, cover): (&String, &HWND)| touched.contains(cover).then(|| id.clone());
        for id in self.covers.iter().filter_map(hit).collect::<Vec<_>>() {
            mark(&self.state, &id, false);
            self.on(&id);
        }
    }
}

/// `false` if the monitor doesn't do it: some say yes and stay as they were.
fn turn(screen: &Handle, to: u32) -> bool {
    for wait in [600, 1200, 2000].into_iter().take(TRIES) {
        if to == OFF && lights::value(screen, POWER).is_none() {
            return false;
        }
        let sent = lights::command(screen, POWER, to);
        std::thread::sleep(Duration::from_millis(wait));
        match lights::value(screen, POWER) {
            Some(now) if now == to => return true,
            // Once off, some no longer answer.
            None if sent && to == OFF => return true,
            _ => {}
        }
    }
    false
}

fn place(cover: HWND, area: monitors::Area) {
    // SAFETY: a window of this thread.
    let _ = unsafe {
        SetWindowPos(
            cover,
            Some(HWND_TOPMOST),
            area.x,
            area.y,
            area.w,
            area.h,
            SWP_NOACTIVATE,
        )
    };
}

fn window() -> windows::core::Result<HWND> {
    const NAME: PCWSTR = w!("NexusDark");
    // SAFETY: constant names; registering the class again only fails.
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(hear),
            hInstance: module,
            lpszClassName: NAME,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        });
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        CreateWindowExW(
            style,
            NAME,
            w!("Nexus"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module),
            None,
        )
    }
}

unsafe extern "system" fn hear(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // SAFETY: the same values that Windows passed.
    unsafe {
        if what == WM_SETCURSOR {
            SetCursor(None);
            return LRESULT(1);
        }
        DefWindowProcW(window, what, wide, long)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_off_is_known_at_once() {
        let dark = Dark::fake();
        dark.off("a", false);
        dark.off("b", true);
        dark.on("a");
        assert_eq!(*dark.subscribe().borrow(), ["b".to_owned()].into());
    }

    /// `cargo test -p nexus-screens real_power -- --ignored --nocapture`: it only reads.
    #[test]
    #[ignore = "asks the monitors of this PC"]
    #[allow(clippy::print_stdout)]
    fn real_power() {
        for screen in monitors::handles() {
            println!("{}: {:?}", screen.id, lights::value(&screen, POWER));
        }
    }
}
