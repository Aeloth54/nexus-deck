//! Which apps are listening to the microphone or looking through the camera: those that are
//! recording now, and those that Windows writes for its own privacy page. Its newest versions don't
//! write them there any more.

use crate::capture::Capture;
use crate::reg::{Key, Turn};
use serde::Serialize;
use std::collections::HashMap;
use std::time::Duration;

const PLACE: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore";
/// The apps that don't come from the store are inside this one.
const OTHERS: &str = "NonPackaged";
/// Windows says nothing when a microphone starts: it has to be asked.
const EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Using {
    pub name: String,
    /// What opens it, for its icon.
    pub path: String,
    pub microphone: bool,
    pub camera: bool,
}

/// Who holds the microphone now. It belongs to the thread that made it.
pub struct Microphone(Capture);

impl Microphone {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(Capture::new())
    }

    /// `file`: an executable, lowercase.
    pub fn held_by(&self, file: &str) -> bool {
        self.0.listening().iter().any(|path| file_of(path) == file)
    }
}

static TURN: Turn = Turn::new();

/// Calls `changed` with the apps using them, now and every time they change.
pub fn start(mut changed: impl FnMut(Vec<Using>) + Send + 'static) {
    let Some(turn) = TURN.start() else { return };
    std::thread::spawn(move || {
        let mut sent = None;
        let mut known = HashMap::new();
        let capture = Capture::new();
        while TURN.is(turn) {
            let now = look(&capture, &mut known);
            if sent.as_ref() != Some(&now) && TURN.is(turn) {
                sent = Some(now.clone());
                changed(now);
            }
            std::thread::sleep(EVERY);
        }
    });
}

pub fn stop() {
    TURN.stop();
}

/// The names in the registry of the apps using that, now.
fn users(what: &str) -> Vec<String> {
    let Some(place) = Key::open(&format!("{PLACE}\\{what}")) else {
        return Vec::new();
    };
    let busy = |key: &Key| {
        let mut all = key.names();
        all.retain(|name| {
            let used = key.inside(name);
            used.is_some_and(|k| {
                k.number("LastUsedTimeStop") == Some(0)
                    && k.number("LastUsedTimeStart").is_some_and(|t| t > 0)
            })
        });
        all
    };
    let mut all = busy(&place);
    if let Some(others) = place.inside(OTHERS) {
        all.extend(busy(&others));
    }
    all
}

/// `known`: the names already found. Asking Windows every few seconds during a call would be a waste.
fn look(capture: &Capture, known: &mut HashMap<String, (String, String)>) -> Vec<Using> {
    let heard = together(users("microphone"), &capture.listening());
    let seen = together(users("webcam"), &capture.filming());
    if heard.is_empty() && seen.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<Using> = Vec::new();
    for id in heard.iter().chain(&seen) {
        // Crashed while it was using them.
        if path_of(id).is_some_and(|p| !nexus_apps::running(&file_of(&p))) {
            continue;
        }
        let (name, path) = known.entry(id.clone()).or_insert_with(|| named(id)).clone();
        if found.iter().all(|u| u.path != path) {
            found.push(Using {
                name,
                path,
                microphone: heard.contains(id),
                camera: seen.contains(id),
            });
        }
    }
    found
}

/// The names of the registry, with those of the executables not already there.
fn together(mut written: Vec<String>, recording: &[String]) -> Vec<String> {
    for id in recording.iter().map(|path| id_of(path)) {
        if !written.iter().any(|w| w.eq_ignore_ascii_case(&id)) {
            written.push(id);
        }
    }
    written
}

/// As Windows would write it in the registry. The folder of an app of the store is
/// `Name_version_kind_language_publisher`, and its family `Name_publisher`.
fn id_of(path: &str) -> String {
    let folder = path
        .split_once("\\WindowsApps\\")
        .and_then(|(_, rest)| rest.split('\\').next());
    let family = folder.and_then(|f| {
        let (name, _) = f.split_once('_')?;
        let (_, publisher) = f.rsplit_once('_')?;
        Some(format!("{name}_{publisher}"))
    });
    family.unwrap_or_else(|| path.replace('\\', "#"))
}

/// The name of an app and what opens it.
fn named(id: &str) -> (String, String) {
    if let Some(path) = path_of(id) {
        let name = crate::tasks::described(&path)
            .unwrap_or_else(|| file_of(&path).trim_end_matches(".exe").to_owned());
        return (name, path);
    }
    // An app of the store: here is its family, and an app can have more than one door.
    let start = format!("{}{id}!", crate::tasks::STORE);
    let app = crate::start::apps()
        .into_iter()
        .find(|a| a.path.starts_with(&start));
    let family = || id.split('_').next().unwrap_or(id);
    app.map_or_else(
        || (family().to_owned(), id.to_owned()),
        |a| (a.name, a.path),
    )
}

/// The executable, lowercase.
fn file_of(path: &str) -> String {
    let file = path.rsplit('\\').next();
    file.unwrap_or(path).to_lowercase()
}

/// Windows writes `C:\a\b.exe` as `C:#a#b.exe`.
fn path_of(id: &str) -> Option<String> {
    (id.get(1..3) == Some(":#")).then(|| id.replace('#', "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_windows() {
        let path = path_of("C:#Program Files#Zoom#zoom.exe");
        assert_eq!(path.as_deref(), Some("C:\\Program Files\\Zoom\\zoom.exe"));
        assert_eq!(
            id_of("C:\\Program Files\\Zoom\\zoom.exe"),
            "C:#Program Files#Zoom#zoom.exe"
        );
        let store =
            "C:\\Program Files\\WindowsApps\\Some.Chat_1.2.0.0_x64__8wekyb3d8bbwe\\a\\chat.exe";
        assert_eq!(id_of(store), "Some.Chat_8wekyb3d8bbwe");
        let both = together(
            vec!["c:#a.exe".into()],
            &["C:\\A.exe".into(), "C:\\b.exe".into()],
        );
        assert_eq!(both, ["c:#a.exe", "C:#b.exe"]);
        assert_eq!(path_of("Microsoft.WindowsCamera_8wekyb3d8bbwe"), None);
        assert_eq!(named("C:#nothing#Here.exe").0, "here");
        assert_eq!(named("Nobody.Nothing_123").0, "Nobody.Nothing");
    }
}
