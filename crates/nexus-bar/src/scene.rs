//! The windows of a scene: how they are now, and putting them back, opening the apps that aren't.

use crate::snap;
use crate::tasks::{self, Task};
use nexus_config::{Shape, Spot};
use std::collections::BTreeSet;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long an app has to show its window.
const PATIENCE: Duration = Duration::from_secs(40);
/// Many open a small window first, or move the real one after showing it.
const CALM: Duration = Duration::from_millis(1500);
/// Off by this much, a window is still in its place: some have a smallest size.
const NEAR: i32 = 40;

const CHROMES: [&str; 6] = [
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "vivaldi.exe",
    "opera.exe",
    "chromium.exe",
];

/// A screen, by its id and by a point on it.
pub type Screen = (String, (i32, i32));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Went {
    Opening,
    Placed,
    /// It never showed a window.
    Missing,
    /// It doesn't let itself be moved.
    Stuck,
}

/// The open windows and where they are, from the front to the back. `screen_of`: the screen with
/// that point.
pub fn look(screen_of: impl Fn((i32, i32)) -> Option<String>) -> Vec<(i64, Spot)> {
    let mut all = tasks::list();
    let order: Vec<i64> = tasks::windows_now().iter().map(|w| w.0 as i64).collect();
    all.sort_by_key(|t| order.iter().position(|w| *w == t.id));
    all.into_iter()
        .filter_map(|t| Some((t.id, spot(&t, screen_of(t.at)?)?)))
        .collect()
}

fn spot(task: &Task, screen: String) -> Option<Spot> {
    let window = HWND(task.id as *mut _);
    let work = work(task.at)?;
    // SAFETY: Windows also accepts windows already closed; the structure declares its size.
    let (state, at) = unsafe {
        if IsIconic(window).as_bool() {
            let mut how = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            GetWindowPlacement(window, &mut how).ok()?;
            (Shape::Away, how.rcNormalPosition)
        } else if IsZoomed(window).as_bool() {
            (Shape::Full, work)
        } else {
            (Shape::Normal, snap::seen(window)?)
        }
    };
    Some(Spot {
        path: task.path.clone(),
        exe: task.exe.clone(),
        name: task.name.clone(),
        title: task.title.clone(),
        screen,
        part: part(at, work),
        state,
        open: Vec::new(),
        fresh: false,
    })
}

fn part(at: RECT, work: RECT) -> [f64; 4] {
    let (w, h) = snap::size(work);
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    // Enough for the widest screen, and short to read.
    let n = |v: i32, all: f64| (f64::from(v) / all * 100_000.0).round() / 100_000.0;
    [
        n(at.left - work.left, w),
        n(at.top - work.top, h),
        n(at.right - at.left, w),
        n(at.bottom - at.top, h),
    ]
}

fn work((x, y): (i32, i32)) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` declares its size.
    let read = unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
    };
    read.as_bool().then_some(info.rcWork)
}

/// Whether a window is of that app. The folder of some changes at every update.
fn is_of(task: &Task, spot: &Spot) -> bool {
    task.path.eq_ignore_ascii_case(&spot.path) || (!spot.exe.is_empty() && task.exe == spot.exe)
}

/// The window for a place: with the same title, or the one that was saved closest in the list.
fn choose(tasks: &[Task], spot: &Spot, taken: &BTreeSet<i64>) -> Option<i64> {
    let free = |t: &&Task| is_of(t, spot) && !taken.contains(&t.id);
    let same = tasks.iter().filter(free).find(|t| t.title == spot.title);
    same.or_else(|| tasks.iter().find(free)).map(|t| t.id)
}

enum Turn {
    Waiting,
    /// A window put in its place, and since when.
    Settling(i64, Instant),
    Done,
}

/// Puts the windows in their places, opening the apps that are missing. `told` hears about each one,
/// by its number; it ends early when `stop` says so. `alone`: the other windows go away. It blocks.
pub fn arrange(
    spots: &[Spot],
    screens: &[Screen],
    alone: bool,
    told: &mut dyn FnMut(usize, Went),
    stop: &dyn Fn() -> bool,
) {
    let on = |spot: &Spot| {
        let its = screens.iter().find(|(id, _)| *id == spot.screen);
        // A screen that is no longer there: the first one, that is the main one.
        its.or(screens.first()).map(|(_, at)| *at)
    };
    let before = tasks::list();
    let old: BTreeSet<i64> = before.iter().map(|t| t.id).collect();
    let mut taken = BTreeSet::new();
    let mut turns = Vec::new();
    // First the windows already there, so each app opens only those missing.
    let found: Vec<Option<i64>> = spots
        .iter()
        .map(|spot| {
            let found = (!spot.fresh)
                .then(|| choose(&before, spot, &taken))
                .flatten();
            taken.extend(found);
            found
        })
        .collect();
    if alone {
        clear(&taken);
    }
    let mut windows: Vec<Option<i64>> = found.clone();
    let mut asked: Vec<&Spot> = Vec::new();
    for (at, (spot, found)) in spots.iter().zip(found).enumerate() {
        if stop() {
            return;
        }
        if let Some(window) = found {
            put(window, spot, on(spot));
            turns.push(Turn::Settling(window, Instant::now()));
            continue;
        }
        told(at, Went::Opening);
        // Opened twice in a row, some apps show only one window.
        if asked.iter().any(|a| a.path == spot.path) {
            std::thread::sleep(Duration::from_millis(1200));
        }
        asked.push(spot);
        if open(spot) {
            turns.push(Turn::Waiting);
        } else {
            told(at, Went::Missing);
            turns.push(Turn::Done);
        }
    }
    let start = Instant::now();
    while turns.iter().any(|t| !matches!(t, Turn::Done)) && !stop() {
        std::thread::sleep(Duration::from_millis(200));
        let now = tasks::list();
        let late = start.elapsed() > PATIENCE;
        for (at, spot) in spots.iter().enumerate() {
            match turns[at] {
                Turn::Done => {}
                Turn::Waiting => {
                    // One that was hidden next to the clock counts as new.
                    let new: Vec<Task> = now
                        .iter()
                        .filter(|t| !old.contains(&t.id))
                        .cloned()
                        .collect();
                    if let Some(window) = choose(&new, spot, &taken) {
                        taken.insert(window);
                        windows[at] = Some(window);
                        put(window, spot, on(spot));
                        turns[at] = Turn::Settling(window, Instant::now());
                    } else if late {
                        told(at, Went::Missing);
                        turns[at] = Turn::Done;
                    }
                }
                Turn::Settling(window, _) if !now.iter().any(|t| t.id == window) => {
                    // It was only the first small window.
                    taken.remove(&window);
                    turns[at] = if late {
                        told(at, Went::Missing);
                        Turn::Done
                    } else {
                        Turn::Waiting
                    };
                }
                Turn::Settling(window, since) if since.elapsed() > CALM => {
                    if !in_place(window, spot, on(spot)) {
                        put(window, spot, on(spot));
                    }
                    told(
                        at,
                        match in_place(window, spot, on(spot)) {
                            true => Went::Placed,
                            false => Went::Stuck,
                        },
                    );
                    turns[at] = Turn::Done;
                }
                Turn::Settling(..) => {}
            }
        }
    }
    if stop() {
        return;
    }
    let placed = spots.iter().zip(windows).rev();
    for (_, window) in placed.filter(|(s, _)| s.state != Shape::Away) {
        if let Some(window) = window {
            raise(window);
            // Each window moves when its own app gets to it: all at once, the order would be lost.
            std::thread::sleep(Duration::from_millis(80));
        }
    }
}

/// In front of the others, without taking the keyboard.
pub fn raise(window: i64) {
    let window = HWND(window as *mut _);
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: Windows also accepts windows already closed.
    unsafe {
        if GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 {
            return;
        }
        // From a program that isn't in front, "at the top" alone is ignored.
        for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
            let _ = SetWindowPos(window, Some(place), 0, 0, 0, 0, how);
        }
    }
}

/// Puts a window where it was. It blocks for a moment.
pub fn put(window: i64, spot: &Spot, on: Option<(i32, i32)>) {
    let part = match spot.state {
        Shape::Full => [0.0, 0.0, 1.0, 1.0],
        _ => spot.part,
    };
    snap::place(window as isize, part, on, false);
    if spot.state == Shape::Away {
        away(window);
    }
}

fn away(window: i64) {
    // SAFETY: no pointers; Windows also accepts windows already closed.
    let _ = unsafe { ShowWindowAsync(HWND(window as *mut _), SW_SHOWMINNOACTIVE) };
}

/// The windows that aren't among these go away.
fn clear(but: &BTreeSet<i64>) {
    for task in tasks::list() {
        if !task.away && !but.contains(&task.id) {
            away(task.id);
        }
    }
    for window in own() {
        away(window);
    }
}

/// The Studio, if it's open: the bar doesn't count it among the windows of this program.
pub fn own() -> Vec<i64> {
    let studio = |w: &HWND| {
        // SAFETY: no pointers; Windows also accepts windows already closed.
        let (style, more, small) = unsafe {
            (
                GetWindowLongW(*w, GWL_STYLE) as u32,
                GetWindowLongW(*w, GWL_EXSTYLE) as u32,
                IsIconic(*w).as_bool(),
            )
        };
        tasks::pid_of(*w) == std::process::id()
            && tasks::is_app(*w)
            && !small
            && style & WS_MINIMIZEBOX.0 != 0
            && more & WS_EX_TOPMOST.0 == 0
    };
    let all = tasks::windows_now();
    let mine = all.iter().filter(|w| studio(w));
    mine.map(|w| w.0 as i64).collect()
}

/// Shows it again, without giving it the keyboard.
pub fn show(window: i64) {
    let handle = HWND(window as *mut _);
    // SAFETY: no pointers; Windows also accepts windows already closed.
    unsafe {
        if IsIconic(handle).as_bool() {
            let _ = ShowWindowAsync(handle, SW_SHOWNOACTIVATE);
        }
    }
}

fn in_place(window: i64, spot: &Spot, on: Option<(i32, i32)>) -> bool {
    let handle = HWND(window as *mut _);
    // SAFETY: Windows also accepts windows already closed.
    let (small, full) = unsafe { (IsIconic(handle).as_bool(), IsZoomed(handle).as_bool()) };
    if spot.state == Shape::Away {
        return small;
    }
    let (Some(work), Some(at)) = (on.and_then(work), snap::seen(handle)) else {
        return false;
    };
    let close = |a: i32, b: i32| (a - b).abs() <= NEAR;
    if spot.state == Shape::Full {
        return full && close(at.left, work.left) && close(at.top, work.top);
    }
    let now = part(at, work);
    let (w, h) = snap::size(work);
    let far = |i: usize, all: i32| ((now[i] - spot.part[i]) * f64::from(all)).abs() as i32;
    far(0, w) <= NEAR && far(1, h) <= NEAR
}

/// A site as a browser takes it. Nothing that could be an option of the program.
fn site(text: &str) -> Option<String> {
    let text = text.trim();
    let bad = |c: char| c.is_whitespace() || c.is_control() || c == '"';
    if text.is_empty() || text.starts_with('-') || text.contains(bad) {
        return None;
    }
    let low = text.to_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") {
        return Some(text.to_owned());
    }
    // `localhost:8100` has a colon too, but not `file:` or `javascript:`.
    let scheme = low
        .split_once(':')
        .is_some_and(|(_, rest)| !rest.starts_with(|c: char| c.is_ascii_digit()));
    (!scheme).then(|| format!("https://{text}"))
}

fn open(spot: &Spot) -> bool {
    let program = Path::new(&spot.path);
    let sites: Vec<String> = spot.open.iter().filter_map(|s| site(s)).collect();
    let mut words: Vec<String> = Vec::new();
    if CHROMES.contains(&spot.exe.as_str()) && (spot.fresh || !sites.is_empty()) {
        words.push("--new-window".into());
        words.extend(sites);
    } else if spot.exe == "firefox.exe" && !sites.is_empty() {
        for (at, site) in sites.into_iter().enumerate() {
            words.push(if at == 0 { "-new-window" } else { "-new-tab" }.into());
            words.push(site);
        }
    } else if spot.exe == "explorer.exe" {
        let folder = spot.open.first().filter(|f| Path::new(f).is_dir());
        // Alone it opens the home of the files.
        let mut explorer = std::process::Command::new("explorer.exe");
        if let Some(folder) = folder {
            explorer.raw_arg(format!("\"{folder}\""));
        }
        return explorer.spawn().is_ok();
    }
    if program.is_file() && !words.is_empty() {
        let started = std::process::Command::new(program).args(&words).spawn();
        return started
            .inspect_err(|e| tracing::warn!("{} not opened: {e}", spot.name))
            .is_ok();
    }
    if program.is_absolute() && !program.exists() {
        // Updated in the meantime: the same app is among those of the Start menu.
        let all = crate::start::apps();
        let its = all
            .iter()
            .find(|a| !spot.exe.is_empty() && a.exe == spot.exe)
            .or_else(|| all.iter().find(|a| a.name == spot.name));
        return its.is_some_and(|a| tasks::launch(&a.path));
    }
    tasks::launch(&spot.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: i64, title: &str) -> Task {
        Task {
            id,
            title: title.into(),
            path: "C:\\app-2\\a.exe".into(),
            exe: "a.exe".into(),
            name: "A".into(),
            calls: false,
            active: false,
            away: false,
            at: (0, 0),
        }
    }

    #[test]
    fn each_place_gets_its_window() {
        let spot = |title: &str| Spot {
            path: "C:\\app-1\\a.exe".into(),
            exe: "a.exe".into(),
            title: title.into(),
            ..Spot::default()
        };
        let all = [task(1, "one"), task(2, "two")];
        assert_eq!(choose(&all, &spot("two"), &BTreeSet::new()), Some(2));
        assert_eq!(choose(&all, &spot("gone"), &[1].into()), Some(2));
        assert_eq!(choose(&all, &spot("one"), &[1, 2].into()), None);
        let mut other = spot("one");
        other.exe = "b.exe".into();
        assert_eq!(choose(&all, &other, &BTreeSet::new()), None);
    }

    #[test]
    fn a_place_is_a_part_of_the_screen() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let work = r(-1920, 40, 0, 1080);
        assert_eq!(part(r(-960, 40, 0, 560), work), [0.5, 0.0, 0.5, 0.5]);
    }

    #[test]
    fn only_sites_are_opened() {
        assert_eq!(
            site("example.com/a").as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(
            site("localhost:8100").as_deref(),
            Some("https://localhost:8100")
        );
        assert_eq!(site(" http://a.b ").as_deref(), Some("http://a.b"));
        for bad in [
            "",
            "--load-extension=x",
            "a b",
            "javascript:alert(1)",
            "file:///c:/x",
            "a\"b",
        ] {
            assert_eq!(site(bad), None, "{bad}");
        }
    }
}
