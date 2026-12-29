//! The configuration, in the format of the Python app (schema 3).
//!
//! Fields without a type here end up in `extra`, so saving loses nothing.

mod bar;
mod ready;
mod scenes;
mod screens;
mod settings;
pub mod snap;
pub mod store;
mod themes;
pub mod widgets;

pub use bar::{Bar, Edge, Look, Pin, Tile};
use nexus_text::tr;
pub use ready::Ready;
pub use scenes::{Scene, Shape, Sound, Spot};
pub use screens::{Panel, Place, Screens, View, WallSet};
pub use settings::{ALWAYS, Ai, Ask, FADERS_MAX, Settings, Volumes};
pub use themes::{THEMES, Themes};
pub use widgets::Widget;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// The latest format of the Python app that can be read.
pub const SCHEMA_MAX: u32 = 3;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{}", tr!("can't read {path}: {source}", path = .path, source = .source))]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("{}", tr!("invalid configuration: {why}", why = .0))]
    Json(#[from] serde_json::Error),
    #[error(
        "{}", tr!("the configuration format ({found}) is newer than the supported one ({max})", found = .found, max = SCHEMA_MAX)
    )]
    TooNew { found: u32 },
    #[error("{0}")]
    Invalid(String),
    #[error("{}", tr!("the configuration has changed in the meantime"))]
    Stale,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub active_page: String,
    /// Page name → page, in the order chosen by the user.
    #[serde(default)]
    pub pages: Map<String, Value>,
    /// Fader number (from 0) → target, for example `@music`.
    #[serde(default)]
    pub hardware_faders: BTreeMap<String, String>,
    #[serde(default)]
    pub hardware_faders_count: u32,
    #[serde(default)]
    pub audio_categories: BTreeMap<String, AudioCategory>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioCategory {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon: String,
    /// Executables separated by commas, as the Python app saves them.
    #[serde(default)]
    pub targets: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl AudioCategory {
    /// The category's executables, lowercase and without quotes.
    pub fn executables(&self) -> Vec<String> {
        self.targets
            .split(',')
            .map(|t| t.trim().trim_matches('"').to_lowercase())
            .filter(|t| !t.is_empty())
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub rows: u32,
    pub cols: u32,
    #[serde(default, rename = "isHidden")]
    pub hidden: bool,
    /// An empty cell may be `null`.
    #[serde(default)]
    pub buttons: Vec<Option<Button>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Button {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub element_type: String,
    #[serde(default)]
    pub action_type: String,
    #[serde(default)]
    pub action_value: String,
    #[serde(default)]
    pub x: u32,
    #[serde(default)]
    pub y: u32,
    #[serde(default = "one")]
    pub w: u32,
    #[serde(default = "one")]
    pub h: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn one() -> u32 {
    1
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: Self = serde_json::from_str(text)?;
        if config.schema_version > SCHEMA_MAX {
            return Err(ConfigError::TooNew {
                found: config.schema_version,
            });
        }
        Ok(config)
    }

    /// Pages with their name, in file order.
    pub fn pages(&self) -> Result<Vec<(&str, Page)>, ConfigError> {
        self.pages
            .iter()
            .map(|(name, page)| Ok((name.as_str(), serde_json::from_value(page.clone())?)))
            .collect()
    }
}

impl Button {
    /// Action written as `{"type", "value", ...}`: step of a macro, long press, sequence.
    pub fn step(action: &Value) -> Option<Self> {
        let action = action.as_object()?;
        let text = |keys: [&str; 2]| {
            let found = keys.iter().find_map(|k| action.get(*k));
            found.and_then(Value::as_str).unwrap_or_default().to_owned()
        };
        let action_type = text(["type", "actionType"]);
        (!action_type.is_empty()).then(|| Self {
            name: text(["name", "name"]),
            icon: String::new(),
            element_type: "button".into(),
            action_type,
            action_value: text(["value", "actionValue"]),
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            extra: action.clone(),
        })
    }

    /// The executable of the app tied to the button, lowercase.
    pub fn app(&self) -> Option<String> {
        let name = self
            .text("processName")?
            .trim()
            .trim_matches('"')
            .to_lowercase();
        (!name.is_empty()).then_some(name)
    }

    /// Contents, if it's a folder.
    pub fn folder(&self) -> Option<Page> {
        serde_json::from_value(
            self.extra
                .get("folder")
                .filter(|_| self.element_type == "folder")?
                .clone(),
        )
        .ok()
    }

    /// An extra text field, if not empty.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.extra
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    }
}

impl Page {
    /// Buttons that fall outside the page's grid.
    pub fn out_of_grid(&self) -> Vec<&Button> {
        self.buttons
            .iter()
            .flatten()
            .filter(|b| b.x.saturating_add(b.w) > self.cols || b.y.saturating_add(b.h) > self.rows)
            .collect()
    }
}
