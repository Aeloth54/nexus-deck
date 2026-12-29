//! Settings of the new Nexus, in a file of its own: the Python app's `config.json` isn't touched.

use crate::{Bar, Config, ConfigError, Ready, Scene, Screens, Themes, Widget};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

/// How many the multiplexer can take.
pub const FADERS_MAX: usize = 16;
/// How many the new board (rev D) has.
const FADERS: usize = 6;
const MIC: &str = "mic";
/// The PC stays awake until someone says otherwise.
pub const ALWAYS: i64 = 0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// What each fader moves: `master`, `mic`, a category, one or more executables separated by
    /// commas, or nothing.
    pub faders: Vec<String>,
    /// Open to the home network too, for the phone.
    #[serde(default)]
    pub lan: bool,
    /// Use the Pico's faders: only one program at a time can.
    #[serde(default)]
    pub use_faders: bool,
    /// The board is mounted the other way round: the first fader is the last one of the Pico.
    #[serde(default)]
    pub faders_flipped: bool,
    /// Installs new versions by itself, when nobody is using the PC.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// `en` or `it`; nothing means the language of Windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default)]
    pub screens: Screens,
    #[serde(default)]
    pub bar: Bar,
    #[serde(default)]
    pub widgets: Vec<Widget>,
    /// The PC doesn't sleep and its screens stay on until this moment, in milliseconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awake: Option<i64>,
    /// The deck goes dark when Windows turns the screens off.
    #[serde(default)]
    pub deck_rests: bool,
    #[serde(default)]
    pub theme: Themes,
    /// The deck takes the colors of the music.
    #[serde(default)]
    pub tint: bool,
    /// Phone and PC can give each other texts, links and files.
    #[serde(default)]
    pub share: bool,
    /// The time spent in each app is measured.
    #[serde(default)]
    pub hours: bool,
    /// What the volumes do by themselves.
    #[serde(default)]
    pub sound: Volumes,
    /// Screens to cover in black instead of turning them off.
    #[serde(default)]
    pub black: BTreeSet<String>,
    /// What the AI apps of this PC can do with Nexus.
    #[serde(default)]
    pub ai: Ai,
    /// Who answers the questions written in the search.
    #[serde(default)]
    pub ask: Ask,
    /// Short words that become longer texts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<Ready>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// They can look.
    pub on: bool,
    /// They can also open apps and change volumes, music, windows and brightness.
    pub acts: bool,
    /// They can also propose changes to Nexus and to the home: the user says yes or no each time.
    pub edits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ask {
    /// Nothing: the search asks no AI.
    pub favorite: Option<String>,
    /// The chosen models.
    pub claude: Option<String>,
    pub ollama: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volumes {
    /// Each app keeps its volume, on any output and after a restart.
    pub remember: bool,
    /// While someone talks in the apps of `voices`, those of `quiet` go down to `to` percent of
    /// their volume. They are ids of audio categories.
    pub hush: bool,
    pub voices: String,
    pub quiet: Vec<String>,
    pub to: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            remember: false,
            hush: false,
            voices: "chat".into(),
            quiet: vec!["music".into()],
            to: 30,
        }
    }
}

impl Settings {
    /// Whether the PC must stay awake now.
    pub fn is_awake(&self, now: i64) -> bool {
        self.awake
            .is_some_and(|until| until == ALWAYS || now < until)
    }

    /// Reads the settings, or starts from the Python app's assignments if there are none yet.
    pub fn load(path: &Path, config: &Config) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut settings: Self = serde_json::from_str(&text)?;
                settings.faders.truncate(FADERS_MAX);
                settings.bar.tidy();
                Ok(settings)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::import(config)),
            Err(source) => Err(ConfigError::Io {
                path: path.display().to_string(),
                source,
            }),
        }
    }

    fn import(config: &Config) -> Self {
        let count = (config.hardware_faders_count as usize).min(FADERS_MAX);
        let faders = (0..count)
            .map(|i| {
                let target = config.hardware_faders.get(&i.to_string());
                target
                    .map(|t| t.trim().trim_start_matches('@').to_owned())
                    .unwrap_or_default()
            })
            .collect();
        let mut settings = Self {
            auto_update: true,
            faders,
            lan: false,
            use_faders: false,
            faders_flipped: false,
            language: None,
            screens: Screens::default(),
            bar: Bar::default(),
            widgets: Vec::new(),
            awake: None,
            deck_rests: false,
            theme: Themes::default(),
            tint: false,
            share: false,
            hours: false,
            sound: Volumes::default(),
            black: BTreeSet::new(),
            ai: Ai::default(),
            ask: Ask::default(),
            texts: Vec::new(),
            scenes: Vec::new(),
            extra: Map::new(),
        };
        settings.resize(settings.faders.len().max(FADERS));
        settings
    }

    /// Extra faders start free; the first one takes the microphone, if nobody moves it already.
    pub fn resize(&mut self, count: usize) {
        self.faders.truncate(count);
        while self.faders.len() < count.min(FADERS_MAX) {
            let free = !self.faders.iter().any(|f| f == MIC);
            self.faders
                .push(if free { MIC.into() } else { String::new() });
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        crate::store::write_twice(path, &serde_json::to_string_pretty(self)?)
    }

    /// If the file is damaged it goes back to its backup. `true` if that was needed.
    pub fn mend(path: &Path) -> Result<bool, ConfigError> {
        crate::store::mend_twin(path, |t| serde_json::from_str::<Self>(t).is_ok())
    }
}
