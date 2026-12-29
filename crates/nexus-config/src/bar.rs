//! The bar on the edge of the screen, in place of the Windows taskbar.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What can be on the bar.
pub const MODULES: [&str; 23] = [
    "start", "desks", "apps", "media", "tray", "stats", "ai", "net", "volume", "notices", "clock",
    "using", "weather", "battery", "light", "shot", "awake", "dictate", "scenes", "phone", "quick",
    "keys", "desktop",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// How it stays on its edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Attached, from one corner to the other.
    #[default]
    Fixed,
    /// Off the edge, with round corners.
    Floating,
    /// The same, with its three zones apart.
    Pieces,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub on: bool,
    pub look: Look,
    /// Screen → edge. Empty: at the top of the main one.
    pub screens: BTreeMap<String, Edge>,
    /// Left or top, middle, right or bottom.
    pub start: Vec<String>,
    pub center: Vec<String>,
    pub end: Vec<String>,
    pub pins: Vec<Pin>,
    /// Apps whose icon next to the clock is always visible: the executable, lowercase.
    pub icons: Vec<String>,
    /// Where the weather is.
    pub city: String,
    /// The language dictated from the bar, such as `it-IT`. Empty: the one of Nexus.
    pub tongue: String,
    /// The screen with the Start menu: empty is the main one, `*` all of them.
    pub start_on: String,
    /// The Start menu is in the middle of the screen.
    pub start_center: bool,
    /// In the middle it's only a search, until something is written.
    pub bare: bool,
    /// What is pinned in the Start menu.
    pub tiles: Vec<Tile>,
    /// The Win key opens the menu of the bar, if the bar has one.
    pub win_key: bool,
    /// Win+V opens what was copied, which from then on is remembered until the bar closes.
    pub clips: bool,
    /// Win+Q asks an AI about the selected text.
    pub ask: bool,
    /// Win+Shift+Q asks it about a piece of the screen. Missing in older settings, where it went with `ask`.
    #[serde(default)]
    pub cut: Option<bool>,
    /// Win+Shift+T copies the text of a piece of the screen.
    pub take: bool,
    /// Win+Shift+C copies a color of the screen. Missing in older settings, where it went with `take`.
    #[serde(default)]
    pub color: Option<bool>,
    /// Alt+Tab shows the windows as the bar does.
    pub alt_tab: bool,
    /// Win+Tab shows the desktops as the bar does.
    pub desk_tab: bool,
    /// It goes away until the mouse reaches its edge.
    pub hide: bool,
    /// It shows for a moment what a physical fader moves.
    pub levels: bool,
    /// It takes the colors of the music.
    pub tint: bool,
    /// The music panel has the words too: title and artist go to the service of the lyrics.
    pub words: bool,
    /// Hides the taskbar of Windows while the bar is there.
    pub alone: bool,
    /// With a bar that floats the windows also keep off the edges and off each other.
    pub gaps: bool,
    /// Dragging a window to the top offers the places it can go to, instead of what Windows does.
    pub snap: bool,
    /// Screen → layouts offered there, in their order. Without one: the usual ones for its shape.
    pub layouts: BTreeMap<String, Vec<String>>,
}

/// An app that stays on the bar even when it's closed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub name: String,
    /// What to open.
    pub path: String,
    /// The executable, lowercase: a shortcut opens something else.
    pub exe: String,
}

/// An app in the Start menu, or a group of them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tile {
    pub name: String,
    pub path: String,
    pub exe: String,
    /// With something here it's a group, and only the name counts.
    pub items: Vec<Pin>,
}

impl Default for Bar {
    fn default() -> Self {
        let list = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect();
        Self {
            on: false,
            look: Look::Fixed,
            screens: BTreeMap::new(),
            start: list(&["start", "apps"]),
            center: list(&["media"]),
            end: list(&[
                "using", "tray", "stats", "net", "volume", "notices", "clock",
            ]),
            pins: Vec::new(),
            icons: Vec::new(),
            city: String::new(),
            tongue: String::new(),
            start_on: String::new(),
            start_center: false,
            bare: false,
            tiles: Vec::new(),
            win_key: true,
            clips: false,
            ask: false,
            cut: Some(false),
            take: false,
            color: Some(false),
            alt_tab: false,
            desk_tab: false,
            hide: false,
            levels: true,
            tint: false,
            words: false,
            alone: false,
            gaps: true,
            snap: true,
            layouts: BTreeMap::new(),
        }
    }
}

impl Bar {
    /// Whether a module is on the bar.
    pub fn has(&self, module: &str) -> bool {
        let mut all = self.start.iter().chain(&self.center).chain(&self.end);
        all.any(|m| m == module)
    }

    /// The layouts offered on a screen of this size.
    pub fn layouts_on(&self, screen: &str, w: i32, h: i32) -> Vec<crate::snap::Layout> {
        let usual = || {
            let all = crate::snap::usual(w, h).into_iter();
            all.filter_map(crate::snap::find).collect()
        };
        self.layouts.get(screen).map_or_else(usual, |list| {
            list.iter().filter_map(|id| crate::snap::find(id)).collect()
        })
    }

    /// Win+Shift+Q asks an AI about a piece of the screen.
    pub fn cuts(&self) -> bool {
        self.cut.unwrap_or(self.ask)
    }

    /// Win+Shift+C copies a color of the screen.
    pub fn colors(&self) -> bool {
        self.color.unwrap_or(self.take)
    }

    /// Each module and layout only once, and only those that exist.
    pub fn tidy(&mut self) {
        (self.cut, self.color) = (Some(self.cuts()), Some(self.colors()));
        self.city = self.city.trim().chars().take(80).collect();
        self.tongue = self.tongue.trim().chars().take(35).collect();
        // A group left with one app is that app.
        for tile in &mut self.tiles {
            if let [_] = tile.items[..] {
                let Pin { name, path, exe } = tile.items.remove(0);
                (tile.name, tile.path, tile.exe) = (name, path, exe);
            }
            tile.name = tile.name.trim().chars().take(60).collect();
        }
        self.tiles
            .retain(|t| !t.path.is_empty() || !t.items.is_empty());
        self.tiles.truncate(60);
        let mut seen = Vec::new();
        for zone in [&mut self.start, &mut self.center, &mut self.end] {
            // For a while turning the screens on and off was a piece of its own.
            for id in zone.iter_mut().filter(|id| *id == "screens") {
                "light".clone_into(id);
            }
            zone.retain(|m| {
                let good = MODULES.contains(&m.as_str()) && !seen.contains(m);
                seen.push(m.clone());
                good
            });
        }
        for list in self.layouts.values_mut() {
            let mut seen = Vec::new();
            list.retain(|id| {
                let good = !seen.contains(id) && crate::snap::find(id).is_some();
                seen.push(id.clone());
                good
            });
            list.truncate(crate::snap::MOST);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_keep_their_shortcuts() {
        let read = |text: &str| {
            let mut bar: Bar = serde_json::from_str(text).unwrap();
            bar.tidy();
            (bar.ask, bar.cuts(), bar.take, bar.colors())
        };
        assert_eq!(read(r#"{"ask":true}"#), (true, true, false, false));
        assert_eq!(read(r#"{"take":true}"#), (false, false, true, true));
        let apart = r#"{"ask":true,"cut":false,"take":false,"color":true}"#;
        assert_eq!(read(apart), (true, false, false, true));
    }

    #[test]
    fn a_group_of_one_is_an_app() {
        let pin = |name: &str| Pin {
            name: name.into(),
            path: name.into(),
            ..Pin::default()
        };
        let group = |items: &[&str]| Tile {
            name: "Group".into(),
            items: items.iter().map(|n| pin(n)).collect(),
            ..Tile::default()
        };
        let mut bar = Bar {
            tiles: vec![group(&["a", "b"]), group(&["c"]), group(&[])],
            ..Bar::default()
        };
        bar.tidy();
        let names: Vec<_> = bar.tiles.iter().map(|t| &*t.name).collect();
        assert_eq!(names, ["Group", "c"]);
        assert!(bar.tiles[1].items.is_empty() && bar.tiles[1].path == "c");
    }

    #[test]
    fn modules_stay_once() {
        let mut bar = Bar {
            end: [
                "clock", "apps", "what", "dictate", "clock", "screens", "light",
            ]
            .map(Into::into)
            .into(),
            layouts: [(
                "a".into(),
                ["rows", "no", "7:1,17:2", "full", "rows"]
                    .map(Into::into)
                    .into(),
            )]
            .into(),
            ..Bar::default()
        };
        bar.tidy();
        assert_eq!(bar.start, ["start", "apps"]);
        assert_eq!(bar.end, ["clock", "dictate", "light"]);
        let ids = |screen| -> Vec<_> {
            let all = bar.layouts_on(screen, 100, 200);
            all.into_iter().map(|l| l.id).collect()
        };
        assert_eq!(ids("a"), ["rows", "7:1,17:2", "full"]);
        assert_eq!(ids("b"), ["full", "rows", "rows3", "quarters"]);
    }
}
