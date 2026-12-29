//! Starts the engine: configuration, connections and server.

use nexus_apps::Apps;
use nexus_audio::Audio;
use nexus_config::store;
use nexus_core::{Desk, Parts};
use nexus_extras::Extras;
use nexus_links::{Links, Services};
use nexus_screens::Screens;
use nexus_server::{App, Host, Phones};
use nexus_text::tr;
use std::error::Error;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

pub type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// Different from the Python app's 8000: the two can run together.
pub const PORT: u16 = 8100;

/// An empty board, for those who start from scratch.
const FIRST: &str = r#"{
  "schema_version": 3,
  "active_page": "Home",
  "top_bar": { "show": true, "items": [{ "type": "volume" }, { "type": "mic" }, { "type": "clock" }] },
  "audio_categories": {
    "master": { "name": "{master}", "icon": "fa-solid fa-volume-high", "targets": "" },
    "music": { "name": "{music}", "icon": "fa-solid fa-music", "targets": "spotify.exe" },
    "chat": { "name": "Chat", "icon": "fa-solid fa-headset", "targets": "discord.exe" },
    "games": { "name": "{games}", "icon": "fa-solid fa-gamepad", "targets": "" }
  },
  "pages": { "Home": { "rows": 4, "cols": 6, "buttons": [] } }
}"#;

#[derive(Clone)]
pub struct Options {
    pub port: u16,
    pub config: PathBuf,
    pub settings: PathBuf,
    /// `None`: as the settings say.
    pub lan: Option<bool>,
    pub faders: Option<bool>,
}

fn appdata() -> Outcome<PathBuf> {
    Ok(std::env::var_os("APPDATA")
        .ok_or("APPDATA is not set")?
        .into())
}

/// The Nexus folder.
pub fn home() -> Outcome<PathBuf> {
    Ok(appdata()?.join("Nexus"))
}

/// Where the installed Python app keeps its pages. Only read.
pub fn python_config() -> Outcome<PathBuf> {
    Ok(appdata()?
        .join("NexusDeck")
        .join("data")
        .join("config.json"))
}

/// The Nexus configuration. The first time it's copied from the Python app.
pub fn own_config() -> Outcome<PathBuf> {
    let file = home()?.join("config.json");
    if !file.exists() && !store::import(&python_config()?, &file)? {
        std::fs::create_dir_all(home()?)?;
        let names = [
            ("master", tr!("Master").to_owned()),
            ("music", tr!("Music").to_owned()),
            ("games", tr!("Games").to_owned()),
        ];
        std::fs::write(&file, nexus_text::fill(FIRST, &names))?;
    }
    Ok(file)
}

/// Up to 0.1.26 the files had Italian names. Without its files Nexus would start as if new, so it
/// doesn't start at all if one can't be renamed.
fn adopt(folder: &Path) -> std::io::Result<()> {
    let before = folder.join("impostazioni.json");
    let first = before.exists() && !folder.join("settings.json").exists();
    for (old, new) in [
        ("impostazioni.json", "settings.json"),
        ("impostazioni.copia", "settings.copy"),
        ("telefoni.json", "phones.json"),
        ("telefoni.copia", "phones.copy"),
        ("segreti.bin", "secrets.bin"),
        ("segreti.copia", "secrets.copy"),
        ("copie", "backups"),
        ("aggiornamento.txt", "update.txt"),
    ] {
        let (old, new) = (folder.join(old), folder.join(new));
        if !old.exists() || new.exists() {
            continue;
        }
        let mut tries = 10;
        while let Err(e) = std::fs::rename(&old, &new) {
            if tries == 0 {
                return Err(e);
            }
            tries -= 1;
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if first {
        stay_italian(&folder.join("settings.json"));
    }
    // The old folder stays: Windows may still be showing a picture from there.
    let used = folder.join("wallpapers").join("in-use.json");
    let before = folder.join("sfondi").join("in-uso.json");
    if before.exists() && !used.exists() {
        std::fs::create_dir_all(folder.join("wallpapers"))?;
        std::fs::copy(before, used)?;
    }
    Ok(())
}

/// Up to 0.1.26 there was only Italian: whoever comes from there doesn't find another language
/// because Windows has one.
fn stay_italian(settings: &Path) {
    let read = std::fs::read(settings).ok();
    let Some(mut all) = read.and_then(|t| serde_json::from_slice::<serde_json::Value>(&t).ok())
    else {
        return;
    };
    if let Some(fields) = all.as_object_mut() {
        fields.entry("language").or_insert("it".into());
        if let Err(e) = store::write(settings, &format!("{all:#}")) {
            tracing::warn!("language not kept: {e}");
        }
    }
}

/// The approved phones.
fn phones() -> Outcome<Phones> {
    let folder = home()?;
    std::fs::create_dir_all(&folder)?;
    // Up to 0.1.25 there was a single key for all: it no longer opens anything.
    for old in ["chiave.txt", "chiave.copia"] {
        let _ = std::fs::remove_file(folder.join(old));
    }
    Ok(Phones::open(Some(folder.join("phones.json")))?)
}

pub struct Engine {
    pub app: Arc<App>,
    listener: TcpListener,
    /// Reachable from the home network.
    lan: bool,
    /// What was damaged and how it was restored, to tell the user.
    pub mended: Vec<String>,
}

impl Engine {
    pub async fn open(options: Options, mut host: Host) -> Outcome<Self> {
        adopt(&home()?)?;
        let known = Arc::new(phones()?);
        let secrets = options.settings.with_file_name("secrets.bin");
        let mut mended = Vec::new();
        if let Some(time) = store::mend(&options.config)? {
            let ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(time);
            let minutes = ago.elapsed().map_or(0, |d| d.as_secs() / 60);
            let ago = match minutes {
                0..=1 => tr!("a moment ago").to_owned(),
                2..=119 => tr!("{minutes} minutes ago", minutes = minutes),
                120..=2879 => tr!("{hours} hours ago", hours = minutes / 60),
                _ => tr!("{days} days ago", days = minutes / 1440),
            };
            mended.push(tr!(
                "The pages were damaged: the backup from {ago} was restored.",
                ago = ago
            ));
        }
        if nexus_config::Settings::mend(&options.settings)? {
            mended.push(tr!("The settings were damaged: their backup was restored.").into());
        }
        for what in &mended {
            tracing::error!("{what}");
        }
        let saved = nexus_config::Settings::load(
            &options.settings,
            &nexus_config::Config::load(&options.config)?,
        )?;
        nexus_text::choose(saved.language.as_deref());
        let lan = options.lan.unwrap_or(saved.lan);
        let faders = options.faders.unwrap_or(saved.use_faders);
        let from = if lan {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        // The port first: if Nexus is already running nothing else is touched. On a restart the
        // previous one may take a moment to release it.
        let place = SocketAddr::from((from, options.port));
        let mut tries = 10;
        let listener = loop {
            match TcpListener::bind(place).await {
                Ok(listener) => break listener,
                Err(e) if tries > 0 && e.kind() == std::io::ErrorKind::AddrInUse => {
                    tries -= 1;
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(e) => {
                    return Err(tr!(
                        "Port {port} is in use: is Nexus already running? ({e})",
                        port = options.port,
                        e = e
                    )
                    .into());
                }
            }
        };
        let port = options.port;
        host.phone_address = Box::new(move || {
            crate::discover::home_address()
                .filter(|_| lan)
                .map(|ip| format!("http://{ip}:{port}/"))
        });
        host.home_address = Box::new(crate::discover::home_address);
        let parts = Parts {
            audio: Audio::start(),
            extras: Extras::start(),
            apps: Apps::start(),
            screens: Screens::start(home()?.join("wallpapers")),
            links: Links::start(secrets, Services::default()),
        };
        let desk = Desk::open(options.config, options.settings, parts, faders)?;
        Ok(Self {
            app: Arc::new(App::new(desk, known, options.port, host)),
            listener,
            lan,
            mended,
        })
    }

    pub async fn run(self) -> std::io::Result<()> {
        if self.lan {
            tokio::spawn(crate::discover::answer(
                SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, self.app.port),
                self.app.known.clone(),
            ));
        }
        nexus_server::serve(self.listener, self.app).await
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn files_with_the_old_names_are_kept() {
        let folder = std::env::temp_dir().join(format!("nexus-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for inside in ["copie", "sfondi"] {
            std::fs::create_dir_all(folder.join(inside)).unwrap();
        }
        for file in [
            "telefoni.json",
            "telefoni.copia",
            "segreti.bin",
            "copie/1.json",
            "sfondi/in-uso.json",
        ] {
            std::fs::write(folder.join(file), file).unwrap();
        }
        std::fs::write(folder.join("impostazioni.json"), r#"{"lan": true}"#).unwrap();
        // Whoever already has the new one keeps it.
        std::fs::write(folder.join("secrets.bin"), "new").unwrap();
        adopt(&folder).unwrap();
        adopt(&folder).unwrap();
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&read("settings.json")).unwrap();
        assert_eq!(settings, serde_json::json!({"lan": true, "language": "it"}));
        assert_eq!(read("phones.json"), "telefoni.json");
        assert_eq!(read("phones.copy"), "telefoni.copia");
        assert_eq!(read("secrets.bin"), "new");
        assert_eq!(read("backups/1.json"), "copie/1.json");
        assert_eq!(read("wallpapers/in-use.json"), "sfondi/in-uso.json");
        assert!(!folder.join("impostazioni.json").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
