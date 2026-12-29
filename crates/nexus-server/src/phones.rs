//! The approved phones. Each has a key of its own, which travels only once: when the Studio
//! approves it. Then phone and PC prove they have it without sending it.

use crate::access::new_key;
use hmac::{Hmac, KeyInit, Mac};
use nexus_config::store;
use nexus_text::tr;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;
use tokio::sync::watch;

#[derive(Clone, Serialize, Deserialize)]
struct Phone {
    id: String,
    key: String,
    name: String,
    /// When it was approved, in seconds since 1970.
    since: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Saved {
    /// Secret part of the addresses of personal icons and backgrounds.
    files: String,
    phones: Vec<Phone>,
}

/// What the Studio may see: no keys.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Known {
    pub id: String,
    pub name: String,
    pub since: u64,
}

pub struct Phones {
    /// `None` in tests: nothing is saved.
    file: Option<PathBuf>,
    saved: Mutex<Saved>,
    changed: watch::Sender<()>,
}

/// The id a phone gives itself: 32 hexadecimal digits.
pub fn valid(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn tidy(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    match name.trim() {
        "" => tr!("Phone").into(),
        name => name.into(),
    }
}

fn sign(key: &str, text: &str) -> String {
    #[allow(clippy::expect_used)]
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC takes any key");
    mac.update(text.as_bytes());
    let print = mac.finalize().into_bytes();
    print.iter().map(|b| format!("{b:02x}")).collect()
}

impl Phones {
    pub fn open(file: Option<PathBuf>) -> Result<Self, String> {
        let good = |text: &str| serde_json::from_str::<Saved>(text).is_ok();
        let mut saved = Saved::default();
        if let Some(file) = &file {
            if store::mend_twin(file, good).map_err(|e| e.to_string())? {
                tracing::warn!("the phone list was damaged: restored from its backup");
            }
            match std::fs::read_to_string(file) {
                Ok(text) => saved = serde_json::from_str(&text).unwrap_or_default(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                // A file that is only busy is no reason to start from scratch: all would have to be
                // approved again.
                Err(e) if e.kind() != std::io::ErrorKind::InvalidData => {
                    return Err(tr!("Can't read {file}: {e}", file = file.display(), e = e));
                }
                Err(_) => {}
            }
        }
        let new = saved.files.is_empty();
        if new {
            saved.files = new_key().map_err(|e| e.to_string())?;
        }
        let phones = Self {
            file,
            saved: Mutex::new(saved),
            changed: watch::Sender::default(),
        };
        if new {
            phones.save(&phones.saved())?;
        }
        Ok(phones)
    }

    fn saved(&self) -> MutexGuard<'_, Saved> {
        self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, saved: &Saved) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let text = serde_json::to_string_pretty(saved).map_err(|e| e.to_string())?;
        store::write_twice(file, &text).map_err(|e| e.to_string())
    }

    fn change(&self, edit: impl FnOnce(&mut Saved)) -> Result<(), String> {
        let mut saved = self.saved();
        let mut new = saved.clone();
        edit(&mut new);
        self.save(&new)?;
        *saved = new;
        drop(saved);
        self.changed.send_replace(());
        Ok(())
    }

    /// Approved by the Studio: returns its key, new even if there already was one.
    pub fn approve(&self, id: &str, name: &str) -> Result<String, String> {
        let key = new_key().map_err(|e| e.to_string())?;
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let phone = Phone {
            id: id.into(),
            key: key.clone(),
            name: tidy(name),
            since: since.map_or(0, |d| d.as_secs()),
        };
        self.change(|s| {
            s.phones.retain(|p| p.id != id);
            s.phones.push(phone);
        })?;
        Ok(key)
    }

    /// The name the Studio gives it.
    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let name = tidy(name);
        self.change(|s| {
            for phone in s.phones.iter_mut().filter(|p| p.id == id) {
                phone.name.clone_from(&name);
            }
        })
    }

    /// `None`: all of them.
    pub fn forget(&self, id: Option<&str>) -> Result<(), String> {
        self.change(|s| s.phones.retain(|p| id.is_some_and(|id| p.id != id)))
    }

    pub fn list(&self) -> Vec<Known> {
        let saved = self.saved();
        let known = saved.phones.iter().map(|p| Known {
            id: p.id.clone(),
            name: p.name.clone(),
            since: p.since,
        });
        known.collect()
    }

    pub fn has(&self, id: &str) -> bool {
        self.saved().phones.iter().any(|p| p.id == id)
    }

    /// Signs `text` with that phone's key; `None` if it isn't approved.
    pub fn sign(&self, id: &str, text: &str) -> Option<String> {
        let saved = self.saved();
        let phone = saved.phones.iter().find(|p| p.id == id)?;
        Some(sign(&phone.key, text))
    }

    pub fn right(&self, id: &str, text: &str, given: &str) -> bool {
        self.sign(id, text)
            .is_some_and(|s| s.as_bytes().ct_eq(given.as_bytes()).into())
    }

    pub fn files(&self) -> String {
        self.saved().files.clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_phone_has_its_key_and_is_forgotten_alone() {
        let file = std::env::temp_dir().join(format!("nexus-telefoni-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let phones = Phones::open(Some(file.clone())).unwrap();
        let (a, b) = ("a".repeat(32), "b".repeat(32));
        let key = phones.approve(&a, " Cucina\n ").unwrap();
        assert_ne!(key, phones.approve(&b, "").unwrap());
        let phones = Phones::open(Some(file.clone())).unwrap();
        let names: Vec<_> = phones.list().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Cucina", "Phone"]);
        assert!(phones.right(&a, "ciao", &sign(&key, "ciao")));
        assert!(
            !phones.right(&b, "ciao", &sign(&key, "ciao")),
            "belongs to another"
        );
        assert!(!phones.right(&a, "altro", &sign(&key, "ciao")));
        assert!(!phones.right(&a, "ciao", ""));
        phones.rename(&a, " Studio ").unwrap();
        assert_eq!(phones.list()[0].name, "Studio");
        assert!(phones.right(&a, "ciao", &sign(&key, "ciao")));
        phones.forget(Some(&a)).unwrap();
        assert!(!phones.has(&a) && phones.has(&b));
        phones.forget(None).unwrap();
        assert!(phones.list().is_empty());
        std::fs::remove_file(file.with_extension("copy")).unwrap();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_signature_is_the_standard_one() {
        // RFC 4231, case 2: the same test is in the interface and in the app.
        assert_eq!(
            sign("Jefe", "what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert!(valid(&"0a".repeat(16)) && !valid("0a") && !valid(&"0A".repeat(16)));
    }
}
