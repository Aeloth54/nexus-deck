//! Dictation from the bar: a click and the PC writes what it hears, another one and it stops.

use crate::bar::{Shared, tell};
use nexus_bar::using::Microphone;
use nexus_extras::dictation::{Heard, Hearing, hear};
use nexus_text::tr;
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// The program of Windows that listens.
const EAR: &str = "textinputhost.exe";
/// After a silence Windows stops listening and leaves voice typing open.
const DEAF: Duration = Duration::from_secs(2);
const LOOK: Duration = Duration::from_millis(500);

#[derive(Default, Serialize)]
pub struct Voice {
    stage: Stage,
    /// Why it stopped, in words.
    why: Option<String>,
    /// What an older one still says no longer counts.
    #[serde(skip)]
    turn: u32,
    #[serde(skip)]
    hearing: Option<Hearing>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Stage {
    #[default]
    Off,
    Opening,
    /// The microphone is open.
    On,
}

impl Voice {
    /// Whether this one is still going on.
    fn is(&self, turn: u32) -> bool {
        self.turn == turn && self.stage != Stage::Off
    }

    /// The last words are still written.
    fn end(&mut self, why: Option<String>) {
        (self.stage, self.why, self.hearing) = (Stage::Off, why, None);
    }
}

pub fn start(app: &AppHandle) {
    let (turn, front, tongue) = {
        let shared = app.state::<Shared>();
        let mut now = shared.now();
        if now.voice.stage != Stage::Off {
            return;
        }
        now.voice.turn += 1;
        (now.voice.stage, now.voice.why) = (Stage::Opening, None);
        let tongue = match now.tongue() {
            "" => nexus_text::language().to_owned(),
            chosen => chosen.to_owned(),
        };
        (now.voice.turn, now.front(), tongue)
    };
    tell(app);
    let app = app.clone();
    std::thread::spawn(move || {
        // Windows writes in the window in front, and stops as soon as it changes.
        if !nexus_bar::give_back(front) {
            let why = tr!("First click where you want to write");
            return said(&app, turn, Heard::Failed(why.to_owned()));
        }
        let shared = app.state::<Shared>();
        let mut now = shared.now();
        if now.voice.is(turn) {
            let app = app.clone();
            now.voice.hearing = Some(hear(&tongue, Box::new(move |h| said(&app, turn, h))));
        }
    });
}

pub fn stop(app: &AppHandle) {
    app.state::<Shared>().now().voice.end(None);
    tell(app);
    std::thread::spawn({
        let front = app.state::<Shared>().now().front();
        move || nexus_bar::give_back(front)
    });
}

fn said(app: &AppHandle, turn: u32, heard: Heard) {
    {
        let shared = app.state::<Shared>();
        let mut now = shared.now();
        if !now.voice.is(turn) {
            return;
        }
        match heard {
            Heard::Ready => {
                now.voice.stage = Stage::On;
                let app = app.clone();
                std::thread::spawn(move || follow(&app, turn));
            }
            Heard::Done => now.voice.end(None),
            Heard::Failed(why) => now.voice.end(Some(why)),
        }
    }
    tell(app);
}

/// Stops when Windows no longer listens.
fn follow(app: &AppHandle, turn: u32) {
    let microphone = Microphone::new();
    let mut last = None;
    while app.state::<Shared>().now().voice.is(turn) {
        if microphone.held_by(EAR) {
            last = Some(Instant::now());
        } else if last.is_some_and(|l| l.elapsed() > DEAF) {
            return said(app, turn, Heard::Done);
        }
        std::thread::sleep(LOOK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_one_no_longer_counts() {
        let mut voice = Voice {
            stage: Stage::On,
            turn: 2,
            ..Voice::default()
        };
        assert!(voice.is(2) && !voice.is(1));
        voice.end(Some("why".into()));
        assert!(!voice.is(2));
        let seen = serde_json::to_value(&voice).ok();
        assert_eq!(
            seen,
            Some(serde_json::json!({ "stage": "off", "why": "why" }))
        );
    }
}
