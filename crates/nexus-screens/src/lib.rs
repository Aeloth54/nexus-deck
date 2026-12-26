//! The PC's screens: the mouse crossing at the same height, and wallpapers for every screen.

pub mod dark;
mod fonts;
pub mod lights;
mod monitors;
mod mouse;
pub mod power;
mod thumbs;
mod walls;

pub use fonts::families as fonts;
pub use monitors::{Area, Monitor, list as monitors};
use nexus_text::tr;
pub use walls::photos;

use mouse::Mouse;
use nexus_config::{Place, Screens as Wanted, View, WallSet};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use walls::{ALL, Step};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseState {
    #[default]
    Off,
    On,
    /// Off while a game is running.
    Game,
    /// With a single screen it isn't needed.
    OneScreen,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub monitors: Vec<Monitor>,
    pub mouse: MouseState,
    /// Name of the wallpaper group in use.
    pub set: Option<String>,
    /// The picture in use: per screen, or under `""` if it's spread across all.
    pub shown: BTreeMap<String, Shown>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub name: String,
    pub file: PathBuf,
    /// Random, new at every change.
    pub id: String,
    /// Small JPEG of the visible part, for the phone.
    pub small: Arc<Vec<u8>>,
}

enum Event {
    Wanted(Wanted),
    Game(bool),
    Next,
    /// A specific photo, for a source of the group in use.
    Show(String, PathBuf),
    /// The photo to start from when the group about to be used arrives.
    Prefer(String, PathBuf),
    /// The mouse thread tells whether the correction is active.
    Hooked(bool),
}

#[derive(Clone)]
pub struct Screens {
    pub lights: lights::Lights,
    pub dark: dark::Dark,
    pub power: power::Power,
    events: Sender<Event>,
    state: Arc<watch::Sender<State>>,
    thumbs: Arc<Mutex<thumbs::Thumbs>>,
}

/// A photo for the Studio, just big enough to place it. It blocks.
pub fn preview(file: &Path) -> Result<Vec<u8>, String> {
    walls::thumbnail(&walls::open(file)?, 1600).ok_or_else(|| tr!("Can't read the picture").into())
}

/// How often to check whether the screens have changed.
const LOOK: Duration = Duration::from_secs(3);
/// How many damaged photos are skipped before giving up, until the next change.
const TRIES: usize = 20;

impl Screens {
    /// `folder`: where to keep the cropped pictures.
    pub fn start(folder: PathBuf) -> Self {
        let (screens, inbox) = Self::parts(
            lights::Lights::start(),
            dark::Dark::start(),
            power::Power::start(),
        );
        let (events, state) = (screens.events.clone(), screens.state.clone());
        let run = move || Worker::new(folder, events, state).run(&inbox);
        if let Err(e) = std::thread::Builder::new()
            .name("schermi".into())
            .spawn(run)
        {
            tracing::error!("screens not available: {e}");
        }
        screens
    }

    /// Without threads, for tests: it touches neither mouse nor wallpapers.
    pub fn fake(state: State) -> Self {
        let (screens, _) = Self::parts(
            lights::Lights::fake(),
            dark::Dark::fake(),
            power::Power::fake(),
        );
        screens.state.send_replace(state);
        screens
    }

    fn parts(
        lights: lights::Lights,
        dark: dark::Dark,
        power: power::Power,
    ) -> (Self, mpsc::Receiver<Event>) {
        let (events, inbox) = mpsc::channel();
        let state = Arc::default();
        let thumbs = Arc::default();
        (
            Self {
                lights,
                dark,
                power,
                events,
                state,
                thumbs,
            },
            inbox,
        )
    }

    pub fn configure(&self, wanted: Wanted) {
        let _ = self.events.send(Event::Wanted(wanted));
    }

    /// While a game is running only the mouse correction stops.
    pub fn game(&self, open: bool) {
        let _ = self.events.send(Event::Game(open));
    }

    pub fn next_wallpaper(&self) {
        let _ = self.events.send(Event::Next);
    }

    pub fn show(&self, key: String, file: PathBuf) {
        let _ = self.events.send(Event::Show(key, file));
    }

    /// Like `show`, for a group that is about to be used.
    pub fn prefer(&self, key: String, file: PathBuf) {
        let _ = self.events.send(Event::Prefer(key, file));
    }

    /// The ids of the small photos, to choose from. It blocks.
    pub fn thumbs(&self, files: &[PathBuf]) -> Vec<String> {
        let mut thumbs = self.thumbs.lock().unwrap_or_else(PoisonError::into_inner);
        thumbs.ids(files)
    }

    /// The photo behind an id.
    pub fn thumb_file(&self, id: &str) -> Option<PathBuf> {
        let thumbs = self.thumbs.lock().unwrap_or_else(PoisonError::into_inner);
        thumbs.file(id).map(Into::into)
    }

    /// The small photo with that id, made now if it's missing. It blocks.
    pub fn thumb(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        thumbs::jpeg(&self.thumbs, id)
    }

    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.state.subscribe()
    }

    /// The small JPEG of a wallpaper in use, from its id.
    pub fn image(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let state = self.state.borrow();
        let mut shown = state.shown.values();
        shown.find(|s| s.id == id).map(|s| s.small.clone())
    }

    pub fn state(&self) -> State {
        self.state.borrow().clone()
    }
}

struct Worker {
    folder: PathBuf,
    state: Arc<watch::Sender<State>>,
    mouse: Option<Mouse>,
    wanted: Wanted,
    game: bool,
    monitors: Vec<Monitor>,
    /// The screens given to the mouse thread; empty if it's off.
    given: Vec<Monitor>,
    /// The chosen pictures, remembered after a restart too.
    chosen: BTreeMap<String, PathBuf>,
    preferred: Option<(String, PathBuf)>,
    next: Option<Instant>,
    round: u32,
}

fn com() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    // SAFETY: no pointers; it applies to this thread and is never undone.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// A game stops only the mouse: wallpapers and the rest of Nexus don't look at it.
fn mouse_state(wanted: bool, monitors: usize, game: bool) -> MouseState {
    match (wanted, monitors) {
        (false, _) => MouseState::Off,
        (_, 0 | 1) => MouseState::OneScreen,
        _ if game => MouseState::Game,
        _ => MouseState::On,
    }
}

/// The photos to start from when the settings change.
fn adopt(
    chosen: &mut BTreeMap<String, PathBuf>,
    old: &Wanted,
    new: &Wanted,
    preferred: Option<(String, PathBuf)>,
) {
    // After a time with the same photo everywhere, they are chosen anew.
    let same = |w: &Wanted| w.active_set().is_some_and(|s| s.same && !s.span);
    if same(old) && !same(new) {
        chosen.clear();
    }
    chosen.extend(preferred);
}

fn new_id() -> String {
    let mut key = [0u8; 16];
    // Without random numbers the picture has no id, and the phone can't ask for it.
    match getrandom::fill(&mut key) {
        Ok(()) => key.iter().map(|b| format!("{b:02x}")).collect(),
        Err(_) => String::new(),
    }
}

fn dice() -> usize {
    getrandom::u32().unwrap_or_default() as usize
}

impl Worker {
    fn new(folder: PathBuf, events: Sender<Event>, state: Arc<watch::Sender<State>>) -> Self {
        let chosen = std::fs::read(folder.join("in-use.json"))
            .ok()
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default();
        Self {
            folder,
            state,
            mouse: Mouse::start(move |on| drop(events.send(Event::Hooked(on)))),
            wanted: Wanted::default(),
            game: false,
            monitors: Vec::new(),
            given: Vec::new(),
            chosen,
            preferred: None,
            next: None,
            round: 0,
        }
    }

    fn run(mut self, inbox: &mpsc::Receiver<Event>) {
        com();
        // SAFETY: it concerns only this thread: positions must be in real pixels.
        unsafe {
            use windows::Win32::UI::HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
            };
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        };
        let mut started = false;
        loop {
            let wait = self.next.map_or(LOOK, |t| {
                t.saturating_duration_since(Instant::now()).min(LOOK)
            });
            match inbox.recv_timeout(wait) {
                Ok(Event::Wanted(new)) => {
                    let old = std::mem::replace(&mut self.wanted, new);
                    let changed = !std::mem::replace(&mut started, true)
                        || old.active_set() != self.wanted.active_set()
                        || old.places != self.wanted.places
                        || old.panels != self.wanted.panels;
                    adopt(&mut self.chosen, &old, &self.wanted, self.preferred.take());
                    self.look();
                    if changed {
                        self.apply(Step::Keep);
                    }
                }
                Ok(Event::Game(open)) => {
                    self.game = open;
                    self.follow_mouse();
                }
                Ok(Event::Next) => self.apply(Step::Next),
                Ok(Event::Show(key, file)) => {
                    self.chosen.insert(key, file);
                    self.apply(Step::Keep);
                }
                Ok(Event::Prefer(key, file)) => self.preferred = Some((key, file)),
                Ok(Event::Hooked(on)) => {
                    let failed = !on && !self.given.is_empty();
                    if failed {
                        self.state.send_modify(|s| s.mouse = MouseState::Failed);
                    }
                }
                Err(RecvTimeoutError::Timeout)
                    if self.next.is_some_and(|t| t <= Instant::now()) =>
                {
                    self.apply(Step::Next);
                }
                // Before the settings arrive there is no knowing what to do.
                Err(RecvTimeoutError::Timeout) if started => {
                    if self.look() {
                        self.apply(Step::Keep);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Reads the screens again. `true` if one of them changed.
    fn look(&mut self) -> bool {
        let now = monitors::list(&self.wanted);
        // While Windows changes resolution there may be no screen for a moment.
        let changed = now != self.monitors && !now.is_empty();
        if changed {
            self.monitors.clone_from(&now);
            self.state.send_modify(|s| s.monitors = now);
        }
        self.follow_mouse();
        changed
    }

    fn follow_mouse(&mut self) {
        let state = mouse_state(self.wanted.mouse, self.monitors.len(), self.game);
        let give = match state {
            MouseState::On => self.monitors.clone(),
            _ => Vec::new(),
        };
        if give == self.given {
            // An error stays written until something changes.
            if state != MouseState::On {
                self.state
                    .send_if_modified(|s| std::mem::replace(&mut s.mouse, state) != state);
            }
            return;
        }
        self.given = give;
        let state = match &self.mouse {
            Some(mouse) => {
                mouse.set(&self.given);
                state
            }
            None => MouseState::Failed,
        };
        tracing::info!("mouse across screens: {state:?}");
        self.state.send_modify(|s| s.mouse = state);
    }

    fn apply(&mut self, step: Step) {
        self.next = None;
        let Some(set) = self.wanted.active_set().cloned() else {
            // No group: the wallpaper stays the current one.
            self.state.send_modify(|s| {
                s.set = None;
                s.shown.clear();
                s.error = None;
            });
            return;
        };
        if self.monitors.is_empty() {
            return;
        }
        if walls::rotates(&set, &self.monitors) {
            self.next = Some(Instant::now() + Duration::from_secs(u64::from(set.minutes) * 60));
        }
        self.round += 1;
        // A photo that won't open is skipped: it must stop neither the folder nor the other
        // screens.
        let mut bad = BTreeSet::new();
        let mut trouble = None;
        let (chosen, result) = loop {
            let chosen = walls::choose(&set, &self.monitors, &self.chosen, step, &bad, dice);
            let result = if chosen.is_empty() && !set.sources.is_empty() {
                let none = tr!("No pictures found for this group").to_owned();
                Err((None, trouble.clone().unwrap_or(none)))
            } else {
                self.show(&set, &chosen)
            };
            match result {
                Err((Some(file), e)) if bad.len() < TRIES => {
                    tracing::warn!("wallpapers: {e}");
                    bad.insert(file);
                    trouble = Some(e);
                }
                result => break (chosen, result.map_err(|(_, e)| e)),
            }
        };
        match &result {
            Ok(_) => self.chosen = chosen,
            Err(e) => tracing::warn!("wallpapers: {e}"),
        }
        let text = serde_json::to_vec_pretty(&self.chosen).unwrap_or_default();
        if result.is_ok()
            && let Err(e) = std::fs::create_dir_all(&self.folder)
                .and_then(|()| std::fs::write(self.folder.join("in-use.json"), text))
        {
            tracing::warn!("current wallpapers not saved: {e}");
        }
        self.state.send_modify(|s| {
            s.set = Some(set.name);
            match result {
                Ok(shown) => (s.shown, s.error) = (shown, trouble),
                Err(e) => s.error = Some(e),
            }
        });
    }

    /// The error also tells which photo won't open, if it's to blame.
    fn show(
        &self,
        set: &WallSet,
        chosen: &BTreeMap<String, PathBuf>,
    ) -> Result<BTreeMap<String, Shown>, (Option<PathBuf>, String)> {
        let mut shown = BTreeMap::new();
        let mut files: Vec<(&str, PathBuf)> = Vec::new();
        let mut last = None;
        for (key, file) in chosen {
            // The same photo on every screen is opened only once.
            let image = match last.take() {
                Some((f, image)) if f == file => image,
                _ => walls::open(file).map_err(|e| (Some(file.clone()), e))?,
            };
            let view = set.view(key, file);
            let screens: Vec<_> = self
                .monitors
                .iter()
                .enumerate()
                .filter(|(_, m)| key == ALL || m.id == *key)
                .collect();
            let places: Vec<Place> = screens.iter().map(|(_, m)| m.place).collect();
            if key == ALL || view != View::default() {
                let cuts: Vec<_> = screens.iter().map(|(n, m)| (*n, m.area, m.place)).collect();
                let made = walls::spread(&image, &cuts, view, &self.folder, self.round)
                    .map_err(|e| (None, e))?;
                files.extend(screens.iter().map(|(_, m)| m.id.as_str()).zip(made));
            } else {
                // Windows takes care of centering, without copies.
                files.push((key, file.clone()));
            }
            let small = walls::shown(&image, &places, view).unwrap_or_default();
            shown.insert(
                key.clone(),
                Shown {
                    name: file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    file: file.clone(),
                    id: new_id(),
                    small: Arc::new(small),
                },
            );
            last = Some((file, image));
        }
        let files: Vec<_> = files.iter().map(|(id, f)| (*id, f.as_path())).collect();
        walls::set(&files).map_err(|e| (None, e))?;
        Ok(shown)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_photo_touched_on_the_phone_wins_over_the_earlier_ones() {
        let group = |id: &str, same| WallSet {
            id: id.into(),
            same,
            ..Default::default()
        };
        let wanted = |active: &str| Wanted {
            sets: vec![group("same", true), group("each", false)],
            active: Some(active.into()),
            ..Default::default()
        };
        let start = || BTreeMap::from([("a".to_owned(), "1".into()), ("b".to_owned(), "1".into())]);
        let touched = |key: &str| Some((key.to_owned(), PathBuf::from("2")));

        let mut chosen = start();
        adopt(&mut chosen, &wanted("same"), &wanted("each"), touched("b"));
        assert_eq!(chosen, [("b".to_owned(), "2".into())].into());
        let mut chosen = start();
        adopt(&mut chosen, &wanted("each"), &wanted("same"), touched(ALL));
        assert_eq!(chosen[ALL], Path::new("2"));
        let mut chosen = start();
        adopt(&mut chosen, &wanted("each"), &wanted("each"), None);
        assert_eq!(chosen, start());
    }

    #[test]
    fn a_game_pauses_only_the_mouse_and_then_it_resumes() {
        assert_eq!(mouse_state(true, 3, false), MouseState::On);
        assert_eq!(mouse_state(true, 3, true), MouseState::Game);
        assert_eq!(mouse_state(true, 1, false), MouseState::OneScreen);
        assert_eq!(mouse_state(false, 3, true), MouseState::Off);
    }

    /// Turns the real correction on and off, without moving the mouse or touching the wallpaper.
    #[test]
    #[ignore = "uses the real screens"]
    fn it_stops_during_a_game_and_then_returns() {
        let folder = std::env::temp_dir().join(format!("nexus-screens-{}", std::process::id()));
        let screens = Screens::start(folder);
        let wait = |state: MouseState| {
            let limit = Instant::now() + Duration::from_secs(4);
            while screens.state().mouse != state {
                assert!(Instant::now() < limit, "{:?}", screens.state().mouse);
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        screens.configure(Wanted {
            mouse: true,
            ..Default::default()
        });
        wait(MouseState::On);
        screens.game(true);
        wait(MouseState::Game);
        screens.game(false);
        wait(MouseState::On);
        assert!(screens.state().shown.is_empty() && screens.state().monitors.len() > 1);
        screens.configure(Wanted::default());
        wait(MouseState::Off);
    }
}
