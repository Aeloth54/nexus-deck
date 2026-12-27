//! Scenes: how the PC should be for something, such as work or a movie.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What is missing is left as it is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub windows: Vec<Spot>,
    /// The windows that aren't here go away.
    pub alone: bool,
    pub audio: Option<Sound>,
    /// The brightness of each monitor.
    pub lights: Option<BTreeMap<String, u8>>,
    /// A group of wallpapers.
    pub walls: Option<String>,
    /// A page of the deck.
    pub page: Option<String>,
    /// A scene or a script of Home Assistant.
    pub home: Option<String>,
}

/// A window and its place.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    pub path: String,
    pub exe: String,
    pub name: String,
    /// When it was saved: with more windows of an app it tells them apart.
    pub title: String,
    pub screen: String,
    /// The part of the screen, from 0 to 1: x, y, width and height.
    pub part: [f64; 4],
    pub state: Shape,
    /// The sites of a browser, or a folder.
    pub open: Vec<String>,
    /// Another window even if there is one.
    pub fresh: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Normal,
    Full,
    Away,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// The device and its name.
    pub output: Option<(String, String)>,
    pub levels: BTreeMap<String, u8>,
}

const MOST: usize = 40;

impl Scene {
    /// Only what makes sense, each one once.
    pub fn tidy(mut all: Vec<Self>) -> Vec<Self> {
        let mut seen = BTreeSet::new();
        all.retain(|s| !s.id.is_empty() && seen.insert(s.id.clone()));
        all.truncate(MOST);
        for scene in &mut all {
            scene.name = scene.name.trim().chars().take(60).collect();
            scene.windows.truncate(MOST);
            for spot in &mut scene.windows {
                let good = spot.part.iter().all(|n| n.is_finite());
                if !good || spot.part[2] <= 0.0 || spot.part[3] <= 0.0 {
                    spot.part = [0.0, 0.0, 1.0, 1.0];
                }
                spot.open.retain(|o| !o.trim().is_empty());
                spot.open.truncate(20);
            }
            let levels = scene.audio.iter_mut().flat_map(|a| a.levels.values_mut());
            for level in levels.chain(scene.lights.iter_mut().flat_map(|l| l.values_mut())) {
                *level = (*level).min(100);
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_impossible_is_kept() {
        let one = Scene {
            id: "a".into(),
            name: "  Work ".into(),
            windows: vec![Spot {
                part: [0.0, f64::NAN, 1.0, 1.0],
                open: vec![" ".into(), "example.com".into()],
                ..Spot::default()
            }],
            lights: Some([("x".to_owned(), 250)].into()),
            ..Scene::default()
        };
        let all = Scene::tidy(vec![one.clone(), one, Scene::default()]);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "Work");
        assert_eq!(all[0].windows[0].part, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(all[0].windows[0].open, ["example.com"]);
        assert_eq!(all[0].lights.as_ref().map(|l| l["x"]), Some(100));
    }
}
