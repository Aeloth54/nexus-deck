//! Updates from the releases published on GitHub. Every installer is signed with a key that isn't
//! on GitHub: whoever got into the account could not get their own program installed.

use crate::engine::home;
use base64::prelude::{BASE64_STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use nexus_server::{App, Ask, News, Update};
use nexus_text::tr;
use serde::Deserialize;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// Those who build their own version put their repository here, and their key in
/// `updates.pub`.
const REPO: &str = match option_env!("NEXUS_REPO") {
    Some(repo) => repo,
    None => "Aeloth54/nexus-deck",
};
/// The public part of the key, as `cargo tauri signer generate` writes it.
const KEY: &str = include_str!("../updates.pub");
/// The installer is a few megabytes: anything bigger isn't it.
const FILE_MAX: u64 = 200 * 1024 * 1024;
/// How long the installer may take to close this Nexus.
const INSTALL_WAIT: Duration = Duration::from_secs(120);
const CHECK_EVERY: Duration = Duration::from_secs(4 * 3600);
/// After a failed download.
const AGAIN: Duration = Duration::from_secs(30 * 60);
/// It updates by itself when nobody has been using the PC for a while.
const IDLE: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, PartialEq)]
struct Release {
    version: String,
    file: Asset,
    signature: Asset,
}

/// What GitHub answers.
#[derive(Deserialize)]
struct Found {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|n| n.parse().ok()).collect()
}

/// The latest versions and the one to install, if there is one newer than `current`.
fn newer(answer: &str, current: &str) -> Result<(Vec<News>, Option<Release>), String> {
    let found: Vec<Found> =
        serde_json::from_str(answer).map_err(|_| tr!("GitHub gave an unexpected answer"))?;
    let mut all: Vec<_> = found
        .into_iter()
        .filter(|f| !f.draft && !f.prerelease)
        .filter_map(|f| {
            let version = f.tag_name.trim_start_matches('v').to_owned();
            Some((numbers(&version)?, version, f))
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    let news = all.iter().take(5).map(|(_, version, f)| News {
        version: version.clone(),
        text: f.body.clone().unwrap_or_default(),
    });
    let news = news.collect();
    let Some((new, version, found)) = all.into_iter().next() else {
        return Err(tr!("No release has been published yet").into());
    };
    if numbers(current).is_none_or(|old| new <= old) {
        return Ok((news, None));
    }
    let name = format!("Nexus_{version}_x64-setup.exe");
    let asset = |name: &str| found.assets.iter().find(|a| a.name == name).cloned();
    let (Some(file), Some(signature)) = (asset(&name), asset(&format!("{name}.sig"))) else {
        return Err(tr!("The new version has no signed installer").into());
    };
    let release = Release {
        version,
        file,
        signature,
    };
    Ok((news, Some(release)))
}

/// The installer is the signed one, and the signature is for this version: not for an older one.
fn signed(key: &str, name: &str, data: &[u8], signature: &str) -> bool {
    let text = |coded: &str| {
        let plain = BASE64_STANDARD.decode(coded.trim()).ok()?;
        String::from_utf8(plain).ok()
    };
    let check = || {
        let key = PublicKey::decode(&text(key)?).ok()?;
        let signature = Signature::decode(&text(signature)?).ok()?;
        key.verify(data, &signature, false).ok()?;
        let name = format!("file:{name}");
        let mut about = signature.trusted_comment().split('\t');
        about.any(|part| part == name).then_some(())
    };
    check().is_some()
}

/// `None`: to those without GitHub access it says the repository doesn't exist.
fn fetch(url: &str) -> Result<Option<Vec<u8>>, String> {
    let lost = |e: reqwest::Error| {
        tracing::warn!("GitHub: {}", e.without_url());
        tr!("GitHub is not responding").to_owned()
    };
    let http = reqwest::blocking::Client::builder()
        .user_agent("Nexus")
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(lost)?;
    let answer = http.get(url).send().map_err(lost)?;
    if answer.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let answer = answer.error_for_status().map_err(lost)?;
    let mut data = Vec::new();
    answer
        .take(FILE_MAX + 1)
        .read_to_end(&mut data)
        .map_err(|_| tr!("GitHub is not responding"))?;
    if data.len() as u64 > FILE_MAX {
        return Err(tr!("The downloaded file is too large").into());
    }
    Ok(Some(data))
}

/// A private repository needs the access already on the PC: there is no key inside Nexus.
fn gh(args: &[&str]) -> Result<Vec<u8>, String> {
    let answer = Command::new("gh")
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|_| tr!("Can't find the Nexus releases on GitHub"))?;
    if answer.status.success() {
        return Ok(answer.stdout);
    }
    let why = String::from_utf8_lossy(&answer.stderr);
    tracing::warn!("gh: {}", why.trim());
    Err(if why.contains("auth login") {
        tr!("GitHub CLI is not signed in: open a terminal and type \"gh auth login\"")
    } else {
        tr!("GitHub is not responding")
    }
    .into())
}

fn releases() -> Result<String, String> {
    let path = format!("repos/{REPO}/releases?per_page=10");
    let answer = match fetch(&format!("https://api.github.com/{path}"))? {
        Some(answer) => answer,
        None => gh(&["api", &path])?,
    };
    String::from_utf8(answer).map_err(|_| tr!("GitHub gave an unexpected answer").into())
}

fn asset(release: &Release, asset: &Asset) -> Result<Vec<u8>, String> {
    if let Some(data) = fetch(&asset.browser_download_url)? {
        return Ok(data);
    }
    let tag = format!("v{}", release.version);
    let args = ["release", "download", &tag, "-R", REPO, "-O", "-", "-p"];
    gh(&[&args[..], &[&asset.name]].concat())
}

fn download(release: &Release) -> Result<PathBuf, String> {
    let signature = asset(release, &release.signature)?;
    let data = asset(release, &release.file)?;
    let signature = String::from_utf8_lossy(&signature);
    if !signed(KEY, &release.file.name, &data, &signature) {
        return Err(tr!(
            "The downloaded file is not signed by the Nexus publisher: it won't be installed"
        )
        .into());
    }
    let folder = std::env::temp_dir().join("nexus-update");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(&release.file.name);
    std::fs::write(&file, data).map_err(|e| e.to_string())?;
    Ok(file)
}

/// The installer closes Nexus, replaces it and opens it again.
fn launch(file: &Path, hidden: bool) -> Result<Child, String> {
    let args = if hidden { crate::tray::HIDDEN } else { "" };
    Command::new(file)
        .raw_arg(format!("/S /UPDATE /R /ARGS {args}"))
        .spawn()
        .map_err(|e| tr!("The installer won't start: {e}", e = e))
}

#[derive(Default)]
struct Inner {
    shown: Update,
    ready: Option<Release>,
}

#[derive(Clone, Default)]
pub struct Updates(Arc<Mutex<Inner>>);

impl Updates {
    /// It blocks: it asks GitHub or downloads.
    pub fn ask(&self, ask: Ask) -> Update {
        match ask {
            Ask::Show => {}
            Ask::Check => self.check(),
            Ask::Install => self.install(false),
        }
        self.inner().shown.clone()
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn check(&self) {
        let found = releases().and_then(|a| newer(&a, env!("CARGO_PKG_VERSION")));
        let mut inner = self.inner();
        inner.shown.checked = true;
        inner.shown.error = found.as_ref().err().cloned();
        if let Ok((news, found)) = found {
            inner.shown.news = news;
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            inner.shown.when = now.ok().map(|d| d.as_secs());
            inner.shown.version = found.as_ref().map(|r| r.version.clone());
            inner.ready = found;
        }
    }

    fn install(&self, hidden: bool) {
        let release = {
            let mut inner = self.inner();
            let Some(release) = inner.ready.clone().filter(|_| !inner.shown.installing) else {
                return;
            };
            inner.shown.installing = true;
            inner.shown.error = None;
            release
        };
        tracing::info!("updating to version {}", release.version);
        let done = download(&release).and_then(|file| {
            // Only for now: if the network is missing it's not this version's fault.
            if let Some(note) = tried() {
                let _ = std::fs::write(note, &release.version);
            }
            launch(&file, hidden)
        });
        let installer = match done {
            Ok(installer) => installer,
            Err(e) => return self.failed(e),
        };
        // If all goes well this Nexus is closed first: whoever gets to the end wasn't updated.
        let own = self.clone();
        std::thread::spawn(move || {
            let mut installer = installer;
            let start = Instant::now();
            while start.elapsed() < INSTALL_WAIT && matches!(installer.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_secs(1));
            }
            std::thread::sleep(Duration::from_secs(5));
            own.failed(tr!("The installer didn't finish: try again, or restart the PC").into());
        });
    }

    fn failed(&self, why: String) {
        tracing::error!("update: {why}");
        let mut inner = self.inner();
        inner.shown.error = Some(why);
        inner.shown.installing = false;
    }

    /// Checks now and then and, if allowed, updates while nobody uses the PC.
    pub fn watch(self, app: Arc<App>) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(60));
            let mut last = None::<Instant>;
            let mut installed = None::<Instant>;
            loop {
                if last.is_none_or(|t| t.elapsed() > CHECK_EVERY) {
                    self.check();
                    last = Some(Instant::now());
                }
                let version = self.inner().ready.as_ref().map(|r| r.version.clone());
                // A version that failed to install isn't tried forever: the button is still there.
                let failed = tried().and_then(|f| std::fs::read_to_string(f).ok());
                let playing = !app.desk.apps.subscribe().borrow().games.is_empty();
                let wanted = app.desk.settings().borrow().auto_update;
                let rested = installed.is_none_or(|t| t.elapsed() > AGAIN);
                if version.is_some()
                    && version != failed
                    && wanted
                    && rested
                    && !playing
                    && idle() > IDLE
                {
                    installed = Some(Instant::now());
                    self.install(true);
                }
                std::thread::sleep(Duration::from_secs(60));
            }
        });
    }
}

fn tried() -> Option<PathBuf> {
    Some(home().ok()?.join("update.txt"))
}

/// How long since anyone touched mouse and keyboard.
fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the structure declares its size and lives for the whole call.
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    // SAFETY: no pointers.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(now.wrapping_sub(last.dwTime).into())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const NAME: &str = "Nexus_9.9.9_x64-setup.exe";

    fn answer(tag: &str, files: &[&str]) -> String {
        let assets = files.iter().map(|name| {
            serde_json::json!({ "name": name, "browser_download_url": format!("https://x/{name}") })
        });
        serde_json::json!([
            { "tag_name": "v10.0.0", "prerelease": true },
            { "tag_name": "v0.1.2", "body": null },
            { "tag_name": tag, "body": "News", "assets": assets.collect::<Vec<_>>() },
        ])
        .to_string()
    }

    #[test]
    fn only_a_newer_signed_version_counts() {
        let sig = format!("{NAME}.sig");
        let good = answer("v9.9.9", &[NAME, &sig]);
        let (news, found) = newer(&good, "0.1.25").unwrap();
        assert_eq!(found.unwrap().version, "9.9.9");
        let versions: Vec<_> = news.iter().map(|n| n.version.as_str()).collect();
        assert_eq!(versions, ["9.9.9", "0.1.2"]);
        assert_eq!(newer(&good, "9.9.9").unwrap().1, None);
        assert_eq!(newer(&good, "9.10.0").unwrap().1, None);
        assert!(newer(&answer("v9.9.9", &[NAME]), "0.1.25").is_err());
        assert!(newer("[]", "0.1.25").is_err() && newer("boh", "0.1.25").is_err());
    }

    #[test]
    fn only_what_is_signed_gets_installed() {
        let (key, sig) = (
            include_str!("../testdata/test.pub"),
            include_str!("../testdata/test.sig"),
        );
        assert!(signed(key, NAME, b"prova", sig));
        assert!(!signed(key, NAME, b"altro", sig));
        assert!(!signed(key, "Nexus_10.0.0_x64-setup.exe", b"prova", sig));
        assert!(!signed(KEY, NAME, b"prova", sig), "a different key");
        assert!(!signed(key, NAME, b"prova", ""));
        let own = BASE64_STANDARD.decode(KEY.trim()).unwrap();
        assert!(PublicKey::decode(&String::from_utf8(own).unwrap()).is_ok());
    }
}
