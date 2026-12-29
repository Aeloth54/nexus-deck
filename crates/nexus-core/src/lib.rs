//! The state of the PC that decks, Studio and faders share.

mod rules;
mod runner;
mod scenes;
pub mod theme;

pub use nexus_apps::now_ms;
use nexus_text::tr;
pub use rules::Rules;
pub use runner::Runner;
pub use scenes::{Run, Stage};

use nexus_actions::{Action, ActionError};
use nexus_apps::{Apps, Exe, Playing};
use nexus_audio::{APP, Audio, Habits, Hush, MASTER, MIC, Target, Targets};
use nexus_config::{
    ALWAYS, Button, Config, ConfigError, FADERS_MAX, Settings, Themes, Volumes, Widget, store,
    widgets,
};
use nexus_extras::{Extras, Needs, Radio, Tones, sensors};
use nexus_faders::Faders;
use nexus_links::Links;
use nexus_screens::Screens;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::{Instant, sleep};

/// What is happening now with games and apps.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Now {
    pub game: Option<Game>,
    /// The page the decks should show by themselves.
    pub page: Option<String>,
    /// Running apps of the buttons.
    pub running: BTreeSet<Exe>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub title: String,
    pub profile: String,
    /// Id of the picture already prepared for the phone.
    pub cover: Option<String>,
    /// Milliseconds since 1970.
    pub started: i64,
}

/// How a tap went.
#[derive(Debug, PartialEq, Eq)]
pub enum Pressed {
    Done,
    /// A second tap is needed.
    Confirm,
    Page(String),
    /// To show on the deck for a moment.
    Said(String),
    /// Open the Spotify list.
    SpotifyList,
}

/// Goes before the name, for volumes and faders that adjust a Home Assistant entity.
pub const HOME: &str = "ha:";
/// The same, for the brightness of a monitor or of all of them.
pub const LIGHT: &str = "light:";

/// The parts the engine puts together.
pub struct Parts {
    pub audio: Audio,
    pub extras: Extras,
    pub apps: Apps,
    pub links: Links,
    pub screens: Screens,
}

pub struct Desk {
    pub audio: Audio,
    pub faders: Faders,
    pub extras: Extras,
    pub apps: Apps,
    pub links: Links,
    pub screens: Screens,
    /// Grows at every change of the pages: open decks read them again.
    version: watch::Sender<u64>,
    runner: Runner,
    rules: watch::Sender<Arc<Rules>>,
    now: watch::Sender<Now>,
    /// Two-action buttons that will do the second one at the next tap.
    alts: watch::Sender<BTreeSet<String>>,
    config_path: PathBuf,
    settings_path: PathBuf,
    /// One change at a time, from the file all the way to the audio.
    changing: Arc<Mutex<()>>,
    settings: Arc<watch::Sender<Settings>>,
    theme: watch::Sender<theme::Worn>,
    /// The last wallpaper looked at, and what it's like.
    backdrop: Mutex<Option<(String, Option<Tones>)>>,
}

/// The app of this PC, from its site or from the store.
struct Spotify;

impl nexus_links::Player for Spotify {
    fn running(&self) -> bool {
        nexus_apps::running("spotify.exe")
    }

    fn open(&self) -> bool {
        nexus_actions::opens("spotify")
            && nexus_actions::run(&Action::Open("spotify:".into())).is_ok()
    }
}

/// Since midnight.
pub fn minute() -> u16 {
    let (time, _) = nexus_apps::front::clock();
    let mut parts = time.split(':').map(|p| p.parse().unwrap_or(0));
    parts.next().unwrap_or(0) * 60 + parts.next().unwrap_or(0)
}

fn mark(screens: &nexus_config::Screens) -> String {
    store::revision(&serde_json::to_string(screens).unwrap_or_default())
}

impl Desk {
    /// `use_faders`: only one program at a time can use the Pico, so it must be asked for
    /// explicitly.
    pub fn open(
        config_path: PathBuf,
        settings_path: PathBuf,
        parts: Parts,
        use_faders: bool,
    ) -> Result<Self, ConfigError> {
        let Parts {
            audio,
            extras,
            apps,
            links,
            screens,
        } = parts;
        let config = Config::load(&config_path)?;
        let settings = Settings::load(&settings_path, &config)?;
        let (count, flipped) = (settings.faders.len(), settings.faders_flipped);
        let settings = Arc::new(watch::Sender::new(settings));
        if !apps.is_fake() {
            links.spotify_player(Spotify);
        }
        let faders = if use_faders {
            let (settings, audio, links) = (settings.clone(), audio.clone(), links.clone());
            let lights = screens.lights.clone();
            Faders::start(count, flipped, move |fader, level| {
                if let Some(target) = settings.borrow().faders.get(fader) {
                    if let Some(monitor) = target.strip_prefix(LIGHT) {
                        return lights.set(monitor, level);
                    }
                    match target.strip_prefix(HOME) {
                        // A fader can't ask for confirmation: it doesn't move locks and gates.
                        Some(entity) if links.home_risky(entity) => {}
                        Some(entity) => links.home_level(entity, level),
                        None => audio.set(target, level),
                    }
                }
            })
        } else {
            Faders::off(count)
        };
        screens.configure(settings.borrow().screens.clone());
        let changing = Arc::new(Mutex::new(()));
        let use_set = {
            let (settings, screens) = (settings.clone(), screens.clone());
            let (changing, path) = (changing.clone(), settings_path.clone());
            move |id: &str| {
                let _one = changing.lock().unwrap_or_else(PoisonError::into_inner);
                let mut new = settings.borrow().clone();
                if !new.screens.sets.iter().any(|s| s.id == id) {
                    return Err(ActionError::Failed(tr!("wallpaper group not found").into()));
                }
                new.screens.active = Some(id.to_owned());
                new.save(&path)
                    .map_err(|e| ActionError::Failed(e.to_string()))?;
                screens.configure(new.screens.clone());
                settings.send_replace(new);
                Ok(())
            }
        };
        let awake = {
            let (settings, path) = (settings.clone(), settings_path.clone());
            let changing = changing.clone();
            move || {
                let _one = changing.lock().unwrap_or_else(PoisonError::into_inner);
                let mut new = settings.borrow().clone();
                let on = !new.is_awake(now_ms());
                new.awake = on.then_some(ALWAYS);
                new.save(&path)
                    .map_err(|e| ActionError::Failed(e.to_string()))?;
                settings.send_replace(new);
                Ok(on)
            }
        };
        let desk = Self {
            faders,
            runner: Runner {
                audio: audio.clone(),
                extras: extras.clone(),
                apps: apps.clone(),
                links: links.clone(),
                screens: screens.clone(),
                use_set: Arc::new(use_set),
                awake: Arc::new(awake),
                scenes: scenes::Scenes::new(settings.clone()),
                chains: Arc::default(),
            },
            links,
            screens,
            version: Default::default(),
            audio,
            extras,
            apps,
            rules: Default::default(),
            now: Default::default(),
            alts: Default::default(),
            config_path,
            settings_path,
            changing,
            settings,
            theme: Default::default(),
            backdrop: Mutex::default(),
        };
        desk.follow(&config);
        Ok(desk)
    }

    pub fn version(&self) -> watch::Receiver<u64> {
        self.version.subscribe()
    }

    /// The text of the configuration and its hash, for the Studio.
    pub fn raw_config(&self) -> Result<(Value, String), ConfigError> {
        let text = store::read(&self.config_path)?;
        Ok((serde_json::from_str(&text)?, store::revision(&text)))
    }

    /// Saves the Studio's changes. `expected`: the hash it started from.
    pub fn save_config(
        &self,
        value: &Value,
        expected: &str,
    ) -> Result<(Config, String), ConfigError> {
        let _one = self.lock();
        let saved = store::save(&self.config_path, value, expected)?;
        self.replaced(&saved.0);
        Ok(saved)
    }

    /// Keeps the like of the current track up to date. Never ends.
    pub async fn follow_likes(&self) {
        /// To notice a like given somewhere else, or music on another device.
        const AGAIN: Duration = Duration::from_secs(30);
        let mut song = None;
        let mut track = None;
        let mut next = Instant::now();
        let mut tries = 0;
        loop {
            sleep(Duration::from_secs(1)).await;
            let Some(now) = self.extras.song().filter(|_| self.links.wants_likes()) else {
                song = None;
                continue;
            };
            let changed = song.as_ref() != Some(&now);
            if changed {
                let same = song
                    .as_ref()
                    .is_some_and(|(t, a, _)| (t, a) == (&now.0, &now.1));
                if !same {
                    self.links.spotify_forget().await;
                    // Spotify notices the new track a moment later.
                    tries = 3;
                }
                song = Some(now);
            } else if Instant::now() < next {
                continue;
            }
            match self.links.spotify_look().await {
                Ok(found) => {
                    let late = tries > 0 && found == track;
                    tries = if late { tries - 1 } else { 0 };
                    next = Instant::now() + if late { Duration::from_secs(2) } else { AGAIN };
                    track = found;
                }
                Err(e) => {
                    tracing::warn!("Spotify like: {e}");
                    next = Instant::now() + AGAIN * 2;
                }
            }
        }
    }

    /// Keeps the items taken from Home Assistant the same as its dashboards.
    pub async fn follow_home(&self) {
        let mut changes = self.links.boards_changed();
        let mut seen = 0;
        while changes.wait_for(|n| *n != seen).await.is_ok() {
            // Changes come in bursts: a single read when they settle.
            sleep(Duration::from_secs(3)).await;
            seen = *changes.borrow();
            let boards = match self.links.home_boards().await {
                Ok(boards) => boards,
                Err(e) => {
                    tracing::warn!("Home Assistant dashboard: {e}");
                    continue;
                }
            };
            match self.refresh_home(&boards) {
                Ok(0) => {}
                Ok(n) => tracing::info!("items updated from Home Assistant: {n}"),
                Err(e) => tracing::warn!("items from Home Assistant not updated: {e}"),
            }
        }
    }

    fn refresh_home(&self, boards: &[nexus_links::Board]) -> Result<usize, ConfigError> {
        // If the Studio saves in the meantime, start again from its version.
        for _ in 0..3 {
            let (mut config, revision) = self.raw_config()?;
            let changed = nexus_links::refresh(&mut config, boards);
            if changed == 0 {
                return Ok(0);
            }
            match self.save_config(&config, &revision) {
                Err(ConfigError::Stale) => {}
                Err(e) => return Err(e),
                Ok(_) => return Ok(changed),
            }
        }
        Err(ConfigError::Stale)
    }

    /// The backups, each with what changes from the previous one. Reads the disk.
    pub fn history(&self) -> Vec<store::Version> {
        store::history(&self.config_path)
    }

    /// `false` if the last backup is already the same.
    pub fn keep_now(&self) -> Result<bool, ConfigError> {
        let _one = self.lock();
        store::keep_now(&self.config_path)
    }

    pub fn read_copy(&self, name: &str) -> Result<String, ConfigError> {
        store::read_copy(&self.config_path, name)
    }

    pub fn remove_copy(&self, name: &str) -> Result<(), ConfigError> {
        let _one = self.lock();
        store::remove_copy(&self.config_path, name)
    }

    pub fn restore(&self, name: &str) -> Result<(), ConfigError> {
        let _one = self.lock();
        let config = store::restore(&self.config_path, name)?;
        self.replaced(&config);
        Ok(())
    }

    fn replaced(&self, config: &Config) {
        self.follow(config);
        self.version.send_modify(|v| *v += 1);
    }

    /// Icons and backgrounds sit next to the configuration.
    pub fn folder(&self, name: &str) -> PathBuf {
        self.config_path.with_file_name(name)
    }

    pub fn set_startup(&self, lan: bool, use_faders: bool) -> Result<(), ConfigError> {
        self.change(|s| (s.lan, s.use_faders) = (lan, use_faders))
    }

    /// `None`: the language of Windows.
    pub fn set_language(&self, language: Option<String>) -> Result<(), ConfigError> {
        self.change(|s| s.language = language)
    }

    pub fn set_auto_update(&self, on: bool) -> Result<(), ConfigError> {
        self.change(|s| s.auto_update = on)
    }

    /// What the AI apps can do.
    pub fn set_ai(&self, new: nexus_config::Ai) -> Result<(), ConfigError> {
        self.change(|s| s.ai = new)
    }

    pub fn set_ask(&self, new: nexus_config::Ask) -> Result<(), ConfigError> {
        self.change(|s| s.ask = new)
    }

    /// Is a wallpaper group in use?
    pub fn wallpaper_set(&self) -> bool {
        self.settings.borrow().screens.active_set().is_some()
    }

    /// Switches to a wallpaper group and remembers it.
    pub fn use_wallpapers(&self, id: &str) -> Result<(), ActionError> {
        (self.runner.use_set)(id)
    }

    /// Shows a photo of a group, which becomes the one in use. `key`: the screen, or `""`.
    pub fn show_wallpaper(
        &self,
        set: &str,
        key: String,
        file: std::path::PathBuf,
    ) -> Result<(), ActionError> {
        let active = self.settings.borrow().screens.active.as_deref() == Some(set);
        if active {
            self.screens.show(key, file);
            return Ok(());
        }
        self.screens.prefer(key, file);
        self.use_wallpapers(set)
    }

    /// The screen settings and their hash.
    pub fn screen_settings(&self) -> (nexus_config::Screens, String) {
        let screens = self.settings.borrow().screens.clone();
        let mark = mark(&screens);
        (screens, mark)
    }

    /// Arrangement of the screens, mouse and wallpaper groups. `expected`: the hash the change
    /// started from, because the phone may have switched group in the meantime.
    pub fn set_screens(
        &self,
        screens: nexus_config::Screens,
        expected: Option<&str>,
    ) -> Result<(), ConfigError> {
        self.try_change(|s| {
            if expected.is_some_and(|e| e != mark(&s.screens)) {
                return Err(ConfigError::Stale);
            }
            s.screens = screens.clone();
            Ok(())
        })?;
        self.screens.configure(screens);
        Ok(())
    }

    /// The widgets on the desktop, without what the notes say.
    pub fn set_widgets(&self, new: Vec<Widget>) -> Result<(), ConfigError> {
        self.change(|s| s.widgets = widgets::tidy(new, &s.widgets))
    }

    /// Each widget as it was and as it becomes; `None` where there is none. If one is no longer as
    /// it was, nothing changes.
    pub fn change_widgets(
        &self,
        pairs: &[(Option<Widget>, Option<Widget>)],
    ) -> Result<(), ConfigError> {
        self.try_change(|s| {
            let mut all = s.widgets.clone();
            for (before, after) in pairs {
                let id = before.as_ref().or(after.as_ref()).map(|w| &w.id);
                let at = all.iter().position(|w| Some(&w.id) == id);
                if at.map(|i| &all[i]) != before.as_ref() {
                    return Err(ConfigError::Stale);
                }
                match (at, after) {
                    (Some(i), Some(new)) => all[i] = new.clone(),
                    (Some(i), None) => drop(all.remove(i)),
                    (None, Some(new)) => all.push(new.clone()),
                    (None, None) => {}
                }
            }
            s.widgets = widgets::tidy(all, &[]);
            Ok(())
        })
    }

    /// What a note says.
    pub fn write_note(&self, id: &str, text: &str) -> Result<(), ConfigError> {
        self.try_change(|s| match widgets::write(&mut s.widgets, id, text) {
            true => Ok(()),
            false => Err(ConfigError::Stale),
        })
    }

    /// For how many minutes the PC stays awake: `Some(0)` always, `None` no longer.
    pub fn keep_awake(&self, minutes: Option<u32>) -> Result<(), ConfigError> {
        let until = |m| match m {
            0 => ALWAYS,
            _ => now_ms() + i64::from(m) * 60_000,
        };
        self.change(|s| s.awake = minutes.map(until))
    }

    pub fn set_deck_rests(&self, on: bool) -> Result<(), ConfigError> {
        self.change(|s| s.deck_rests = on)
    }

    pub fn set_hours(&self, on: bool) -> Result<(), ConfigError> {
        self.change(|s| s.hours = on)
    }

    pub fn theme(&self) -> watch::Receiver<theme::Worn> {
        self.theme.subscribe()
    }

    /// It blocks if the wallpaper has to be read.
    pub fn set_theme(&self, new: Themes) -> Result<(), ConfigError> {
        new.check()?;
        self.change(|s| s.theme = new)?;
        self.dress();
        Ok(())
    }

    /// Wears the theme of this moment. It blocks if the wallpaper has to be read.
    pub fn dress(&self) {
        let themes = self.settings.borrow().theme.clone();
        let new = theme::now(&themes, minute(), || self.tones());
        self.theme.send_if_modified(|old| {
            let changed = *old != new;
            if changed {
                *old = new;
            }
            changed
        });
    }

    /// What the wallpaper of the main screen is like, read only when it changes.
    pub fn tones(&self) -> Option<Tones> {
        let state = self.screens.state();
        let main = state.monitors.iter().find(|m| m.primary);
        let shown = main.and_then(|m| state.shown.get(&m.id));
        let shown = shown
            .or(state.shown.get(""))
            .or(state.shown.values().next());
        let file = shown.is_none().then(nexus_extras::wallpaper_file).flatten();
        let key = match (shown, &file) {
            (Some(shown), _) => shown.id.clone(),
            (None, Some(file)) => {
                // Windows changes the picture under the same name.
                let date = file.metadata().and_then(|m| m.modified()).ok();
                format!("{} {date:?}", file.display())
            }
            _ => return None,
        };
        let mut known = self.backdrop.lock().unwrap_or_else(PoisonError::into_inner);
        if known.as_ref().is_none_or(|(old, _)| *old != key) {
            let tones = match (shown, file) {
                (Some(shown), _) => Tones::of(&shown.small),
                (None, Some(file)) => Tones::of_file(&file),
                _ => None,
            };
            *known = Some((key, tones));
        }
        known.as_ref()?.1.clone()
    }

    pub fn set_tint(&self, on: bool) -> Result<(), ConfigError> {
        self.change(|s| s.tint = on)
    }

    pub fn set_sound(&self, sound: Volumes) -> Result<(), ConfigError> {
        self.change(|s| s.sound = sound)
    }

    pub fn set_share(&self, on: bool) -> Result<(), ConfigError> {
        self.change(|s| s.share = on)
    }

    /// Whether that screen is covered in black instead of being turned off.
    pub fn set_black(&self, screen: &str, on: bool) -> Result<(), ConfigError> {
        self.change(|s| {
            if on {
                s.black.insert(screen.to_owned());
            } else {
                s.black.remove(screen);
            }
        })?;
        let dark = &self.screens.dark;
        if dark.subscribe().borrow().contains(screen) {
            dark.on(screen);
        }
        Ok(())
    }

    /// Turns one screen on or off. The last one stays on, or nobody could turn the others on again.
    pub fn turn_screen(&self, screen: &str, on: bool) -> Result<(), String> {
        let dark = &self.screens.dark;
        if on {
            dark.on(screen);
            return Ok(());
        }
        let monitors = self.screens.state().monitors;
        let off = dark.subscribe().borrow().clone();
        let left = |id: &String| id != screen && !off.contains(id);
        if !monitors.iter().any(|m| left(&m.id)) {
            return Err(tr!("One screen has to stay on").into());
        }
        dark.off(screen, self.settings.borrow().black.contains(screen));
        Ok(())
    }

    /// Whether the decks should be dark: the screens of the PC are off, and they go with them.
    pub fn rests(&self) -> bool {
        self.settings.borrow().deck_rests && !*self.screens.power.lit().borrow()
    }

    /// Keeps the PC awake for as long as it was asked. Never ends.
    pub async fn follow_awake(&self) {
        /// The clock may change, and during sleep timers stop.
        const LOOK: Duration = Duration::from_secs(20);
        let mut settings = self.settings();
        loop {
            let now = settings.borrow_and_update().clone();
            let on = now.is_awake(now_ms());
            self.screens.power.stay_awake(on);
            if now.awake.is_some() && !on {
                if let Err(e) = self.change(|s| s.awake = s.awake.filter(|_| s.is_awake(now_ms())))
                {
                    tracing::warn!("{e}");
                    sleep(LOOK).await;
                }
                continue;
            }
            let left = now.awake.filter(|t| *t != ALWAYS).map(|t| t - now_ms());
            let wait = left.map_or(LOOK, |ms| {
                Duration::from_millis(ms.max(0) as u64 + 50).min(LOOK)
            });
            tokio::select! {
                changed = settings.changed() => if changed.is_err() { return },
                () = sleep(wait), if left.is_some() => {}
            }
        }
    }

    /// The bar, without its pinned apps and icons: those change from the bar itself.
    pub fn set_bar(&self, mut bar: nexus_config::Bar) -> Result<(), ConfigError> {
        bar.tidy();
        self.change(|s| {
            bar.pins = std::mem::take(&mut s.bar.pins);
            bar.icons = std::mem::take(&mut s.bar.icons);
            s.bar = bar;
        })
    }

    pub fn set_pins(&self, pins: Vec<nexus_config::Pin>) -> Result<(), ConfigError> {
        self.change(|s| s.bar.pins = pins)
    }

    /// The user takes the text of a piece of the screen, or a color: what to tell them.
    pub async fn take(&self, color: bool) -> Result<Option<String>, ActionError> {
        self.runner.taken(color).await
    }

    pub fn set_texts(&self, texts: Vec<nexus_config::Ready>) -> Result<(), ConfigError> {
        self.change(|s| s.texts = nexus_config::Ready::tidy(texts))
    }

    pub fn set_scenes(&self, scenes: Vec<nexus_config::Scene>) -> Result<(), ConfigError> {
        self.change(|s| s.scenes = nexus_config::Scene::tidy(scenes))
    }

    /// How the PC is now, to make a scene of it.
    pub async fn scene_now(&self) -> Result<nexus_config::Scene, ActionError> {
        self.runner.scene_now().await
    }

    /// `only`: one step of the last scene, again.
    pub async fn start_scene(&self, id: &str, only: Option<usize>) -> Result<(), ActionError> {
        self.runner.scene(id, only).await
    }

    /// The PC as it was before the last scene.
    pub async fn scene_back(&self) -> Result<(), ActionError> {
        self.runner.scene_back().await
    }

    /// The last scene started and how it's going.
    pub fn scene_run(&self) -> watch::Receiver<Run> {
        self.runner.scenes.run.subscribe()
    }

    /// The pages the scenes ask the decks for, with how many there have been.
    pub fn scene_page(&self) -> watch::Receiver<(u64, String)> {
        self.runner.scenes.page.subscribe()
    }

    /// The icons next to the clock that are always visible.
    pub fn set_icons(&self, icons: Vec<String>) -> Result<(), ConfigError> {
        self.change(|s| s.bar.icons = icons)
    }

    /// A slider on the deck: Windows volume or Home Assistant entity. `sure`: confirmed. `false` if
    /// a confirmation was needed and wasn't there.
    pub fn set_level(&self, id: &str, level: u8, sure: bool) -> bool {
        if let Some(monitor) = id.strip_prefix(LIGHT) {
            self.screens.lights.set(monitor, level);
            return true;
        }
        match id.strip_prefix(HOME) {
            // The phone only adjusts what is on the pages.
            Some(entity)
                if self
                    .links
                    .subscribe()
                    .borrow()
                    .entities
                    .contains_key(entity) =>
            {
                if self.links.home_risky(entity) && !sure {
                    return false;
                }
                self.links.home_level(entity, level);
            }
            Some(_) => {}
            None => self.audio.set(id, level),
        }
        true
    }

    /// A tap on the slider.
    pub async fn toggle(&self, id: &str) -> Result<(), ActionError> {
        // A monitor has nothing to mute.
        if id.starts_with(LIGHT) {
            return Ok(());
        }
        let Some(entity) = id.strip_prefix(HOME) else {
            self.audio.toggle_mute(id);
            return Ok(());
        };
        let known = self
            .links
            .subscribe()
            .borrow()
            .entities
            .contains_key(entity);
        if !known || self.links.home_risky(entity) {
            return Err(ActionError::Unsupported);
        }
        self.links
            .home_press(entity, None, None)
            .await
            .map_err(runner::link)
    }

    /// Reads the configuration again.
    pub fn config(&self) -> Result<Config, ConfigError> {
        // Together with a save, the one just replaced would be applied.
        let _one = self.lock();
        let config = Config::load(&self.config_path)?;
        self.follow(&config);
        Ok(config)
    }

    pub fn settings(&self) -> watch::Receiver<Settings> {
        self.settings.subscribe()
    }

    pub fn assign(&self, fader: usize, target: &str) -> Result<(), ConfigError> {
        self.change(|s| {
            if let Some(slot) = s.faders.get_mut(fader) {
                *slot = target.trim().to_owned();
            }
        })
    }

    /// What each one moves stays with its number.
    pub fn flip_faders(&self, flipped: bool) -> Result<(), ConfigError> {
        self.change(|s| s.faders_flipped = flipped)?;
        self.faders.flip(flipped);
        Ok(())
    }

    pub fn set_count(&self, count: usize) -> Result<(), ConfigError> {
        let count = count.clamp(1, FADERS_MAX);
        self.change(|s| s.resize(count))?;
        self.faders.set_count(count);
        Ok(())
    }

    fn change(&self, edit: impl FnOnce(&mut Settings)) -> Result<(), ConfigError> {
        self.try_change(|s| {
            edit(s);
            Ok(())
        })
    }

    fn try_change(
        &self,
        edit: impl FnOnce(&mut Settings) -> Result<(), ConfigError>,
    ) -> Result<(), ConfigError> {
        let _one = self.lock();
        let mut settings = self.settings.borrow().clone();
        edit(&mut settings)?;
        settings.save(&self.settings_path)?;
        self.settings.send_replace(settings);
        let config = Config::load(&self.config_path)?;
        self.follow(&config);
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn now(&self) -> watch::Receiver<Now> {
        self.now.subscribe()
    }

    pub fn alts(&self) -> watch::Receiver<BTreeSet<String>> {
        self.alts.subscribe()
    }

    /// A tap (`hold`: long) on the button. `sure`: it's the second tap of a confirmation.
    pub async fn press(
        &self,
        id: &str,
        button: &Button,
        hold: bool,
        sure: bool,
    ) -> Result<Pressed, ActionError> {
        let other = |key: &str| button.extra.get(key).and_then(Button::step);
        let mut alt = None;
        let chosen = if hold {
            match (other("holdAction"), button.app()) {
                (Some(action), _) => action,
                (None, Some(app)) => {
                    if !self.apps.is_fake() {
                        runner::blocking(move || nexus_apps::close(&app)).await?;
                    }
                    return Ok(Pressed::Done);
                }
                _ => return Err(ActionError::Empty),
            }
        } else {
            match button.element_type.as_str() {
                "button" => {}
                "audio_output" => {
                    self.audio.next_output();
                    return Ok(Pressed::Done);
                }
                // A group in use is in charge: the widget's folder only counts without one.
                "wallpaper" if self.wallpaper_set() => {
                    self.screens.next_wallpaper();
                    return Ok(Pressed::Done);
                }
                "wallpaper" => {
                    let folder = button.text("widgetData").ok_or(ActionError::Empty)?;
                    self.extras.next_wallpaper(folder);
                    return Ok(Pressed::Done);
                }
                _ => return Err(ActionError::Unsupported),
            }
            alt = button
                .text("altId")
                .filter(|_| other("altAction").is_some());
            let second = alt.is_some_and(|id| self.alts.borrow().contains(id));
            other("altAction")
                .filter(|_| second)
                .unwrap_or_else(|| button.clone())
        };
        // An app already running is brought to the front instead of being started again.
        if !hold
            && button.action_type != "change_page"
            && let Some(app) = button.app()
            && !self.apps.is_fake()
            && runner::blocking(move || nexus_apps::focus(&app)).await?
        {
            return Ok(Pressed::Done);
        }
        let action = nexus_actions::plan(&chosen)?;
        if action == Action::CloseGame && self.apps.subscribe().borrow().games.is_empty() {
            return Err(ActionError::NoGame);
        }
        let risky = action
            .homes()
            .into_iter()
            .any(|(entity, service, data)| self.links.home_guarded(entity, service, data));
        let asked = chosen.extra.get("confirm") == Some(&Value::Bool(true));
        // Without Bluetooth the mouse may be lost, without Wi-Fi the phone: turning them on is
        // fine.
        let wireless = [
            (Action::ToggleWifi, Radio::Wifi),
            (Action::ToggleBluetooth, Radio::Bluetooth),
        ];
        let mut wireless = wireless
            .into_iter()
            .filter(|(a, _)| action.has(a))
            .peekable();
        let cuts = !sure && wireless.peek().is_some() && {
            let now = self.runner.radios().await?;
            wireless.any(|(_, radio)| now.get(radio) == Some(true))
        };
        if (action.needs_confirm() || risky || asked || cuts) && !sure {
            return Ok(Pressed::Confirm);
        }
        let turn = || {
            if let Some(id) = alt {
                self.alts.send_modify(|on| {
                    if !on.remove(id) {
                        on.insert(id.to_owned());
                    }
                });
            }
        };
        turn();
        let done = self.act(id, action).await;
        if done.is_err() {
            // Nothing happened: the next tap is still for the same action.
            turn();
        }
        done
    }

    async fn act(&self, id: &str, action: Action) -> Result<Pressed, ActionError> {
        match action {
            Action::Page(page) => return Ok(Pressed::Page(page)),
            Action::SpotifyList => return Ok(Pressed::SpotifyList),
            Action::SpotifyLike => {
                let (title, liked) = self.links.spotify_like(None).await.map_err(runner::link)?;
                let said = match liked {
                    true => tr!("Added to your favorites: {title}", title = title),
                    false => tr!("Removed from your favorites: {title}", title = title),
                };
                return Ok(Pressed::Said(said));
            }
            Action::ScreenText | Action::ScreenColor => {
                let said = self.runner.taken(action == Action::ScreenColor).await?;
                return Ok(said.map_or(Pressed::Done, Pressed::Said));
            }
            Action::KeepAwake => {
                return (self.runner.awake)().map(|on| {
                    Pressed::Said(match on {
                        true => tr!("The PC stays awake").into(),
                        false => tr!("The PC can sleep again").into(),
                    })
                });
            }
            _ => {}
        }
        self.runner.run(id, action).await.map(|()| Pressed::Done)
    }

    /// Follows games and apps: profile macros, automatic page, cover. Never ends.
    pub async fn automate(&self) {
        let mut apps = self.apps.subscribe();
        let mut rules = self.rules.subscribe();
        let mut library = apps.borrow().library.clone();
        let mut playing: BTreeMap<Exe, (Playing, Option<Button>)> = BTreeMap::new();
        let mut covers: HashMap<Exe, Option<String>> = HashMap::new();
        let mut gaming = false;
        loop {
            let state = apps.borrow_and_update().clone();
            if !Arc::ptr_eq(&library, &state.library) {
                library = state.library.clone();
                // New games join the Games audio category.
                if let Err(e) = self.config() {
                    tracing::error!("{e}");
                }
            }
            let now_rules = rules.borrow_and_update().clone();
            for game in &state.games {
                if playing.contains_key(&game.exe) {
                    continue;
                }
                let profile = now_rules.profile(&game.exe);
                tracing::info!("game started: {} (profile {})", game.title, profile.name);
                if game.fresh {
                    self.macro_of(&game.exe, rules::chain(&profile.on_start));
                }
                // On closing, the profile from when it started counts.
                let end = rules::chain(&profile.on_end);
                playing.insert(game.exe.clone(), (game.clone(), end));
            }
            playing.retain(|exe, (game, end)| {
                let open = state.games.iter().any(|g| g.exe == *exe);
                if !open {
                    tracing::info!("game closed: {}", game.title);
                    self.macro_of(exe, end.take());
                }
                open
            });
            if std::mem::replace(&mut gaming, !state.games.is_empty()) == state.games.is_empty() {
                self.screens.game(gaming);
            }
            let game = match state.games.last() {
                None => None,
                Some(game) => {
                    let cover = match covers.get(&game.exe) {
                        Some(known)
                            if known
                                .as_ref()
                                .is_none_or(|id| self.extras.image(id).is_some()) =>
                        {
                            known.clone()
                        }
                        _ => {
                            let (extras, file) = (self.extras.clone(), game.cover.clone());
                            let made = runner::blocking(move || extras.cover(&file?))
                                .await
                                .ok()
                                .flatten();
                            covers.insert(game.exe.clone(), made.clone());
                            made
                        }
                    };
                    Some(Game {
                        title: game.title.clone(),
                        profile: now_rules.profile(&game.exe).name.clone(),
                        cover,
                        started: game.started,
                    })
                }
            };
            let now = Now {
                game,
                page: now_rules.page(&state),
                running: state.running,
            };
            self.now.send_if_modified(|old| {
                let changed = *old != now;
                if changed {
                    *old = now;
                }
                changed
            });
            tokio::select! {
                changed = apps.changed() => if changed.is_err() { return },
                changed = rules.changed() => if changed.is_err() { return },
            }
        }
    }

    fn macro_of(&self, exe: &str, steps: Option<Button>) {
        let Some(steps) = steps else { return };
        let (runner, id) = (self.runner.clone(), format!("game {exe}"));
        tokio::spawn(async move {
            let done = match nexus_actions::plan(&steps) {
                Ok(action) => runner.run(&id, action).await,
                Err(e) => Err(e),
            };
            if let Err(e) = done {
                tracing::warn!("{id}: {e}");
            }
        });
    }

    fn follow(&self, config: &Config) {
        let rules = Rules::read(config);
        let catalog = rules::catalog(&self.config_path.with_file_name("apps.json"));
        let needs_apps = rules.needs(config, &catalog);
        let library = self.apps.subscribe().borrow().library.clone();
        let games = needs_apps
            .games
            .keys()
            .chain(library.keys())
            .cloned()
            .collect();
        self.apps.configure(needs_apps);
        self.rules.send_if_modified(|old| {
            let changed = **old != rules;
            if changed {
                *old = Arc::new(rules);
            }
            changed
        });
        let aliases: HashMap<String, String> = config
            .extra
            .get("audio_aliases")
            .and_then(|v| v.as_object())
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect();
        self.extras.configure(needs(config));
        self.links
            .configure(link_needs(config, &self.settings.borrow()));
        let settings = self.settings.borrow();
        let targets = targets(config, &settings, &games);
        let habits = habits(&settings.sound, &targets, self.folder("volumes.json"));
        drop(settings);
        self.audio.configure(targets, aliases, habits);
    }
}

/// What the volumes do by themselves. A voice never lowers itself.
fn habits(sound: &Volumes, targets: &Targets, file: PathBuf) -> Habits {
    let apps = |id: &String| match targets.get(id) {
        Some(Target::Apps(apps)) => apps.clone(),
        _ => Vec::new(),
    };
    let voices = apps(&sound.voices);
    let mut quiet: Vec<String> = sound.quiet.iter().flat_map(apps).collect();
    quiet.retain(|app| !voices.contains(app));
    Habits {
        file,
        remember: sound.remember,
        hush: (sound.hush && !voices.is_empty()).then_some(Hush {
            voices,
            quiet,
            to: sound.to.min(100),
        }),
    }
}

/// The audio category of games.
const GAMES: &str = "games";

/// The wallpaper folders, in the order they appear on the pages.
pub fn wallpaper_folders(config: &Config) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut look = |button: &Button| {
        if button.element_type == "wallpaper"
            && let Some(folder) = button.text("widgetData")
            && !found.iter().any(|f| f == folder)
        {
            found.push(folder.to_owned());
        }
    };
    for (_, page) in config.pages().unwrap_or_default() {
        for button in page.buttons.iter().flatten() {
            look(button);
            button
                .folder()
                .iter()
                .flat_map(|f| f.buttons.iter().flatten())
                .for_each(&mut look);
        }
    }
    found
}

/// Is there a button with one of these Windows actions?
fn uses(config: &Config, actions: &[&str]) -> bool {
    let is_one = |b: &Button| actions.contains(&b.action_value.trim());
    let pages = config.pages().unwrap_or_default();
    pages
        .iter()
        .flat_map(|(_, p)| p.buttons.iter().flatten())
        .any(|b| {
            is_one(b)
                || b.folder()
                    .is_some_and(|f| f.buttons.iter().flatten().any(is_one))
        })
}

/// Entities, cities, printers and OBS inputs that appear somewhere.
fn link_needs(config: &Config, settings: &Settings) -> nexus_links::Needs {
    let mut found = nexus_links::Needs::default();
    let slider = |target: &str| target.strip_prefix(HOME).map(str::to_owned);
    found
        .entities
        .extend(settings.faders.iter().filter_map(|f| slider(f)));
    let bar = &settings.bar;
    // The city of Nexus, for everything that has none of its own.
    let mut common =
        (bar.on && bar.has("weather")) || settings.widgets.iter().any(|w| w.kind == "weather");
    found.lyrics = (bar.on && bar.words && bar.has("media"))
        || settings.widgets.iter().any(|w| w.kind == "lyrics");
    let mut bars: Vec<&Value> = config.extra.get("top_bar").into_iter().collect();
    let pages = config.pages().unwrap_or_default();
    for (_, page) in &pages {
        bars.extend(page.extra.get("top_bar"));
        rules::each_button(page, &mut |b| {
            let data = b.text("widgetData").unwrap_or_default();
            match b.element_type.as_str() {
                "weather" if data.trim().is_empty() => common = true,
                "weather" => found.cities.extend([data.trim().to_owned()]),
                "printer" if !data.trim().is_empty() => {
                    found.printers.extend([data.trim().to_owned()])
                }
                "lyrics" => found.lyrics = true,
                "category_volume" => found.entities.extend(slider(data)),
                _ => {}
            }
            let steps = b
                .extra
                .get("steps")
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            let others = ["holdAction", "altAction"]
                .iter()
                .filter_map(|k| b.extra.get(*k));
            let others = others.chain(steps).filter_map(Button::step);
            for action in others.chain([b.clone()]) {
                let action = nexus_actions::plan(&action);
                // Also inside macros: a gate must be known to be a gate.
                for (entity, _, data) in action.iter().flat_map(Action::homes) {
                    found.entities.extend([entity.to_owned()]);
                    found.entities.extend(nexus_links::named(data));
                }
                match action {
                    Ok(Action::SpotifyLike) => found.likes = true,
                    Ok(Action::Obs(command)) => {
                        let input = command
                            .strip_prefix("ToggleInputMute:")
                            .map(|i| i.trim().to_owned());
                        found.obs_inputs.extend(input);
                    }
                    _ => {}
                }
            }
        });
    }
    let items = bars.iter().filter_map(|b| b["items"].as_array()).flatten();
    for item in items.filter(|i| i["type"] == "weather") {
        match item["city"].as_str().map(str::trim).unwrap_or_default() {
            "" => common = true,
            city => found.cities.extend([city.to_owned()]),
        }
    }
    if common && !bar.city.is_empty() {
        found.cities.insert(bar.city.clone());
    }
    found
}

fn needs(config: &Config) -> Needs {
    let razer = config
        .extra
        .get("features")
        .and_then(|f| f.get("razer"))
        .and_then(|v| v.as_bool());
    Needs {
        wallpapers: wallpaper_folders(config),
        razer: razer.unwrap_or(true),
        bin: uses(config, &["empty_recycle_bin"]),
        radios: uses(config, &["toggle_wifi", "toggle_bluetooth"]),
        sensors: shown_sensors(config),
    }
}

/// The sensors shown by the widgets and the top bar.
fn shown_sensors(config: &Config) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut bars: Vec<&Value> = config.extra.get("top_bar").into_iter().collect();
    let pages = config.pages().unwrap_or_default();
    for (_, page) in &pages {
        bars.extend(page.extra.get("top_bar"));
        rules::each_button(page, &mut |b| {
            let id = b.text("widgetData").unwrap_or_default();
            if b.element_type == "sys_stat" && (id == sensors::CPU || id.starts_with('/')) {
                found.insert(id.to_owned());
            }
        });
    }
    let mut items = bars.iter().filter_map(|b| b["items"].as_array()).flatten();
    if items.any(|i| i["type"] == sensors::CPU) {
        found.insert(sensors::CPU.to_owned());
    }
    found
}

/// Master, microphone, the categories with each of their apps, and the executables put directly on
/// a fader.
fn targets(config: &Config, settings: &Settings, games: &BTreeSet<Exe>) -> Targets {
    let mut targets = Targets::new();
    for fader in &settings.faders {
        let apps: Vec<String> = fader
            .split(',')
            .map(|a| a.trim().trim_matches('"').to_lowercase())
            .filter(|a| a.ends_with(".exe"))
            .collect();
        if !apps.is_empty() {
            targets.insert(fader.clone(), Target::Apps(apps));
        }
    }
    for (id, category) in &config.audio_categories {
        targets.insert(id.clone(), Target::Apps(category.executables()));
    }
    // The games found automatically, unless another category already has them.
    let taken: BTreeSet<String> = targets
        .values()
        .flat_map(|t| match t {
            Target::Apps(apps) => apps.clone(),
            _ => Vec::new(),
        })
        .collect();
    if let Some(Target::Apps(apps)) = targets.get_mut(GAMES) {
        apps.extend(games.iter().filter(|g| !taken.contains(*g)).cloned());
    }
    let members: BTreeSet<String> = config
        .audio_categories
        .keys()
        .filter(|id| *id != MASTER && *id != MIC)
        .filter_map(|id| match targets.get(id) {
            Some(Target::Apps(apps)) => Some(apps.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    targets.extend(
        members
            .into_iter()
            .map(|exe| (format!("{APP}{exe}"), Target::Apps(vec![exe]))),
    );
    targets.insert(MASTER.into(), Target::Master);
    targets.insert(MIC.into(), Target::Mic);
    targets
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_fader_finds_its_channel() {
        let config = Config::parse(
            r#"{"audio_categories":{"master":{"targets":""},"music":{"targets":"Spotify.exe, tidal.exe"},"games":{"targets":"doom.exe"}}}"#,
        )
        .unwrap();
        let faders = vec![
            "master".into(),
            "music".into(),
            "vlc.exe, mpv.exe".into(),
            String::new(),
        ];
        let found = targets(
            &config,
            &Settings {
                faders,
                ..Settings::load(std::path::Path::new("there is no such file"), &config).unwrap()
            },
            &["cs2.exe".to_owned(), "tidal.exe".to_owned()].into(),
        );
        let apps = |list: &[&str]| Target::Apps(list.iter().map(|s| (*s).to_owned()).collect());
        assert_eq!(
            found["master"],
            Target::Master,
            "not the Python app's empty category"
        );
        assert_eq!(found["music"], apps(&["spotify.exe", "tidal.exe"]));
        let sound = Volumes {
            hush: true,
            voices: "app:tidal.exe".into(),
            quiet: vec!["music".into(), "gone".into(), "master".into()],
            ..Volumes::default()
        };
        let hush = habits(&sound, &found, PathBuf::new()).hush.unwrap();
        assert_eq!(hush.quiet, ["spotify.exe"], "a voice never lowers itself");
        assert_eq!(found["vlc.exe, mpv.exe"], apps(&["vlc.exe", "mpv.exe"]));
        assert_eq!(found["app:tidal.exe"], apps(&["tidal.exe"]));
        assert!(
            found.contains_key("app:cs2.exe"),
            "a game found automatically"
        );
        assert!(!found.contains_key("app:vlc.exe"), "not in a group");
        assert_eq!(found["mic"], Target::Mic);
        assert_eq!(found["games"], apps(&["doom.exe", "cs2.exe"]));
        assert_eq!(found.len(), 9, "five channels and four single apps");
    }

    #[test]
    fn only_what_is_on_the_pages_is_followed() {
        let text = r#"{"top_bar": {"items": [{"type": "weather", "city": "Roma"}]},
            "pages": {"Home": {"rows": 1, "cols": 1, "buttons": [
                {"elementType": "category_volume", "widgetData": "ha:light.sala"},
                {"elementType": "weather", "widgetData": "Milano"},
                {"elementType": "printer", "widgetData": " 192.168.1.30 "}, {"elementType": "printer"},
                {"elementType": "button", "actionType": "home_assistant", "actionValue": "script.a",
                 "holdAction": {"type": "home_assistant", "value": "lock.porta"}},
                {"elementType": "folder", "folder": {"rows": 1, "cols": 1, "buttons": [
                    {"elementType": "button", "actionType": "obs", "actionValue": "ToggleInputMute:Mic/Aux"}]}}]}}}"#;
        let config = Config::parse(text).unwrap();
        let mut settings: Settings =
            serde_json::from_str(r#"{"faders": ["master", "ha:light.studio"]}"#).unwrap();
        settings.resize(2);
        settings.bar.on = true;
        settings.bar.city = "Torino".into();
        settings.bar.end.push("weather".into());
        let needs = link_needs(&config, &settings);
        let all = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(" ");
        assert_eq!(
            all(&needs.entities),
            "light.sala light.studio lock.porta script.a"
        );
        assert_eq!(all(&needs.cities), "Milano Roma Torino");
        assert_eq!(all(&needs.printers), "192.168.1.30");
        assert_eq!(all(&needs.obs_inputs), "Mic/Aux");

        // The words are asked for only by who shows them.
        assert!(!needs.lyrics);
        settings.bar.center = vec!["media".into()];
        settings.bar.words = true;
        assert!(link_needs(&config, &settings).lyrics);
        settings.bar.on = false;
        assert!(!link_needs(&config, &settings).lyrics);

        // Without the bar its city is still the one of the widgets.
        assert!(!link_needs(&config, &settings).cities.contains("Torino"));
        settings.widgets = vec![nexus_config::Widget {
            kind: "weather".into(),
            ..Default::default()
        }];
        assert!(link_needs(&config, &settings).cities.contains("Torino"));
    }
}
