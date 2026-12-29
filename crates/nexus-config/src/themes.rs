//! The colors of Nexus: which theme, with which main color, and another one for the evening.

use crate::ConfigError;
use nexus_text::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The first one is where everybody starts.
pub const THEMES: [&str; 6] = ["nexus", "black", "day", "glass", "desk", "wall"];
const DAY: u16 = 24 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Themes {
    pub name: String,
    /// The one to use from `from` to `to`, in minutes since midnight. It can go past midnight.
    pub evening: Option<String>,
    pub from: u16,
    pub to: u16,
    /// Theme → main color, where it was changed.
    pub colors: BTreeMap<String, String>,
}

impl Default for Themes {
    fn default() -> Self {
        Self {
            name: THEMES[0].into(),
            evening: None,
            from: 20 * 60,
            to: 7 * 60,
            colors: BTreeMap::new(),
        }
    }
}

impl Themes {
    /// The theme of this minute of the day.
    pub fn at(&self, minute: u16) -> &str {
        let evening = if self.from <= self.to {
            (self.from..self.to).contains(&minute)
        } else {
            minute >= self.from || minute < self.to
        };
        match &self.evening {
            Some(name) if evening => name,
            _ => &self.name,
        }
    }

    pub fn check(&self) -> Result<(), ConfigError> {
        let known = |name: &String| THEMES.contains(&name.as_str());
        let color = |c: &String| {
            c.strip_prefix('#')
                .is_some_and(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        };
        let good = known(&self.name)
            && self.evening.iter().all(known)
            && self.colors.keys().all(known)
            && self.colors.values().all(color)
            && self.from < DAY
            && self.to < DAY;
        good.then_some(())
            .ok_or_else(|| ConfigError::Invalid(tr!("unknown theme or color").into()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_evening_goes_past_midnight() {
        let mut themes = Themes {
            evening: Some("black".into()),
            name: "day".into(),
            ..Themes::default()
        };
        let all = |t: &Themes| [0, 419, 420, 1199, 1200].map(|m| t.at(m).to_owned());
        assert_eq!(all(&themes), ["black", "black", "day", "day", "black"]);
        (themes.from, themes.to) = (400, 420);
        assert_eq!(all(&themes), ["day", "black", "day", "day", "day"]);
        themes.evening = None;
        assert_eq!(themes.at(410), "day");
    }

    #[test]
    fn only_known_themes_and_colors() {
        let good = Themes {
            colors: [("black".into(), "#12abEF".into())].into(),
            ..Themes::default()
        };
        good.check().unwrap();
        for color in ["#12abE", "12abEF0", "#12abEg", "red"] {
            let mut bad = good.clone();
            bad.colors.insert("day".into(), color.into());
            assert!(bad.check().is_err(), "{color}");
        }
        for bad in [
            Themes {
                name: "x".into(),
                ..good.clone()
            },
            Themes {
                evening: Some("x".into()),
                ..good.clone()
            },
            Themes {
                to: 1440,
                ..good.clone()
            },
        ] {
            assert!(bad.check().is_err());
        }
    }
}
