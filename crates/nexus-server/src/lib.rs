//! The deck's server: web page, icons and a WebSocket for everything else.

mod access;
mod api;
mod ask;
mod bridge;
mod edits;
mod gate;
mod groups;
mod hours;
mod mcp;
pub use mcp::APP as AI_APP;
mod pairing;
mod phones;
mod timed;
mod view;
mod ws;

pub use bridge::Arrived;
pub use nexus_actions::hand::{Hand, Side};
pub use pairing::Pairing;
pub use phones::{Phones, valid as valid_phone};

use axum::{
    Router,
    extract::{
        ConnectInfo, Path as UrlPath, Query, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use bridge::Bridge;
use nexus_core::Desk;
use nexus_extras::dictation::{Heard, Tell};
use nexus_links::Entity;
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;

pub struct App {
    pub desk: Desk,
    /// Who can come in from the network. From the PC itself it isn't needed.
    pub known: Arc<Phones>,
    pub pairing: Pairing,
    /// Spotify covers already prepared: address → picture id.
    pictures: Mutex<HashMap<String, String>>,
    /// Secret part of the camera addresses, new at every start: decks get it only after being
    /// authorized.
    cameras: Option<String>,
    /// The programs shown last in the Studio: only of those it gives the icon.
    programs: Mutex<HashSet<String>>,
    pub port: u16,
    pub host: Host,
    /// Phones with the deck open: address and id → how many connections.
    phones: Mutex<HashMap<(IpAddr, String), usize>>,
    /// A question of an AI app is on the screen.
    asking: tokio::sync::Mutex<()>,
    /// What the AI apps changed, oldest first.
    changes: Mutex<Vec<edits::Change>>,
    bridge: Bridge,
    hours: hours::Hours,
}

/// A connected phone, for as long as this value exists.
struct Here<'a>(&'a App, (IpAddr, String));

impl Drop for Here<'_> {
    fn drop(&mut self) {
        let mut phones = self.0.phones();
        if let Some(n) = phones.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                phones.remove(&self.1);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    Show,
    Check,
    Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AiLink {
    /// That app isn't on this PC.
    Missing,
    Off,
    On,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Update {
    /// The new one, if any.
    pub version: Option<String>,
    pub checked: bool,
    pub installing: bool,
    pub error: Option<String>,
    /// Last successful check, in seconds since 1970.
    pub when: Option<u64>,
    /// The latest published versions, newest first.
    pub news: Vec<News>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct News {
    pub version: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiApp {
    Claude,
    Codex,
    Antigravity,
}

/// What an AI app wants to do, in the user's words.
#[derive(Debug, Clone, Serialize)]
pub struct Question {
    pub title: String,
    pub lines: Vec<String>,
}

pub type Answered = std::pin::Pin<Box<dyn Future<Output = Option<bool>> + Send>>;

type Received = dyn Fn(bridge::Arrived) -> Result<(), String> + Send + Sync;
type Point = dyn Fn(&Hand) -> Result<(), String> + Send + Sync;
type Hear = dyn Fn(&str, Tell) -> Box<dyn Send + Sync> + Send + Sync;
type Write = dyn Fn(&str) -> Result<(), String> + Send + Sync;

/// What only the program hosting the server can do.
pub struct Host {
    /// Start with Windows: `Some` changes it, and it returns how it is now.
    pub autostart: Box<dyn Fn(Option<bool>) -> bool + Send + Sync>,
    pub restart: Box<dyn Fn() + Send + Sync>,
    /// The address to open on the phone.
    pub phone_address: Box<dyn Fn() -> Option<String> + Send + Sync>,
    /// The PC's address on the home network, even if phones can't connect.
    pub home_address: Box<dyn Fn() -> Option<std::net::IpAddr> + Send + Sync>,
    /// Whoever connects from the PC itself comes in without approval. False only in tests.
    pub trust_local: bool,
    /// Updates. It may block for a few seconds.
    pub update: Box<dyn Fn(Ask) -> Update + Send + Sync>,
    /// Whether an AI app knows Nexus: `Some` connects or disconnects it. It blocks for a few
    /// seconds.
    pub ai: Box<dyn Fn(AiApp, Option<bool>) -> Result<AiLink, String> + Send + Sync>,
    /// Asks the user on the PC's screen, for an AI app. `None`: nobody answered. If the future is
    /// dropped the question goes away.
    pub ask: Box<dyn Fn(Question) -> Answered + Send + Sync>,
    /// Dictation from the PC's microphone, in a language such as `it-IT`, until what it returns
    /// is dropped.
    pub hear: Box<Hear>,
    /// Types where the cursor is. It blocks until it's written.
    pub write: Box<Write>,
    /// Moves the mouse or presses keys, from the phone.
    pub hand: Box<Point>,
    /// Where the files from the phones go.
    pub received: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    /// Sharing with the phones was turned on or off.
    pub sharing: Box<dyn Fn(bool) + Send + Sync>,
    /// Something came from a phone.
    pub arrived: Box<Received>,
    /// With the tray icon, not started by hand.
    pub installed: bool,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            autostart: Box::new(|_| false),
            restart: Box::new(|| {}),
            phone_address: Box::new(|| None),
            home_address: Box::new(|| None),
            trust_local: true,
            update: Box::new(|_| Update::default()),
            ai: Box::new(|_, _| Ok(AiLink::Missing)),
            ask: Box::new(|_| Box::pin(std::future::ready(None))),
            hear: Box::new(|_, tell| {
                tell(Heard::Done);
                Box::new(())
            }),
            write: Box::new(|_| Ok(())),
            hand: Box::new(|_| Ok(())),
            received: Box::new(|| None),
            sharing: Box::new(|_| {}),
            arrived: Box::new(|_| Ok(())),
            installed: false,
        }
    }
}

impl App {
    pub fn new(desk: Desk, known: Arc<Phones>, port: u16, host: Host) -> Self {
        Self {
            hours: hours::Hours::open(desk.folder("hours.json")),
            desk,
            known,
            pairing: Pairing::default(),
            pictures: Mutex::default(),
            cameras: secret(),
            programs: Mutex::default(),
            port,
            host,
            phones: Mutex::default(),
            asking: Default::default(),
            changes: Mutex::default(),
            bridge: Bridge::default(),
        }
    }

    fn phones(&self) -> MutexGuard<'_, HashMap<(IpAddr, String), usize>> {
        self.phones.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The addresses of the phones with the deck open.
    fn here(&self) -> Vec<String> {
        let mut all: Vec<String> = self.phones().keys().map(|k| k.0.to_string()).collect();
        all.sort();
        all.dedup();
        all
    }

    fn arrived(&self, ip: IpAddr, id: &str) -> Here<'_> {
        let phone = (ip, id.to_owned());
        *self.phones().entry(phone.clone()).or_default() += 1;
        Here(self, phone)
    }

    /// The approved phones, and where they are now.
    fn phone_list(&self) -> Vec<serde_json::Value> {
        let here = self.phones();
        let at = |id: &str| here.keys().find(|k| k.1 == id).map(|k| k.0.to_string());
        let known = self.known.list();
        let shown = known.iter().map(|p| {
            serde_json::json!({ "id": p.id, "name": p.name, "since": p.since, "here": at(&p.id) })
        });
        shown.collect()
    }

    /// From this same PC.
    fn trusts(&self, peer: SocketAddr) -> bool {
        self.host.trust_local && access::local(peer)
    }

    pub(crate) fn camera_path(&self, entity: &Entity) -> Option<String> {
        let secret = self.cameras.as_deref()?;
        let shown = entity.id.starts_with("camera.") && entity.available();
        shown.then(|| format!("{secret}/{}", entity.id))
    }

    /// Only the cameras on the pages, and only with the right address.
    fn sees(&self, secret: &str, entity: &str) -> bool {
        let right = self.cameras.as_ref();
        right.is_some_and(|r| r.as_bytes().ct_eq(secret.as_bytes()).into())
            && entity.starts_with("camera.")
            && self
                .desk
                .links
                .subscribe()
                .borrow()
                .entities
                .contains_key(entity)
    }
}

fn secret() -> Option<String> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).ok()?;
    Some(random.iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Embed)]
#[folder = "../../ui/dist"]
struct Ui;

/// Hash of the interface: if it changes, decks already open reload.
fn ui_build() -> String {
    let pages = [
        "index.html",
        "studio.html",
        "bar.html",
        "ground.html",
        "ask.html",
    ]
    .into_iter()
    .filter_map(Ui::get);
    pages
        .flat_map(|f| f.metadata.sha256_hash()[..6].to_vec())
        .map(|b| format!("{b:02x}"))
        .chain([nexus_text::language().to_owned()])
        .collect()
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/ws", get(socket))
        .route("/app/nexus.apk", get(phone_app))
        .route("/user-icons/{*path}", get(user_icon))
        .route("/user-bg/{*path}", get(user_background))
        .route("/image/{id}", get(image))
        .route("/mdi/{name}", get(mdi))
        .route("/camera/{secret}/{entity}/photo", get(camera_photo))
        .route("/camera/{secret}/{entity}/video", get(camera_video))
        .route("/give", post(bridge::begin))
        .route("/give/{nonce}", post(bridge::give))
        .route("/parcel/{id}", get(bridge::parcel))
        .merge(api::router())
        .fallback(page)
        .layer(middleware::from_fn(guard))
        .with_state(app)
}

pub async fn serve(listener: TcpListener, app: Arc<App>) -> std::io::Result<()> {
    let follow = app.clone();
    tokio::spawn(async move { follow.desk.automate().await });
    let follow = app.clone();
    tokio::spawn(async move { follow.desk.follow_home().await });
    let follow = app.clone();
    tokio::spawn(async move { follow.desk.follow_likes().await });
    let follow = app.clone();
    tokio::spawn(async move { follow.desk.follow_awake().await });
    tokio::spawn(hours::follow(app.clone()));
    tokio::spawn(timed::follow(app.clone()));
    axum::serve(
        gate::Gate::new(listener),
        router(app).into_make_service_with_connect_info::<gate::Peer>(),
    )
    .await
}

/// A site open in the browser must not be able to use the deck in the user's place.
async fn guard(mut request: Request, next: Next) -> Response {
    if let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<gate::Peer>>() {
        let peer = ConnectInfo(peer.0);
        request.extensions_mut().insert(peer);
    }
    // The bar, the widgets and the questions also talk to the program that holds them.
    let bar = matches!(
        request.uri().path(),
        "/bar.html" | "/ground.html" | "/ask.html"
    );
    if !access::same_site(request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static(if bar {
            "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost; frame-ancestors 'none'"
        } else {
            "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'"
        }),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"),
    );
    response
}

async fn socket(
    State(app): State<Arc<App>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade
        .max_message_size(4096)
        .on_upgrade(move |s| ws::run(s, app, peer))
}

/// The phone app, put here by `gradlew embed`. It contains no secrets.
static PHONE_APP: &[u8] = include_bytes!("../assets/nexus.apk");

/// Its version: if it's newer than the one on the phone, the app updates.
pub fn phone_app_version() -> u32 {
    let text = include_str!("../assets/app-version.txt");
    text.trim().parse().unwrap_or_default()
}

async fn phone_app() -> Response {
    let mime = "application/vnd.android.package-archive";
    ([(header::CONTENT_TYPE, mime)], PHONE_APP).into_response()
}

async fn page(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        p => p,
    };
    match Ui::get(path) {
        Some(file) => {
            // Files generated by Vite have a hash in their name: they can be kept forever.
            let cache = if path.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let mut data = file.data.into_owned();
            if path.ends_with(".html") {
                // The pages know their language before the first message.
                let written = format!("<html lang=\"{}\">", nexus_text::language());
                let text = String::from_utf8_lossy(&data).replace(r#"<html lang="en">"#, &written);
                data = text.into_bytes();
            }
            asset(path, cache, data)
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The secret part of the address, which a phone gets with the pages.
#[derive(Deserialize)]
struct Pass {
    #[serde(default)]
    s: String,
}

async fn user_icon(
    State(app): State<Arc<App>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Query(pass): Query<Pass>,
    UrlPath(path): UrlPath<String>,
) -> Response {
    user_file(&app, peer, pass, "icons", path).await
}

async fn user_background(
    State(app): State<Arc<App>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Query(pass): Query<Pass>,
    UrlPath(path): UrlPath<String>,
) -> Response {
    user_file(&app, peer, pass, "backgrounds", path).await
}

async fn user_file(
    app: &App,
    peer: SocketAddr,
    pass: Pass,
    folder: &str,
    path: String,
) -> Response {
    let secret = app.known.files();
    if !app.trusts(peer) && !bool::from(secret.as_bytes().ct_eq(pass.s.as_bytes())) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(relative) = access::safe_icon_path(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::read(app.desk.folder(folder).join(relative)).await {
        Ok(data) => asset(&path, "max-age=3600", data),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A Home Assistant icon, by its name. `ui/scripts/mdi.mjs` makes the file.
async fn mdi(UrlPath(name): UrlPath<String>) -> Response {
    static ICONS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        let lines = include_str!("../assets/mdi.txt").lines();
        lines.filter_map(|l| l.split_once(' ')).collect()
    });
    match ICONS.get(name.strip_suffix(".svg").unwrap_or(&name)) {
        Some(path) => asset(
            "x.svg",
            "public, max-age=2592000",
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}"/></svg>"#)
                .into_bytes(),
        ),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Covers and wallpapers: only an already authorized deck knows the random id.
async fn image(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> Response {
    let extras = app.desk.extras.image(&id);
    match extras.or_else(|| app.desk.screens.image(&id)) {
        Some(jpeg) => asset(
            "x.jpg",
            "private, max-age=31536000, immutable",
            jpeg.to_vec(),
        ),
        None => small_photo(&app, id).await,
    }
}

/// A wallpaper to choose from. Opening a 4K photo is work: a few at a time.
async fn small_photo(app: &App, id: String) -> Response {
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let _turn = TURNS.acquire().await;
    let screens = app.desk.screens.clone();
    match tokio::task::spawn_blocking(move || screens.thumb(&id)).await {
        Ok(Some(jpeg)) => asset(
            "x.jpg",
            "private, max-age=31536000, immutable",
            jpeg.to_vec(),
        ),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn camera_photo(
    State(app): State<Arc<App>>,
    UrlPath((secret, entity)): UrlPath<(String, String)>,
) -> Response {
    if !app.sees(&secret, &entity) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match app.desk.links.home_photo(&entity).await {
        Ok(jpeg) => asset("x.jpg", "no-store", jpeg),
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

/// Brings the deck and Home Assistant to an agreement; then the video goes directly between them.
async fn camera_video(
    State(app): State<Arc<App>>,
    UrlPath((secret, entity)): UrlPath<(String, String)>,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !app.sees(&secret, &entity) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let talk = async move |mut socket: WebSocket| {
        let Some(Ok(Message::Text(offer))) = socket.recv().await else {
            return;
        };
        let Ok(mut events) = app.desk.links.home_video(&entity, &offer).await else {
            return;
        };
        // As long as the deck is watching, the connection with Home Assistant stays open.
        loop {
            tokio::select! {
                event = events.recv() => {
                    let Some(event) = event else { return };
                    if socket.send(Message::text(event.to_string())).await.is_err() {
                        return;
                    }
                }
                heard = socket.recv() => match heard {
                    None | Some(Err(_) | Ok(Message::Close(_))) => return,
                    Some(Ok(_)) => {}
                }
            }
        }
    };
    upgrade.max_message_size(32 * 1024).on_upgrade(talk)
}

fn asset(path: &str, cache: &'static str, data: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut headers = HeaderMap::new();
    if let Ok(value) = mime.as_ref().parse() {
        headers.insert(header::CONTENT_TYPE, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static(cache),
    );
    (headers, data).into_response()
}
