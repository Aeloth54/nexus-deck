//! Screens: where they really are on the desk, and the wallpaper groups.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Screens {
    /// The pointer crosses from one screen to the next at the same physical height.
    pub mouse: bool,
    /// Where the screens moved by hand are. The others line up as in Windows.
    pub places: BTreeMap<String, Place>,
    /// Inches and aspect ratio corrected by hand. The others use those read from the monitor.
    pub panels: BTreeMap<String, Panel>,
    pub sets: Vec<WallSet>,
    /// Id of the group in use.
    pub active: Option<String>,
}

impl Screens {
    pub fn active_set(&self) -> Option<&WallSet> {
        let id = self.active.as_ref()?;
        self.sets.iter().find(|s| s.id == *id)
    }
}

/// How big a screen is: with the resolution it's enough to work out its measures.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub inches: f64,
    /// Like "21:9". Empty: that of the resolution.
    pub ratio: String,
}

impl Panel {
    pub fn is_sane(&self) -> bool {
        (5.0..=200.0).contains(&self.inches) && (self.ratio.is_empty() || self.shape().is_some())
    }

    /// Width divided by height. The 21:9 on sale are really 64:27.
    fn shape(&self) -> Option<f64> {
        Some(match self.ratio.as_str() {
            "4:3" => 4.0 / 3.0,
            "5:4" => 5.0 / 4.0,
            "3:2" => 3.0 / 2.0,
            "16:10" => 16.0 / 10.0,
            "16:9" => 16.0 / 9.0,
            "21:9" => 64.0 / 27.0,
            "32:9" => 32.0 / 9.0,
            _ => return None,
        })
    }

    /// Width and height in millimeters, for a screen of `pixels`.
    pub fn size(&self, pixels: (f64, f64)) -> (f64, f64) {
        let own = pixels.0 / pixels.1;
        let shape = self
            .shape()
            .map_or(own, |s| if own < 1.0 { 1.0 / s } else { s });
        let h = self.inches * 25.4 / shape.hypot(1.0);
        (h * shape, h)
    }
}

/// Millimeters on the desk.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Place {
    pub fn inches(&self) -> f64 {
        (self.w.hypot(self.h) / 2.54).round() / 10.0
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// A wrong measure in the file must not be able to block the mouse.
    pub fn is_sane(&self) -> bool {
        let all = [self.x, self.y, self.w, self.h];
        all.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) && self.w >= 20.0 && self.h >= 20.0
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WallSet {
    pub id: String,
    pub name: String,
    /// A single picture spread across all the screens.
    pub span: bool,
    /// Without `span`: every screen shows the same picture, whole.
    pub same: bool,
    /// Picture or folder: per screen, or under `""` if there is one for all.
    pub sources: BTreeMap<String, String>,
    /// How often it changes, for folders. 0: never by itself.
    pub minutes: u32,
    pub shuffle: bool,
    /// How each photo is placed: by source, then by file. The others are centered.
    pub views: BTreeMap<String, BTreeMap<String, View>>,
}

/// Which part of a photo is visible.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// 1: the smallest that covers everything.
    pub zoom: f64,
    /// The point of the photo that sits in the center, from 0 to 1.
    pub x: f64,
    pub y: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            x: 0.5,
            y: 0.5,
        }
    }
}

impl WallSet {
    /// There is a single source for all the screens.
    pub fn shared(&self) -> bool {
        self.span || self.same
    }

    pub fn view(&self, key: &str, file: &Path) -> View {
        let files = self.views.get(key);
        files
            .and_then(|f| f.get(file.to_string_lossy().as_ref()))
            .copied()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_come_from_resolution_inches_and_ratio() {
        let size = |inches, ratio: &str, pixels| {
            let panel = Panel {
                inches,
                ratio: ratio.into(),
            };
            let (w, h) = panel.size(pixels);
            (w.round(), h.round())
        };
        assert_eq!(size(34.0, "", (3440.0, 1440.0)), (797.0, 333.0));
        assert_eq!(size(27.0, "", (2560.0, 1440.0)), (598.0, 336.0));
        assert_eq!(size(27.0, "", (1440.0, 2560.0)), (336.0, 598.0), "girato");
        // A resolution that isn't the panel's own.
        assert_eq!(size(27.0, "16:9", (1024.0, 768.0)), (598.0, 336.0));
        assert_eq!(size(27.0, "16:9", (768.0, 1024.0)), (336.0, 598.0));
    }

    #[test]
    fn an_impossible_panel_is_not_valid() {
        let sane = |inches, ratio: &str| {
            Panel {
                inches,
                ratio: ratio.into(),
            }
            .is_sane()
        };
        assert!(sane(27.0, "") && sane(34.0, "21:9"));
        assert!(!sane(0.0, "") && !sane(f64::NAN, "") && !sane(27.0, "7:1"));
    }
}
