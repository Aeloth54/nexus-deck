//! Apps and games running on the PC: which run, which is in the foreground, bringing to front and
//! closing.

pub mod front;
pub mod menu;
mod processes;
mod steam;
mod windows_of;

pub use processes::{CloseError, close_game, name_of, path as exe_of};
pub use steam::{Game, game_exe};
pub use windows_of::{close, focus};

use processes::Process;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// Name of the executable, lowercase.
pub type Exe = String;
pub type Library = BTreeMap<Exe, Game>;

/// What to watch. The configuration decides.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Needs {
    /// Apps of the buttons: whether they are running matters.
    pub watched: BTreeSet<Exe>,
    /// Games beyond the Steam ones, with their title. It wins over Steam's title.
    pub games: BTreeMap<Exe, String>,
    /// There is a page that follows the foreground window.
    pub front: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playing {
    pub exe: Exe,
    pub title: String,
    pub cover: Option<PathBuf>,
    /// Process start, in milliseconds since 1970.
    pub started: i64,
    /// The game's folder, if Steam knows it.
    pub folder: Option<PathBuf>,
    /// Started now, not found already running when Nexus started.
    pub fresh: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub running: BTreeSet<Exe>,
    /// From the oldest to the most recent.
    pub games: Vec<Playing>,
    pub front: Option<Exe>,
    /// The installed Steam games.
    pub library: Arc<Library>,
}

enum Event {
    Needs(Needs),
    Library(Library),
}

#[derive(Clone)]
pub struct Apps {
    events: Sender<Event>,
    state: Arc<watch::Sender<State>>,
    fake: bool,
}

const SCAN: Duration = Duration::from_millis(1500);
const FRONT: Duration = Duration::from_millis(500);
const LIBRARY: Duration = Duration::from_secs(300);
/// A process older than this, when first seen, was already running.
const FRESH_MS: i64 = 15_000;

impl Apps {
    pub fn start() -> Self {
        let (apps, inbox) = Self::parts(State::default(), false);
        let state = apps.state.clone();
        thread("running apps", move || watch_apps(&inbox, &state));
        let events = apps.events.clone();
        thread("Steam library", move || {
            let mut scanner = steam::Scanner::default();
            while events.send(Event::Library(scanner.scan())).is_ok() {
                std::thread::sleep(LIBRARY);
            }
        });
        apps
    }

    /// For tests: whoever tests decides the state and no real window is touched.
    pub fn fake(state: State) -> Self {
        Self::parts(state, true).0
    }

    fn parts(state: State, fake: bool) -> (Self, Receiver<Event>) {
        let (events, inbox) = mpsc::channel();
        let state = Arc::new(watch::Sender::new(state));
        (
            Self {
                events,
                state,
                fake,
            },
            inbox,
        )
    }

    pub fn is_fake(&self) -> bool {
        self.fake
    }

    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.state.subscribe()
    }

    /// Only for tests, together with `fake`.
    pub fn pretend(&self, state: State) {
        self.state.send_replace(state);
    }

    pub fn configure(&self, needs: Needs) {
        let _ = self.events.send(Event::Needs(needs));
    }
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(run) {
        tracing::error!("thread \"{name}\" not started: {e}");
    }
}

fn watch_apps(inbox: &Receiver<Event>, publish: &watch::Sender<State>) {
    let mut needs = Needs::default();
    let mut state = State::default();
    let mut processes: Vec<Process> = Vec::new();
    let mut scanned = None::<Instant>;
    loop {
        match inbox.recv_timeout(if needs.front { FRONT } else { SCAN }) {
            Ok(Event::Needs(new)) if new == needs => continue,
            Ok(Event::Needs(new)) => {
                needs = new;
                scanned = None;
            }
            Ok(Event::Library(new)) if new == *state.library => continue,
            Ok(Event::Library(new)) => {
                tracing::info!("Steam games found: {}", new.len());
                state.library = Arc::new(new);
                scanned = None;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if scanned.is_none_or(|t| t.elapsed() >= SCAN) {
            scanned = Some(Instant::now());
            processes = processes::list();
            let open: BTreeSet<&str> = processes.iter().map(|p| p.name.as_str()).collect();
            state.running = needs
                .watched
                .iter()
                .filter(|w| open.contains(w.as_str()))
                .cloned()
                .collect();
            state.games = playing(&needs, &state, &processes);
        }
        state.front = if needs.front {
            front(state.front.take(), &processes)
        } else {
            None
        };
        publish.send_if_modified(|old| {
            let changed = *old != state;
            if changed {
                *old = state.clone();
            }
            changed
        });
    }
}

fn playing(needs: &Needs, state: &State, processes: &[Process]) -> Vec<Playing> {
    let mut found: BTreeMap<&str, Playing> = BTreeMap::new();
    for p in processes {
        // Another program's "game.exe" is not the Steam game with the same name.
        let steam = state.library.get(&p.name);
        let steam = steam.filter(|g| processes::belongs(p.pid, Some(&g.folder)));
        let title = needs.games.get(&p.name).or(steam.map(|g| &g.title));
        let Some(title) = title else { continue };
        if found.contains_key(p.name.as_str()) {
            continue;
        }
        let game = match state.games.iter().find(|g| g.exe == p.name) {
            // The start time doesn't change any more, even if the process can't be read.
            Some(known) => Playing {
                title: title.clone(),
                folder: steam.map(|g| g.folder.clone()),
                ..known.clone()
            },
            None => {
                let now = now_ms();
                let same = processes.iter().filter(|q| q.name == p.name);
                let started = same
                    .filter_map(|q| processes::started(q.pid))
                    .min()
                    .unwrap_or(now);
                Playing {
                    exe: p.name.clone(),
                    title: title.clone(),
                    cover: steam.and_then(|g| g.cover.clone()),
                    started,
                    folder: steam.map(|g| g.folder.clone()),
                    fresh: now - started < FRESH_MS,
                }
            }
        };
        found.insert(&p.name, game);
    }
    let mut games: Vec<_> = found.into_values().collect();
    games.sort_by_key(|g| g.started);
    games
}

/// Transient windows: they don't change the foreground app.
const PASSING: [&str; 7] = [
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "applicationframehost.exe",
];

fn front(last: Option<Exe>, processes: &[Process]) -> Option<Exe> {
    let pid = windows_of::front_pid();
    match processes.iter().find(|p| Some(p.pid) == pid) {
        Some(p) if !PASSING.contains(&p.name.as_str()) => Some(p.name.clone()),
        // The last one counts, as long as it's running.
        _ => last.filter(|l| processes.iter().any(|p| p.name == *l)),
    }
}

/// Whether a program is running: its executable, lowercase.
pub fn running(exe: &str) -> bool {
    processes::list().iter().any(|p| p.name == exe)
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_game_keeps_its_start_time() {
        let process = |name: &str, pid| Process {
            pid,
            parent: 0,
            name: name.into(),
        };
        let game = Game {
            id: String::new(),
            title: "Da Steam".into(),
            cover: None,
            // The test process lives under this folder.
            folder: std::env::current_exe()
                .and_then(|e| e.parent().unwrap().canonicalize())
                .unwrap(),
        };
        let mut state = State {
            library: Arc::new([("cs2.exe".to_owned(), game)].into()),
            ..Default::default()
        };
        let mut needs = Needs::default();
        // The test process has just started.
        let me = std::process::id();
        state.games = playing(
            &needs,
            &state,
            &[process("cs2.exe", me), process("altro.exe", 4)],
        );
        assert_eq!(state.games.len(), 1);
        assert_eq!(state.games[0].title, "Da Steam");
        assert!(state.games[0].fresh);

        // Same name, but in another folder: it's not it.
        let mut elsewhere = state.clone();
        let game = Arc::make_mut(&mut elsewhere.library);
        game.get_mut("cs2.exe").unwrap().folder = "C:\\Another place".into();
        assert!(playing(&needs, &elsewhere, &[process("cs2.exe", me)]).is_empty());

        let started = state.games[0].started;
        needs.games.insert("cs2.exe".into(), "My title".into());
        let again = playing(&needs, &state, &[process("cs2.exe", 0)]);
        assert_eq!(
            (again[0].started, again[0].title.as_str()),
            (started, "My title")
        );
        assert!(playing(&needs, &state, &[]).is_empty());
    }

    #[test]
    #[ignore = "reads the PC's real processes and games"]
    fn real_pc() {
        let start = Instant::now();
        println!(
            "{} processi in {:?}",
            processes::list().len(),
            start.elapsed()
        );
        let start = Instant::now();
        let mut scanner = steam::Scanner::default();
        let library = scanner.scan();
        let covers = library.values().filter(|g| g.cover.is_some()).count();
        println!(
            "{} giochi, {covers} copertine in {:?}",
            library.len(),
            start.elapsed()
        );
        if let Some((exe, _)) = library.iter().find(|(_, g)| g.cover.is_some()) {
            println!("with cover: {exe}");
        }
        let start = Instant::now();
        assert_eq!(scanner.scan(), library);
        println!("second time {:?}", start.elapsed());
    }
}
