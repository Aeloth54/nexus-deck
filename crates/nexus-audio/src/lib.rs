//! Windows audio: master volume, microphone, volumes by group of apps, output switching.
//!
//! A single thread talks to Core Audio; the others send commands and read the latest state. No
//! polling: Windows tells when something changes.

mod engine;
mod hush;
mod memory;
mod wanted;
pub mod wave;

pub use hush::Hush;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;
use tokio::sync::watch;

pub const MASTER: &str = "master";
pub const MIC: &str = "mic";
/// Before the executable: the channel of a single app.
pub const APP: &str = "app:";

/// What a channel moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Master,
    Mic,
    /// Names of the executables, lowercase.
    Apps(Vec<String>),
}

/// Channel id (`master`, `mic`, `music`...) → what it moves.
pub type Targets = BTreeMap<String, Target>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Channel {
    /// From 0 to 100. `None` = not known yet (no app running, no value chosen).
    pub level: Option<u8>,
    pub muted: bool,
    /// There is really something to adjust right now.
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub channels: BTreeMap<String, Channel>,
    /// Name of the output and of the microphone in use, already with the names chosen by the user.
    pub output: Option<String>,
    pub mic: Option<String>,
    /// The id of the output in use, and every output: id and name.
    pub output_id: Option<String>,
    pub outputs: Vec<(String, String)>,
}

/// What it does by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Habits {
    /// Where the volumes are written down.
    pub file: PathBuf,
    /// Each app keeps its volume, on any output and after a restart.
    pub remember: bool,
    pub hush: Option<Hush>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Set(String, u8),
    ToggleMute(String),
    Mute(String, bool),
    NextOutput,
    UseOutput(String),
    Configure(Targets, HashMap<String, String>, Habits),
    /// Outputs or inputs connected, removed or changed.
    Devices,
    /// An app has started or stopped using audio.
    Sessions,
    /// An app has started or stopped making sound.
    Playing,
    /// Nexus is closing: nothing may stay lowered.
    Rest(Sender<()>),
    /// Volume changed from outside; for an app, its executable.
    Changed(Option<String>),
}

#[derive(Clone)]
pub struct Audio {
    events: Sender<Event>,
    state: watch::Receiver<State>,
}

impl Audio {
    pub fn start() -> Self {
        let (events, inbox) = mpsc::channel();
        let (publish, state) = watch::channel(State::default());
        let notify = events.clone();
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let mut wait = Duration::from_secs(2);
                while let Err(e) = engine::run(&inbox, &notify, &publish) {
                    tracing::error!("audio not available, retrying in {wait:?}: {e}");
                    std::thread::sleep(wait);
                    wait = (wait * 2).min(Duration::from_secs(60));
                    // The volumes asked for in the meantime are old; what to follow is still
                    // needed.
                    let last = inbox
                        .try_iter()
                        .filter(|e| matches!(e, Event::Configure(..)))
                        .last();
                    if let Some(last) = last {
                        let _ = notify.send(last);
                    }
                }
            })
            .map(drop)
            .unwrap_or_else(|e| tracing::error!("audio thread not started: {e}"));
        Self { events, state }
    }

    /// For tests: the audio thread has stopped.
    pub fn gone() -> Self {
        let (events, _) = mpsc::channel();
        let (_, state) = watch::channel(State::default());
        Self { events, state }
    }

    /// Fake audio for tests: it keeps the state in memory and doesn't touch Windows.
    pub fn fake() -> Self {
        let (events, inbox) = mpsc::channel();
        let (publish, state) = watch::channel(State {
            output: Some("Headphones".into()),
            ..State::default()
        });
        std::thread::spawn(move || {
            for event in inbox {
                publish.send_modify(|s| match event {
                    Event::Configure(targets, ..) => {
                        let fresh = Channel {
                            level: Some(40),
                            muted: false,
                            active: true,
                        };
                        s.channels = targets
                            .into_keys()
                            .map(|id| (id.clone(), s.channels.get(&id).copied().unwrap_or(fresh)))
                            .collect();
                    }
                    Event::Set(id, level) => {
                        if let Some(c) = s.channels.get_mut(&id) {
                            c.level = Some(level);
                        }
                    }
                    Event::ToggleMute(id) => {
                        if let Some(c) = s.channels.get_mut(&id) {
                            c.muted = !c.muted;
                        }
                    }
                    Event::Mute(id, muted) => {
                        if let Some(c) = s.channels.get_mut(&id) {
                            c.muted = muted;
                        }
                    }
                    Event::NextOutput => s.output = Some("Speakers".into()),
                    Event::UseOutput(id) => s.output_id = Some(id),
                    Event::Devices | Event::Sessions | Event::Playing | Event::Changed(_) => {}
                    Event::Rest(done) => drop(done.send(())),
                });
            }
        });
        Self { events, state }
    }

    /// Channels to follow and names chosen for the devices (by id or by Windows name).
    pub fn configure(&self, targets: Targets, aliases: HashMap<String, String>, habits: Habits) {
        self.send(Event::Configure(targets, aliases, habits));
    }

    /// Before closing: what is lowered goes back to its volume.
    pub fn rest(&self) {
        let (done, wait) = mpsc::channel();
        self.send(Event::Rest(done));
        let _ = wait.recv_timeout(Duration::from_millis(500));
    }

    /// An unknown channel is ignored.
    pub fn set(&self, channel: &str, level: u8) {
        self.send(Event::Set(channel.into(), level.min(100)));
    }

    pub fn toggle_mute(&self, channel: &str) {
        self.send(Event::ToggleMute(channel.into()));
    }

    /// Muted or not, whatever it is now: the state read from outside may be a moment old.
    pub fn mute(&self, channel: &str, muted: bool) {
        self.send(Event::Mute(channel.into(), muted));
    }

    /// Moves to the next audio output, in a circle.
    pub fn next_output(&self) {
        self.send(Event::NextOutput);
    }

    /// Moves to an output, by its id. One that is gone changes nothing.
    pub fn use_output(&self, id: &str) {
        self.send(Event::UseOutput(id.into()));
    }

    /// Listeners always get the latest state: a slow phone skips the old ones.
    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.state.clone()
    }

    fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }
}
