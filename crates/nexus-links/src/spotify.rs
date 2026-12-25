//! Spotify: saving the track, recently played and playlists. The user uses their own Spotify app
//! and signs in with PKCE, so there is no app secret to keep.

use crate::{LinkError, Secret, Shared, fail, network};
use base64::Engine;
use nexus_text::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::Mutex as AsyncMutex;

const SCOPES: &str = "user-read-recently-played user-read-playback-state user-modify-playback-state \
    user-library-read user-library-modify playlist-read-private playlist-read-collaborative";
const LOGIN_TIME: Duration = Duration::from_secs(600);
const CARDS: usize = 30;

/// A card of the list: track, album or playlist.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    pub uri: String,
    pub name: String,
    pub detail: String,
    /// Where it was being played from: it restarts from there, so the music goes on after the
    /// track.
    #[serde(skip)]
    pub context: Option<String>,
    #[serde(skip)]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Tracks,
    Playlists,
    Albums,
}

struct Pending {
    state: String,
    verifier: String,
    back: String,
    since: Instant,
}

pub struct Spotify {
    shared: Arc<Shared>,
    pending: Mutex<Option<Pending>>,
    access: AsyncMutex<Option<(String, Instant)>>,
    /// How many times it was disconnected.
    gone: Mutex<u64>,
    /// The track the shown state refers to. Held for the whole request, so a slow read doesn't
    /// cover a tap just made.
    song: AsyncMutex<Option<String>>,
    player: OnceLock<Box<dyn Player>>,
    /// One start at a time: a second choice waits for Spotify to open too.
    starting: AsyncMutex<()>,
}

/// The Spotify of this PC.
pub trait Player: Send + Sync {
    fn running(&self) -> bool;
    /// `false` if it isn't installed.
    fn open(&self) -> bool;
}
/// How long Spotify has to open and tell its servers that it's there.
const OPENING: Duration = Duration::from_secs(40);
const STEP: Duration = Duration::from_millis(1000);

/// `spotify:kind:id`, with Spotify's id.
fn uri(text: &str, kinds: &[&str]) -> bool {
    let mut parts = text.split(':');
    let (service, kind, id) = (parts.next(), parts.next(), parts.next());
    service == Some("spotify")
        && kind.is_some_and(|k| kinds.contains(&k))
        && id.is_some_and(|i| i.len() == 22 && i.chars().all(|c| c.is_ascii_alphanumeric()))
        && parts.next().is_none()
}

fn random() -> Result<String, LinkError> {
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).map_err(|e| LinkError(e.to_string()))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

impl Spotify {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            pending: Mutex::default(),
            access: AsyncMutex::default(),
            gone: Mutex::default(),
            song: AsyncMutex::default(),
            player: OnceLock::new(),
            starting: AsyncMutex::default(),
        }
    }

    pub fn player(&self, player: Box<dyn Player>) {
        let _ = self.player.set(player);
    }

    /// Installed or not, it isn't open on this PC.
    pub fn closed(&self) -> bool {
        self.player.get().is_some_and(|p| !p.running())
    }

    pub fn login(&self, back: &str) -> Result<String, LinkError> {
        let Some(client) = self.shared.secrets.get(Secret::SpotifyClient) else {
            return fail(tr!("First enter the Client ID of your Spotify app"));
        };
        let (verifier, state) = (random()?, random()?);
        let challenge =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let page = format!("{}/authorize", self.shared.services.spotify_accounts);
        let query = [
            ("client_id", client.as_str()),
            ("response_type", "code"),
            ("redirect_uri", back),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
            ("state", &state),
            ("scope", SCOPES),
        ];
        let url =
            reqwest::Url::parse_with_params(&page, query).map_err(|e| LinkError(e.to_string()))?;
        let pending = Pending {
            state,
            verifier,
            back: back.into(),
            since: Instant::now(),
        };
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(pending);
        Ok(url.into())
    }

    pub async fn finish(&self, code: &str, state: &str) -> Result<String, LinkError> {
        let pending = {
            let mut slot = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            // An answer with the wrong state must not burn the sign-in in progress.
            slot.take_if(|p| p.state == state && p.since.elapsed() < LOGIN_TIME)
        };
        let Some(pending) = pending else {
            return fail(tr!("This sign-in has expired: press Connect Spotify again"));
        };
        let client = self
            .shared
            .secrets
            .get(Secret::SpotifyClient)
            .unwrap_or_default();
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &pending.back),
            ("client_id", &client),
            ("code_verifier", &pending.verifier),
        ];
        *self.access.lock().await = Some(self.token(&form).await?);
        let me = self.get("/me", &[]).await?;
        let name = me["display_name"]
            .as_str()
            .or(me["id"].as_str())
            .unwrap_or("Spotify")
            .to_owned();
        self.shared.secrets.set(Secret::SpotifyUser, &name)?;
        self.shared
            .state
            .send_modify(|s| s.spotify = Some(name.clone()));
        Ok(name)
    }

    pub fn disconnect(&self) -> Result<(), LinkError> {
        // Whoever is renewing the token must not write it again right after.
        let mut gone = self.gone();
        *gone += 1;
        self.shared.secrets.set(Secret::SpotifyRefresh, "")?;
        self.shared.secrets.set(Secret::SpotifyUser, "")?;
        if let Ok(mut access) = self.access.try_lock() {
            *access = None;
        }
        self.shared
            .state
            .send_modify(|s| (s.spotify, s.liked) = (None, None));
        Ok(())
    }

    /// Asks for a token and saves the one to renew it, which may change every time.
    async fn token(&self, form: &[(&str, &str)]) -> Result<(String, Instant), LinkError> {
        let started = *self.gone();
        let url = format!("{}/api/token", self.shared.services.spotify_accounts);
        let answer = self
            .shared
            .http
            .post(url)
            .form(form)
            .send()
            .await
            .map_err(|e| network("Spotify", &e))?;
        let code = answer.status().as_u16();
        let value: Value = answer.json().await.unwrap_or_default();
        if code == 400 || code == 401 {
            let why = value["error_description"].as_str().unwrap_or_default();
            if why.to_lowercase().contains("redirect") {
                return fail(tr!(
                    "Spotify rejects the redirect address: add the one shown in the Studio to your Spotify app"
                ));
            }
            self.disconnect_kept()?;
            return fail(tr!(
                "The Spotify sign-in is no longer valid: reconnect it in Nexus Studio"
            ));
        }
        let Some(access) = value["access_token"].as_str().filter(|_| code == 200) else {
            return fail(tr!(
                "Spotify is having problems (error {code})",
                code = code
            ));
        };
        let gone = self.gone();
        if *gone != started {
            return fail(tr!("Spotify was disconnected"));
        }
        if let Some(refresh) = value["refresh_token"].as_str() {
            self.shared.secrets.set(Secret::SpotifyRefresh, refresh)?;
        }
        let lasts = value["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .saturating_sub(60);
        Ok((
            access.to_owned(),
            Instant::now() + Duration::from_secs(lasts),
        ))
    }

    fn gone(&self) -> std::sync::MutexGuard<'_, u64> {
        self.gone.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Like `disconnect`, by whoever already holds the token.
    fn disconnect_kept(&self) -> Result<(), LinkError> {
        self.shared.secrets.set(Secret::SpotifyRefresh, "")?;
        self.shared
            .state
            .send_modify(|s| (s.spotify, s.liked) = (None, None));
        Ok(())
    }

    async fn access(&self, renew: bool) -> Result<String, LinkError> {
        let mut access = self.access.lock().await;
        if let Some((token, until)) = access.as_ref().filter(|_| !renew)
            && Instant::now() < *until
        {
            return Ok(token.clone());
        }
        let secrets = &self.shared.secrets;
        let (Some(refresh), Some(client)) = (
            secrets.get(Secret::SpotifyRefresh),
            secrets.get(Secret::SpotifyClient),
        ) else {
            return fail(tr!(
                "Spotify is not connected: open Nexus Studio, Connections"
            ));
        };
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &client),
        ];
        *access = None;
        let fresh = self.token(&form).await?;
        let token = fresh.0.clone();
        *access = Some(fresh);
        Ok(token)
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, LinkError> {
        let url = format!("{}{path}", self.shared.services.spotify_api);
        for renew in [false, true] {
            let token = self.access(renew).await?;
            let mut request = self
                .shared
                .http
                .request(method.clone(), &url)
                .query(query)
                .bearer_auth(token);
            request = match body {
                Some(body) => request.json(body),
                // Without a body Spotify wants the length all the same.
                None if method != reqwest::Method::GET => request.header("content-length", "0"),
                None => request,
            };
            let answer = request.send().await.map_err(|e| network("Spotify", &e))?;
            let code = answer.status().as_u16();
            if code == 401 && !renew {
                continue;
            }
            let value: Value = answer.json().await.unwrap_or_default();
            if code < 300 {
                return Ok(value);
            }
            let error = &value["error"];
            return fail(match (error["reason"].as_str().unwrap_or_default(), code) {
                ("PREMIUM_REQUIRED", _) => tr!("Playing a track needs Spotify Premium").into(),
                ("NO_ACTIVE_DEVICE", _) => tr!("Open Spotify on the PC first").into(),
                (_, 429) => tr!("Spotify asks you to wait a moment").into(),
                (_, 403) => {
                    tr!("Spotify doesn't allow it: try reconnecting it in Nexus Studio").to_owned()
                }
                _ => format!(
                    "Spotify: {}",
                    error["message"].as_str().unwrap_or(tr!("unknown error"))
                ),
            });
        }
        fail(tr!("Spotify refuses access: reconnect it in Nexus Studio"))
    }

    pub async fn ping(&self) -> Result<(), LinkError> {
        self.get("/me", &[]).await.map(drop)
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, LinkError> {
        self.request(reqwest::Method::GET, path, query, None).await
    }

    /// Address and title of the current track.
    async fn current(&self) -> Result<Option<(String, String)>, LinkError> {
        let now = self.get("/me/player/currently-playing", &[]).await?;
        let song = &now["item"];
        let track = song["uri"].as_str().filter(|t| uri(t, &["track"]));
        let name = song["name"].as_str().unwrap_or(tr!("Track"));
        Ok(track.map(|t| (t.to_owned(), name.to_owned())))
    }

    fn show(&self, liked: Option<bool>) {
        self.shared
            .state
            .send_if_modified(|s| std::mem::replace(&mut s.liked, liked) != liked);
    }

    /// Checks whether the current track is among the favorites, and returns which it is.
    pub async fn look(&self) -> Result<Option<String>, LinkError> {
        let mut shown = self.song.lock().await;
        let Some((track, _)) = self.current().await? else {
            *shown = None;
            self.show(None);
            return Ok(None);
        };
        let answer = self
            .get("/me/library/contains", &[("uris", &track)])
            .await?;
        self.show(answer[0].as_bool());
        *shown = Some(track.clone());
        Ok(Some(track))
    }

    /// The track changed: until something is known the like of the previous one isn't shown.
    pub async fn forget(&self) {
        *self.song.lock().await = None;
        self.show(None);
    }

    /// Adds or removes the track from the favorites. `None`: the opposite of what is seen.
    pub async fn like(&self, want: Option<bool>) -> Result<(String, bool), LinkError> {
        let mut shown = self.song.lock().await;
        let before = self.shared.state.borrow().liked;
        let want = want.unwrap_or(before != Some(true));
        let Some((track, name)) = self.current().await? else {
            return fail(tr!("No track is playing on Spotify"));
        };
        // The full heart belonged to another track: this one must not be removed by mistake.
        if !want && shown.as_ref() != Some(&track) {
            return fail(tr!("The track has just changed: try again"));
        }
        let method = match want {
            true => reqwest::Method::PUT,
            false => reqwest::Method::DELETE,
        };
        self.request(method, "/me/library", &[("uris", &track)], None)
            .await?;
        *shown = Some(track);
        self.show(Some(want));
        Ok((name, want))
    }

    pub async fn cards(&self, kind: Kind) -> Result<Vec<Card>, LinkError> {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let names = |v: &Value| {
            let all: Vec<_> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["name"].as_str())
                .collect();
            all.join(", ")
        };
        let mut seen = BTreeSet::new();
        let mut cards = Vec::new();
        if kind == Kind::Playlists {
            let answer = self.get("/me/playlists", &[("limit", "50")]).await?;
            for p in answer["items"].as_array().into_iter().flatten() {
                cards.push(Card {
                    uri: text(&p["uri"]),
                    name: text(&p["name"]),
                    detail: text(&p["owner"]["display_name"]),
                    context: None,
                    image: picture(&p["images"]),
                });
            }
        } else {
            let answer = self
                .get("/me/player/recently-played", &[("limit", "50")])
                .await?;
            for played in answer["items"].as_array().into_iter().flatten() {
                let (track, album) = (&played["track"], &played["track"]["album"]);
                let what = if kind == Kind::Tracks { track } else { album };
                let from = [&played["context"]["uri"], &album["uri"]]
                    .into_iter()
                    .filter_map(Value::as_str);
                cards.push(Card {
                    uri: text(&what["uri"]),
                    name: text(&what["name"]),
                    detail: names(&what["artists"]),
                    context: from
                        .into_iter()
                        .find(|c| uri(c, &["album", "playlist"]))
                        .filter(|_| kind == Kind::Tracks)
                        .map(str::to_owned),
                    image: picture(&album["images"]),
                });
            }
        }
        cards
            .retain(|c| uri(&c.uri, &["track", "album", "playlist"]) && seen.insert(c.uri.clone()));
        cards.truncate(CARDS);
        Ok(cards)
    }

    pub async fn play(&self, what: &str, context: Option<&str>) -> Result<(), LinkError> {
        if uri(what, &["album", "playlist", "artist"]) {
            return self.start(json!({"context_uri": what})).await;
        }
        if !uri(what, &["track"]) {
            return fail(tr!("Not a Spotify track, album or playlist"));
        }
        if let Some(context) = context.filter(|c| uri(c, &["album", "playlist"])) {
            let inside = json!({"context_uri": context, "offset": {"uri": what}});
            match self.start(inside).await {
                // Private or deleted playlist: the track starts on its own.
                Err(e) if e.0.starts_with("Spotify") => tracing::info!("context not usable: {e}"),
                done => return done,
            }
        }
        self.start(json!({"uris": [what]})).await
    }

    /// Those that can play.
    async fn devices(&self) -> Result<Vec<Value>, LinkError> {
        let mut answer = self.get("/me/player/devices", &[]).await?;
        let Value::Array(mut devices) = answer["devices"].take() else {
            return Ok(Vec::new());
        };
        devices.retain(|d| d["id"].is_string() && d["is_restricted"] != true);
        Ok(devices)
    }

    /// Always on a chosen device: the active one could be the phone or another PC. If Spotify is
    /// closed on this PC it's opened, whatever the other devices do: Spotify may say that one is
    /// playing when nothing is heard.
    async fn start(&self, body: Value) -> Result<(), LinkError> {
        let _turn = self.starting.lock().await;
        let mut devices = self.devices().await?;
        // For a while Spotify still lists a computer where it was closed.
        let ready = !self.closed() && devices.iter().any(here);
        if !ready && let Some(player) = self.player.get() {
            if player.open() {
                tracing::info!("opening Spotify on this PC");
                return self.start_opened(&body, &devices).await;
            } else {
                tracing::warn!("Spotify can't be opened on this PC");
            }
        }
        devices.sort_by_key(|d| {
            let computer = d["type"] == "Computer";
            (!here(d), d["is_active"] != true, !computer)
        });
        let Some(id) = devices.first().and_then(|d| d["id"].as_str()) else {
            return fail(tr!("Open Spotify on the PC first"));
        };
        self.play_on(id, &body).await
    }

    async fn play_on(&self, id: &str, body: &Value) -> Result<(), LinkError> {
        let query = [("device_id", id)];
        self.request(reqwest::Method::PUT, "/me/player/play", &query, Some(body))
            .await
            .map(drop)
    }

    /// Asks again until the music is really playing on this PC.
    async fn start_opened(&self, body: &Value, before: &[Value]) -> Result<(), LinkError> {
        let until = Instant::now() + OPENING;
        let mut last = None;
        while Instant::now() < until {
            tokio::time::sleep(STEP).await;
            if self.closed() {
                continue;
            }
            // Its name can be another one: a computer that wasn't there is this one.
            let new = |d: &Value| {
                d["type"] == "Computer" && before.iter().all(|old| old["id"] != d["id"])
            };
            let devices = self.devices().await?;
            let found = devices.iter().find(|d| here(d));
            let computers = || devices.iter().filter(|d| d["type"] == "Computer");
            let Some(id) = found
                .or_else(|| devices.iter().find(|d| new(d)))
                .or_else(|| computers().next().filter(|_| computers().count() == 1))
                .and_then(|d| d["id"].as_str())
            else {
                continue;
            };
            if let Err(e) = self.play_on(id, body).await {
                last = Some(e);
                continue;
            }
            // Not listening yet, it says yes and does nothing.
            tokio::time::sleep(STEP).await;
            let now = self.get("/me/player", &[]).await?;
            if now["is_playing"] == true && now["device"]["id"] == id {
                tracing::info!("Spotify plays on this PC");
                return Ok(());
            }
        }
        Err(last.unwrap_or_else(|| {
            LinkError(tr!("Spotify is taking too long to open: try again").into())
        }))
    }

    pub async fn queue(&self, track: &str) -> Result<(), LinkError> {
        if !uri(track, &["track"]) {
            return fail(tr!("Only tracks can be queued"));
        }
        self.request(
            reqwest::Method::POST,
            "/me/player/queue",
            &[("uri", track)],
            None,
        )
        .await
        .map(drop)
    }
}

/// Whether a device is this PC, by its name.
fn here(device: &Value) -> bool {
    let plain = |t: &str| {
        let t = t.to_lowercase();
        t.chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
    };
    let name = plain(&std::env::var("COMPUTERNAME").unwrap_or_default());
    device["type"] == "Computer"
        && !name.is_empty()
        && plain(device["name"].as_str().unwrap_or_default()) == name
}

/// The picture closest to 200 pixels: on the phone it's about that big.
fn picture(images: &Value) -> Option<String> {
    let images = images.as_array()?.iter().filter(|i| i["url"].is_string());
    let best = images.min_by_key(|i| (i["width"].as_i64().unwrap_or(300) - 200).abs())?;
    best["url"].as_str().map(str::to_owned)
}
