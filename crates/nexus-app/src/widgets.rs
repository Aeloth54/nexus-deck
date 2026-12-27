//! The widgets on the desktop: a window for each screen that has some, in the program of the bar.

use crate::bar;
use nexus_audio::wave::{self, Ear, Source};
use nexus_bar::ground::{self, Ground};
use nexus_config::{Screens, Widget};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use webview2_core::HSTRING;

/// How often to look whether the waves can be seen: listening for nobody is a waste.
const LOOK: Duration = Duration::from_millis(700);

#[derive(Default)]
pub struct Grounds {
    now: Mutex<Now>,
    arranging: Mutex<()>,
}

#[derive(Default)]
struct Now {
    widgets: Vec<Widget>,
    /// Window → its screen and where it is.
    spots: HashMap<String, (String, [i32; 4])>,
    handles: HashMap<String, isize>,
    /// The pages that loaded.
    ready: HashSet<String>,
    sent: HashMap<String, String>,
    /// Someone looks after the waves.
    listening: bool,
}

impl Grounds {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Now {
    fn on<'a>(&'a self, label: &str) -> impl Iterator<Item = &'a Widget> {
        let screen = self.spots.get(label).map(|(id, _)| id.clone());
        let mine = move |w: &&Widget| screen.as_deref() == Some(w.screen.as_str());
        self.widgets.iter().filter(mine)
    }

    fn forget(&mut self, label: &str) {
        self.sent.remove(label);
        self.ready.remove(label);
        self.handles.remove(label);
    }

    fn view(&self, label: &str) -> String {
        serde_json::to_string(&self.on(label).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
    }

    /// Whether what is there is to be used and not only looked at. In points inside the page.
    fn answers(&self, label: &str, x: f64, y: f64, scale: f64) -> bool {
        let Some((_, [_, _, w, h])) = self.spots.get(label) else {
            return false;
        };
        let (x, y) = (x * scale / f64::from(*w), y * scale / f64::from(*h));
        self.on(label)
            .filter(|i| ["note", "agenda"].contains(&i.kind.as_str()))
            .any(|i| (i.x..i.x + i.w).contains(&x) && (i.y..i.y + i.h).contains(&y))
    }

    /// Where the widgets of that kind are, in pixels of the desktop.
    fn places(&self, label: &str, kind: &str) -> Vec<[i32; 4]> {
        let Some((_, [x, y, w, h])) = self.spots.get(label) else {
            return Vec::new();
        };
        let part = |of: &i32, how: f64| (f64::from(*of) * how) as i32;
        let place = |i: &Widget| {
            let (left, top) = (x + part(w, i.x), y + part(h, i.y));
            [left, top, part(w, i.w), part(h, i.h)]
        };
        self.on(label)
            .filter(|i| i.kind == kind)
            .map(place)
            .collect()
    }
}

/// Takes the new ones and shows them.
pub fn set(app: &AppHandle, widgets: Vec<Widget>) {
    app.state::<Grounds>().now().widgets = widgets;
    arrange(app);
}

/// The screens may be the same, but Windows may have moved the windows.
pub fn unsettle(app: &AppHandle) {
    for (_, place) in app.state::<Grounds>().now().spots.values_mut() {
        *place = [0; 4];
    }
}

/// The windows that went away with Explorer are forgotten: others take their place.
fn bury(app: &AppHandle) {
    let grounds = app.state::<Grounds>();
    let mut gone = Vec::new();
    {
        let mut now = grounds.now();
        let dead = |(_, h): &(&String, &isize)| !ground::alive(**h);
        let labels: Vec<String> = now
            .handles
            .iter()
            .filter(dead)
            .map(|(l, _)| l.clone())
            .collect();
        for label in labels {
            now.spots.remove(&label);
            now.forget(&label);
            gone.push(label);
        }
    }
    for label in gone {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
    }
}

/// Opens, moves and closes the windows until they are where the widgets are.
pub fn arrange(app: &AppHandle) {
    let grounds = app.state::<Grounds>();
    let _one = grounds
        .arranging
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    bury(app);
    let old = grounds.now().spots.clone();
    let widgets = grounds.now().widgets.clone();
    let mut free = (0..)
        .map(|n| format!("ground-{n}"))
        .filter(|l| !old.contains_key(l) && app.get_webview_window(l).is_none());
    let mut spots = HashMap::new();
    for m in nexus_screens::monitors(&Screens::default()) {
        if !widgets.iter().any(|w| w.screen == m.id) {
            continue;
        }
        let known = old.iter().find(|(_, (id, _))| *id == m.id);
        if let Some(label) = known.map(|(l, _)| l.clone()).or_else(|| free.next()) {
            spots.insert(label, (m.id, [m.area.x, m.area.y, m.area.w, m.area.h]));
        }
    }
    grounds.now().spots = spots.clone();
    for label in old.keys().filter(|l| !spots.contains_key(*l)) {
        grounds.now().forget(label);
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
        }
    }
    for (label, spot) in spots {
        let there = app.get_webview_window(&label);
        if there.is_some() && old.get(&label) == Some(&spot) {
            continue;
        }
        let Some(window) = there.or_else(|| make(app, &label)) else {
            continue;
        };
        let Some(handle) = bar::raw(&window) else {
            continue;
        };
        grounds.now().handles.insert(label, handle);
        let shown = window.clone();
        let _ = window.run_on_main_thread(move || {
            Ground::place(handle, spot.1);
            let _ = shown.show();
        });
    }
    tell(app);
    listen(app);
}

fn tell(app: &AppHandle) {
    let mut fresh = Vec::new();
    {
        let grounds = app.state::<Grounds>();
        let mut now = grounds.now();
        for label in now.spots.keys().cloned().collect::<Vec<_>>() {
            let view = now.view(&label);
            if now.sent.get(&label) != Some(&view) {
                now.sent.insert(label.clone(), view.clone());
                fresh.push((label, view));
            }
        }
    }
    for (label, view) in fresh {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.eval(format!("window.nexusGround?.({view})"));
        }
    }
}

fn make(app: &AppHandle, label: &str) -> Option<WebviewWindow> {
    let url = bar::address(app, "ground.html")?;
    let made = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url.clone()))
        .title("Nexus")
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .transparent(true)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .general_autofill_enabled(false)
        .devtools(false)
        .on_navigation(|url| url.host_str() == Some("localhost"))
        .build();
    let window = made
        .inspect_err(|e| tracing::error!("widgets not opened: {e}"))
        .ok()?;
    let handle = bar::raw(&window)?;
    let (again, page, name) = (app.clone(), window.clone(), label.to_owned());
    let _ = window.run_on_main_thread(move || {
        let near = again.clone();
        let touched = move |x: f64, y: f64| {
            let scale = page.scale_factor().unwrap_or(1.0);
            if near.state::<Grounds>().now().answers(&name, x, y, scale) {
                Ground::lift(handle);
                let _ = page.eval(format!("window.nexusTouch?.({x},{y})"));
            }
        };
        Ground::attach(handle, move || bar::later(&again), touched);
    });
    let name = label.to_owned();
    bar::insist(&window, url, move |app| {
        app.state::<Grounds>().now().ready.contains(&name)
    });
    Some(window)
}

/// Listens only to what some widget shows, and only while it can be seen.
fn listen(app: &AppHandle) {
    let waves = |now: &Now| now.widgets.iter().any(|w| kind(&w.kind).is_some());
    {
        let grounds = app.state::<Grounds>();
        let mut now = grounds.now();
        if now.listening || !waves(&now) {
            return;
        }
        now.listening = true;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut ears: HashMap<&'static str, (Ear, Vec<String>)> = HashMap::new();
        loop {
            for name in ["sound", "voice"] {
                let pages = {
                    let grounds = app.state::<Grounds>();
                    let now = grounds.now();
                    let shows = |label: &&String| {
                        let parts = now.places(label, name);
                        let handle = now.handles.get(*label).copied();
                        !parts.is_empty()
                            && now.ready.contains(*label)
                            && handle.is_some_and(|h| ground::seen(h, &parts))
                    };
                    let mut pages: Vec<String> = now.spots.keys().filter(shows).cloned().collect();
                    pages.sort();
                    pages
                };
                let same = ears.get(name).is_some_and(|(_, old)| *old == pages);
                if same || (pages.is_empty() && !ears.contains_key(name)) {
                    continue;
                }
                ears.remove(name);
                if let Some(source) = kind(name).filter(|_| !pages.is_empty()) {
                    ears.insert(name, (follow(&app, name, source, &pages), pages));
                }
            }
            std::thread::sleep(LOOK);
            let grounds = app.state::<Grounds>();
            let mut now = grounds.now();
            if !waves(&now) {
                now.listening = false;
                return;
            }
        }
    });
}

fn kind(name: &str) -> Option<Source> {
    match name {
        "sound" => Some(Source::Output),
        "voice" => Some(Source::Microphone),
        _ => None,
    }
}

fn follow(app: &AppHandle, name: &'static str, source: Source, pages: &[String]) -> Ear {
    let windows: Vec<_> = pages
        .iter()
        .filter_map(|l| app.get_webview_window(l))
        .collect();
    wave::listen(source, move |bars| {
        // A letter for each bar, after the first one of the name.
        let text: String = name
            .chars()
            .take(1)
            .chain(bars.iter().map(|b| char::from(b + b' ')))
            .collect();
        for window in &windows {
            let text = text.clone();
            let _ = window.with_webview(move |view| post(&view, text));
        }
    })
}

/// Something for the page, 30 times a second: a script would be compiled every time.
fn post(view: &tauri::webview::PlatformWebview, text: String) {
    // SAFETY: COM calls on the thread of the page, with a text that lives until they are over.
    let sent = unsafe {
        let page = view.controller().CoreWebView2();
        page.and_then(|p| p.PostWebMessageAsString(&HSTRING::from(text)))
    };
    if let Err(e) = sent {
        tracing::debug!("the page doesn't hear: {e}");
    }
}

#[tauri::command]
pub fn ground_state(
    window: WebviewWindow,
    grounds: tauri::State<'_, Grounds>,
) -> Option<Box<serde_json::value::RawValue>> {
    let mut now = grounds.now();
    if now.ready.insert(window.label().to_owned()) {
        // A new page takes the keyboard for itself.
        std::thread::spawn(nexus_bar::leave);
    }
    serde_json::value::RawValue::from_string(now.view(window.label())).ok()
}

/// Where the widgets are, in points inside the page.
#[tauri::command]
pub fn ground_shape(window: WebviewWindow, shapes: Vec<[f64; 4]>) {
    let handle = bar::raw(&window);
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            Ground::shape(handle, &shapes);
        }
    });
}

/// A note is being written, and the click came straight to it.
#[tauri::command]
pub fn ground_lift(window: WebviewWindow) {
    let handle = bar::raw(&window);
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            Ground::lift(handle);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_has_the_widgets_of_its_screen() {
        let widget = |id: &str, kind: &str, screen: &str| Widget {
            id: id.into(),
            kind: kind.into(),
            screen: screen.into(),
            x: 0.5,
            y: 0.25,
            w: 0.25,
            h: 0.5,
            ..Widget::default()
        };
        let now = Now {
            widgets: vec![
                widget("1", "clock", "a"),
                widget("2", "sound", "b"),
                widget("3", "note", "gone"),
            ],
            spots: [
                ("ground-0".to_owned(), ("a".to_owned(), [0, 0, 100, 100])),
                ("ground-1".to_owned(), ("b".to_owned(), [-200, 40, 200, 80])),
            ]
            .into(),
            ..Now::default()
        };
        let ids = |label| -> Vec<&str> { now.on(label).map(|w| w.id.as_str()).collect() };
        assert_eq!((ids("ground-0"), ids("ground-1")), (vec!["1"], vec!["2"]));
        assert_eq!(now.places("ground-1", "sound"), [[-100, 60, 50, 40]]);
        assert!(now.places("ground-0", "sound").is_empty());
    }
}
