//! Texts, links and files from the phone to the PC and back. Only approved phones, and only if the
//! user turned it on.
//!
//! The phone asks for a number never used before, signs with its key what it's about to give, and
//! gives it. The other way round the PC tells the page what there is, and the app comes to take the
//! files at an address that only it knows.

use crate::App;
use crate::api::{Oops, blocking, oops};
use axum::Json;
use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use nexus_text::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;
use tokio::time::timeout;

/// How long a phone has to give what it announced.
const SOON: Duration = Duration::from_secs(60);
/// How long a phone that isn't connected is waited for.
const PATIENCE: Duration = Duration::from_secs(24 * 3600);
/// How long a file can still be taken after the phone knows of it.
const TAKING: Duration = Duration::from_secs(3600);
/// Nothing arrives for this long: the phone is gone.
const STALL: Duration = Duration::from_secs(30);
const TEXT_MOST: usize = 64 << 10;
/// Things waiting for one phone.
const WAITING: usize = 50;
const PIECE: usize = 64 << 10;

/// What came from a phone, for the program to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arrived {
    /// To copy.
    Text(String),
    /// To open.
    Link(String),
    File(PathBuf),
}

#[derive(Clone)]
enum Source {
    Disk(PathBuf),
    Memory(Arc<[u8]>),
}

/// What the page is told: no paths of the PC.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum What {
    Text {
        text: String,
    },
    Link {
        text: String,
    },
    File {
        name: String,
        size: u64,
        #[serde(skip)]
        source: Source,
    },
}

struct Parcel {
    id: String,
    phone: String,
    what: What,
    made: Instant,
    /// The phone knows of it.
    told: Option<Instant>,
}

impl Parcel {
    fn good(&self) -> bool {
        match self.told {
            Some(when) => when.elapsed() < TAKING,
            None => self.made.elapsed() < PATIENCE,
        }
    }
}

#[derive(Default)]
pub struct Bridge {
    /// The numbers given to the phones: whose they are and since when.
    asked: Mutex<HashMap<String, (String, Instant)>>,
    parcels: Mutex<Vec<Parcel>>,
    news: watch::Sender<()>,
    /// The connected phones whose app can take something.
    takers: Mutex<HashMap<String, usize>>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A phone that can take things, as long as this is here.
pub struct Taker<'a>(&'a Bridge, String);

impl Drop for Taker<'_> {
    fn drop(&mut self) {
        let mut all = lock(&self.0.takers);
        if let Some(n) = all.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.1);
            }
        }
    }
}

impl Bridge {
    pub fn taker(&self, phone: &str) -> Taker<'_> {
        *lock(&self.takers).entry(phone.to_owned()).or_default() += 1;
        Taker(self, phone.to_owned())
    }

    pub fn takes(&self, phone: &str) -> bool {
        lock(&self.takers).contains_key(phone)
    }

    pub fn news(&self) -> watch::Receiver<()> {
        self.news.subscribe()
    }

    /// What that phone doesn't know yet, with its id.
    pub fn waiting(&self, phone: &str) -> Vec<(String, Value)> {
        let all = lock(&self.parcels);
        let mine = all
            .iter()
            .filter(|p| p.phone == phone && p.told.is_none() && p.good());
        mine.map(|p| (p.id.clone(), json!(p.what))).collect()
    }

    /// The phone has it.
    pub fn told(&self, phone: &str, id: &str) {
        let mut all = lock(&self.parcels);
        all.retain_mut(|p| {
            if p.id != id || p.phone != phone {
                return true;
            }
            p.told = Some(Instant::now());
            matches!(p.what, What::File { .. })
        });
    }

    fn put(&self, phone: &str, what: Vec<What>) -> Result<(), Oops> {
        let mut new = Vec::new();
        for what in what {
            new.push(Parcel {
                id: crate::access::new_key().map_err(oops)?,
                phone: phone.to_owned(),
                what,
                made: Instant::now(),
                told: None,
            });
        }
        let mut all = lock(&self.parcels);
        all.retain(Parcel::good);
        let mine = all.iter().filter(|p| p.phone == phone && p.told.is_none());
        if mine.count() + new.len() > WAITING {
            return Err(oops(tr!("Too many things together: send fewer at a time")));
        }
        all.extend(new);
        drop(all);
        self.news.send_replace(());
        Ok(())
    }
}

/// A web address, and nothing else.
fn is_link(text: &str) -> bool {
    let low = text.to_lowercase();
    let rest = low
        .strip_prefix("https://")
        .or_else(|| low.strip_prefix("http://"));
    let bad = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\');
    rest.is_some_and(|r| r.starts_with(|c: char| c.is_alphanumeric() || c == '['))
        && text.len() <= 4096
        && !text.contains(bad)
}

/// The name of a file as Windows wants it, whatever the phone says.
fn safe(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let bad = |c: char| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*');
    // Marks that turn the text around could hide the real extension.
    let trick = |c: &char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let name: String = name
        .chars()
        .filter(|c| !trick(c))
        .map(|c| if bad(c) { '_' } else { c })
        .collect();
    let name = name.trim().trim_end_matches(['.', ' ']);
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && end.chars().count() <= 12 => (stem, Some(end)),
        _ => (name, None),
    };
    let mut stem: String = stem.chars().take(100).collect();
    let low = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_uppercase();
    let device = matches!(
        low.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (low.starts_with("COM") || low.starts_with("LPT"))
        && low.chars().count() == 4;
    if stem.trim().is_empty() || device {
        stem = format!("file {stem}").trim().to_owned();
    }
    match end {
        Some(end) => format!("{stem}.{end}"),
        None => stem,
    }
}

/// `photo.jpg`, or `photo (2).jpg` if there's one already.
fn numbered(name: &str, n: usize) -> String {
    match name.rsplit_once('.') {
        _ if n < 2 => name.to_owned(),
        Some((stem, end)) if !stem.is_empty() => format!("{stem} ({n}).{end}"),
        _ => format!("{name} ({n})"),
    }
}

/// A file that isn't whole yet: without `keep` it goes away, even if the phone leaves halfway.
struct Part(PathBuf);

impl Part {
    /// Its real name, without touching what is already there.
    fn keep(self, folder: &Path, name: &str) -> std::io::Result<PathBuf> {
        for n in 1..10_000 {
            let to = folder.join(numbered(name, n));
            match std::fs::File::create_new(&to) {
                Ok(_) => {
                    if let Err(e) = std::fs::rename(&self.0, &to) {
                        let _ = std::fs::remove_file(&to);
                        return Err(e);
                    }
                    return Ok(to);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(std::io::ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn receive(folder: PathBuf, name: &str, size: u64, body: Body) -> Result<PathBuf, String> {
    let unsaved = |e: std::io::Error| tr!("The file can't be saved: {e}", e = e);
    tokio::fs::create_dir_all(&folder).await.map_err(unsaved)?;
    let key = crate::access::new_key().map_err(|e| e.to_string())?;
    let path = folder.join(format!("{key}.part"));
    let part = Part(path.clone());
    let mut file = tokio::fs::File::create_new(path).await.map_err(unsaved)?;
    let mut pieces = body.into_data_stream();
    let mut got = 0;
    let halfway = || tr!("The file arrived only in part").to_owned();
    while let Some(piece) = timeout(STALL, pieces.next()).await.map_err(|_| halfway())? {
        let piece = piece.map_err(|_| halfway())?;
        got += piece.len() as u64;
        if got > size {
            return Err(halfway());
        }
        file.write_all(&piece).await.map_err(unsaved)?;
    }
    file.flush().await.map_err(unsaved)?;
    drop(file.into_std().await);
    if got != size {
        return Err(halfway());
    }
    let name = safe(name);
    let kept = tokio::task::spawn_blocking(move || part.keep(&folder, &name)).await;
    kept.map_err(|e| e.to_string())?.map_err(unsaved)
}

fn no(code: StatusCode, why: &str) -> Response {
    (code, Json(json!({ "error": why }))).into_response()
}

impl App {
    fn shares(&self) -> bool {
        self.desk.settings().borrow().share
    }
}

#[derive(Deserialize)]
pub struct Who {
    device: String,
}

/// A phone wants to give something.
pub async fn begin(State(app): State<Arc<App>>, Json(who): Json<Who>) -> Response {
    if !app.known.has(&who.device) {
        return no(StatusCode::FORBIDDEN, "stranger");
    }
    if !app.shares() {
        return no(StatusCode::FORBIDDEN, "off");
    }
    let Ok(nonce) = crate::access::new_key() else {
        return no(StatusCode::INTERNAL_SERVER_ERROR, "");
    };
    let mut asked = lock(&app.bridge.asked);
    asked.retain(|_, (_, when)| when.elapsed() < SOON);
    if asked.len() >= 64 {
        return no(StatusCode::TOO_MANY_REQUESTS, "busy");
    }
    asked.insert(nonce.clone(), (who.device, Instant::now()));
    Json(json!({ "nonce": nonce })).into_response()
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Given {
    Text {
        mac: String,
    },
    File {
        mac: String,
        name: String,
        /// In digits: inside a tagged value everything is a text.
        size: String,
    },
}

pub async fn give(
    State(app): State<Arc<App>>,
    UrlPath(nonce): UrlPath<String>,
    Query(given): Query<Given>,
    body: Body,
) -> Response {
    let asked = lock(&app.bridge.asked).remove(&nonce);
    let Some((phone, _)) = asked.filter(|(_, when)| when.elapsed() < SOON) else {
        return no(StatusCode::FORBIDDEN, "late");
    };
    if !app.shares() {
        return no(StatusCode::FORBIDDEN, "off");
    }
    let arrived = match given {
        Given::Text { mac } => {
            let read = timeout(STALL, axum::body::to_bytes(body, TEXT_MOST)).await;
            let Some(text) = read
                .ok()
                .and_then(Result::ok)
                .and_then(|b| String::from_utf8(b.to_vec()).ok())
            else {
                return no(StatusCode::BAD_REQUEST, tr!("The text is too long"));
            };
            if !app
                .known
                .right(&phone, &format!("give:{nonce}:text:{text}"), &mac)
            {
                return no(StatusCode::FORBIDDEN, "stranger");
            }
            let text = text.trim();
            match text {
                "" => return no(StatusCode::BAD_REQUEST, tr!("There is nothing to send")),
                link if is_link(link) => Arrived::Link(link.to_owned()),
                text => Arrived::Text(text.to_owned()),
            }
        }
        Given::File { mac, name, size } => {
            let signed = format!("give:{nonce}:file:{size}:{name}");
            if !app.known.right(&phone, &signed, &mac) {
                return no(StatusCode::FORBIDDEN, "stranger");
            }
            let Ok(size) = size.parse() else {
                return no(StatusCode::BAD_REQUEST, "size");
            };
            let Some(folder) = (app.host.received)() else {
                return no(StatusCode::INTERNAL_SERVER_ERROR, "folder");
            };
            match receive(folder, &name, size, body).await {
                Ok(file) => Arrived::File(file),
                Err(e) => {
                    tracing::warn!("not received from a phone: {e}");
                    return no(StatusCode::BAD_REQUEST, &e);
                }
            }
        }
    };
    let shown = tokio::task::spawn_blocking(move || (app.host.arrived)(arrived)).await;
    match shown {
        Ok(Ok(())) => Json(json!({})).into_response(),
        Ok(Err(e)) => no(StatusCode::INTERNAL_SERVER_ERROR, &e),
        Err(e) => no(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

/// The app takes a file it was told about.
pub async fn parcel(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> Response {
    let found = {
        let all = lock(&app.bridge.parcels);
        let mine = all.iter().find(|p| p.id == id && p.good());
        mine.and_then(|p| match &p.what {
            What::File { source, .. } => Some((p.phone.clone(), source.clone())),
            _ => None,
        })
    };
    let Some((_, source)) = found.filter(|(phone, _)| app.shares() && app.known.has(phone)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (size, body) = match source {
        Source::Memory(bytes) => (bytes.len() as u64, Body::from(bytes.to_vec())),
        Source::Disk(path) => {
            let Ok(file) = tokio::fs::File::open(&path).await else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let Ok(about) = file.metadata().await else {
                return StatusCode::NOT_FOUND.into_response();
            };
            // It may grow while it goes.
            let pieces = futures_util::stream::unfold(file.take(about.len()), async |mut file| {
                let mut piece = vec![0; PIECE];
                match file.read(&mut piece).await {
                    Ok(0) => None,
                    Ok(n) => {
                        piece.truncate(n);
                        Some((Ok(piece), file))
                    }
                    Err(e) => Some((Err(e), file)),
                }
            });
            (about.len(), Body::from_stream(pieces))
        }
    };
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
            (header::CONTENT_LENGTH, size.to_string()),
        ],
        body,
    )
        .into_response()
}

// From here on only from this PC.

#[derive(Deserialize)]
pub struct Send {
    /// Without it: the one that is connected.
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    files: Vec<PathBuf>,
    #[serde(default)]
    text: String,
    /// What was copied last.
    #[serde(default)]
    copied: bool,
    /// The user chooses the files.
    #[serde(default)]
    choose: bool,
}

fn words(text: &str) -> Result<What, Oops> {
    let text = text.trim();
    if text.is_empty() {
        return Err(oops(tr!("There is nothing to send")));
    }
    if text.len() > TEXT_MOST {
        return Err(oops(tr!("The text is too long")));
    }
    let text = text.to_owned();
    Ok(match is_link(&text) {
        true => What::Link { text },
        false => What::Text { text },
    })
}

fn files(paths: Vec<PathBuf>) -> Result<Vec<What>, Oops> {
    let one = |path: PathBuf| {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let about =
            std::fs::metadata(&path).map_err(|_| oops(tr!("Can't read {file}", file = name)))?;
        if !about.is_file() {
            return Err(oops(tr!(
                "{file} is a folder: make a zip file of it first",
                file = name
            )));
        }
        Ok(What::File {
            name,
            size: about.len(),
            source: Source::Disk(path),
        })
    };
    paths.into_iter().map(one).collect()
}

/// The phone to send to: the one chosen, or the one connected, or the last one approved.
fn whom(app: &App, chosen: Option<&str>) -> Result<(String, String), Oops> {
    let known = app.known.list();
    let found = match chosen {
        Some(id) => known.iter().find(|p| p.id == id),
        None => known
            .iter()
            .rev()
            .find(|p| app.bridge.takes(&p.id))
            .or(known.last()),
    };
    let found = found.ok_or_else(|| oops(tr!("No phone has been approved yet")))?;
    Ok((found.id.clone(), found.name.clone()))
}

pub async fn send(
    State(app): State<Arc<App>>,
    Json(what): Json<Send>,
) -> Result<Json<Value>, Oops> {
    if !app.shares() {
        return Err(oops(tr!(
            "First turn on “Share between phone and PC” in the Studio, in System"
        )));
    }
    let (phone, name) = whom(&app, what.phone.as_deref())?;
    let mut list = Vec::new();
    if what.choose {
        let Some(chosen) = crate::api::choose_files().await? else {
            return Ok(Json(json!({ "said": null })));
        };
        list.extend(blocking(move || files(chosen)).await??);
    }
    if what.copied {
        use nexus_bar::post::Copied;
        match blocking(nexus_bar::post::copied).await? {
            Some(Copied::Text(text)) => list.push(words(&text)?),
            Some(Copied::Files(paths)) => list.extend(blocking(move || files(paths)).await??),
            Some(Copied::Picture(png)) => list.push(What::File {
                name: format!("{}.png", tr!("Picture")),
                size: png.len() as u64,
                source: Source::Memory(png.into()),
            }),
            None => return Err(oops(tr!("There is nothing copied that can be sent"))),
        }
    }
    if !what.text.trim().is_empty() {
        list.push(words(&what.text)?);
    }
    list.extend(blocking(move || files(what.files)).await??);
    if list.is_empty() {
        return Err(oops(tr!("There is nothing to send")));
    }
    app.bridge.put(&phone, list)?;
    let said = if app.bridge.takes(&phone) {
        tr!("Sent to {name}", name = name)
    } else if app.phones().keys().any(|k| k.1 == phone) {
        tr!(
            "To receive, {name} needs the new version of the Nexus app: update it from the phone",
            name = name
        )
    } else {
        tr!(
            "{name} isn’t connected: it gets it as soon as it opens Nexus",
            name = name
        )
    };
    Ok(Json(json!({ "said": said })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_phone_stay_in_their_folder() {
        for (given, kept) in [
            ("photo.jpg", "photo.jpg"),
            ("../../Startup/evil.lnk", "evil.lnk"),
            ("C:\\Windows\\win.ini", "win.ini"),
            ("a:b?.txt", "a_b_.txt"),
            ("con.txt", "file con.txt"),
            ("con.tar.gz", "file con.tar.gz"),
            ("..", "file"),
            ("", "file"),
            (".profile", ".profile"),
            ("notes. ", "notes"),
            ("gpj.\u{202e}exe", "gpj.exe"),
        ] {
            assert_eq!(safe(given), kept, "{given}");
        }
        assert_eq!(
            safe(&format!("{}.jpg", "é".repeat(300))).chars().count(),
            104
        );
        assert_eq!(numbered("a.tar.gz", 2), "a.tar (2).gz");
        assert_eq!(numbered("notes", 3), "notes (3)");
        assert_eq!(numbered("notes", 1), "notes");
    }

    #[test]
    fn only_web_addresses_are_opened() {
        assert!(is_link("https://example.com/a?b=c#d"));
        assert!(is_link("HTTP://192.168.1.2:8100"));
        for bad in [
            "file:///c:/windows",
            "javascript:alert(1)",
            "https://",
            "http://a b",
            "look at https://example.com",
            "https://a\"b",
            "\\\\server\\share",
        ] {
            assert!(!is_link(bad), "{bad}");
        }
    }
}
