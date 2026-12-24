//! Choosing a wallpaper from the phone: the groups, their screens and their photos.

use nexus_config::WallSet;
use nexus_core::Desk;
use nexus_screens::{Monitor, State};
use nexus_text::tr;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct Groups {
    sets: Vec<Name>,
    /// The group these photos belong to.
    set: String,
    /// Width of a photo compared to its height, as it will be seen.
    shape: f64,
    /// Only if each one has its own photo.
    screens: Vec<Screen>,
    screen: usize,
    photos: Vec<String>,
    /// The one in use.
    now: Option<usize>,
}

#[derive(Debug, Serialize)]
struct Name {
    id: String,
    name: String,
}

#[derive(Debug, Serialize)]
struct Screen {
    name: String,
    w: f64,
    h: f64,
    image: Option<String>,
}

const WIDE: f64 = 16.0 / 9.0;

/// The shape of all the screens together.
fn spread(monitors: &[Monitor]) -> f64 {
    let places = || monitors.iter().map(|m| m.place);
    let x = places().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let y = places().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let w = places().map(|p| p.right() - x).fold(0.0, f64::max);
    let h = places().map(|p| p.bottom() - y).fold(0.0, f64::max);
    if h > 0.0 { w / h } else { WIDE }
}

fn find<'a>(sets: &'a [WallSet], id: &str) -> Result<&'a WallSet, String> {
    let set = sets.iter().find(|s| s.id == id);
    set.ok_or_else(|| tr!("wallpaper group not found").into())
}

/// Where the photos of a screen come from.
fn key(set: &WallSet, state: &State, screen: usize) -> Option<String> {
    match set.shared() {
        true => Some(String::new()),
        false => state.monitors.get(screen).map(|m| m.id.clone()),
    }
}

fn photos(set: &WallSet, key: Option<&str>) -> Vec<PathBuf> {
    let source = key.and_then(|k| set.sources.get(k));
    source.map_or_else(Vec::new, |s| nexus_screens::photos(Path::new(s)))
}

/// It blocks. Missing `set`: the group in use. Missing `screen`: the primary one.
pub fn look(desk: &Desk, set: Option<String>, screen: Option<usize>) -> Result<Groups, String> {
    let wanted = desk.settings().borrow().screens.clone();
    let id = set.or(wanted.active.clone()).unwrap_or_default();
    let set = find(&wanted.sets, &id)?;
    let state = desk.screens.state();
    let monitors = &state.monitors;
    let has = |n: usize| {
        monitors
            .get(n)
            .is_some_and(|m| set.sources.contains_key(&m.id))
    };
    let screen = screen.unwrap_or_else(|| {
        let primary = monitors.iter().position(|m| m.primary).unwrap_or_default();
        let any = || (0..monitors.len()).find(|n| has(*n));
        if has(primary) {
            primary
        } else {
            any().unwrap_or(primary)
        }
    });
    let key = key(set, &state, screen);
    let files = photos(set, key.as_deref());
    // Right after a change the state still tells about the earlier group.
    let active = wanted.active.as_ref() == Some(&set.id);
    let shown = |k: &str| state.shown.get(k).filter(|_| active);
    let current = match set.same && !set.span {
        true => state.shown.values().next().filter(|_| active),
        false => key.as_deref().and_then(shown),
    };
    Ok(Groups {
        sets: wanted
            .sets
            .iter()
            .map(|s| Name {
                id: s.id.clone(),
                name: s.name.clone(),
            })
            .collect(),
        set: set.id.clone(),
        shape: if set.span { spread(monitors) } else { WIDE },
        screens: match set.shared() || monitors.len() < 2 {
            true => Vec::new(),
            false => monitors
                .iter()
                .map(|m| Screen {
                    name: m.name.clone(),
                    w: m.place.w,
                    h: m.place.h,
                    image: shown(&m.id).map(|s| s.id.clone()),
                })
                .collect(),
        },
        screen,
        now: current.and_then(|c| files.iter().position(|f| *f == c.file)),
        photos: desk.screens.thumbs(&files),
    })
}

/// It blocks. Only a photo of that group: the ids are not a way to show anything else.
pub fn show(desk: &Desk, set: &str, screen: usize, id: &str) -> Result<(), String> {
    let wanted = desk.settings().borrow().screens.clone();
    let group = find(&wanted.sets, set)?;
    let key = key(group, &desk.screens.state(), screen);
    let file = desk.screens.thumb_file(id);
    let (Some(key), Some(file)) = (key, file) else {
        return Err(tr!("Wallpaper not found").into());
    };
    if !photos(group, Some(&key)).contains(&file) {
        return Err(tr!("Wallpaper not found").into());
    }
    desk.show_wallpaper(set, key, file)
        .map_err(|e| e.to_string())
}
