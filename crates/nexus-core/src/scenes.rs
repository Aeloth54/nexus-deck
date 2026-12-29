//! Scenes: how the PC is now, putting it as a scene wants, and back as it was before.

use crate::runner::{Runner, blocking};
use nexus_actions::ActionError;
use nexus_audio::{APP, MASTER, MIC};
use nexus_bar::scene::{self as windows, Screen, Went};
use nexus_config::{Scene, Settings, Shape, Sound, Spot};
use nexus_text::tr;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::timeout;

/// Another output takes a moment to be in use: the volumes are for that one.
const SWITCH: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Waiting,
    Opening,
    Done,
    /// The app never showed a window.
    Missing,
    /// The window doesn't let itself be moved.
    Stuck,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// `window`, `audio`, `lights`, `walls`, `page` or `home`.
    pub kind: &'static str,
    pub name: String,
    pub path: String,
    pub stage: Stage,
}

/// The last scene started.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Run {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub steps: Vec<Step>,
    pub busy: bool,
    /// Everything can go back to how it was before.
    pub back: bool,
}

struct Before {
    windows: Vec<(i64, Spot)>,
    /// The Studio, if it was open.
    own: Vec<i64>,
    scene: Scene,
}

#[derive(Clone)]
pub(crate) struct Scenes {
    pub settings: Arc<watch::Sender<Settings>>,
    pub run: Arc<watch::Sender<Run>>,
    /// A page for the decks to go to, and how many there have been.
    pub page: Arc<watch::Sender<(u64, String)>>,
    /// Grows with each scene: the one before stops.
    turn: Arc<AtomicU64>,
    before: Arc<Mutex<Option<Arc<Before>>>>,
}

impl Scenes {
    pub fn new(settings: Arc<watch::Sender<Settings>>) -> Self {
        Self {
            settings,
            run: Arc::default(),
            page: Arc::default(),
            turn: Arc::default(),
            before: Arc::default(),
        }
    }
}

impl Runner {
    fn screens_now(&self) -> Vec<Screen> {
        let mut all = self.screens.state().monitors;
        all.sort_by_key(|m| !m.primary);
        let middle =
            |m: &nexus_screens::Monitor| (m.area.x + m.area.w / 2, m.area.y + m.area.h / 2);
        all.iter().map(|m| (m.id.clone(), middle(m))).collect()
    }

    async fn windows_now(&self) -> Result<(Vec<(i64, Spot)>, Option<usize>), ActionError> {
        if self.apps.is_fake() {
            return Ok((Vec::new(), None));
        }
        let monitors = self.screens.state().monitors;
        blocking(move || {
            windows::look(|(x, y)| {
                let its = monitors.iter().find(|m| m.area.contains(x, y));
                its.or(monitors.first()).map(|m| m.id.clone())
            })
        })
        .await
    }

    /// How the PC is now, as a scene still without a name.
    pub(crate) async fn scene_now(&self) -> Result<Scene, ActionError> {
        Ok(self.look_now().await?.scene)
    }

    async fn look_now(&self) -> Result<Before, ActionError> {
        let (windows, desk) = self.windows_now().await?;
        let mut lights = self.screens.lights.subscribe();
        if lights.borrow().is_empty() && !self.apps.is_fake() {
            // Nobody has asked them yet. Some monitors never answer.
            self.screens.lights.look();
            let _ = timeout(Duration::from_secs(2), lights.wait_for(|l| !l.is_empty())).await;
        }
        let lights = lights.borrow().clone();
        let sound = self.audio.subscribe().borrow().clone();
        let levels = sound.channels.iter().filter(|(id, _)| *id != MIC);
        let levels = levels.filter(|(id, c)| c.active || *id == MASTER);
        let audio = Sound {
            output: sound.output_id.clone().zip(sound.output.clone()),
            levels: levels
                .filter_map(|(id, c)| Some((id.clone(), c.level?)))
                .collect(),
        };
        let scene = Scene {
            windows: windows.iter().map(|(_, s)| s.clone()).collect(),
            audio: Some(audio),
            lights: (!lights.is_empty())
                .then(|| lights.into_iter().map(|(id, l)| (id, l.level)).collect()),
            walls: self.scenes.settings.borrow().screens.active.clone(),
            desk,
            ..Scene::default()
        };
        let fake = self.apps.is_fake();
        let own = if fake { Vec::new() } else { windows::own() };
        Ok(Before {
            windows,
            own,
            scene,
        })
    }

    /// Starts a scene, without waiting for its end. `only`: one step of the last one, again.
    pub(crate) async fn scene(&self, id: &str, only: Option<usize>) -> Result<(), ActionError> {
        let scene = {
            let settings = self.scenes.settings.borrow();
            let found = settings.scenes.iter().find(|s| s.id == id).cloned();
            found.ok_or_else(|| ActionError::Link(tr!("This scene no longer exists").into()))?
        };
        if let Some(at) = only {
            let now = self.scenes.run.borrow().clone();
            let spot = scene.windows.get(at).cloned();
            let same = now.id == id && now.steps.get(at).is_some_and(|s| s.kind == "window");
            let Some(spot) = spot.filter(|_| same && !now.busy) else {
                return Ok(());
            };
            let turn = self.scenes.turn.fetch_add(1, Ordering::SeqCst) + 1;
            self.scenes.run.send_modify(|r| {
                r.steps[at].stage = Stage::Waiting;
                r.busy = true;
            });
            let runner = self.clone();
            tokio::spawn(async move {
                runner.place(vec![spot], at, false, None, turn).await;
                runner.over(turn);
            });
            return Ok(());
        }
        let turn = self.scenes.turn.fetch_add(1, Ordering::SeqCst) + 1;
        let mut before = self.look_now().await?;
        if scene.desks().is_none() {
            // The other desktops stay as they are, also when going back.
            let here = before.scene.desk.take();
            before.windows.retain(|(_, s)| s.desk == here);
            before.windows.iter_mut().for_each(|(_, s)| s.desk = None);
        }
        if self.old(turn) {
            return Ok(());
        }
        *self
            .scenes
            .before
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(before));
        let step = |kind, name: &str, path: &str| Step {
            kind,
            name: name.into(),
            path: path.into(),
            stage: Stage::Waiting,
        };
        let mut steps: Vec<Step> = scene
            .windows
            .iter()
            .map(|w| step("window", &w.name, &w.path))
            .collect();
        for (on, kind) in [
            (scene.audio.is_some(), "audio"),
            (scene.lights.is_some(), "lights"),
            (scene.walls.is_some(), "walls"),
            (scene.page.is_some(), "page"),
            (scene.home.is_some(), "home"),
        ] {
            if on {
                steps.push(step(kind, "", ""));
            }
        }
        self.scenes.run.send_replace(Run {
            id: scene.id.clone(),
            name: scene.name.clone(),
            icon: scene.icon.clone(),
            steps,
            busy: true,
            back: true,
        });
        let runner = self.clone();
        tokio::spawn(async move {
            tokio::join!(
                runner.place(scene.windows.clone(), 0, scene.alone, scene.desk, turn),
                runner.rest(&scene, turn),
            );
            runner.over(turn);
        });
        Ok(())
    }

    /// Everything as it was before the last scene. The apps it opened stay open.
    pub(crate) async fn scene_back(&self) -> Result<(), ActionError> {
        let before = {
            let mut kept = self
                .scenes
                .before
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            kept.take()
        };
        let Some(before) = before else {
            return Ok(());
        };
        let turn = self.scenes.turn.fetch_add(1, Ordering::SeqCst) + 1;
        self.scenes.run.send_replace(Run::default());
        let screens = self.screens_now();
        let old = before.clone();
        let windows = blocking(move || {
            old.own.iter().for_each(|w| windows::show(*w));
            for (window, spot) in old.windows.iter().rev() {
                if let Some(desk) = spot.desk {
                    windows::bring(*window, desk);
                }
                let on = screens.iter().find(|(id, _)| *id == spot.screen);
                windows::put(*window, spot, on.map(|(_, at)| *at));
                if spot.state != Shape::Away {
                    windows::raise(*window);
                }
            }
            if let Some(desk) = old.scene.desk {
                nexus_bar::desks::go(desk);
            }
        });
        let (windows, ()) = tokio::join!(windows, self.rest(&before.scene, turn));
        windows
    }

    fn old(&self, turn: u64) -> bool {
        self.scenes.turn.load(Ordering::SeqCst) != turn
    }

    fn over(&self, turn: u64) {
        if !self.old(turn) {
            self.scenes.run.send_modify(|r| r.busy = false);
        }
    }

    async fn place(
        &self,
        spots: Vec<Spot>,
        from: usize,
        alone: bool,
        last: Option<usize>,
        turn: u64,
    ) {
        if self.apps.is_fake() || (spots.is_empty() && !alone && last.is_none()) {
            return;
        }
        let (scenes, screens) = (self.scenes.clone(), self.screens_now());
        let done = blocking(move || {
            let old = || scenes.turn.load(Ordering::SeqCst) != turn;
            let mut told = |at: usize, went| {
                if old() {
                    return;
                }
                let stage = match went {
                    Went::Opening => Stage::Opening,
                    Went::Placed => Stage::Done,
                    Went::Missing => Stage::Missing,
                    Went::Stuck => Stage::Stuck,
                };
                scenes.run.send_modify(|r| {
                    if let Some(step) = r.steps.get_mut(from + at) {
                        step.stage = stage;
                    }
                });
            };
            windows::arrange(&spots, &screens, alone, last, &mut told, &old);
        });
        if let Err(e) = done.await {
            tracing::warn!("windows of a scene: {e}");
        }
    }

    /// All that isn't a window.
    async fn rest(&self, scene: &Scene, turn: u64) {
        let told = |kind: &str, well: bool| {
            if self.old(turn) {
                return;
            }
            self.scenes.run.send_modify(|r| {
                for step in r.steps.iter_mut().filter(|s| s.kind == kind) {
                    step.stage = if well { Stage::Done } else { Stage::Failed };
                }
            });
        };
        if let Some(audio) = &scene.audio {
            told("audio", self.sound(audio).await);
        }
        if let Some(lights) = &scene.lights {
            for (id, level) in lights {
                self.screens.lights.set(id, *level);
            }
            told("lights", true);
        }
        if let Some(set) = &scene.walls {
            let used = self.scenes.settings.borrow().screens.active.as_ref() == Some(set);
            told("walls", used || (self.use_set)(set).is_ok());
        }
        if let Some(page) = &scene.page {
            self.scenes
                .page
                .send_modify(|(n, to)| (*n, *to) = (*n + 1, page.clone()));
            told("page", true);
        }
        if let Some(entity) = &scene.home {
            // Only what is made to be started at once: never a lock or a gate by itself.
            let good = ["scene.", "script."].iter().any(|d| entity.starts_with(d));
            let done = good && self.links.home_press(entity, None, None).await.is_ok();
            told("home", done);
        }
    }

    async fn sound(&self, sound: &Sound) -> bool {
        let mut well = true;
        if let Some((id, name)) = &sound.output {
            let mut state = self.audio.subscribe();
            let now = state.borrow().clone();
            if now.output_id.as_ref() != Some(id) {
                // Connected to another port, the same device has another id.
                let its = now.outputs.iter().find(|(o, _)| o == id);
                let its = its.or_else(|| now.outputs.iter().find(|(_, n)| n == name));
                well = match its.map(|(o, _)| o.clone()) {
                    Some(id) => {
                        self.audio.use_output(&id);
                        let there = state.wait_for(|s| s.output_id.as_ref() == Some(&id));
                        matches!(timeout(SWITCH, there).await, Ok(Ok(_)))
                    }
                    None => false,
                };
            }
        }
        // On another output the master volume would be wrong.
        let good = |id: &String| well || id != MASTER;
        let mut levels: Vec<_> = sound.levels.iter().filter(|(id, _)| good(id)).collect();
        // A category moves all its apps: each one has its own volume after that.
        levels.sort_by_key(|(id, _)| id.starts_with(APP));
        for (id, level) in levels {
            self.audio.set(id, *level);
        }
        well
    }
}
