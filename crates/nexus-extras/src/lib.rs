//! Live data for the widgets: statistics, music, batteries and PC wallpaper.
//!
//! Every part has its own thread and writes to a single state. If no deck is watching nothing is
//! read (music is the exception: it waits for Windows' notices, which cost nothing at rest).

mod batteries;
mod images;
mod media;
pub mod radios;
pub mod sensors;
mod stats;
mod wallpaper;

pub use batteries::Battery;
pub use media::{Media, MediaCommand};
pub use radios::{Radio, Radios};
pub use stats::Stats;
pub use wallpaper::{Wallpaper, list as images_in};

use images::Images;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Live {
    pub stats: Option<Stats>,
    /// Only the sensors someone shows.
    pub sensors: BTreeMap<String, (i64, sensors::Kind)>,
    pub media: Option<Media>,
    pub batteries: Vec<Battery>,
    /// Folder → picture in use.
    pub wallpapers: BTreeMap<String, Wallpaper>,
    /// Items in the recycle bin, if a button shows them.
    pub bin: Option<u64>,
    /// Wi-Fi and Bluetooth, if a button shows them.
    pub radios: Radios,
}

/// What the widgets of the configuration need.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Needs {
    pub wallpapers: Vec<String>,
    pub razer: bool,
    pub bin: bool,
    pub radios: bool,
    pub sensors: BTreeSet<String>,
}

enum Slow {
    Needs(Needs),
    /// A deck has just connected.
    Refresh,
    Bin,
    Radios,
    NextWallpaper(String),
    Wallpaper(String, String),
}

#[derive(Clone)]
pub struct Extras {
    live: Arc<watch::Sender<Live>>,
    sensors: Arc<Mutex<BTreeSet<String>>>,
    slow: Sender<Slow>,
    media: Sender<media::Event>,
    covers: Arc<Images>,
    walls: Arc<Images>,
    games: Arc<Images>,
    /// Spotify covers and wallpaper thumbnails.
    cards: Arc<Images>,
    gallery: Arc<Mutex<wallpaper::Known>>,
}

/// Windows already knows the Bluetooth batteries, Razer ones must be queried: less often, so as not
/// to keep the mouse awake.
const SLOW: Duration = Duration::from_secs(10);
const RAZER: Duration = Duration::from_secs(30);

impl Extras {
    pub fn start() -> Self {
        let (extras, slow, media_inbox) = Self::parts();
        let live = extras.live.clone();
        thread("statistiche", move || stats::run(&live));
        let (live, wanted) = (extras.live.clone(), extras.sensors.clone());
        thread("sensors", move || sensors::run(&live, &wanted));
        let (live, covers, notify) = (
            extras.live.clone(),
            extras.covers.clone(),
            extras.media.clone(),
        );
        thread("musica", move || {
            if let Err(e) = media::run(&media_inbox, &notify, &live, &covers) {
                tracing::error!("music not available: {e}");
            }
        });
        let (live, walls) = (extras.live.clone(), extras.walls.clone());
        thread("batteries and wallpaper", move || {
            slow_loop(&slow, &live, &walls)
        });
        extras
    }

    /// Without threads, for tests: whoever tests decides the state.
    pub fn fake(live: Live) -> Self {
        let (extras, _, _) = Self::parts();
        extras.live.send_replace(live);
        extras
    }

    fn parts() -> (Self, mpsc::Receiver<Slow>, mpsc::Receiver<media::Event>) {
        let (slow, slow_inbox) = mpsc::channel();
        let (media, media_inbox) = mpsc::channel();
        let live = Arc::new(watch::Sender::new(Live::default()));
        let extras = Self {
            live,
            sensors: Arc::default(),
            slow,
            media,
            covers: Images::new(32),
            walls: Images::new(32),
            games: Images::new(32),
            cards: Images::new(200),
            gallery: Arc::default(),
        };
        (extras, slow_inbox, media_inbox)
    }

    /// As long as someone is listening, the data is refreshed.
    pub fn subscribe(&self) -> watch::Receiver<Live> {
        let _ = self.slow.send(Slow::Refresh);
        self.live.subscribe()
    }

    /// Title, artist and whether it's playing. `None` if no deck is watching.
    pub fn song(&self) -> Option<(String, String, bool)> {
        if self.live.receiver_count() == 0 {
            return None;
        }
        let live = self.live.borrow();
        let song = live.media.as_ref();
        Some(song.map_or_else(Default::default, |m| {
            (m.title.clone(), m.artist.clone(), m.playing)
        }))
    }

    pub fn configure(&self, needs: Needs) {
        *self.sensors.lock().unwrap_or_else(PoisonError::into_inner) = needs.sensors.clone();
        let _ = self.slow.send(Slow::Needs(needs));
    }

    pub fn media(&self, command: MediaCommand) {
        let _ = self.media.send(media::Event::Command(command));
    }

    pub fn next_wallpaper(&self, folder: &str) {
        let _ = self.slow.send(Slow::NextWallpaper(folder.into()));
    }

    /// Name and thumbnail of the pictures in the folder. It blocks.
    pub fn gallery(&self, folder: &str) -> Vec<(String, String)> {
        let mut known = self.gallery.lock().unwrap_or_else(PoisonError::into_inner);
        wallpaper::gallery(folder.as_ref(), &mut known, &self.cards)
    }

    /// A thumbnail for every picture or folder (its first picture). It blocks.
    pub fn covers_of(&self, sources: &[PathBuf]) -> Vec<Option<String>> {
        let first = |s: &PathBuf| match s.is_dir() {
            true => images_in(s).into_iter().next().unwrap_or_default(),
            false => s.clone(),
        };
        let files: Vec<PathBuf> = sources.iter().map(first).collect();
        let mut known = self.gallery.lock().unwrap_or_else(PoisonError::into_inner);
        wallpaper::prepare(&files, &mut known, &self.cards);
        let id = |f| known.get(f).map(|(_, id)| id.clone());
        files.iter().map(id).collect()
    }

    pub fn wallpaper(&self, folder: &str, name: &str) {
        let _ = self.slow.send(Slow::Wallpaper(folder.into(), name.into()));
    }

    /// Prepares a downloaded picture. It blocks.
    pub fn picture(&self, data: &[u8]) -> Option<String> {
        self.cards.put(&image::load_from_memory(data).ok()?, 160)
    }

    /// The recycle bin has just been emptied.
    pub fn refresh(&self) {
        let _ = self.slow.send(Slow::Bin);
    }

    /// Wi-Fi or Bluetooth has just changed.
    pub fn refresh_radios(&self) {
        let _ = self.slow.send(Slow::Radios);
    }

    /// Prepares a game's cover and returns its id. It blocks: it reads and shrinks a file.
    pub fn cover(&self, file: &std::path::Path) -> Option<String> {
        self.games.put(&image::open(file).ok()?, 420)
    }

    /// JPEG of a cover or a wallpaper, from its random id.
    pub fn image(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        self.covers
            .get(id)
            .or_else(|| self.walls.get(id))
            .or_else(|| self.games.get(id))
            .or_else(|| self.cards.get(id))
    }
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(run) {
        tracing::error!("thread \"{name}\" not started: {e}");
    }
}

fn slow_loop(inbox: &mpsc::Receiver<Slow>, live: &watch::Sender<Live>, walls: &Images) {
    let mut needs = Needs::default();
    let mut razer = (None::<Instant>, batteries::Remembered::default());
    let mut last = None::<Instant>;
    loop {
        match inbox.recv_timeout(SLOW) {
            Ok(Slow::Needs(new)) => {
                if new == needs {
                    continue;
                }
                needs = new;
            }
            // Several decks connecting together don't read everything again each time.
            Ok(Slow::Refresh) if last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) => {
                continue;
            }
            Ok(Slow::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Slow::NextWallpaper(folder)) => {
                if needs.wallpapers.contains(&folder)
                    && let Err(e) = wallpaper::next(&PathBuf::from(&folder))
                {
                    tracing::warn!("wallpaper not changed: {e}");
                }
                show_wallpapers(&needs, live, walls);
                continue;
            }
            Ok(Slow::Wallpaper(folder, name)) => {
                if needs.wallpapers.contains(&folder)
                    && let Err(e) = wallpaper::choose(&PathBuf::from(&folder), &name)
                {
                    tracing::warn!("wallpaper not changed: {e}");
                }
                show_wallpapers(&needs, live, walls);
                continue;
            }
            Ok(Slow::Bin) => {
                show_bin(&needs, live);
                continue;
            }
            Ok(Slow::Radios) => {
                show_radios(&needs, live);
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if live.receiver_count() == 0 {
            continue;
        }
        last = Some(Instant::now());
        show_bin(&needs, live);
        show_radios(&needs, live);
        show_wallpapers(&needs, live, walls);
        if !needs.razer {
            razer = Default::default();
        } else if razer.0.is_none_or(|t| t.elapsed() >= RAZER) {
            razer.0 = Some(Instant::now());
            razer.1.update(batteries::razer());
        }
        let mut found = batteries::bluetooth();
        found.extend(razer.1.list());
        live.send_if_modified(|l| replace(&mut l.batteries, found));
    }
}

fn show_bin(needs: &Needs, live: &watch::Sender<Live>) {
    use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure declares its size; no path = every recycle bin.
    let read = needs.bin && unsafe { SHQueryRecycleBinW(None, &mut info) }.is_ok();
    let count = info.i64NumItems.max(0) as u64;
    live.send_if_modified(|l| replace(&mut l.bin, read.then_some(count)));
}

fn show_radios(needs: &Needs, live: &watch::Sender<Live>) {
    let now = needs.radios.then(radios::read).unwrap_or_default();
    live.send_if_modified(|l| replace(&mut l.radios, now));
}

fn show_wallpapers(needs: &Needs, live: &watch::Sender<Live>, walls: &Images) {
    let old = live.borrow().wallpapers.clone();
    let new = needs
        .wallpapers
        .iter()
        .map(|folder| {
            (
                folder.clone(),
                wallpaper::state(&PathBuf::from(folder), old.get(folder), walls),
            )
        })
        .collect();
    live.send_if_modified(|l| replace(&mut l.wallpapers, new));
}

fn replace<T: PartialEq>(slot: &mut T, new: T) -> bool {
    let changed = *slot != new;
    if changed {
        *slot = new;
    }
    changed
}
