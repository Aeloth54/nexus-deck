//! When to change page automatically and what to do when a game starts or closes.

use nexus_apps::{Exe, Needs, State};
use nexus_config::{Button, Config, Page};
use nexus_text::tr;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    pub name: String,
    pub page: Option<String>,
    /// Steps as in the configuration.
    pub on_start: Vec<Value>,
    pub on_end: Vec<Value>,
    games: BTreeSet<Exe>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct AutoPage {
    page: String,
    apps: BTreeSet<Exe>,
    /// Only while the app is in the foreground.
    front: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rules {
    default: Profile,
    profiles: Vec<Profile>,
    auto: Vec<AutoPage>,
    /// Hidden pages included.
    pages: BTreeSet<String>,
}

fn exe(value: &str) -> Exe {
    value.trim().trim_matches('"').to_lowercase()
}

fn exes(value: Option<&Value>) -> BTreeSet<Exe> {
    let list = value.and_then(Value::as_array).into_iter().flatten();
    list.filter_map(Value::as_str)
        .map(exe)
        .filter(|e| !e.is_empty())
        .collect()
}

impl Profile {
    fn read(value: &Value) -> Self {
        let steps = |key: &str| value[key].as_array().cloned().unwrap_or_default();
        let text = |key: &str| value[key].as_str().map(str::trim).filter(|s| !s.is_empty());
        Self {
            name: text("name").unwrap_or(tr!("Default")).to_owned(),
            page: text("page").map(str::to_owned),
            on_start: steps("on_start"),
            on_end: steps("on_end"),
            games: exes(value.get("games")),
        }
    }
}

impl Rules {
    pub fn read(config: &Config) -> Self {
        let mut rules = Self::default();
        rules.default.name = tr!("Default").into();
        let saved = config.extra.get("game_profiles").unwrap_or(&Value::Null);
        if saved["version"] == 2 {
            for value in saved["profiles"].as_array().into_iter().flatten() {
                let profile = Profile::read(value);
                if value["id"] == "default" {
                    rules.default = Profile {
                        name: tr!("Default").into(),
                        ..profile
                    };
                } else {
                    rules.profiles.push(profile);
                }
            }
        } else {
            // Old format: one profile per executable.
            for (name, value) in saved.as_object().into_iter().flatten() {
                let mut profile = Profile::read(value);
                profile.name = value["title"].as_str().unwrap_or(name).to_owned();
                profile.games = [exe(name)].into();
                rules.profiles.push(profile);
            }
        }
        for (name, page) in config.pages().unwrap_or_default() {
            rules.pages.insert(name.to_owned());
            let Some(auto) = page.extra.get("autoOpen") else {
                continue;
            };
            let apps = exes(auto.get("apps"));
            if !apps.is_empty() {
                rules.auto.push(AutoPage {
                    page: name.to_owned(),
                    apps,
                    front: auto["when"] == "focus",
                });
            }
        }
        rules
    }

    pub fn profile(&self, exe: &str) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.games.contains(exe))
            .unwrap_or(&self.default)
    }

    /// The page to show now. The foreground app wins, then the most recent among running games and
    /// apps.
    pub fn page(&self, now: &State) -> Option<String> {
        let front = self
            .auto
            .iter()
            .find(|a| a.front && now.front.as_ref().is_some_and(|f| a.apps.contains(f)));
        let game = || {
            let game = now.games.last()?;
            self.profile(&game.exe).page.as_ref()
        };
        let open = || {
            self.auto
                .iter()
                .find(|a| !a.front && !a.apps.is_disjoint(&now.running))
        };
        front
            .map(|a| &a.page)
            .or_else(game)
            .or_else(|| open().map(|a| &a.page))
            .filter(|p| self.pages.contains(*p))
            .cloned()
    }

    /// Pages something can open: hidden ones are sent to the phone only if they are here.
    pub fn reachable(&self, pages: &[(&str, Page)]) -> BTreeSet<String> {
        let profiles = self.profiles.iter().chain([&self.default]);
        let mut found: BTreeSet<String> = profiles.filter_map(|p| p.page.clone()).collect();
        found.extend(self.auto.iter().map(|a| a.page.clone()));
        for (_, page) in pages {
            each_button(page, &mut |b| {
                let mut look = |b: &Button| {
                    if b.action_type == "change_page" {
                        found.insert(b.action_value.trim().to_owned());
                    }
                };
                look(b);
                for other in ["holdAction", "altAction"] {
                    b.extra
                        .get(other)
                        .and_then(Button::step)
                        .iter()
                        .for_each(&mut look);
                }
            });
        }
        found
    }

    pub fn needs(&self, config: &Config, catalog: &BTreeMap<Exe, String>) -> Needs {
        let mut watched: BTreeSet<Exe> = BTreeSet::new();
        for (_, page) in config.pages().unwrap_or_default() {
            each_button(&page, &mut |b| watched.extend(b.app()));
        }
        watched.extend(
            self.auto
                .iter()
                .filter(|a| !a.front)
                .flat_map(|a| a.apps.clone()),
        );

        let mut games = catalog.clone();
        for profile in &self.profiles {
            for exe in &profile.games {
                games.entry(exe.clone()).or_insert_with(|| exe.clone());
            }
        }
        let saved = config.extra.get("game_profiles").unwrap_or(&Value::Null);
        let titles = if saved["version"] == 2 {
            saved.get("games")
        } else {
            Some(saved)
        };
        for (name, game) in titles.and_then(Value::as_object).into_iter().flatten() {
            let title = game["title"]
                .as_str()
                .map(str::trim)
                .filter(|t| !t.is_empty());
            games.insert(exe(name), title.unwrap_or(name).to_owned());
        }
        games.retain(|exe, _| exe.ends_with(".exe"));
        Needs {
            watched,
            games,
            front: self.auto.iter().any(|a| a.front),
        }
    }
}

/// The steps of a profile as a button with a macro.
pub fn chain(steps: &[Value]) -> Option<Button> {
    let mut action = Map::new();
    action.insert("type".into(), json!("sequence"));
    action.insert("steps".into(), json!(steps));
    (!steps.is_empty())
        .then(|| Button::step(&action.into()))
        .flatten()
}

pub fn each_button(page: &Page, look: &mut dyn FnMut(&Button)) {
    for button in page.buttons.iter().flatten() {
        look(button);
        if let Some(folder) = button.folder() {
            each_button(&folder, look);
        }
    }
}

/// Stores and launchers that the Python app's list counts as games.
const LAUNCHERS: &[&str] = &[
    "steam",
    "steamwebhelper",
    "epicgameslauncher",
    "gamebar",
    "galaxyclient",
    "battlenet",
    "eadesktop",
    "eaapp",
    "origin",
    "upc",
    "ubisoftconnect",
    "riotclientservices",
    "riotclientux",
    "playnitedesktopapp",
    "playnitefullscreenapp",
    "heroic",
    "overwolf",
    "curseforge",
    "itch",
    "minecraftlauncher",
    "xboxpcapp",
    "rockstargameslauncher",
    "launcher",
    "amazongames",
    "solitaire",
    "solitairecasualgames",
];

/// The apps the Python app knows as games (Epic, chosen by hand...). Empty if the file is missing.
pub fn catalog(file: &Path) -> BTreeMap<Exe, String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let value: Value = serde_json::from_str(&text).unwrap_or_default();
    let apps = value["apps"].as_array().into_iter().flatten();
    apps.filter(|a| a["category"] == "games")
        .filter_map(|a| {
            let exe = exe(a["process"].as_str()?);
            let stem: String = exe
                .strip_suffix(".exe")?
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect();
            let title = a["name"].as_str().unwrap_or(&exe).to_owned();
            (!LAUNCHERS.contains(&stem.as_str())).then_some((exe, title))
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use nexus_apps::Playing;

    fn config() -> Config {
        let value = json!({
            "game_profiles": {"version": 2,
                "profiles": [
                    {"id": "default", "page": "Giochi"},
                    {"id": "p1", "name": "FPS", "page": "Mira", "games": ["CS2.exe"],
                     "on_start": [{"type": "keys", "value": "f13"}]}],
                "games": {"altro.exe": {"title": "Another game"}}},
            "pages": {
                "Home": {"rows": 1, "cols": 1, "buttons": [
                    {"elementType": "button", "processName": "\"Discord.exe\"",
                     "holdAction": {"type": "change_page", "value": "Segreta"}}]},
                "Giochi": {"rows": 1, "cols": 1, "isHidden": true, "buttons": []},
                "Mira": {"rows": 1, "cols": 1, "buttons": []},
                "Obs": {"rows": 1, "cols": 1, "buttons": [], "autoOpen": {"apps": ["obs64.exe"], "when": "focus"}},
                "Chat": {"rows": 1, "cols": 1, "buttons": [], "autoOpen": {"apps": ["teams.exe"], "when": "running"}}
            }
        });
        Config::parse(&value.to_string()).unwrap()
    }

    fn playing(exe: &str) -> Playing {
        Playing {
            exe: exe.into(),
            title: exe.into(),
            cover: None,
            folder: None,
            started: 0,
            fresh: true,
        }
    }

    #[test]
    fn the_page_follows_games_and_apps() {
        let rules = Rules::read(&config());
        let mut now = State::default();
        assert_eq!(rules.page(&now), None);
        now.running = ["teams.exe".to_owned()].into();
        assert_eq!(rules.page(&now).as_deref(), Some("Chat"));
        now.games = vec![playing("altro.exe")];
        assert_eq!(
            rules.page(&now).as_deref(),
            Some("Giochi"),
            "default profile"
        );
        now.games.push(playing("cs2.exe"));
        assert_eq!(rules.page(&now).as_deref(), Some("Mira"), "vince l'ultimo");
        now.front = Some("obs64.exe".into());
        assert_eq!(rules.page(&now).as_deref(), Some("Obs"));
    }

    #[test]
    fn only_what_is_needed_is_watched() {
        let config = config();
        let rules = Rules::read(&config);
        let needs = rules.needs(
            &config,
            &[("epic.exe".to_owned(), "Epico".to_owned())].into(),
        );
        assert_eq!(
            needs.watched,
            ["discord.exe".to_owned(), "teams.exe".to_owned()].into()
        );
        assert_eq!(needs.games["altro.exe"], "Another game");
        assert_eq!(needs.games["epic.exe"], "Epico");
        assert!(needs.games.contains_key("cs2.exe") && needs.front);
        let reachable = rules.reachable(&config.pages().unwrap());
        assert!(reachable.contains("Giochi") && reachable.contains("Segreta"));
        assert!(!reachable.contains("Home"));
        assert!(chain(&rules.profile("cs2.exe").on_start).is_some());
        assert!(chain(&rules.profile("cs2.exe").on_end).is_none());
    }

    #[test]
    fn the_old_profile_format_still_works() {
        let old = json!({"game_profiles": {"Doom.exe": {"title": "Doom", "page": "Home"}},
            "pages": {"Home": {"rows": 1, "cols": 1, "buttons": []}}});
        let config = Config::parse(&old.to_string()).unwrap();
        let rules = Rules::read(&config);
        assert_eq!(rules.profile("doom.exe").page.as_deref(), Some("Home"));
        assert_eq!(
            rules.needs(&config, &BTreeMap::new()).games["doom.exe"],
            "Doom"
        );
    }
}
