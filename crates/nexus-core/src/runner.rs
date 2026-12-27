//! Runs the actions. Macros run on their own and can be canceled.

use crate::scenes::Scenes;
use nexus_actions::{Action, ActionError, Step};
use nexus_apps::{Apps, CloseError};
use nexus_audio::{Audio, MASTER, MIC};
use nexus_extras::{Extras, MediaCommand, Radio, Radios, radios};
use nexus_links::{LinkError, Links};
use nexus_screens::Screens;
use nexus_text::tr;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::task::{AbortHandle, spawn_blocking};

/// The time a game has to save before being terminated.
const GRACE: Duration = Duration::from_secs(5);
/// The time for a mute just asked for to show up in the audio state.
const SETTLE: Duration = Duration::from_millis(60);

#[derive(Clone)]
pub struct Runner {
    pub(crate) audio: Audio,
    pub(crate) extras: Extras,
    pub(crate) apps: Apps,
    pub(crate) links: Links,
    pub(crate) screens: Screens,
    /// Switches to a wallpaper group and remembers it.
    pub(crate) use_set: UseSet,
    /// Keeps the PC awake, or lets it sleep; it says which one.
    pub(crate) awake: Awake,
    pub(crate) scenes: Scenes,
    pub(crate) chains: Arc<Mutex<HashMap<String, AbortHandle>>>,
}

type Awake = Arc<dyn Fn() -> Result<bool, ActionError> + Send + Sync>;
type UseSet = Arc<dyn Fn(&str) -> Result<(), ActionError> + Send + Sync>;

impl Runner {
    /// `id`: who launches it. Launching the same macro again cancels the one in progress.
    pub async fn run(&self, id: &str, action: Action) -> Result<(), ActionError> {
        let Action::Chain(steps) = action else {
            return self.one(action).await;
        };
        let runner = self.clone();
        let task = {
            let mut chains = self.chains.lock().unwrap_or_else(PoisonError::into_inner);
            chains.retain(|_, c| !c.is_finished());
            let old = chains.remove(id);
            if let Some(old) = &old {
                old.abort();
            }
            let task = tokio::spawn(async move {
                if let Some(old) = old {
                    // First the other one puts the microphone back, then this one looks at how it
                    // is.
                    while !old.is_finished() {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    tokio::time::sleep(SETTLE).await;
                }
                runner.chain(steps).await
            });
            chains.insert(id.to_owned(), task.abort_handle());
            task
        };
        match task.await {
            Ok(done) => done,
            // Canceled: whoever did it already knows.
            Err(e) if e.is_cancelled() => Ok(()),
            Err(e) => Err(ActionError::Failed(e.to_string())),
        }
    }

    async fn chain(&self, steps: Vec<Step>) -> Result<(), ActionError> {
        let mic = |s: &Step| matches!(s.action, Ok(Action::ToggleMicMute | Action::MuteMic(_)));
        // If the macro is canceled halfway, the microphone goes back to how it was.
        let mut restore = steps.iter().any(mic).then(|| Restore {
            audio: &self.audio,
            muted: self.mic_muted(),
        });
        let mut first = Ok(());
        for step in steps {
            let done = match step.action {
                Ok(action) => self.one(action).await,
                Err(e) => Err(e),
            };
            if let Err(e) = &done {
                tracing::warn!("macro step: {e}");
            }
            first = first.and(done);
            tokio::time::sleep(step.wait).await;
        }
        if let Some(restore) = &mut restore {
            restore.muted = None;
        }
        first
    }

    fn mic_muted(&self) -> Option<bool> {
        self.audio
            .subscribe()
            .borrow()
            .channels
            .get(MIC)
            .map(|c| c.muted)
    }

    async fn one(&self, action: Action) -> Result<(), ActionError> {
        match action {
            Action::ToggleMasterMute => self.audio.toggle_mute(MASTER),
            Action::ToggleMicMute => self.audio.toggle_mute(MIC),
            Action::MuteMic(muted) => self.audio.mute(MIC, muted),
            Action::NextOutput => self.audio.next_output(),
            Action::MediaToggle => self.extras.media(MediaCommand::Toggle),
            Action::MediaNext => self.extras.media(MediaCommand::Next),
            Action::MediaPrevious => self.extras.media(MediaCommand::Previous),
            Action::CloseGame => return self.close_game().await,
            Action::Home {
                entity,
                service,
                data,
            } => {
                return self
                    .links
                    .home_press(&entity, service.as_deref(), data)
                    .await
                    .map_err(link);
            }
            Action::Obs(command) => return self.links.obs(&command).await.map_err(link),
            Action::SpotifyLike => {
                // In a macro the track is only added.
                return self
                    .links
                    .spotify_like(Some(true))
                    .await
                    .map(drop)
                    .map_err(link);
            }
            Action::SpotifyPlay(uri) => {
                return self.links.spotify_play(&uri, None).await.map_err(link);
            }
            Action::NextWallpaper => self.screens.next_wallpaper(),
            Action::KeepAwake => return (self.awake)().map(drop),
            Action::ScreenText | Action::ScreenColor => {
                return self.taken(action == Action::ScreenColor).await.map(drop);
            }
            Action::Scene(id) => return self.scene(&id, None).await,
            Action::Wallpapers(set) => return (self.use_set)(&set),
            Action::PhoneScreen(on) => return self.links.phone_screen(on).await.map_err(link),
            Action::ToggleWifi => return self.radio(Radio::Wifi).await,
            Action::ToggleBluetooth => return self.radio(Radio::Bluetooth).await,
            // In tests nobody's PC is turned off.
            action if self.apps.is_fake() && action.needs_confirm() => {
                return Err(ActionError::Failed("prova".into()));
            }
            action => {
                let bin = action == Action::EmptyBin;
                blocking(move || nexus_actions::run(&action)).await??;
                if bin {
                    self.extras.refresh();
                }
            }
        }
        Ok(())
    }

    /// The user takes the text of a piece of the screen, or a color: what to tell them.
    pub(crate) async fn taken(&self, color: bool) -> Result<Option<String>, ActionError> {
        if self.apps.is_fake() {
            return Err(ActionError::Failed("prova".into()));
        }
        blocking(move || nexus_bar::taken(color))
            .await?
            .map_err(ActionError::Link)
    }

    /// In tests the fake state counts.
    pub(crate) async fn radios(&self) -> Result<Radios, ActionError> {
        if self.apps.is_fake() {
            return Ok(self.extras.subscribe().borrow().radios);
        }
        blocking(radios::read).await
    }

    async fn radio(&self, radio: Radio) -> Result<(), ActionError> {
        if self.apps.is_fake() {
            return Err(ActionError::Failed("prova".into()));
        }
        let done = blocking(move || radios::set(radio, None)).await?;
        self.extras.refresh_radios();
        done.map_err(ActionError::Failed)
    }

    async fn close_game(&self) -> Result<(), ActionError> {
        let game = self
            .apps
            .subscribe()
            .borrow()
            .games
            .last()
            .cloned()
            .ok_or(ActionError::NoGame)?;
        if self.apps.is_fake() {
            return Err(ActionError::Failed("prova".into()));
        }
        tracing::info!("closing {}", game.exe);
        let closed =
            blocking(move || nexus_apps::close_game(&game.exe, game.folder.as_deref(), GRACE))
                .await?;
        let failed = |text: &str| ActionError::Failed(text.into());
        closed.map_err(|e| match e {
            CloseError::NotRunning => ActionError::NoGame,
            CloseError::NeedsAdmin => failed(tr!("the game is running as administrator")),
            CloseError::StillOpen => failed(tr!("the game won't close")),
        })
    }
}

pub fn link(e: LinkError) -> ActionError {
    ActionError::Link(e.0)
}

pub async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ActionError> {
    spawn_blocking(run)
        .await
        .map_err(|e| ActionError::Failed(e.to_string()))
}

struct Restore<'a> {
    audio: &'a Audio,
    /// `None`: nothing to put back.
    muted: Option<bool>,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        if let Some(muted) = self.muted {
            self.audio.mute(MIC, muted);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use nexus_audio::Target;

    #[tokio::test]
    async fn a_canceled_macro_restores_the_microphone() {
        let audio = Audio::fake();
        audio.configure(
            [(MIC.to_owned(), Target::Mic)].into(),
            HashMap::new(),
            Default::default(),
        );
        let runner = Runner {
            audio: audio.clone(),
            extras: Extras::fake(Default::default()),
            apps: Apps::fake(Default::default()),
            links: Links::fake(Default::default()),
            screens: Screens::fake(Default::default()),
            use_set: Arc::new(|_| Ok(())),
            awake: Arc::new(|| Ok(true)),
            scenes: Scenes::new(Arc::new(tokio::sync::watch::Sender::new(
                nexus_config::Settings::load(
                    std::path::Path::new("none"),
                    &serde_json::from_str("{}").unwrap(),
                )
                .unwrap(),
            ))),
            chains: Arc::default(),
        };
        let mut state = audio.subscribe();
        let mut muted = async |wanted: bool| {
            let reached =
                state.wait_for(|s| s.channels.get(MIC).is_some_and(|c| c.muted == wanted));
            tokio::time::timeout(Duration::from_secs(5), reached)
                .await
                .unwrap()
                .unwrap();
        };
        muted(false).await;
        let step = |action, wait| Step {
            action: Ok(action),
            wait: Duration::from_millis(wait),
        };
        let long = Action::Chain(vec![step(Action::MuteMic(true), 60_000)]);
        let first = tokio::spawn({
            let runner = runner.clone();
            async move { runner.run("tasto", long).await }
        });
        muted(true).await;
        let empty = Action::Chain(vec![step(Action::MediaNext, 0)]);
        runner.run("tasto", empty).await.unwrap();
        muted(false).await;
        assert_eq!(first.await.unwrap(), Ok(()));

        // Launched again while running, then canceled: the microphone goes back to how it was at
        // the start.
        for _ in 0..2 {
            let long = Action::Chain(vec![step(Action::MuteMic(true), 60_000)]);
            let runner = runner.clone();
            tokio::spawn(async move { runner.run("tasto", long).await });
            tokio::time::sleep(SETTLE * 3).await;
        }
        muted(true).await;
        let empty = Action::Chain(vec![step(Action::MediaNext, 0)]);
        runner.run("tasto", empty).await.unwrap();
        muted(false).await;

        let whole = Action::Chain(vec![step(Action::MuteMic(true), 0)]);
        runner.run("tasto", whole).await.unwrap();
        muted(true).await;
    }
}
