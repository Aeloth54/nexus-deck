//! The names of all the files on the disks of the PC, to find them while one writes. It needs no
//! special permissions: each disk is read once in the background, then Windows tells what appears.
//! What disappears is noticed when it's about to be shown.

mod kind;
mod list;
mod walk;

pub use list::Hit;

use kind::{NOISE, fold, score};
use list::List;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Answer {
    pub list: Vec<Found>,
    /// Every disk was read.
    pub ready: bool,
}

const SHOWN: usize = 12;
/// Of these it looks at the date, and whether they are still there. The second time if most were
/// gone, as after deleting a big folder.
const LOOKED: [usize; 2] = [60, 1500];
/// A disk that was asleep doesn't hold the others.
const PATIENCE: Duration = Duration::from_millis(250);
/// The lists leave the memory this long after a search.
const REST: Duration = Duration::from_secs(60);
const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
/// Read again no more often than this when some changes were lost.
const SOONEST: Duration = Duration::from_secs(6 * 3600);
/// So long without Nexus and what changed is no longer known, in seconds of the PC being on.
const AWAY: u64 = 15 * 60;
/// Names that appeared since the last reading.
const MOST: usize = 50_000;

#[derive(Debug, Clone)]
struct More {
    /// Lowercase.
    name: String,
    path: String,
    folder: bool,
    kind: u8,
}

#[derive(Default)]
struct Disk {
    /// Where its list is.
    dir: Option<PathBuf>,
    open: Option<Arc<List>>,
    more: Vec<More>,
    known: HashSet<String>,
    /// Some changes were lost.
    holes: bool,
}

#[derive(Default)]
struct State {
    on: bool,
    /// Changes every time it's turned on or off.
    turn: u32,
    disks: HashMap<String, Disk>,
    used: Option<Instant>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut State) -> T) -> T {
    let mut state: MutexGuard<_> = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    work(state.get_or_insert_default())
}

/// `home`: the folder for the lists.
pub fn start(home: PathBuf) {
    let turn = with(|s| {
        if s.on {
            return None;
        }
        s.on = true;
        s.turn += 1;
        Some(s.turn)
    });
    if let Some(turn) = turn {
        std::thread::spawn(move || keep(&home, turn));
    }
}

pub fn stop() {
    with(|s| {
        s.on = false;
        s.turn += 1;
        s.disks.clear();
    });
}

fn over(turn: u32) -> bool {
    with(|s| s.turn != turn)
}

/// Seconds of the PC being on since it started, without those asleep.
fn awake() -> u64 {
    let mut time = 0;
    // SAFETY: a number valid for the call.
    let _ = unsafe { QueryUnbiasedInterruptTime(&mut time) };
    time / 10_000_000
}

/// Whether what changed while Nexus wasn't there can be ignored. `then`: when it was last there.
fn trusted(then: Option<u64>, now: u64) -> bool {
    then.is_some_and(|then| {
        // After a restart the count begins again.
        let away = if now >= then { now - then } else { now };
        away < AWAY
    })
}

fn keep(home: &Path, turn: u32) {
    let alive = home.join("alive");
    let then = std::fs::read_to_string(&alive).ok();
    let trusted = trusted(then.and_then(|t| t.trim().parse().ok()), awake());
    if let Err(e) = std::fs::create_dir_all(home) {
        return tracing::error!("list of the files: {e}");
    }
    while !over(turn) {
        for disk in walk::disks() {
            let new = with(|s| {
                let new = s.turn == turn && !s.disks.contains_key(&disk);
                if new {
                    s.disks.insert(disk.clone(), Disk::default());
                }
                new
            });
            if new {
                let home = home.to_owned();
                std::thread::spawn(move || follow(&home, &disk, trusted, turn));
            }
        }
        let _ = std::fs::write(&alive, awake().to_string());
        // Little by little: a short pause after the last search the memory goes back to Windows.
        for _ in 0..12 {
            std::thread::sleep(Duration::from_secs(5));
            with(|s| {
                if s.used.is_some_and(|u| u.elapsed() > REST) {
                    s.used = None;
                    s.disks.values_mut().for_each(|d| d.open = None);
                }
            });
            if over(turn) {
                return;
            }
        }
    }
}

/// `C-1700000000`: the disk and when its reading began.
fn lists(home: &Path, disk: &str) -> Vec<(u64, PathBuf)> {
    let begin = format!("{}-", disk.trim_end_matches(':'));
    let all = std::fs::read_dir(home).into_iter().flatten().flatten();
    let mut all: Vec<_> = all
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some((name.strip_prefix(&begin)?.parse().ok()?, e.path()))
        })
        .collect();
    all.sort();
    all
}

fn seconds() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

/// One disk, as long as it's needed: its list, its changes, and reading it again now and then.
fn follow(home: &Path, disk: &str, mut trusted: bool, turn: u32) {
    let mut last = None;
    for (when, dir) in lists(home, disk).into_iter().rev() {
        if last.is_none() && list::is_whole(&dir) {
            let more = read_more(&dir);
            with(|s| {
                if let Some(d) = s.disks.get_mut(disk).filter(|_| s.turn == turn) {
                    d.known = more.iter().map(|m| m.path.clone()).collect();
                    (d.dir, d.more, d.holes) = (Some(dir), more, !trusted);
                }
            });
            last = Some(when);
        } else {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    {
        let disk = disk.to_owned();
        std::thread::spawn(move || {
            while !over(turn) {
                walk::watch(&disk, |path| hear(&disk, path, turn));
                // The disk went away, for now or for good.
                hear(&disk, None, turn);
                std::thread::sleep(Duration::from_secs(60));
            }
        });
    }
    let there = || with(|s| s.turn == turn && s.disks.contains_key(disk));
    let mut failed = 0;
    while there() {
        let age = Duration::from_secs(seconds().saturating_sub(last.unwrap_or(0)));
        let holes = with(|s| s.disks.get(disk).is_some_and(|d| d.holes));
        // Not in the first minutes of the PC, when everything else is starting.
        let calm = awake() > 180;
        let old = age > WEEK || (holes && (age > SOONEST || !trusted) && calm);
        if (last.is_none() || old) && failed < 3 {
            let when = seconds();
            let dir = home.join(format!("{}-{when}", disk.trim_end_matches(':')));
            let before = with(|s| s.disks.get(disk).map_or(0, |d| d.more.len()));
            match read_disk(disk, &dir, last.is_none(), || !there()) {
                Ok(()) => {
                    renew(disk, dir, before, turn);
                    last = Some(when);
                    trusted = true;
                }
                Err(e) => {
                    failed += 1;
                    let _ = std::fs::remove_dir_all(dir);
                    if there() {
                        tracing::warn!("{disk} can't be listed: {e}");
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}

/// On a thread of its own, that gives way to all the others.
fn read_disk(
    disk: &str,
    dir: &Path,
    first: bool,
    stop: impl Fn() -> bool + Send,
) -> std::io::Result<()> {
    let start = Instant::now();
    let done = std::thread::scope(|scope| {
        let work = scope.spawn(|| {
            // The first time someone is waiting for it.
            let how = if first {
                THREAD_PRIORITY_BELOW_NORMAL
            } else {
                THREAD_MODE_BACKGROUND_BEGIN
            };
            // SAFETY: the thread is this one.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), how) };
            walk::list(disk, dir, stop)
        });
        work.join()
    });
    done.unwrap_or_else(|_| Err(std::io::Error::other("the reading stopped")))?;
    tracing::info!("{disk} read in {} seconds", start.elapsed().as_secs());
    Ok(())
}

/// The new list takes the place of the old one. What appeared during the reading stays apart: it
/// may have been missed. `before`: how many had appeared when it began.
fn renew(disk: &str, dir: PathBuf, before: usize, turn: u32) {
    let old = with(|s| {
        let d = s.disks.get_mut(disk).filter(|_| s.turn == turn)?;
        d.open = None;
        d.holes = false;
        d.more.drain(..before.min(d.more.len()));
        d.known = d.more.iter().map(|m| m.path.clone()).collect();
        let _ = d.more.iter().try_for_each(|m| write_more(&dir, m));
        d.dir.replace(dir)
    });
    // A search may still be reading it: then it goes at the next start.
    if let Some(old) = old {
        let _ = std::fs::remove_dir_all(old);
    }
}

fn read_more(dir: &Path) -> Vec<More> {
    let text = std::fs::read_to_string(dir.join("more")).unwrap_or_default();
    let one = |line: &str| {
        let (mark, path) = line.split_once(' ')?;
        more(path.to_owned(), mark == "d")
    };
    text.lines().filter_map(one).collect()
}

fn more(path: String, folder: bool) -> Option<More> {
    let kind = walk::place(&path)?;
    let name = fold(path.rsplit('\\').next()?);
    (!name.is_empty()).then_some(More {
        name,
        path,
        folder,
        kind,
    })
}

fn write_more(dir: &Path, one: &More) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    let mut file = options.create(true).append(true).open(dir.join("more"))?;
    writeln!(file, "{} {}", if one.folder { 'd' } else { 'f' }, one.path)
}

fn hear(disk: &str, path: Option<String>, turn: u32) -> bool {
    let Some(path) = path else {
        return with(|s| {
            let d = s.disks.get_mut(disk).filter(|_| s.turn == turn);
            d.map(|d| d.holes = true).is_some()
        });
    };
    // The caches and the files of programs change all the time.
    let good = walk::place(&path).is_some_and(|k| k != NOISE);
    if !good || with(|s| s.disks.get(disk).is_some_and(|d| d.known.contains(&path))) {
        return !over(turn);
    }
    let Ok(about) = std::fs::symlink_metadata(&path) else {
        // Already gone.
        return !over(turn);
    };
    let folder = about.is_dir();
    let mut all = vec![(path.clone(), folder)];
    if folder {
        // Moved here with everything inside.
        all.extend(walk::arrived(&path, 5000));
    }
    let new: Vec<More> = all.into_iter().filter_map(|(p, f)| more(p, f)).collect();
    with(|s| {
        let Some(d) = s.disks.get_mut(disk).filter(|_| s.turn == turn) else {
            return false;
        };
        for one in new {
            if one.kind == NOISE || !d.known.insert(one.path.clone()) {
                continue;
            }
            if d.more.len() >= MOST {
                d.holes = true;
                break;
            }
            if let Some(dir) = &d.dir {
                let _ = write_more(dir, &one);
            }
            d.more.push(one);
        }
        true
    })
}

/// Whether the user made it, not a program for itself.
pub fn is_mine(path: &str) -> bool {
    walk::place(path).is_some_and(|k| k != NOISE)
}

/// What to look for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Only {
    #[default]
    All,
    Documents,
    Folders,
    Photos,
}

impl Only {
    fn has(self, path: &str, folder: bool) -> bool {
        const DOCUMENTS: &str =
            "pdf doc docx odt rtf txt md xls xlsx ods csv ppt pptx odp epub one pages numbers";
        const PHOTOS: &str =
            "jpg jpeg png gif webp heic heif bmp tif tiff svg raw cr2 nef arw dng avif";
        let end = path.rsplit_once('.').map(|(_, end)| end.to_lowercase());
        let one_of = |list: &str| {
            let mut all = list.split(' ');
            !folder && end.as_deref().is_some_and(|e| all.any(|l| l == e))
        };
        match self {
            Self::All => true,
            Self::Folders => folder,
            Self::Documents => one_of(DOCUMENTS),
            Self::Photos => one_of(PHOTOS),
        }
    }
}

/// The files and folders with these words, the best first. `used`: how much each file is opened
/// from here. It blocks for a moment; a new search stops the one before, which finds nothing.
pub fn find(text: &str, used: &[(String, u32)], only: Only) -> Answer {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let turn = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let stop = || LAST.load(Ordering::Relaxed) != turn;
    let words: Vec<String> = fold(text).split_whitespace().map(str::to_owned).collect();
    let (disks, ready) = with(|s| {
        s.used = Some(Instant::now());
        let mut disks = Vec::new();
        for d in s.disks.values_mut() {
            if d.open.is_none()
                && let Some(dir) = &d.dir
            {
                d.open = List::open(dir).map(Arc::new).ok();
            }
            let near = |m: &&More| words.iter().any(|w| m.name.contains(w.as_str()));
            let more: Vec<More> = d.more.iter().filter(near).cloned().collect();
            disks.push((d.open.clone(), more));
        }
        let ready = s.on && !s.disks.is_empty() && s.disks.values().all(|d| d.dir.is_some());
        (disks, ready)
    });
    if words.is_empty() {
        return Answer {
            list: Vec::new(),
            ready,
        };
    }
    let more = disks.iter().flat_map(|(_, more)| more);
    let near: Vec<Hit> = more
        .filter_map(|m| {
            let above = || fold(&m.path);
            let score = score(&m.name, &words, m.kind, m.folder, above)?;
            Some(Hit {
                score,
                path: m.path.clone(),
                folder: m.folder,
            })
        })
        // What is opened often comes first, wherever it is.
        .chain(used.iter().filter_map(|(path, times)| {
            let name = fold(path.rsplit('\\').next()?);
            let kind = walk::place(path)?;
            let score = score(&name, &words, kind, false, || fold(path))?;
            Some(Hit {
                score: score.saturating_sub(12 + (*times).min(10)),
                path: path.clone(),
                folder: false,
            })
        }))
        .collect();
    let mut list = Vec::new();
    // One kind may be far down among all of them.
    let from = usize::from(only != Only::All);
    for most in LOOKED.into_iter().skip(from) {
        let mut hits: Vec<Hit> = std::thread::scope(|scope| {
            let work: Vec<_> = disks
                .iter()
                .filter_map(|(list, _)| list.as_ref())
                .map(|list| scope.spawn(|| list.search(&words, most, stop)))
                .collect();
            let done = work.into_iter().filter_map(|w| w.join().ok());
            done.flatten().collect()
        });
        hits.extend(near.iter().cloned());
        hits.retain(|h| only.has(&h.path, h.folder));
        hits.sort_by_key(|h| (h.score, h.path.len()));
        let mut seen = HashSet::new();
        hits.retain(|h| seen.insert(h.path.to_lowercase()));
        let whole = hits.len() <= most;
        hits.truncate(most);
        if stop() {
            return Answer::default();
        }
        let (some, gone) = look(hits);
        list = some;
        if whole || gone * 2 < most {
            break;
        }
    }
    Answer { list, ready }
}

/// Leaves out those that are gone, and puts the latest first among equals. Returns how many were
/// gone too.
fn look(hits: Vec<Hit>) -> (Vec<Found>, usize) {
    let all_of_them = hits.len();
    let mut disks: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for (i, h) in hits.iter().enumerate() {
        let disk = h.path.get(..2).unwrap_or_default().to_owned();
        disks.entry(disk).or_default().push((i, h.path.clone()));
    }
    let (say, hear) = mpsc::channel();
    for some in disks.into_values() {
        let say = say.clone();
        std::thread::spawn(move || {
            for (i, path) in some {
                let about = std::fs::symlink_metadata(path);
                let when = about.as_ref().ok().and_then(|a| a.modified().ok());
                let when = when.and_then(|w| w.duration_since(UNIX_EPOCH).ok());
                let about = about.map(|a| (when.map_or(0, |w| w.as_secs()), a.is_dir()));
                // Only what isn't there: without permission it's still a file.
                let gone = about
                    .as_ref()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
                if say.send((i, about.ok(), gone)).is_err() {
                    return;
                }
            }
        });
    }
    drop(say);
    let end = Instant::now() + PATIENCE;
    let mut about = HashMap::new();
    while let Ok((i, one, gone)) = hear.recv_timeout(end.saturating_duration_since(Instant::now()))
    {
        about.insert(i, (one, gone));
    }
    let mut all: Vec<_> = hits
        .into_iter()
        .enumerate()
        .filter_map(|(i, h)| {
            let (one, gone) = about.remove(&i).unwrap_or_default();
            let (when, folder) = one.unwrap_or((0, h.folder));
            // Many folders down it's rarely what one looks for.
            let deep = h.path.matches('\\').count().saturating_sub(6).min(9) as u32;
            (!gone).then_some((h.score + deep, std::cmp::Reverse(when), h.path, folder))
        })
        .collect();
    let gone = all_of_them - all.len();
    all.sort();
    all.truncate(SHOWN);
    // Of what programs and Windows keep for themselves only a few.
    let mut noise = 0;
    all.retain(|(score, ..)| {
        noise += usize::from(*score >= 100);
        noise <= 4
    });
    let named = |(_, _, path, folder): (u32, _, String, bool)| Found {
        name: path.rsplit('\\').next().unwrap_or_default().to_owned(),
        path,
        folder,
    };
    (all.into_iter().map(named).collect(), gone)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_told_by_the_ending() {
        assert!(Only::All.has(r"C:\a", false));
        assert!(Only::Documents.has(r"C:\a.b\Plan.PDF", false));
        assert!(!Only::Documents.has(r"C:\a.pdf\plan", false));
        assert!(
            !Only::Photos.has(r"C:\sea.jpg", true),
            "a folder with that name"
        );
        assert!(Only::Photos.has(r"C:\sea.jpg", false));
        assert!(Only::Folders.has(r"C:\sea", true) && !Only::Folders.has(r"C:\sea", false));
    }

    #[test]
    fn a_short_absence_is_trusted() {
        assert!(!trusted(None, 100));
        assert!(trusted(Some(1000), 1100));
        assert!(!trusted(Some(1000), 9000), "Nexus was closed for long");
        assert!(trusted(Some(9000), 60), "the PC has just started");
        assert!(!trusted(Some(9000), 5000));
    }

    #[test]
    fn what_is_gone_is_not_shown() {
        let dir = std::env::temp_dir().join(format!("nexus-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("here.txt"), "").unwrap();
        let hit = |name: &str| Hit {
            score: 1,
            path: dir.join(name).to_string_lossy().into_owned(),
            folder: false,
        };
        let (found, gone) = look(vec![hit("gone.txt"), hit("here.txt")]);
        assert_eq!((found.len(), gone), (1, 1));
        assert_eq!(found[0].name, "here.txt");
        let one = more(dir.join("here.txt").to_string_lossy().into_owned(), false).unwrap();
        write_more(&dir, &one).unwrap();
        assert_eq!(read_more(&dir)[0].path, one.path);
        assert_eq!(one.kind, NOISE, "the folder for temporary files");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
