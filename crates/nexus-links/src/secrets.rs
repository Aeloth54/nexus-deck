//! Passwords and tokens, encrypted by Windows for this user (DPAPI): copied elsewhere, the file
//! won't open.

use crate::{LinkError, fail};
use nexus_text::tr;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Secret {
    HomeUrl,
    HomeToken,
    SpotifyClient,
    SpotifyRefresh,
    SpotifyUser,
    ObsHost,
    ObsPassword,
    PhoneHost,
    PhonePassword,
    /// The phone to send the commands to, by the name it gave itself.
    PhoneId,
    /// The connected calendars with their links: see `agenda.rs`.
    Calendars,
    /// The API key for Claude.
    ClaudeKey,
}

impl Secret {
    pub fn is_public(self) -> bool {
        matches!(
            self,
            Self::HomeUrl
                | Self::SpotifyClient
                | Self::SpotifyUser
                | Self::ObsHost
                | Self::PhoneHost
        )
    }

    /// Cleans and checks what the user writes.
    pub(crate) fn check(self, value: &str) -> Result<String, LinkError> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(String::new());
        }
        if value.len() > 4096 || value.chars().any(char::is_control) {
            return fail(tr!("Invalid value"));
        }
        match self {
            Self::HomeUrl => {
                let value = if value.contains("://") {
                    value.to_owned()
                } else {
                    format!("http://{value}")
                };
                match reqwest::Url::parse(&value) {
                    Ok(url) if matches!(url.scheme(), "http" | "https") && url.has_host() => {
                        Ok(url.origin().ascii_serialization())
                    }
                    _ => fail(tr!(
                        "Invalid Home Assistant address, for example http://192.168.1.10:8123"
                    )),
                }
            }
            Self::SpotifyClient => {
                let value = value.to_lowercase();
                let valid = value.len() == 32 && value.chars().all(|c| c.is_ascii_hexdigit());
                if valid {
                    Ok(value)
                } else {
                    fail(tr!("The Spotify Client ID has 32 letters and digits"))
                }
            }
            Self::PhoneHost if value.parse::<std::net::IpAddr>().is_err() => {
                fail(tr!("Invalid phone address, for example 192.168.1.20"))
            }
            Self::ObsHost => {
                let valid = value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c));
                if valid {
                    Ok(value.to_owned())
                } else {
                    fail(tr!("Invalid OBS address, for example localhost:4455"))
                }
            }
            _ => Ok(value.to_owned()),
        }
    }
}

/// Extension of the backup, always the same as the file.
const TWIN: &str = "copy";

pub struct Secrets {
    file: Option<PathBuf>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    values: BTreeMap<Secret, String>,
    /// The file is there but won't open: until it can be read it must not be lost.
    damaged: bool,
}

/// `None`: the file is there but won't open, and neither will its backup.
fn read(file: &Path) -> Option<BTreeMap<Secret, String>> {
    let open = |path: &Path| {
        let plain = crypt(&std::fs::read(path).ok()?, false)?;
        serde_json::from_slice(&plain).ok()
    };
    if matches!(file.try_exists(), Ok(false)) {
        return Some(BTreeMap::new());
    }
    open(file).or_else(|| {
        let found = open(&file.with_extension(TWIN))?;
        tracing::warn!("the secrets file won't open: using its backup");
        Some(found)
    })
}

/// The content is on disk before the swap: if the power fails the earlier file remains.
fn write(file: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = file.with_extension("new");
    let mut out = std::fs::File::create(&new)?;
    out.write_all(data)?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&new, file)
}

impl Secrets {
    /// Without a file they stay only in memory, for tests.
    pub fn open(file: Option<PathBuf>) -> Self {
        let mut inner = Inner::default();
        if let Some(file) = &file {
            match read(file) {
                Some(values) => inner.values = values,
                None => {
                    tracing::error!("the secrets file won't open: leaving it as it is");
                    inner.damaged = true;
                }
            }
            let twin = file.with_extension(TWIN);
            // Whoever comes from a version without the backup gets it right away.
            if !inner.damaged
                && !twin.exists()
                && let Ok(data) = std::fs::read(file)
                && let Err(e) = write(&twin, &data)
            {
                tracing::warn!("secrets backup not written: {e}");
            }
        }
        Self {
            file,
            inner: Mutex::new(inner),
        }
    }

    pub fn get(&self, secret: Secret) -> Option<String> {
        self.lock().values.get(&secret).cloned()
    }

    pub fn has(&self, secret: Secret) -> bool {
        self.get(secret).is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The user wrote it: if the file won't open it starts over, setting it aside.
    pub fn set(&self, secret: Secret, value: &str) -> Result<(), LinkError> {
        self.put(secret, value, true)
    }

    /// Nexus found it out by itself: it's not worth a file that can't be read.
    pub fn learn(&self, secret: Secret, value: &str) -> Result<(), LinkError> {
        self.put(secret, value, false)
    }

    fn put(&self, secret: Secret, value: &str, asked: bool) -> Result<(), LinkError> {
        let mut inner = self.lock();
        if let Some(file) = self.file.as_ref().filter(|_| inner.damaged) {
            match read(file) {
                // It was busy only for a moment.
                Some(values) => inner.values = values,
                None if asked => std::fs::rename(file, file.with_extension("damaged"))
                    .map_err(|e| LinkError(tr!("The credentials won't open: {e}", e = e)))?,
                None => return fail(tr!("the saved credentials won't open")),
            }
            inner.damaged = false;
        }
        let mut next = inner.values.clone();
        if value.is_empty() {
            next.remove(&secret);
        } else {
            next.insert(secret, value.to_owned());
        }
        if next == inner.values {
            return Ok(());
        }
        if let Some(file) = &self.file {
            let write = || {
                let plain = serde_json::to_vec(&next)?;
                let data = crypt(&plain, true)
                    .ok_or_else(|| std::io::Error::other(tr!("Windows can't encrypt")))?;
                write(file, &data)?;
                // Same as the original, so a removed value disappears from here too.
                write(&file.with_extension(TWIN), &data)
            };
            write().map_err(|e| LinkError(tr!("Can't save the credentials: {e}", e = e)))?;
        }
        inner.values = next;
        Ok(())
    }
}

fn crypt(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows reads `input` and allocates `output`, which is copied and freed here.
    unsafe {
        let done = if protect {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        done.ok()?;
        let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Some(copy)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn secrets_come_back_but_cannot_be_read_in_the_file() {
        let file = std::env::temp_dir().join(format!("nexus-segreti-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        Secrets::open(Some(file.clone()))
            .set(Secret::HomeToken, "parola-segreta")
            .unwrap();
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.windows(7).any(|w| w == b"segreta"));
        let again = Secrets::open(Some(file.clone()));
        assert_eq!(
            again.get(Secret::HomeToken).as_deref(),
            Some("parola-segreta")
        );
        again.set(Secret::HomeToken, "").unwrap();
        assert!(!Secrets::open(Some(file.clone())).has(Secret::HomeToken));
        std::fs::remove_file(file.with_extension(TWIN)).unwrap();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_damaged_file_is_not_lost() {
        let dir = std::env::temp_dir().join(format!("nexus-rovinati-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("secrets.bin");
        let open = || Secrets::open(Some(file.clone()));
        open().set(Secret::HomeToken, "parola").unwrap();
        let good = std::fs::read(&file).unwrap();

        std::fs::write(&file, "rotto").unwrap();
        assert!(open().has(Secret::HomeToken), "the copy is there");

        std::fs::write(file.with_extension(TWIN), "rotta").unwrap();
        let lost = open();
        assert!(!lost.has(Secret::HomeToken));
        assert!(lost.learn(Secret::PhoneHost, "192.168.1.20").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"rotto", "stays as it is");

        // It becomes readable again: the new value joins the earlier ones.
        std::fs::write(&file, &good).unwrap();
        lost.learn(Secret::PhoneHost, "192.168.1.20").unwrap();
        assert!(lost.has(Secret::HomeToken) && open().has(Secret::HomeToken));

        // It doesn't come back: whoever reconnects starts over, and the old file stays aside.
        std::fs::write(&file, "rotto").unwrap();
        std::fs::write(file.with_extension(TWIN), "rotta").unwrap();
        open().set(Secret::HomeToken, "nuova").unwrap();
        assert_eq!(open().get(Secret::HomeToken).as_deref(), Some("nuova"));
        assert_eq!(
            std::fs::read(file.with_extension("damaged")).unwrap(),
            b"rotto"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn addresses_are_checked() {
        assert_eq!(
            Secret::HomeUrl.check("192.168.1.10:8123/lovelace").unwrap(),
            "http://192.168.1.10:8123"
        );
        assert_eq!(
            Secret::HomeUrl.check("https://casa.example/").unwrap(),
            "https://casa.example"
        );
        assert!(Secret::HomeUrl.check("file:///c:/x").is_err());
        assert!(Secret::SpotifyClient.check("abc").is_err());
        assert!(Secret::PhoneHost.check("192.168.1.1/x").is_err());
        assert!(Secret::ObsHost.check("a@b").is_err());
    }
}
