//! The brightness of the monitors, asked to the monitors themselves over their cable (DDC/CI).

use crate::monitors::{self, Handle};
use nexus_text::tr;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitor, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
    SetVCPFeature,
};
use windows::Win32::Graphics::Gdi::HMONITOR;

/// In place of a monitor: all of them.
pub const ALL: &str = "*";
/// The code of the brightness in the language of the monitors.
const BRIGHTNESS: u8 = 0x10;
/// And that of being on or off.
pub(crate) const POWER: u8 = 0xD6;
/// A monitor that has just been asked something wants a moment before the next question.
const REST: Duration = Duration::from_millis(50);
const TRIES: usize = 3;
/// With the slider still this long, the monitors are asked whether they did it.
const SETTLED: Duration = Duration::from_millis(500);
/// Asked again no sooner than this: it changes only from here or from the keys of the monitor.
const FRESH: Duration = Duration::from_secs(20);

/// Only the monitors that answer. By their id, from 0 to 100.
pub type Levels = BTreeMap<String, Light>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Light {
    pub name: String,
    pub level: u8,
    /// Its turn, from left to right.
    pub at: usize,
}

enum Ask {
    Look,
    Set(String, u8),
}

#[derive(Clone)]
pub struct Lights {
    asks: Sender<Ask>,
    state: Arc<watch::Sender<Levels>>,
}

impl Lights {
    pub(crate) fn start() -> Self {
        let (lights, inbox) = Self::parts();
        let state = lights.state.clone();
        let run = move || run(&inbox, &state);
        if let Err(e) = std::thread::Builder::new().name("lights".into()).spawn(run) {
            tracing::error!("brightness not available: {e}");
        }
        lights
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

    /// Only for tests, together with `fake`.
    pub fn pretend(&self, levels: Levels) {
        self.state.send_replace(levels);
    }

    pub fn subscribe(&self) -> watch::Receiver<Levels> {
        self.state.subscribe()
    }

    /// Asks the monitors, unless they were asked just now.
    pub fn look(&self) {
        let _ = self.asks.send(Ask::Look);
    }

    /// `ALL` or the id of a monitor. Close requests are reduced to the last one.
    pub fn set(&self, id: &str, level: u8) {
        let level = level.min(100);
        // Shown at once: the monitor takes its time.
        self.state.send_if_modified(|all| paint(all, id, level));
        let _ = self.asks.send(Ask::Set(id.to_owned(), level));
    }
}

fn paint(all: &mut Levels, id: &str, level: u8) -> bool {
    let mut changed = false;
    for (_, light) in all.iter_mut().filter(|(i, _)| id == ALL || *i == id) {
        changed |= light.level != level;
        light.level = level;
    }
    changed
}

fn run(inbox: &mpsc::Receiver<Ask>, state: &watch::Sender<Levels>) {
    let mut asked: Option<(Instant, Vec<String>)> = None;
    // The highest value of each monitor: not every one goes up to 100.
    let mut tops: BTreeMap<String, u32> = BTreeMap::new();
    // What was asked of each monitor and not checked yet.
    let mut asked_for: BTreeMap<String, u8> = BTreeMap::new();
    loop {
        let first = if asked_for.is_empty() {
            inbox.recv().ok()
        } else {
            match inbox.recv_timeout(SETTLED) {
                Err(RecvTimeoutError::Timeout) => {
                    check(&std::mem::take(&mut asked_for), &tops, state);
                    continue;
                }
                other => other.ok(),
            }
        };
        let Some(first) = first else { return };
        let mut look = false;
        let mut wanted: BTreeMap<String, u8> = BTreeMap::new();
        for ask in std::iter::once(first).chain(inbox.try_iter()) {
            match ask {
                Ask::Look => look = true,
                Ask::Set(id, level) if id == ALL => wanted = [(id, level)].into(),
                Ask::Set(id, level) => drop(wanted.insert(id, level)),
            }
        }
        let screens = monitors::handles();
        if !wanted.is_empty() {
            let job = |screen: &Handle| {
                let level = *wanted.get(&screen.id).or_else(|| wanted.get(ALL))?;
                Some((level, tops.get(&screen.id).copied()))
            };
            let jobs = screens.iter().map(job).collect::<Vec<_>>();
            // Together, or a slider for all of them would move in steps.
            let found = together(&screens, |i, screen| {
                let (level, top) = jobs[i]?;
                write(screen, level, top)
            });
            for (screen, top) in screens.iter().zip(found) {
                if let Some(top) = top {
                    tops.insert(screen.id.clone(), top);
                    let level = wanted.get(&screen.id).or_else(|| wanted.get(ALL));
                    asked_for.extend(level.map(|l| (screen.id.clone(), *l)));
                }
            }
        }
        // A fader moved before anyone looked needs no answer.
        if !look {
            continue;
        }
        let ids: Vec<String> = screens.iter().map(|s| s.id.clone()).collect();
        let same = |(at, old): &(Instant, Vec<String>)| at.elapsed() < FRESH && *old == ids;
        if asked.as_ref().is_some_and(same) {
            continue;
        }
        let names = names(&screens);
        let levels = together(&screens, |_, screen| read(screen));
        let mut found = Levels::new();
        for (at, ((screen, name), level)) in screens.iter().zip(names).zip(levels).enumerate() {
            // One that is turned off doesn't answer: it keeps the level it had.
            let known = || state.borrow().get(&screen.id).map(|light| light.level);
            if let Some(level) = level.or_else(known) {
                found.insert(screen.id.clone(), Light { name, level, at });
            }
        }
        asked = Some((Instant::now(), ids));
        state.send_if_modified(|old| {
            let changed = *old != found;
            *old = found;
            changed
        });
    }
}

/// Some monitors say yes and lose the command: it's sent again, more slowly. One that refuses it
/// goes back to its real level, or the slider would lie.
fn check(
    wanted: &BTreeMap<String, u8>,
    tops: &BTreeMap<String, u32>,
    state: &watch::Sender<Levels>,
) {
    let mut screens = monitors::handles();
    screens.retain(|s| wanted.contains_key(&s.id));
    let found = together(&screens, |_, screen| {
        let level = *wanted.get(&screen.id)?;
        // The steps of a monitor can be bigger than one.
        let done = |now: u8| now.abs_diff(level) <= 2;
        let mut now = read(screen)?;
        for pause in [200, 600] {
            if done(now) {
                break;
            }
            write(screen, level, tops.get(&screen.id).copied());
            std::thread::sleep(Duration::from_millis(pause));
            now = read(screen)?;
        }
        if done(now) {
            return None;
        }
        tracing::warn!("{} stays at {now}% instead of {level}%", screen.name);
        Some(now)
    });
    for (screen, now) in screens.iter().zip(found) {
        if let Some(now) = now {
            state.send_if_modified(|all| paint(all, &screen.id, now));
        }
    }
}

/// Every monitor on its own cable, at the same time.
pub(crate) fn together<T: Send>(
    screens: &[Handle],
    work: impl Fn(usize, &Handle) -> Option<T> + Sync,
) -> Vec<Option<T>> {
    let work = &work;
    std::thread::scope(|scope| {
        let jobs = screens.iter().enumerate();
        let jobs: Vec<_> = jobs.map(|(i, s)| scope.spawn(move || work(i, s))).collect();
        jobs.into_iter().map(|j| j.join().ok()?).collect()
    })
}

/// Monitors of the same model are told apart by where they are, from left to right.
fn names(screens: &[Handle]) -> Vec<String> {
    let name = |(i, screen): (usize, &Handle)| {
        let name = &screen.name;
        let same = |list: &[Handle]| list.iter().filter(|s| s.name == *name).count();
        match (same(screens), same(&screens[..i])) {
            (1, _) => name.clone(),
            (2, 0) => tr!("{name}, left", name = name),
            (2, _) => tr!("{name}, right", name = name),
            (_, before) => format!("{name} {}", before + 1),
        }
    };
    screens.iter().enumerate().map(name).collect()
}

/// Current and highest value.
fn ask(monitor: &PHYSICAL_MONITOR, code: u8) -> Option<(u32, u32)> {
    for _ in 0..TRIES {
        let (mut now, mut most) = (0, 0);
        // SAFETY: the handle is open, and Windows writes only the two numbers.
        let done = unsafe {
            GetVCPFeatureAndVCPFeatureReply(
                monitor.hPhysicalMonitor,
                code,
                None,
                &mut now,
                Some(&mut most),
            )
        };
        std::thread::sleep(REST);
        if done != 0 && most > 0 {
            return Some((now.min(most), most));
        }
    }
    None
}

fn read(screen: &Handle) -> Option<u8> {
    let (now, most) = with(screen, |m| ask(m, BRIGHTNESS))?;
    Some(percent(now, most))
}

/// The value of one of its codes, if it knows it.
pub(crate) fn value(screen: &Handle, code: u8) -> Option<u32> {
    with(screen, |m| ask(m, code)).map(|(now, _)| now & 0xff)
}

/// `false` if the monitor refuses it.
pub(crate) fn command(screen: &Handle, code: u8, value: u32) -> bool {
    let done = with(screen, |monitor| {
        // SAFETY: the handle is open.
        let done = unsafe { SetVCPFeature(monitor.hPhysicalMonitor, code, value) };
        std::thread::sleep(REST);
        (done != 0).then_some(())
    });
    done.is_some()
}

/// Returns the highest value, to give it back the next time.
fn write(screen: &Handle, level: u8, top: Option<u32>) -> Option<u32> {
    let done = with(screen, |monitor| {
        let most = top.or_else(|| Some(ask(monitor, BRIGHTNESS)?.1))?;
        let value = (u32::from(level) * most + 50) / 100;
        // SAFETY: the handle is open.
        let done = unsafe { SetVCPFeature(monitor.hPhysicalMonitor, BRIGHTNESS, value) };
        std::thread::sleep(REST);
        (done != 0).then_some(most)
    });
    if done.is_none() {
        tracing::debug!("{} doesn't change its brightness", screen.name);
    }
    done
}

fn percent(now: u32, most: u32) -> u8 {
    ((now * 100 + most / 2) / most).min(100) as u8
}

/// The first of the monitors behind that piece of desktop that gives an answer.
fn with<T>(screen: &Handle, work: impl Fn(&PHYSICAL_MONITOR) -> Option<T>) -> Option<T> {
    let handle = HMONITOR(screen.handle as *mut _);
    let mut count = 0;
    // SAFETY: Windows writes only the number.
    unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(handle, &mut count) }.ok()?;
    let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
    // SAFETY: the list is as long as Windows said.
    unsafe { GetPhysicalMonitorsFromHMONITOR(handle, &mut list) }.ok()?;
    let found = list.iter().find_map(work);
    for monitor in &list {
        // SAFETY: opened above, and not used any more.
        let _ = unsafe { DestroyPhysicalMonitor(monitor.hPhysicalMonitor) };
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(name: &str, level: u8) -> Light {
        Light {
            name: name.into(),
            level,
            at: 0,
        }
    }

    #[test]
    fn one_or_all() {
        let lights = Lights::fake();
        lights.pretend([("a".into(), light("A", 10)), ("b".into(), light("B", 20))].into());
        let levels = || -> Vec<u8> {
            lights
                .subscribe()
                .borrow()
                .values()
                .map(|l| l.level)
                .collect()
        };
        lights.set("b", 70);
        assert_eq!(levels(), [10, 70]);
        lights.set(ALL, 200);
        assert_eq!(levels(), [100, 100]);
        lights.set("gone", 5);
        assert_eq!(levels(), [100, 100]);
    }

    #[test]
    fn same_model_is_told_apart() {
        let screens = |list: &[&str]| -> Vec<String> {
            let screens = list.iter().map(|name| Handle {
                handle: 0,
                id: String::new(),
                name: (*name).into(),
            });
            names(&screens.collect::<Vec<_>>())
        };
        assert_eq!(screens(&["A", "B", "A"]), ["A, left", "B", "A, right"]);
        assert_eq!(screens(&["A", "A", "A"]), ["A 1", "A 2", "A 3"]);
        assert_eq!((percent(50, 200), percent(255, 255)), (25, 100));
    }

    /// `cargo test -p nexus-screens real_lights -- --ignored --nocapture`: it only reads.
    #[test]
    #[ignore = "asks the monitors of this PC"]
    #[allow(clippy::print_stdout)]
    fn real_lights() {
        for screen in monitors::handles() {
            println!("{}: {:?}", screen.id, read(&screen));
        }
    }
}
