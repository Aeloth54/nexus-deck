//! Links to other programs: Home Assistant, calendars, Spotify, OBS, weather, 3D printers and the phone's
//! screen.
//!
//! Every link recovers by itself. Passwords and tokens live in a file encrypted by Windows and
//! never go out to the pages.

mod agenda;
mod boards;
mod chat;
mod commands;
mod controls;
mod follow;
mod home;
mod ics;
mod lyrics;
mod obs;
mod phone;
mod printer;
mod secrets;
mod spotify;
mod weather;

pub use agenda::{Connected, Event, Wanted, local_time};
pub use boards::Board;
pub use chat::{Eyes, Mind, Piece, Ready, Turn, in_path};
pub use commands::Command;
pub use controls::Control;
pub use follow::refresh;
pub use home::{Entity, Listed, named};
pub use lyrics::{Lyrics, Song};
use nexus_text::tr;
pub use obs::Obs;
pub use printer::{Found, Phase, Printer};
pub use secrets::Secret;
pub use spotify::{Card, Kind, Player};
pub use weather::{Day, Hour, Weather};

use secrets::Secrets;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

/// An error already written for the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LinkError(pub String);

pub(crate) fn fail<T>(text: impl Into<String>) -> Result<T, LinkError> {
    Err(LinkError(text.into()))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Link {
    /// Not configured.
    #[default]
    Off,
    Connecting,
    Connected,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub home: Link,
    /// Only the entities used on the pages or by the faders.
    pub entities: BTreeMap<String, Entity>,
    pub obs: Link,
    pub obs_state: Obs,
    pub weather: BTreeMap<String, Weather>,
    /// The appointments of every calendar, in order.
    pub events: Arc<Vec<Event>>,
    /// The connected calendars, by id.
    pub calendars: BTreeMap<String, Link>,
    /// 3D printers, by the address written in the widget.
    pub printers: BTreeMap<String, Printer>,
    /// Name of the connected Spotify account.
    pub spotify: Option<String>,
    /// The words of the track playing now. `None`: still looking, or nobody shows them.
    pub lyrics: Option<Arc<Lyrics>>,
    /// Is the current track among the favorites? `None`: not known.
    pub liked: Option<bool>,
}

/// The services connected from the Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Home,
    Spotify,
    Phone,
    Obs,
}

/// What the configuration uses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Needs {
    pub entities: BTreeSet<String>,
    pub cities: BTreeSet<String>,
    pub printers: BTreeSet<String>,
    /// OBS audio inputs whose mute is shown.
    pub obs_inputs: BTreeSet<String>,
    /// The words of the songs are shown somewhere.
    pub lyrics: bool,
    /// There is a like button.
    pub likes: bool,
}

/// Addresses of the online services: in tests they point to a fake server.
#[derive(Debug, Clone)]
pub struct Services {
    pub spotify_accounts: String,
    pub spotify_api: String,
    pub geocoding: String,
    pub forecast: String,
    pub lyrics: String,
    pub claude: String,
    pub ollama: String,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            spotify_accounts: "https://accounts.spotify.com".into(),
            spotify_api: "https://api.spotify.com/v1".into(),
            geocoding: "https://geocoding-api.open-meteo.com/v1/search".into(),
            forecast: "https://api.open-meteo.com/v1/forecast".into(),
            lyrics: "https://lrclib.net/api/search".into(),
            claude: "https://api.anthropic.com".into(),
            ollama: "http://127.0.0.1:11434".into(),
        }
    }
}

pub(crate) struct Shared {
    secrets: Secrets,
    http: reqwest::Client,
    services: Services,
    state: watch::Sender<State>,
    needs: watch::Sender<Needs>,
    /// The track playing now.
    song: watch::Sender<Option<Song>>,
    /// Grows when an address or a password changes.
    changed: watch::Sender<u64>,
    /// Grows when Home Assistant's dashboards may have changed.
    boards: watch::Sender<u64>,
    /// How the last command to the phone went. `Off`: not tried yet.
    phone: watch::Sender<Link>,
    /// Turn the screen on or off, for the phones with the Nexus app connected now.
    screens: broadcast::Sender<bool>,
}

#[derive(Clone)]
pub struct Links {
    shared: Arc<Shared>,
    levels: Arc<home::Levels>,
    obs: mpsc::Sender<obs::Request>,
    spotify: Arc<spotify::Spotify>,
    fake: bool,
}

impl Links {
    /// Must be called inside the tokio runtime.
    pub fn start(secrets: PathBuf, services: Services) -> Self {
        let (links, inbox) = Self::parts(Some(secrets), services);
        tokio::spawn(home::run(links.shared.clone()));
        tokio::spawn(home::send_levels(
            links.shared.clone(),
            links.levels.clone(),
        ));
        tokio::spawn(obs::run(links.shared.clone(), inbox));
        tokio::spawn(weather::run(links.shared.clone()));
        tokio::spawn(agenda::run(links.shared.clone()));
        tokio::spawn(lyrics::run(links.shared.clone()));
        tokio::spawn(printer::run(links.shared.clone()));
        tokio::spawn(phone::keep_awake(links.shared.clone()));
        links
    }

    /// For tests: no network, whoever tests decides the state.
    pub fn fake(state: State) -> Self {
        let (mut links, _) = Self::parts(None, Services::default());
        links.fake = true;
        links.shared.state.send_replace(state);
        links
    }

    fn parts(secrets: Option<PathBuf>, services: Services) -> (Self, mpsc::Receiver<obs::Request>) {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(4))
            .user_agent("Nexus")
            .build()
            .unwrap_or_default();
        let secrets = Secrets::open(secrets);
        let state = State {
            spotify: secrets
                .get(Secret::SpotifyUser)
                .filter(|_| secrets.has(Secret::SpotifyRefresh)),
            ..State::default()
        };
        let shared = Arc::new(Shared {
            secrets,
            http,
            services,
            state: watch::Sender::new(state),
            needs: Default::default(),
            song: Default::default(),
            changed: Default::default(),
            boards: Default::default(),
            phone: Default::default(),
            screens: broadcast::Sender::new(4),
        });
        let (obs, inbox) = mpsc::channel(16);
        let links = Self {
            spotify: Arc::new(spotify::Spotify::new(shared.clone())),
            shared,
            levels: Arc::default(),
            obs,
            fake: false,
        };
        (links, inbox)
    }

    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.shared.state.subscribe()
    }

    /// Only for tests, together with `fake`.
    pub fn pretend(&self, state: State) {
        self.shared.state.send_replace(state);
    }

    pub fn configure(&self, needs: Needs) {
        self.shared.needs.send_if_modified(|old| {
            let changed = *old != needs;
            if changed {
                *old = needs;
            }
            changed
        });
    }

    /// The track that is playing: its words are looked for only if something shows them.
    pub fn play(&self, song: Option<Song>) {
        self.shared.song.send_if_modified(|old| {
            let different = *old != song;
            if different {
                *old = song;
            }
            different
        });
    }

    pub fn has(&self, secret: Secret) -> bool {
        self.shared.secrets.has(secret)
    }

    /// Only for what isn't secret: addresses and Client ID.
    pub fn public(&self, secret: Secret) -> Option<String> {
        self.shared
            .secrets
            .get(secret)
            .filter(|_| secret.is_public())
    }

    /// An empty value deletes.
    pub fn set(&self, secret: Secret, value: &str) -> Result<(), LinkError> {
        let value = secret.check(value)?;
        if secret == Secret::SpotifyClient && self.public(secret).unwrap_or_default() != value {
            // Another Spotify app: the old sign-in no longer holds.
            self.spotify.disconnect()?;
        }
        if secret == Secret::HomeUrl && self.public(secret).unwrap_or_default() != value {
            // The token must never be sent to an address other than the one it was given for.
            self.shared.secrets.set(Secret::HomeToken, "")?;
        }
        if secret == Secret::PhoneHost && self.public(secret).unwrap_or_default() != value {
            // Another phone: it will be recognized when it connects from there.
            self.shared.secrets.set(Secret::PhoneId, "")?;
        }
        self.shared.secrets.set(secret, &value)?;
        self.shared.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    /// Several values together: if one is no good none is changed.
    pub fn save(&self, values: &BTreeMap<Secret, String>) -> Result<(), LinkError> {
        for (secret, value) in values {
            secret.check(value)?;
        }
        if let Some(url) = values.get(&Secret::HomeUrl).filter(|u| !u.is_empty()) {
            let moved = self.public(Secret::HomeUrl) != Some(Secret::HomeUrl.check(url)?);
            if moved && values.get(&Secret::HomeToken).is_none_or(String::is_empty) {
                return fail(tr!("A new address needs the access token again"));
            }
        }
        // In order: the address before its key.
        for (secret, value) in values {
            self.set(*secret, value)?;
        }
        if values.contains_key(&Secret::PhoneHost) || values.contains_key(&Secret::PhonePassword) {
            self.shared.phone.send_replace(Link::Off);
        }
        Ok(())
    }

    /// Really asks the service whether it responds.
    pub async fn test(&self, service: Service) -> Result<(), LinkError> {
        if self.fake {
            return fail("prova");
        }
        match service {
            Service::Home => {
                home::ping(&self.shared).await?;
                if self.shared.state.borrow().home != Link::Connected {
                    // It responds: no point in waiting for the next attempt.
                    self.shared.changed.send_modify(|n| *n += 1);
                }
                Ok(())
            }
            Service::Spotify => self.spotify.ping().await,
            Service::Phone if self.has_phone_app() => Ok(()),
            Service::Phone => phone::command(&self.shared, "deviceInfo").await,
            Service::Obs => self.test_obs().await,
        }
    }

    async fn test_obs(&self) -> Result<(), LinkError> {
        if !self.has(Secret::ObsHost) {
            return fail(tr!("OBS is not connected"));
        }
        let mut state = self.subscribe();
        if state.borrow().obs != Link::Connected {
            self.shared.state.send_modify(|s| s.obs = Link::Connecting);
            self.shared.changed.send_modify(|n| *n += 1);
        }
        let done = state.wait_for(|s| s.obs != Link::Connecting);
        match tokio::time::timeout(Duration::from_secs(12), done).await {
            Ok(Ok(s)) => match &s.obs {
                Link::Failed(why) => fail(why.clone()),
                _ => Ok(()),
            },
            _ => fail(tr!("OBS is not responding")),
        }
    }

    // ── Home Assistant ──────────────────────────────────────────────────────

    /// All the entities, to choose from in the Studio.
    pub async fn home_entities(&self) -> Result<Vec<Listed>, LinkError> {
        home::all(&self.shared).await
    }

    pub fn boards_changed(&self) -> watch::Receiver<u64> {
        self.shared.boards.subscribe()
    }

    /// The dashboards, in pieces ready for the deck.
    pub async fn home_boards(&self) -> Result<Vec<Board>, LinkError> {
        home::boards(&self.shared).await
    }

    /// What a camera sees now, in JPEG.
    pub async fn home_photo(&self, entity: &str) -> Result<Vec<u8>, LinkError> {
        home::photo(&self.shared, entity).await
    }

    /// Asks for live video: the answer and the addresses to connect to arrive. Dropping the channel
    /// ends the video.
    pub async fn home_video(
        &self,
        entity: &str,
        offer: &str,
    ) -> Result<mpsc::Receiver<serde_json::Value>, LinkError> {
        home::video(&self.shared, entity, offer).await
    }

    /// A gesture in the control panel of an entity that is on the pages.
    pub async fn home_control(
        &self,
        entity: &str,
        key: &str,
        value: &serde_json::Value,
    ) -> Result<(), LinkError> {
        home::control(&self.shared, entity, key, value).await
    }

    /// The commands an entity accepts, with their values.
    pub async fn home_commands(&self, entity: &str) -> Result<Vec<Command>, LinkError> {
        home::commands(&self.shared, entity).await
    }

    /// Asks for a second tap: locks, gates and doors.
    pub fn home_risky(&self, entity: &str) -> bool {
        home::risky(entity, self.shared.state.borrow().entities.get(entity))
    }

    /// Like `home_risky`, for a whole command: the items may also be in the data, or be missing
    /// because the command applies to an area.
    pub fn home_guarded(
        &self,
        entity: &str,
        service: Option<&str>,
        data: Option<&serde_json::Value>,
    ) -> bool {
        let mut all = named(data);
        if !entity.is_empty() {
            all.push(entity.to_owned());
        }
        let everywhere = all.is_empty() || all.iter().any(|e| e == "all") || home::wide(data);
        (everywhere && home::risky_everywhere(service)) || all.iter().any(|e| self.home_risky(e))
    }

    /// Empty `service`: the natural one for the kind of entity.
    pub async fn home_press(
        &self,
        entity: &str,
        service: Option<&str>,
        data: Option<serde_json::Value>,
    ) -> Result<(), LinkError> {
        if self.fake {
            return fail("prova");
        }
        home::press(&self.shared, entity, service, data).await
    }

    /// Brightness, blinds, volume... from 0 to 100. Close requests are reduced to the last one.
    pub fn home_level(&self, entity: &str, level: u8) {
        self.levels.set(entity, level.min(100));
    }

    // ── Calendars ───────────────────────────────────────────────────────────

    pub fn calendars(&self) -> Vec<Connected> {
        agenda::list(&self.shared)
    }

    pub fn set_calendars(&self, wanted: Vec<Wanted>) -> Result<(), LinkError> {
        agenda::save(&self.shared, wanted)
    }

    /// Reads them again now.
    pub fn refresh_calendars(&self) {
        self.shared.changed.send_modify(|n| *n += 1);
    }

    /// Those of Home Assistant, to choose from: entity and name.
    pub async fn home_calendars(&self) -> Result<Vec<(String, String)>, LinkError> {
        home::calendars(&self.shared).await
    }

    // ── OBS ─────────────────────────────────────────────────────────────────

    pub async fn obs(&self, command: &str) -> Result<(), LinkError> {
        obs::ask(&self.obs, command).await
    }

    // ── 3D printers ─────────────────────────────────────────────────────────

    /// Those that answer on the same network as `home`, the PC's address.
    pub async fn find_printers(&self, home: std::net::Ipv4Addr) -> Result<Vec<Found>, LinkError> {
        printer::find(&self.shared, home).await
    }

    // ── Phone screen ───────────────────────────────────────────────────────

    pub async fn phone_screen(&self, on: bool) -> Result<(), LinkError> {
        // The app gets the command through the deck's connection: Fully is only for those without
        // the app.
        if self.shared.screens.send(on).is_ok() {
            return Ok(());
        }
        phone::command(&self.shared, if on { "screenOn" } else { "screenOff" }).await
    }

    /// To keep for as long as the app is connected.
    pub fn phone_app(&self) -> broadcast::Receiver<bool> {
        self.shared.screens.subscribe()
    }

    pub fn has_phone_app(&self) -> bool {
        self.shared.screens.receiver_count() > 0
    }

    pub fn phone(&self) -> Link {
        if self.has_phone_app() {
            return Link::Connected;
        }
        self.shared.phone.borrow().clone()
    }

    /// A device has connected. Fully's password will go to that address, so only one phone is
    /// followed: the first, or the one at the address written in the Studio. `device` is the name
    /// the deck gave itself, and it stays the same when the router changes the address.
    pub fn phone_seen(&self, device: Option<&str>, address: &str) {
        let secrets = &self.shared.secrets;
        let device = device.filter(|d| {
            (16..=64).contains(&d.len()) && d.chars().all(|c| c.is_ascii_alphanumeric())
        });
        let (known, host) = (secrets.get(Secret::PhoneId), secrets.get(Secret::PhoneHost));
        let here = host.as_deref() == Some(address);
        let new = match (known, device) {
            (Some(known), Some(device)) if known == device && !here => {
                vec![(Secret::PhoneHost, address)]
            }
            (None, Some(device)) if here => vec![(Secret::PhoneId, device)],
            (None, Some(device)) if host.is_none() => {
                vec![(Secret::PhoneHost, address), (Secret::PhoneId, device)]
            }
            _ => return,
        };
        for (secret, value) in new {
            if let Err(e) = secrets.learn(secret, value) {
                tracing::warn!("phone not saved: {e}");
                return;
            }
        }
    }

    // ── Spotify ─────────────────────────────────────────────────────────────

    /// Consent page to open in the browser. `back`: where Spotify returns at the end.
    pub fn spotify_login(&self, back: &str) -> Result<String, LinkError> {
        self.spotify.login(back)
    }

    pub async fn spotify_finish(&self, code: &str, state: &str) -> Result<String, LinkError> {
        self.spotify.finish(code, state).await
    }

    pub fn spotify_logout(&self) -> Result<(), LinkError> {
        self.spotify.disconnect()
    }

    /// Title of the track, and whether it's now among the favorites. `None`: the opposite of
    /// before.
    pub async fn spotify_like(&self, want: Option<bool>) -> Result<(String, bool), LinkError> {
        if self.fake {
            return fail("prova");
        }
        self.spotify.like(want).await
    }

    /// Does anyone need to know whether the current track is among the favorites?
    pub fn wants_likes(&self) -> bool {
        !self.fake
            && self.shared.needs.borrow().likes
            && self.shared.state.borrow().spotify.is_some()
    }

    /// Updates `State::liked` and returns the current track.
    pub async fn spotify_look(&self) -> Result<Option<String>, LinkError> {
        self.spotify.look().await
    }

    pub async fn spotify_forget(&self) {
        self.spotify.forget().await;
    }

    pub async fn spotify_cards(&self, kind: Kind) -> Result<Vec<Card>, LinkError> {
        self.spotify.cards(kind).await
    }

    pub async fn spotify_play(&self, uri: &str, context: Option<&str>) -> Result<(), LinkError> {
        if self.fake {
            return fail("prova");
        }
        self.spotify.play(uri, context).await
    }

    /// How to open Spotify on this PC, when something has to play and it's closed.
    pub fn spotify_player(&self, player: impl Player + 'static) {
        self.spotify.player(Box::new(player));
    }

    pub fn spotify_closed(&self) -> bool {
        self.spotify.closed()
    }

    pub async fn spotify_queue(&self, uri: &str) -> Result<(), LinkError> {
        self.spotify.queue(uri).await
    }

    /// MicroPython for the RP2040, from the official site: always the version tested with Nexus.
    pub async fn micropython(&self) -> Result<Vec<u8>, LinkError> {
        const FILE: &str =
            "https://micropython.org/resources/firmware/RPI_PICO-20260406-v1.28.0.uf2";
        const SHA256: &str = "00aedb8431ebea83b470ef909509f16432c5b1b43e8f6eaf015f6f9560bc8152";
        let lost = |e: reqwest::Error| network("micropython.org", &e);
        let sent = self.shared.http.get(FILE).send().await;
        let answer = sent.and_then(reqwest::Response::error_for_status);
        let data = answer.map_err(lost)?.bytes().await.map_err(lost)?;
        let sum: String = Sha256::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if sum != SHA256 {
            return fail(tr!(
                "The file from micropython.org is not the expected one: it won't be uploaded"
            ));
        }
        Ok(data.to_vec())
    }

    /// A small picture from an https address given by Spotify.
    pub async fn picture(&self, url: &str) -> Option<Vec<u8>> {
        const MAX: usize = 2 * 1024 * 1024;
        if !url.starts_with("https://") {
            return None;
        }
        let mut answer = self
            .shared
            .http
            .get(url)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut data = Vec::new();
        while let Some(chunk) = answer.chunk().await.ok()? {
            data.extend_from_slice(&chunk);
            if data.len() > MAX {
                return None;
            }
        }
        Some(data)
    }
}

impl Shared {
    /// Wakes up when addresses, passwords or used entities change.
    async fn reconfigured(changed: &mut watch::Receiver<u64>, needs: &mut watch::Receiver<Needs>) {
        tokio::select! {
            r = changed.changed() => if r.is_err() { std::future::pending::<()>().await },
            r = needs.changed() => if r.is_err() { std::future::pending::<()>().await },
        }
    }
}

/// Short message for a network error.
pub(crate) fn network(what: &str, e: &reqwest::Error) -> LinkError {
    LinkError(if e.is_timeout() {
        tr!("{what} is not responding", what = what)
    } else if e.is_connect() {
        tr!("{what} can't be reached", what = what)
    } else {
        tr!("{what} gave an unexpected answer", what = what)
    })
}
