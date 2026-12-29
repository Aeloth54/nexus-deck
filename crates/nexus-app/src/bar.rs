//! The bar: a program of its own, so that if it stops the deck goes on, and the other way round.
//! Nexus starts it and writes the settings on its standard input, one line each time.

use crate::ai;
use crate::engine::{Outcome, PORT};
use crate::speed;
use crate::voice::{self, Voice};
use crate::widgets;
use nexus_actions::Action;
use nexus_bar::net::{self, Link, Network, Trouble, Vpn};
use nexus_bar::notices::{self, Notice};
use nexus_bar::tray::{self, Icon, Touch};
use nexus_bar::using::Using;
use nexus_bar::win::Wanted;
use nexus_bar::{
    Form, Strip, Task, clips, desks, find, jump, lately, live, menu, pick, press, quick, remove,
    rim, run, session, settings, shell, snap, snapbar, taskbar, using, win,
};
use nexus_config::{Bar, Edge, Look, Screens, Widget};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, Command};

/// After this many falls in a row the bar stays closed.
const FALLS: usize = 3;
const FALLS_IN: Duration = Duration::from_secs(120);

/// How many times in a row the bar started Nexus again: one passes it to the other. Without it Nexus
/// was started from a terminal, and isn't started again.
const RAISED: &str = "NEXUS_RAISED";
const RAISES: u32 = 3;
const RAISES_IN: Duration = Duration::from_secs(600);

/// What Nexus writes to this program.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Wish {
    bar: Bar,
    widgets: Vec<Widget>,
    /// The colors of what the bar draws by itself.
    paint: [u32; 4],
}

impl Wish {
    /// Whether there is anything to show.
    fn any(&self) -> bool {
        self.bar.on || !self.widgets.is_empty()
    }
}

/// The bar on one screen.
#[derive(Debug, Clone, PartialEq)]
struct Spot {
    monitor: String,
    screen: [i32; 4],
    form: Form,
    /// On the main screen.
    main: bool,
}

#[derive(Default)]
pub struct Now {
    bar: Bar,
    tasks: Vec<Task>,
    /// Window of the bar → where it is.
    spots: HashMap<String, Spot>,
    /// The pages that loaded.
    ready: HashSet<String>,
    /// What each page already knows, a piece at a time.
    sent: HashMap<(String, usize), String>,
    /// The handle of each window.
    handles: HashMap<String, isize>,
    tray: Vec<Icon>,
    /// Nothing if Windows doesn't let them be read.
    notices: Option<Vec<Notice>>,
    using: Vec<Using>,
    marks: nexus_bar::marks::Marks,
    desks: desks::Desks,
    /// Whether windows can go to another desktop.
    sends: bool,
    /// Whether desktops can be given a name.
    named: bool,
    /// What is dictated from the bar.
    pub voice: Voice,
}

pub struct Shared {
    port: u16,
    now: Mutex<Now>,
    /// One arrangement at a time.
    arranging: Mutex<()>,
}

#[derive(Serialize)]
struct View<'a> {
    edge: Edge,
    look: Look,
    search: bool,
    bare: bool,
    tiles: &'a [nexus_config::Tile],
    start: &'a [String],
    center: &'a [String],
    end: &'a [String],
    pins: &'a [nexus_config::Pin],
    /// Always visible icons.
    icons: &'a [String],
    /// Where the weather is.
    city: &'a str,
    /// The language to dictate in.
    tongue: &'a str,
    tint: bool,
    words: bool,
    tasks: Vec<&'a Task>,
    /// Whether the Start menu is on this bar.
    menu: bool,
    /// It goes away until the mouse reaches its edge.
    hide: bool,
    /// It shows what the physical faders move.
    levels: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Do {
    /// Brings it to the front, or minimizes it if it already is.
    Toggle {
        id: i64,
    },
    Minimize {
        id: i64,
    },
    Close {
        id: i64,
    },
    /// Opens the folder that has it.
    Reveal {
        path: String,
    },
    Launch {
        path: String,
    },
    /// Brings a window to the front.
    Show {
        id: i64,
    },
    /// A command, or an app as administrator.
    Run {
        text: String,
        admin: bool,
    },
    /// Starts the uninstaller of an app, or opens where Windows removes it.
    Uninstall {
        path: String,
    },
    /// A picture of the screen, or a video.
    Shot {
        film: bool,
    },
    /// Chosen with the mouse among those of Alt+Tab.
    Switched {
        id: i64,
    },
    Hover {
        id: u32,
        on: bool,
    },
    /// Removes a notification, or all of them.
    Dismiss {
        id: Option<u32>,
    },
    Power {
        what: Power,
    },
    /// Goes to a desktop.
    Desk {
        at: usize,
    },
    NewDesk {
        /// The panel is still open: the keyboard stays there.
        #[serde(default)]
        stays: bool,
    },
    /// Without a name it goes back to its number.
    NameDesk {
        at: usize,
        name: String,
    },
    /// Goes to a window, on whichever desktop it is.
    Visit {
        id: i64,
    },
    /// Opens the view of all the desktops, or closes it.
    Spread {
        /// The keyboard goes back to the window that had it.
        back: bool,
    },
    /// A window to the screen with that point.
    Carry {
        id: i64,
        to: (i32, i32),
    },
    CloseDesk {
        at: usize,
        #[serde(default)]
        stays: bool,
    },
    /// Windows to another desktop, or to a new one.
    Send {
        ids: Vec<i64>,
        at: Option<usize>,
        #[serde(default)]
        stays: bool,
        /// A point of the screen they go to, if it's another one.
        #[serde(default)]
        to: Option<(i32, i32)>,
    },
    /// Something copied before, in the window that had the keyboard.
    Paste {
        id: u32,
    },
    /// Over the selected text, in the window that had the keyboard.
    Replace {
        text: String,
    },
    /// Where the cursor is, without leaving it on the clipboard.
    Insert {
        text: String,
    },
    /// What the menu of a window does.
    System {
        id: i64,
        what: nexus_bar::Move,
    },
    /// Ends the program of a window that doesn't answer.
    Kill {
        id: i64,
    },
    /// The language of the keyboard.
    Speak {
        id: i64,
    },
    Night {
        on: bool,
    },
    /// Do not disturb.
    Quiet {
        on: bool,
    },
    /// What the second screen shows.
    Project {
        what: quick::Show,
    },
    /// Something that only Windows has.
    Windows {
        what: quick::Ask,
    },
    /// Without a number, all of them.
    Forget {
        id: Option<u32>,
    },
    /// Writes what is said, in the window that has the keyboard, or stops.
    Dictate {
        on: bool,
    },
    /// The mouse is on a piece that must not take the keyboard, there; nothing when it goes away.
    Mine {
        place: Option<[f64; 4]>,
    },
    /// The text of a piece of the screen, or a color.
    Take {
        color: bool,
    },
    /// Turns off all the screens.
    Dim,
    /// Gives the keyboard back to the window that had it.
    Back,
    /// The Studio, on one of its pages.
    Studio {
        #[serde(default)]
        page: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Power {
    Lock,
    Sleep,
    Restart,
    Shutdown,
    SignOut,
    Hibernate,
    /// Another account comes in, this one stays open.
    Switch,
    /// Restarts and installs the updates that wait.
    Update,
}

impl Shared {
    pub fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Now {
    /// The windows of that screen; those on a screen without a bar go to the first bar.
    fn view(&self, label: &str) -> Option<String> {
        let spot = self.spots.get(label)?;
        let inside = |s: &Spot, (x, y): (i32, i32)| {
            let [left, top, w, h] = s.screen;
            (left..left + w).contains(&x) && (top..top + h).contains(&y)
        };
        let first = self.first() == Some(label);
        let mine = |t: &&Task| {
            inside(spot, t.at) || (first && !self.spots.values().any(|s| inside(s, t.at)))
        };
        let view = View {
            edge: spot.form.edge,
            look: self.bar.look,
            search: self.bar.start_center,
            bare: self.bar.bare,
            tiles: &self.bar.tiles,
            start: &self.bar.start,
            center: &self.bar.center,
            end: &self.bar.end,
            pins: &self.bar.pins,
            icons: &self.bar.icons,
            city: &self.bar.city,
            tongue: self.tongue(),
            tint: self.bar.tint,
            words: self.bar.words,
            tasks: self.tasks.iter().filter(mine).collect(),
            menu: self.menu(label),
            hide: self.bar.hide,
            levels: self.bar.levels,
        };
        serde_json::to_string(&view).ok()
    }

    /// The bar on the main screen, or any other always the same.
    fn first(&self) -> Option<&str> {
        let main = self.spots.iter().find(|(_, s)| s.main).map(|(l, _)| l);
        main.or_else(|| self.spots.keys().min()).map(String::as_str)
    }

    /// Whether the Start menu is on this bar. If its screen has no bar, it's on the first one.
    fn menu(&self, label: &str) -> bool {
        let on = &self.bar.start_on;
        let chosen = self.spots.iter().find(|(_, s)| s.monitor == *on);
        on == "*" || chosen.map(|(l, _)| l.as_str()).or_else(|| self.first()) == Some(label)
    }

    /// What the page shows, in pieces that change on their own.
    fn pieces(&self, label: &str) -> Option<Vec<String>> {
        let desks =
            serde_json::json!({ "desks": self.desks, "sends": self.sends, "named": self.named })
                .to_string();
        if label == SPREAD {
            return Some(vec![desks]);
        }
        // Icons exist once: they stay on one bar.
        let tray = (self.first() == Some(label)).then_some(&self.tray);
        Some(vec![
            self.view(label)?,
            serde_json::json!({ "tray": tray }).to_string(),
            serde_json::json!({ "notices": self.notices }).to_string(),
            serde_json::json!({ "speed": speed::now() }).to_string(),
            serde_json::json!({ "using": self.using }).to_string(),
            desks,
            serde_json::json!({ "voice": self.voice }).to_string(),
            serde_json::json!({ "marks": self.marks }).to_string(),
        ])
    }

    /// The window in use.
    pub fn front(&self) -> Option<i64> {
        self.tasks.iter().find(|t| t.active).map(|t| t.id)
    }

    /// The language to dictate in: empty is the one of Nexus.
    pub fn tongue(&self) -> &str {
        &self.bar.tongue
    }

    /// The bar on the screen with the mouse.
    fn at(&self, (x, y): (i32, i32)) -> Option<&str> {
        let here = self.spots.iter().find(|(_, s)| {
            let [left, top, w, h] = s.screen;
            (left..left + w).contains(&x) && (top..top + h).contains(&y)
        });
        here.map(|(l, _)| l.as_str()).or_else(|| self.first())
    }
}

/// Tells the pages what changed.
pub fn tell(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let mut fresh = Vec::new();
    {
        let mut now = shared.now();
        let mut labels: Vec<String> = now.spots.keys().cloned().collect();
        labels.extend(now.ready.get(SPREAD).cloned());
        for label in labels {
            for (i, piece) in now.pieces(&label).into_iter().flatten().enumerate() {
                let key = (label.clone(), i);
                if now.sent.get(&key) != Some(&piece) {
                    now.sent.insert(key, piece.clone());
                    fresh.push((label.clone(), piece));
                }
            }
        }
    }
    for (label, view) in fresh {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.eval(format!("window.nexusBar?.({view})"));
        }
    }
}

#[tauri::command]
fn bar_state(
    window: WebviewWindow,
    shared: tauri::State<'_, Shared>,
) -> Vec<Box<serde_json::value::RawValue>> {
    let mut now = shared.now();
    if now.ready.insert(window.label().to_owned()) && window.label() != SPREAD {
        // A new page takes the keyboard for itself.
        std::thread::spawn(nexus_bar::leave);
    }
    let pieces = now.pieces(window.label()).into_iter().flatten();
    pieces
        .filter_map(|p| serde_json::value::RawValue::from_string(p).ok())
        .collect()
}

#[tauri::command]
async fn bar_icon(path: String) -> Option<String> {
    let made = tauri::async_runtime::spawn_blocking(move || nexus_bar::icon(&path));
    made.await.ok()?
}

#[tauri::command]
fn bar_open(window: WebviewWindow, panels: Vec<[f64; 4]>, glass: bool) {
    let handle = raw(&window);
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            Strip::open(handle, &panels, glass);
        }
    });
}

/// The levels of the faders: where they are, or nothing.
#[tauri::command]
fn bar_hint(window: WebviewWindow, place: Option<[f64; 4]>, glass: bool) {
    let handle = raw(&window);
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            Strip::hint(handle, place, glass);
        }
    });
}

/// A click on an icon next to the clock.
#[tauri::command]
async fn bar_menu(window: WebviewWindow, id: u32, touch: Touch) -> Result<menu::Answer, String> {
    let handle = raw(&window).unwrap_or_default();
    away(move || menu::ask(id, touch, handle)).await
}

#[tauri::command]
async fn bar_choose(id: u32, touch: Touch, path: Vec<(usize, String)>) -> Result<bool, String> {
    away(move || menu::choose(id, touch, &path)).await
}

/// What can be seen of the bar. `glass`: where Windows blurs what is behind.
#[tauri::command]
fn bar_shape(window: WebviewWindow, shapes: Vec<[f64; 4]>, glass: Vec<[f64; 4]>) {
    let handle = raw(&window);
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            Strip::shape(handle, &shapes, &glass);
        }
    });
}

#[tauri::command]
fn bar_do(app: AppHandle, window: WebviewWindow, shared: tauri::State<'_, Shared>, what: Do) {
    match what {
        // Another window may take its time to answer.
        Do::Toggle { id } => drop(std::thread::spawn(move || nexus_bar::toggle(id))),
        Do::Reveal { path } => nexus_bar::reveal(&path),
        Do::Minimize { id } => nexus_bar::minimize(id),
        Do::Close { id } => {
            nexus_bar::close(id);
            // Once it's gone the keyboard goes to the window below.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(350));
                nexus_bar::leave();
            });
        }
        Do::Hover { id, on } => tray::hover(id, on),
        Do::Dismiss { id } => {
            let mut ids = Vec::new();
            if let Some(list) = &mut shared.now().notices {
                ids = list.iter().map(|n| n.id).collect();
                ids.retain(|n| id.is_none_or(|id| id == *n));
                list.retain(|n| !ids.contains(&n.id));
            }
            // First it goes away here, then Windows is asked.
            std::thread::spawn(move || {
                tell(&app);
                notices::dismiss(&ids);
            });
        }
        Do::Power { what } => {
            let other: Option<fn()> = match what {
                Power::Hibernate => Some(session::hibernate),
                Power::Switch => Some(session::switch),
                Power::Update => Some(session::update),
                _ => None,
            };
            if let Some(other) = other {
                std::thread::spawn(other);
                return;
            }
            let action = match what {
                Power::Lock => Action::Lock,
                Power::Sleep => Action::Sleep,
                Power::Restart => Action::Restart,
                Power::Shutdown => Action::Shutdown,
                _ => Action::SignOut,
            };
            std::thread::spawn(move || {
                if let Err(e) = nexus_actions::run(&action) {
                    tracing::error!("{what:?}: {e}");
                }
            });
        }
        Do::Launch { path } => drop(std::thread::spawn(move || nexus_bar::launch(&path))),
        Do::Show { id } => drop(std::thread::spawn(move || nexus_bar::focus(id))),
        Do::Run { text, admin } => drop(std::thread::spawn(move || run::run(&text, admin))),
        Do::Uninstall { path } => drop(std::thread::spawn(move || remove::run(&path))),
        Do::Shot { film } => {
            std::thread::spawn(move || {
                // The panel that was open would be in the picture.
                std::thread::sleep(Duration::from_millis(150));
                win::picture(film);
            });
        }
        Do::Dictate { on: true } => voice::start(&app),
        Do::Dictate { on: false } => voice::stop(&app),
        Do::Mine { place } => {
            let Some(handle) = raw(&window) else { return };
            match place {
                Some(place) => press::take(handle, place, move || {
                    let _ = window.eval("window.nexusPress?.()");
                }),
                None => press::leave(handle),
            }
        }
        Do::Take { color } => {
            std::thread::spawn(move || {
                // The panel that was open would be in the picture.
                std::thread::sleep(Duration::from_millis(150));
                take(&window, color);
            });
        }
        Do::Dim => {
            std::thread::spawn(|| {
                // The hand still on the mouse would turn them on again.
                std::thread::sleep(Duration::from_millis(700));
                if let Err(e) = nexus_actions::run(&Action::MonitorOff) {
                    tracing::error!("screens: {e}");
                }
            });
        }
        Do::Switched { id } => switch(&app, Step::Pick(id)),
        Do::Back => match shared.now().front() {
            Some(id) => nexus_bar::focus(id),
            None => nexus_bar::desktop(),
        },
        Do::Desk { at } => drop(std::thread::spawn(move || desks::go(at))),
        Do::NewDesk { stays } => drop(std::thread::spawn(move || desks::add(stays))),
        Do::CloseDesk { at, stays } => {
            drop(std::thread::spawn(move || desks::close(at, stays)));
        }
        Do::NameDesk { at, name } => {
            drop(std::thread::spawn(move || desks::rename(at, &name)));
        }
        Do::Visit { id } => drop(std::thread::spawn(move || desks::visit(id))),
        Do::Send { ids, at, stays, to } => {
            std::thread::spawn(move || {
                desks::send(&ids, at, stays);
                if let Some(to) = to {
                    ids.iter().for_each(|id| nexus_bar::scene::carry(*id, to));
                }
            });
        }
        Do::Spread { back } => spread(&app, back),
        Do::Carry { id, to } => drop(std::thread::spawn(move || nexus_bar::scene::carry(id, to))),
        Do::Paste { id } => {
            let front = shared.now().front();
            std::thread::spawn(move || clips::paste(id, front));
        }
        Do::Replace { text } => {
            let front = shared.now().front();
            std::thread::spawn(move || pick::replace(&text, front));
        }
        Do::Insert { text } => {
            let front = shared.now().front();
            std::thread::spawn(move || pick::enter(&text, front));
        }
        Do::System { id, what } => drop(std::thread::spawn(move || nexus_bar::system(id, what))),
        Do::Kill { id } => drop(std::thread::spawn(move || nexus_bar::kill(id))),
        Do::Speak { id } => {
            if let Some(front) = shared.now().front() {
                quick::speak(front, id);
            }
        }
        Do::Night { on } => drop(std::thread::spawn(move || quick::set_night(on))),
        Do::Quiet { on } => drop(std::thread::spawn(move || quick::set_quiet(on))),
        Do::Project { what } => drop(std::thread::spawn(move || quick::show(what))),
        Do::Windows { what } => {
            std::thread::spawn(move || {
                // First the bar gives the keyboard back.
                std::thread::sleep(Duration::from_millis(120));
                quick::ask(what);
            });
        }
        Do::Forget { id } => clips::forget(id),
        // A second start opens the Studio of the one already running.
        Do::Studio { page } => studio(page.as_deref()),
    }
}

pub fn studio(page: Option<&str>) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut nexus = std::process::Command::new(exe);
    if let Some(page) = page {
        nexus.args([crate::tray::OPEN, page]);
    }
    if let Err(e) = nexus.spawn() {
        tracing::error!("the Studio doesn't open: {e}");
    }
}

pub fn raw(window: &WebviewWindow) -> Option<isize> {
    window.hwnd().ok().map(|h| h.0 as isize)
}

/// Opens, moves and closes the bars until they are where the settings say.
fn arrange(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let _one = shared
        .arranging
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let monitors = nexus_screens::monitors(&Screens::default());
    let bar = shared.now().bar.clone();
    let floating = bar.gaps && bar.look != Look::Fixed;
    let desks = monitors
        .iter()
        .filter(|_| bar.on && bar.snap)
        .map(|m| snap::Desk {
            screen: [m.area.x, m.area.y, m.area.w, m.area.h],
            layouts: bar.layouts_on(&m.id, m.area.w, m.area.h),
        });
    snap::offer(desks.collect(), floating);
    let wanted: Vec<Spot> = monitors
        .iter()
        .filter(|_| bar.on)
        .filter_map(|m| {
            let edge = match bar.screens.is_empty() {
                true => m.primary.then_some(Edge::Top),
                false => bar.screens.get(&m.id).copied(),
            }?;
            Some(Spot {
                monitor: m.id.clone(),
                screen: [m.area.x, m.area.y, m.area.w, m.area.h],
                form: Form {
                    edge,
                    floats: bar.look != Look::Fixed,
                    center: bar.start_center || bar.alt_tab || bar.ask || bar.cuts(),
                    hides: bar.hide,
                },
                main: m.primary,
            })
        })
        .collect();
    let old = shared.now().spots.clone();
    let mut rims = Vec::new();
    // With no bar on the screens there are now, windows go back to the edges.
    for m in monitors.iter().filter(|_| floating && !wanted.is_empty()) {
        let bar = wanted.iter().find(|s| s.monitor == m.id);
        let edges = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
        let free = edges
            .into_iter()
            .filter(|e| bar.is_none_or(|b| b.form.hides || b.form.edge != *e));
        rims.extend(free.map(|e| ([m.area.x, m.area.y, m.area.w, m.area.h], e)));
    }
    // See `later`.
    let afresh = old.values().any(|s| s.screen == [0; 4]);
    let _ = app.run_on_main_thread(move || rim::set(&rims, afresh));
    let mut free = (0..)
        .map(|n| format!("bar-{n}"))
        .filter(|l| !old.contains_key(l));
    let mut spots = HashMap::new();
    for spot in wanted {
        let known = old.iter().find(|(_, s)| s.monitor == spot.monitor);
        if let Some(label) = known.map(|(l, _)| l.clone()).or_else(|| free.next()) {
            spots.insert(label, spot);
        }
    }
    shared.now().spots = spots.clone();
    for label in old.keys().filter(|l| !spots.contains_key(*l)) {
        {
            let mut now = shared.now();
            now.sent.retain(|(l, _), _| l != label);
            now.ready.remove(label);
            now.handles.remove(label);
        }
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
        let Some(handle) = raw(&window) else { continue };
        shared.now().handles.insert(label.clone(), handle);
        let shown = window.clone();
        let _ = window.run_on_main_thread(move || {
            Strip::place(handle, spot.screen, spot.form);
            let _ = shown.show();
        });
    }
    tell(app);
}

/// A page served by Nexus.
pub fn address(app: &AppHandle, page: &str) -> Option<tauri::Url> {
    let port = app.state::<Shared>().port;
    format!("http://localhost:{port}/{page}").parse().ok()
}

fn make(app: &AppHandle, label: &str) -> Option<WebviewWindow> {
    let url = address(app, "bar.html")?;
    let made = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url.clone()))
        .title("Nexus")
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        // The bar can have round corners and gaps.
        .transparent(true)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .general_autofill_enabled(false)
        .devtools(false)
        // Or its pieces couldn't be dragged.
        .disable_drag_drop_handler()
        .on_navigation(|url| url.host_str() == Some("localhost"))
        .build();
    let window = match made {
        Ok(window) => window,
        Err(e) => {
            tracing::error!("bar not opened: {e}");
            return None;
        }
    };
    let handle = raw(&window)?;
    let again = app.clone();
    let _ = window.run_on_main_thread(move || {
        Strip::attach(handle, move || later(&again));
    });
    let name = label.to_owned();
    insist(&window, url, move |app| {
        app.state::<Shared>().now().ready.contains(&name)
    });
    Some(window)
}

/// If Nexus was restarting just then the page isn't there: it's asked for again until it's ready.
pub fn insist(
    window: &WebviewWindow,
    url: tauri::Url,
    ready: impl Fn(&AppHandle) -> bool + Send + 'static,
) {
    let page = window.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(4));
            let app = page.app_handle();
            let gone = app.get_webview_window(page.label()).is_none();
            if gone || ready(app) {
                return;
            }
            let _ = page.navigate(url.clone());
        }
    });
}

/// Screens turn on one after the other: it waits for all of them.
pub fn later(app: &AppHandle) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    const CALM: Duration = Duration::from_millis(800);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let waiting = last.replace(Instant::now()).is_some();
    drop(last);
    if waiting {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
            if last.is_none_or(|l| l.elapsed() > CALM) {
                *last = None;
                break;
            }
        }
        // Even if the measures are the same, Windows may have moved the windows.
        for spot in app.state::<Shared>().now().spots.values_mut() {
            spot.screen = [0; 4];
        }
        widgets::unsettle(&app);
        arrange(&app);
        widgets::arrange(&app);
    });
}

/// Without the bar this program holds only the widgets.
fn nothing() -> Bar {
    Bar {
        start: Vec::new(),
        center: Vec::new(),
        end: Vec::new(),
        win_key: false,
        clips: false,
        ask: false,
        alt_tab: false,
        desk_tab: false,
        alone: false,
        gaps: false,
        snap: false,
        ..Bar::default()
    }
}

/// Turns on only what the bar shows.
fn services(app: &AppHandle, bar: &Bar) {
    // Without the icons there is still what apps draw on theirs.
    if bar.has("tray") || bar.has("apps") {
        let app = app.clone();
        tray::start(move |icons| {
            let marks = nexus_bar::marks::now();
            {
                let shared = app.state::<Shared>();
                let mut now = shared.now();
                (now.tray, now.marks) = (icons, marks);
            }
            tell(&app);
        });
    } else {
        tray::stop();
    }
    if bar.has("notices") {
        let app = app.clone();
        notices::start(move |list| {
            app.state::<Shared>().now().notices = list;
            tell(&app);
        });
    } else {
        notices::stop();
    }
    if bar.has("using") {
        let app = app.clone();
        using::start(move |list| {
            app.state::<Shared>().now().using = list;
            tell(&app);
        });
    } else {
        using::stop();
    }
    if bar.has("desks") || bar.desk_tab {
        let app = app.clone();
        desks::start(move |desks| {
            let sends = app.state::<Shared>().now().sends || desks::can_send();
            let named = sends && desks::can_name();
            {
                let shared = app.state::<Shared>();
                let mut now = shared.now();
                (now.desks, now.sends, now.named) = (desks, sends, named);
            }
            tell(&app);
        });
    } else {
        desks::stop();
    }
    if bar.clips {
        clips::start();
    } else {
        clips::stop();
    }
    if bar.clips
        || bar.ask
        || bar.cuts()
        || bar.take
        || bar.colors()
        || bar.alt_tab
        || bar.desk_tab
        || bar.win_key && (bar.has("start") || bar.has("apps"))
    {
        let app = app.clone();
        win::start(move |wanted| summon(&app, wanted));
    } else {
        win::stop();
    }
    match app.path().app_local_data_dir() {
        Ok(home) if bar.has("start") => nexus_files::start(home.join("files")),
        _ => nexus_files::stop(),
    }
    if let Some(memory) = snap_memory() {
        if bar.snap {
            snapbar::hide(&memory);
        } else {
            snapbar::restore(&memory);
        }
    }
    if let Some(memory) = memory() {
        // Only if there is a bar in its place.
        if bar.alone && !app.state::<Shared>().now().spots.is_empty() {
            taskbar::hide(&memory);
        } else {
            taskbar::restore(&memory);
        }
    }
}

/// How the taskbar of Windows was before being hidden.
fn memory() -> Option<std::path::PathBuf> {
    Some(crate::engine::home().ok()?.join("taskbar.txt"))
}

/// How the snap bar of Windows was before being turned off.
fn snap_memory() -> Option<std::path::PathBuf> {
    Some(crate::engine::home().ok()?.join("snapbar.txt"))
}

/// Gives back the taskbar and the snap bar of Windows, if the bar had hidden them.
pub fn restore() {
    if let Some(memory) = memory() {
        taskbar::restore(&memory);
    }
    if let Some(memory) = snap_memory() {
        snapbar::restore(&memory);
    }
}

/// What happens while Alt is held.
#[derive(Debug)]
enum Step {
    /// The next window, or the one before.
    Next(bool),
    /// Alt was let go.
    Done,
    /// Esc: everything stays as it was.
    Stay,
    /// A click on a window.
    Pick(i64),
}

/// The windows of Alt+Tab.
struct Switch {
    windows: Vec<i64>,
    at: usize,
    /// When to show them: with a quick touch there is nothing to see.
    show: Instant,
    /// The bar that shows them.
    on: Option<WebviewWindow>,
}

/// One step at a time, in their order.
fn switch(app: &AppHandle, step: Step) {
    static STEPS: OnceLock<mpsc::Sender<Step>> = OnceLock::new();
    let steps = STEPS.get_or_init(|| {
        let (steps, inbox) = mpsc::channel();
        let app = app.clone();
        std::thread::spawn(move || {
            let mut now: Option<Switch> = None;
            loop {
                let step = if now.is_some() {
                    match inbox.recv_timeout(Duration::from_millis(30)) {
                        Ok(step) => Some(step),
                        Err(mpsc::RecvTimeoutError::Timeout) if win::alt() => None,
                        // The release of Alt gets lost if a question of Windows covers the screen.
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            let last = inbox.recv_timeout(Duration::from_millis(20));
                            Some(last.unwrap_or(Step::Stay))
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                } else {
                    let Ok(step) = inbox.recv() else { return };
                    Some(step)
                };
                now = stepped(&app, now, step);
            }
        });
        steps
    });
    let _ = steps.send(step);
}

fn stepped(app: &AppHandle, now: Option<Switch>, step: Option<Step>) -> Option<Switch> {
    const CALM: Duration = Duration::from_millis(110);
    let end = |now: Option<Switch>, chosen: Option<i64>| {
        if let Some(id) = chosen {
            nexus_bar::used(id);
            menu::touch();
            nexus_bar::focus(id);
        }
        if let Some(page) = now.and_then(|n| n.on) {
            let _ = page.eval("window.nexusSwitch?.(null)");
        }
        None
    };
    match step {
        Some(Step::Next(back)) => {
            let mut now = now.unwrap_or_else(|| {
                let (windows, first) = nexus_bar::recent();
                Switch {
                    // From the desktop the first one is already another window.
                    at: if first || back {
                        0
                    } else {
                        windows.len().max(1) - 1
                    },
                    windows,
                    show: Instant::now() + CALM,
                    on: None,
                }
            });
            let many = now.windows.len();
            if many == 0 {
                return None;
            }
            now.at = (now.at + if back { many - 1 } else { 1 }) % many;
            tell_switch(app, &now);
            Some(now)
        }
        Some(Step::Done) => {
            let id = now.as_ref().and_then(|n| n.windows.get(n.at).copied());
            end(now, id)
        }
        Some(Step::Pick(id)) => {
            // Already gone if Alt was let go at the same time.
            let id = now.is_some().then_some(id);
            end(now, id)
        }
        Some(Step::Stay) => end(now, None),
        None => {
            let mut now = now?;
            if now.on.is_none() && now.show <= Instant::now() {
                let shared = app.state::<Shared>();
                let (label, handle) = {
                    let all = shared.now();
                    let label = all.at(nexus_bar::mouse_at())?.to_owned();
                    let handle = *all.handles.get(&label)?;
                    (label, handle)
                };
                now.on = app.get_webview_window(&label);
                Strip::uncover(handle);
                tell_switch(app, &now);
            }
            Some(now)
        }
    }
}

fn tell_switch(app: &AppHandle, now: &Switch) {
    let Some(page) = &now.on else { return };
    let shared = app.state::<Shared>();
    let view = {
        let all = shared.now();
        let task = |id: &i64| all.tasks.iter().find(|t| t.id == *id);
        let tasks: Vec<&Task> = now.windows.iter().filter_map(task).collect();
        let on = now.windows.get(now.at);
        serde_json::json!({ "tasks": tasks, "on": on }).to_string()
    };
    let _ = page.eval(format!("window.nexusSwitch?.({view})"));
}

/// The Win key: opens the menu on the screen with the mouse, or does what the other keys ask. `false`
/// leaves it to Windows. The keyboard waits for this answer, so the work is done elsewhere.
/// The text of a piece of the screen, or a color. It waits for the user, then the bar tells them.
fn take(window: &tauri::WebviewWindow, color: bool) {
    let said = nexus_bar::taken(color).unwrap_or_else(Some);
    if let Some(said) = said {
        let _ = window.eval(format!("window.nexusSay?.({})", serde_json::json!(said)));
    }
}

fn summon(app: &AppHandle, wanted: Wanted) -> bool {
    match wanted {
        Wanted::Switch { back } => {
            let shared = app.state::<Shared>();
            let now = shared.now();
            // A game in full screen has its own ways of going away: Windows knows them.
            let mine = now.bar.alt_tab
                && now.first().is_some_and(|l| now.ready.contains(l))
                && !nexus_bar::full_screen();
            drop(now);
            if mine {
                switch(app, Step::Next(back));
            }
            return mine;
        }
        Wanted::Switched => {
            switch(app, Step::Done);
            return true;
        }
        Wanted::Stay => {
            switch(app, Step::Stay);
            return true;
        }
        Wanted::Desks => {
            let mine = app.state::<Shared>().now().bar.desk_tab;
            if mine {
                spread(app, true);
            }
            return mine;
        }
        _ => {}
    }
    let shared = app.state::<Shared>();
    let (label, handle) = {
        let now = shared.now();
        let on = |l: &str| match wanted {
            Wanted::Menu | Wanted::Search | Wanted::Command | Wanted::Power => {
                now.bar.win_key && now.bar.has("start") && now.menu(l)
            }
            Wanted::Clips => now.bar.clips,
            Wanted::Ask => now.bar.ask,
            Wanted::Look => now.bar.cuts(),
            Wanted::Text => now.bar.take,
            Wanted::Color => now.bar.colors(),
            Wanted::App(_) => now.bar.win_key && now.bar.has("apps"),
            // Where Windows would answer from a taskbar that can't be seen.
            Wanted::Quick | Wanted::Notices | Wanted::Apps | Wanted::Icons => {
                now.bar.win_key && now.bar.alone && now.first() == Some(l)
            }
            Wanted::Desks | Wanted::Switch { .. } | Wanted::Switched | Wanted::Stay => false,
        };
        let here = now.at(nexus_bar::mouse_at()).filter(|l| on(l));
        let Some(label) = here.or_else(|| now.spots.keys().map(String::as_str).find(|l| on(l)))
        else {
            return false;
        };
        let Some(handle) = now.handles.get(label) else {
            return false;
        };
        // Before the page has loaded.
        if !now.ready.contains(label) {
            return false;
        }
        (label.to_owned(), *handle)
    };
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(&label) {
            if let Wanted::App(at) = wanted {
                // Windows only lets whoever had the last touch bring windows to the front.
                menu::come_back(handle);
                let _ = window.eval(format!("window.nexusApp?.({at})"));
                return;
            }
            if matches!(wanted, Wanted::Text | Wanted::Color) {
                return take(&window, wanted == Wanted::Color);
            }
            // Before the bar comes to the front. On the bar itself there is nothing to read.
            let about = (wanted == Wanted::Ask && !nexus_bar::has_keyboard(handle))
                .then(|| pick::selected().unwrap_or_default());
            let picture = match wanted {
                Wanted::Look => match pick::pictured() {
                    Some(picture) => picture,
                    // They gave up: everything stays as it is.
                    None => return,
                },
                _ => String::new(),
            };
            Strip::uncover(handle);
            grab(&window, handle);
            let _ = window.eval(match wanted {
                Wanted::Clips => "window.nexusClips?.()".to_owned(),
                Wanted::Ask => format!("window.nexusAsk?.({})", serde_json::json!(about)),
                Wanted::Look => format!("window.nexusLook?.({})", serde_json::json!(picture)),
                Wanted::Search => "window.nexusStart?.(false, true)".to_owned(),
                Wanted::Power => "window.nexusKey?.('power')".to_owned(),
                Wanted::Quick => "window.nexusKey?.('quick')".to_owned(),
                Wanted::Notices => "window.nexusKey?.('notices')".to_owned(),
                Wanted::Apps => "window.nexusKey?.('apps')".to_owned(),
                Wanted::Icons => "window.nexusKey?.('tray')".to_owned(),
                _ => format!("window.nexusStart?.({})", wanted == Wanted::Command),
            });
        }
    });
    true
}

#[tauri::command]
async fn bar_find(
    text: String,
    used: Vec<(String, u32)>,
    only: nexus_files::Only,
) -> Result<nexus_files::Answer, String> {
    away(move || nexus_files::find(&text, &used, only)).await
}

/// The documents with these words inside.
#[tauri::command]
async fn bar_inside(text: String) -> Result<Vec<String>, String> {
    away(move || {
        let mut list = find::inside(&text);
        list.retain(|p| nexus_files::is_mine(p));
        list.truncate(6);
        list
    })
    .await
}

/// Whether it's a command, a folder or an address.
#[tauri::command]
async fn bar_known(text: String) -> Result<Option<run::Known>, String> {
    away(move || run::known(&text)).await
}

/// Every open window, on any screen.
#[tauri::command]
fn bar_windows(shared: tauri::State<'_, Shared>) -> Vec<Task> {
    shared.now().tasks.clone()
}

/// A window, and its middle on the screens.
#[derive(Serialize)]
struct Placed {
    #[serde(flatten)]
    task: Task,
    at: (i32, i32),
}

/// The windows of every desktop.
#[tauri::command]
async fn bar_desks() -> Result<Vec<Placed>, String> {
    let placed = |task: Task| Placed { at: task.at, task };
    away(move || nexus_bar::every().into_iter().map(placed).collect()).await
}

/// The window with all the desktops: a single one over all the screens, so that windows can be dragged
/// from one screen to another. It's there only while it's open.
const SPREAD: &str = "bar-desks";

fn spread(app: &AppHandle, back: bool) {
    let app = app.clone();
    // Creating a window can take a while.
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(SPREAD) {
            fold(&app, &window);
            let front = app.state::<Shared>().now().front().filter(|_| back);
            if let Some(front) = front {
                nexus_bar::focus(front);
            }
            return;
        }
        let Some(url) = address(&app, "bar.html?desks") else {
            return;
        };
        let made = WebviewWindowBuilder::new(&app, SPREAD, WebviewUrl::External(url.clone()))
            .title("Nexus")
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .focused(false)
            .transparent(true)
            .browser_accelerator_keys(false)
            .zoom_hotkeys_enabled(false)
            .general_autofill_enabled(false)
            .devtools(false)
            .on_navigation(|url| url.host_str() == Some("localhost"))
            .build();
        match made {
            Ok(window) => {
                if let Some(handle) = raw(&window) {
                    nexus_bar::cover(handle, whole(&screens()), false);
                }
                insist(&window, url, |app| {
                    app.state::<Shared>().now().ready.contains(SPREAD)
                });
            }
            Err(e) => tracing::error!("desktops not shown: {e}"),
        }
    });
}

/// Takes the view of the desktops away.
fn fold(app: &AppHandle, window: &WebviewWindow) {
    {
        let shared = app.state::<Shared>();
        let mut now = shared.now();
        now.ready.remove(SPREAD);
        now.sent.retain(|(l, _), _| l != SPREAD);
    }
    let handle = raw(window);
    let gone = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            live::show(handle, &[]);
        }
        let _ = gone.destroy();
    });
}

fn screens() -> Vec<nexus_screens::Monitor> {
    nexus_screens::monitors(&Screens::default())
}

/// All the screens together: x, y, width and height.
fn whole(screens: &[nexus_screens::Monitor]) -> [i32; 4] {
    let edge = |of: fn(&nexus_screens::Area) -> i32| screens.iter().map(move |m| of(&m.area));
    let left = edge(|a| a.x).min().unwrap_or(0);
    let top = edge(|a| a.y).min().unwrap_or(0);
    let right = edge(|a| a.x + a.w).max().unwrap_or(0);
    let bottom = edge(|a| a.y + a.h).max().unwrap_or(0);
    [left, top, right - left, bottom - top]
}

#[derive(Serialize)]
struct Screen {
    /// In pixels.
    place: [i32; 4],
    scale: f64,
    main: bool,
}

#[derive(Serialize)]
struct Wall {
    whole: [i32; 4],
    screens: Vec<Screen>,
}

/// The screens that the view of the desktops covers.
#[tauri::command]
async fn bar_wall() -> Result<Wall, String> {
    away(|| {
        let all = screens();
        let screens = all.iter().map(|m| Screen {
            place: [m.area.x, m.area.y, m.area.w, m.area.h],
            scale: m.scale.max(1.0),
            main: m.primary,
        });
        Wall {
            whole: whole(&all),
            screens: screens.collect(),
        }
    })
    .await
}

/// The view of the desktops is drawn: now it can be seen. `glass`: Windows blurs what is behind.
#[tauri::command]
async fn bar_rise(window: WebviewWindow, glass: bool) {
    let Some(handle) = raw(&window) else { return };
    if window.label() != SPREAD {
        return;
    }
    let _ = window.run_on_main_thread(move || nexus_bar::glass::behind(handle, glass));
    let _ = away(move || {
        nexus_bar::cover(handle, whole(&screens()), true);
        grab(&window, handle);
    })
    .await;
}

/// Gives the keyboard to a window of the bar.
fn grab(window: &WebviewWindow, handle: isize) {
    nexus_bar::focus(handle as i64);
    // Some windows of Windows don't let go of the keyboard at the first try.
    for _ in 0..3 {
        if nexus_bar::has_keyboard(handle) {
            break;
        }
        menu::come_back(handle);
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = window.set_focus();
}

/// Windows to draw small and alive on this bar: which, and where.
#[tauri::command]
fn bar_live(window: WebviewWindow, views: Vec<(i64, [f64; 4])>) {
    let handle = raw(&window);
    let _ = window.run_on_main_thread(move || {
        if let Some(handle) = handle {
            live::show(handle, &views);
        }
    });
}

#[tauri::command]
fn bar_clips() -> Vec<clips::Shown> {
    clips::list()
}

/// The menu of Windows for a file or an app; without a path the one that is open is no longer needed.
#[tauri::command]
async fn bar_shell(path: Option<String>, more: bool) -> Result<Option<Vec<menu::Item>>, String> {
    away(move || {
        path.map_or_else(
            || {
                shell::close();
                None
            },
            |path| shell::ask(&path, more),
        )
    })
    .await
}

#[tauri::command]
async fn bar_shell_choose(path: Vec<usize>) -> Result<bool, String> {
    away(move || shell::choose(&path)).await
}

#[tauri::command]
async fn bar_rename(path: String, name: String) -> Result<bool, String> {
    away(move || shell::rename(&path, &name)).await
}

#[tauri::command]
async fn bar_jumps(path: String, window: Option<i64>) -> Result<Vec<jump::Jump>, String> {
    away(move || jump::list(&path, window)).await
}

#[tauri::command]
async fn bar_jump(path: String, window: Option<i64>, jump: jump::Jumped) -> Result<bool, String> {
    away(move || jump::open(&path, window, &jump)).await
}

#[tauri::command]
async fn bar_lately() -> Result<lately::Lately, String> {
    away(|| lately::look(8)).await
}

#[tauri::command]
async fn bar_user() -> Result<session::User, String> {
    away(session::user).await
}

#[tauri::command]
async fn bar_settings() -> Result<Vec<settings::Setting>, String> {
    away(settings::all).await
}

#[tauri::command]
async fn bar_quick() -> Result<quick::Quick, String> {
    away(quick::now).await
}

#[tauri::command]
fn bar_tongues(shared: tauri::State<'_, Shared>) -> Vec<quick::Tongue> {
    quick::tongues(shared.now().front())
}

/// Something that blocks, away from the window.
async fn away<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let done = tauri::async_runtime::spawn_blocking(work).await;
    done.map_err(|e| e.to_string())
}

#[tauri::command]
async fn bar_link() -> Result<Link, String> {
    away(net::link).await
}

#[derive(Serialize)]
struct Net {
    networks: Vec<Network>,
    trouble: Option<Trouble>,
    vpns: Vec<Vpn>,
}

/// It takes a few seconds: the Wi-Fi looks around.
#[tauri::command]
async fn bar_net() -> Result<Net, String> {
    away(|| {
        let (networks, trouble) = match net::networks() {
            Ok(networks) => (networks, None),
            Err(trouble) => (Vec::new(), Some(trouble)),
        };
        Net {
            networks,
            trouble,
            vpns: net::vpns(),
        }
    })
    .await
}

/// Without a name it leaves the network in use. Returns what went wrong.
#[tauri::command]
async fn bar_wifi(
    name: Option<String>,
    password: Option<String>,
) -> Result<Option<Trouble>, String> {
    away(move || {
        let done = match name {
            Some(name) => net::join(&name, password.as_deref()),
            None => net::part(),
        };
        done.err()
    })
    .await
}

/// Returns the number of the error of Windows.
#[tauri::command]
async fn bar_vpn(name: String, on: bool) -> Result<Option<i32>, String> {
    away(move || net::vpn(&name, on).err()).await
}

/// On if it's off, and the other way round.
#[tauri::command]
async fn bar_radio(what: String) -> Result<(), String> {
    let radio = match what.as_str() {
        "wifi" => nexus_extras::Radio::Wifi,
        _ => nexus_extras::Radio::Bluetooth,
    };
    away(move || nexus_extras::radios::set(radio, None)).await?
}

#[tauri::command]
fn bar_speed(app: AppHandle) {
    speed::start(move || tell(&app));
}

#[tauri::command]
async fn bar_ai() -> Result<ai::Ai, String> {
    away(ai::read).await
}

#[tauri::command]
async fn bar_claude() -> Result<(), String> {
    away(|| ai::remove_line().map_err(|e| e.to_string())).await?
}

/// What uninstalling that app would remove; nothing if only Windows can do it.
#[tauri::command]
async fn bar_remover(path: String) -> Result<Option<String>, String> {
    away(move || remove::name(&path)).await
}

#[tauri::command]
async fn bar_apps() -> Vec<nexus_bar::start::App> {
    let list = tauri::async_runtime::spawn_blocking(nexus_bar::start::apps);
    list.await.unwrap_or_default()
}

/// The argument that makes this program the guard of a bar.
pub const GUARD: &str = "bar-guard";
const STAY: &str = "stay";

fn call_guard(args: &[String]) {
    let mut command = std::process::Command::new(match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return tracing::error!("the bar has no guard: {e}"),
    });
    let command = command.arg(GUARD).args(args).stdin(Stdio::null());
    if let Err(e) = command.spawn() {
        tracing::error!("the bar has no guard: {e}");
    }
}

/// Stays next to the bar until it ends, then gives back the taskbar of Windows if nobody else did:
/// Nexus does it on its own, but it could have gone down with the bar.
pub fn guard(args: &[String]) -> Outcome<()> {
    let [port, bar, stay @ ..] = args else {
        return Err("bar-guard PORT PROCESS".into());
    };
    if stay.is_empty() {
        // Whoever closes a program with all those it started must not find this one: it's started
        // by a program that is gone.
        call_guard(&[port.clone(), bar.clone(), STAY.to_owned()]);
        return Ok(());
    }
    nexus_bar::guard::wait(bar.parse()?);
    // The time for Nexus to open another one.
    std::thread::sleep(Duration::from_secs(5));
    if !nexus_bar::is_open(port.parse()?) {
        restore();
    }
    Ok(())
}

pub fn run(port: u16) -> Outcome<()> {
    let app = tauri::Builder::default()
        // Or, with a window of this program in front, Windows would hide the keyboard and the mouse
        // from the hooks.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .invoke_handler(tauri::generate_handler![
            bar_state,
            bar_icon,
            bar_open,
            bar_hint,
            bar_menu,
            bar_choose,
            bar_shape,
            bar_do,
            bar_apps,
            bar_find,
            bar_inside,
            bar_known,
            bar_windows,
            bar_desks,
            bar_wall,
            bar_rise,
            bar_live,
            bar_clips,
            bar_link,
            bar_net,
            bar_wifi,
            bar_vpn,
            bar_speed,
            bar_radio,
            bar_ai,
            bar_claude,
            bar_remover,
            bar_shell,
            bar_shell_choose,
            bar_rename,
            bar_jumps,
            bar_jump,
            bar_lately,
            bar_user,
            bar_settings,
            bar_quick,
            bar_tongues,
            widgets::ground_state,
            widgets::ground_shape,
            widgets::ground_lift,
            widgets::ground_studio,
            widgets::ground_waves
        ])
        .manage(Shared {
            port,
            now: Mutex::default(),
            arranging: Mutex::default(),
        })
        .manage(widgets::Grounds::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            nexus_bar::only_one(port, move || handle.exit(0));
            call_guard(&[port.to_string(), std::process::id().to_string()]);
            let handle = app.handle().clone();
            nexus_bar::watch(move |tasks| {
                handle.state::<Shared>().now().tasks = tasks;
                tell(&handle);
            });
            let handle = app.handle().clone();
            // If Nexus stops the lines end, and the bar goes on with the last ones.
            std::thread::spawn(move || {
                let born = Instant::now();
                for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                    match serde_json::from_str(&line) {
                        Ok(Wish {
                            bar,
                            widgets,
                            paint,
                        }) => {
                            nexus_bar::paint::set(paint);
                            let bar = if bar.on { bar } else { nothing() };
                            let old = handle.state::<Shared>().now().bar.clone();
                            if old != bar {
                                handle.state::<Shared>().now().bar = bar.clone();
                                arrange(&handle);
                                services(&handle, &bar);
                            }
                            widgets::set(&handle, widgets);
                        }
                        Err(e) => tracing::error!("settings of the bar: {e}"),
                    }
                }
                raise(port, born);
            });
            Ok(())
        })
        .build(crate::tray::context())?;
    app.run(|_, event| {
        if let RunEvent::Exit = event {
            restore();
        }
        // With no screen chosen it waits for the next settings.
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
        }
    });
    Ok(())
}

/// Nexus is gone. If someone had closed it the bar would be closing too: it stopped by itself, and
/// is started again. Its new bar takes the place of this one.
fn raise(port: u16, born: Instant) {
    let before = std::env::var(RAISED).ok().and_then(|n| n.parse().ok());
    let Some(before): Option<u32> = before else {
        return;
    };
    std::thread::sleep(Duration::from_secs(4));
    let place = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    if std::net::TcpStream::connect_timeout(&place, Duration::from_secs(1)).is_ok() {
        return;
    }
    let before = if born.elapsed() > RAISES_IN {
        0
    } else {
        before
    };
    if before >= RAISES {
        return tracing::error!("Nexus keeps stopping: it stays closed");
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let nexus = std::process::Command::new(exe)
        .arg(crate::tray::HIDDEN)
        .env(RAISED, (before + 1).to_string())
        .spawn();
    if let Err(e) = nexus {
        tracing::error!("Nexus doesn't start again: {e}");
    }
}

/// In Nexus: keeps the bar open while the settings want it.
pub async fn keep(app: Arc<nexus_server::App>) {
    let (mut settings, mut theme) = (app.desk.settings(), app.desk.theme());
    let mut open: Option<(Child, ChildStdin)> = None;
    let mut sent = None;
    let mut falls: Vec<Instant> = Vec::new();
    // Left hidden the last time, if everything went down together.
    put_back().await;
    loop {
        let wish = {
            let now = settings.borrow_and_update();
            Wish {
                bar: now.bar.clone(),
                widgets: now.widgets.clone(),
                paint: theme.borrow_and_update().native,
            }
        };
        if !wish.any() {
            falls.clear();
            if open.is_some() {
                close();
            }
        } else if open.is_none() && falls.len() < FALLS {
            sent = None;
            open = start();
            if open.is_none() {
                falls.push(Instant::now());
            }
        }
        if wish.any()
            && let Some((_, input)) = &mut open
            && sent.as_ref() != Some(&wish)
            && let Ok(mut line) = serde_json::to_string(&wish)
        {
            line.push('\n');
            if input.write_all(line.as_bytes()).await.is_ok() {
                sent = Some(wish);
            }
        }
        let ended = async {
            match &mut open {
                Some((child, _)) => child.wait().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            changed = settings.changed() => if changed.is_err() { return },
            _ = theme.changed() => {}
            status = ended => {
                open = None;
                put_back().await;
                let wanted = {
                    let now = settings.borrow();
                    now.bar.on || !now.widgets.is_empty()
                };
                if wanted {
                    tracing::warn!("the bar closed by itself: {status:?}");
                    falls.retain(|f| f.elapsed() < FALLS_IN);
                    falls.push(Instant::now());
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    }
}

/// The taskbar of Windows comes back whenever the bar isn't there.
async fn put_back() {
    let _ = tokio::task::spawn_blocking(restore).await;
}

/// Wears the right theme as the hours pass and the wallpaper changes. Never ends.
pub async fn follow_theme(app: Arc<nexus_server::App>) {
    const LOOK: Duration = Duration::from_secs(5);
    let mut settings = app.desk.settings();
    loop {
        let now = settings.borrow_and_update().theme.clone();
        let still = now.evening.is_none() && !nexus_core::theme::looks_at_wallpaper(&now.name);
        let desk = app.clone();
        let _ = tokio::task::spawn_blocking(move || desk.desk.dress()).await;
        tokio::select! {
            changed = settings.changed() => if changed.is_err() { return },
            () = tokio::time::sleep(LOOK), if !still => {}
        }
    }
}

/// The ready texts work without the bar too. Never ends.
pub async fn follow_texts(app: Arc<nexus_server::App>) {
    let mut settings = app.desk.settings();
    let mut set = Vec::new();
    loop {
        let now = settings.borrow_and_update().texts.clone();
        if now != set {
            nexus_bar::ready::set(now.clone());
            set = now;
        }
        if settings.changed().await.is_err() {
            return;
        }
    }
}

fn start() -> Option<(Child, ChildStdin)> {
    let exe = std::env::current_exe().ok()?;
    let raised = std::env::var(RAISED).unwrap_or_else(|_| "0".into());
    let child = Command::new(exe)
        .arg("bar")
        .env(RAISED, raised)
        .stdin(Stdio::piped())
        .spawn();
    let mut child = child
        .inspect_err(|e| tracing::error!("the bar doesn't start: {e}"))
        .ok()?;
    let input = child.stdin.take()?;
    Some((child, input))
}

/// Closes it when Nexus closes, too.
pub fn close() {
    nexus_bar::quit(PORT);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// One that is missing stays silent, and only in the app that is installed.
    #[test]
    fn the_page_may_ask_for_every_command() {
        let (code, may) = (
            include_str!("bar.rs"),
            include_str!("../capabilities/bar.json"),
        );
        let made = code.split("#[tauri::command]").skip(1).filter_map(|rest| {
            let name = rest.split_once("fn ")?.1.split(['(', '<']).next()?;
            name.starts_with("bar_").then(|| name.replace('_', "-"))
        });
        let missing: Vec<_> = made
            .filter(|n| !may.contains(&format!("\"allow-{n}\"")))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn every_window_is_on_one_bar() {
        let spot = |monitor: &str, x| Spot {
            monitor: monitor.into(),
            screen: [x, 0, 100, 100],
            form: Form {
                edge: Edge::Left,
                floats: false,
                center: false,
                hides: false,
            },
            main: false,
        };
        let task = |id, x| Task {
            desk: None,
            id,
            title: "t".into(),
            path: "p".into(),
            name: "n".into(),
            exe: "p.exe".into(),
            calls: false,
            active: false,
            away: false,
            at: (x, 50),
        };
        let now = Now {
            tasks: vec![task(1, 50), task(2, 150), task(3, 950)],
            spots: [
                ("bar-0".to_owned(), spot("a", 0)),
                ("bar-1".to_owned(), spot("b", 100)),
            ]
            .into(),
            ..Now::default()
        };
        let ids = |label: &str| -> Vec<i64> {
            let view: serde_json::Value = serde_json::from_str(&now.view(label).unwrap()).unwrap();
            assert_eq!(view["edge"], "left");
            let tasks = view["tasks"].as_array().unwrap();
            tasks.iter().map(|t| t["id"].as_i64().unwrap()).collect()
        };
        assert_eq!(ids("bar-0"), [1, 3]);
        assert_eq!(ids("bar-1"), [2]);
        let menus = |now: &Now| [now.menu("bar-0"), now.menu("bar-1")];
        assert_eq!(menus(&now), [true, false]);
        let mut now = now;
        for (on, wanted) in [
            ("b", [false, true]),
            ("*", [true, true]),
            ("gone", [true, false]),
        ] {
            now.bar.start_on = on.into();
            assert_eq!(menus(&now), wanted);
        }
    }
}
