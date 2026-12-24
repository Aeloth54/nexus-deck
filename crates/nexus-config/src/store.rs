//! The Nexus configuration on disk: a copy all its own, with earlier saves.

use crate::{Config, ConfigError};
use nexus_text::tr;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const FOLDER: &str = "backups";
const KEEP: usize = 30;
/// While editing it's saved all the time: one backup every ten minutes is enough.
const EVERY_S: u64 = 600;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Backup {
    pub name: String,
    /// Seconds since 1970.
    pub time: u64,
}

/// A backup and what changes compared with the previous one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Version {
    #[serde(flatten)]
    pub copy: Backup,
    /// `None`: it's the oldest, or one of the two can't be read.
    pub changes: Option<Vec<String>>,
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> ConfigError {
    move |source| ConfigError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// First time: copies pages, icons and backgrounds from the Python app, which stays as it is.
/// `true` if it copied.
pub fn import(from: &Path, to: &Path) -> Result<bool, ConfigError> {
    if to.exists() || !from.exists() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(from).map_err(io(from))?;
    check(&text)?;
    let (Some(source), Some(target)) = (from.parent(), to.parent()) else {
        return Ok(false);
    };
    std::fs::create_dir_all(target).map_err(io(target))?;
    for folder in ["icons", "backgrounds"] {
        copy(&source.join(folder), &target.join(folder)).map_err(io(&source.join(folder)))?;
    }
    if source.join("apps.json").is_file() {
        std::fs::copy(source.join("apps.json"), target.join("apps.json")).map_err(io(target))?;
    }
    write(to, &text)?;
    Ok(true)
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Writes next to it and then swaps: if the power fails the earlier file remains.
pub fn write(path: &Path, text: &str) -> Result<(), ConfigError> {
    let new = path.with_extension("new");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io(dir))?;
    }
    let fill = || {
        let mut out = std::fs::File::create(&new)?;
        out.write_all(text.as_bytes())?;
        // First to disk, then the swap: otherwise an empty file may remain.
        out.sync_all()
    };
    fill().map_err(io(&new))?;
    std::fs::rename(&new, path).map_err(io(path))
}

fn twin(path: &Path) -> PathBuf {
    path.with_extension("copy")
}

/// For files without earlier saves: an identical copy is always kept next to them.
pub fn write_twice(path: &Path, text: &str) -> Result<(), ConfigError> {
    write(path, text)?;
    write(&twin(path), text)
}

/// The file is there, can be read and is no good. If it's only busy it's left alone.
fn broken(path: &Path, good: impl Fn(&str) -> bool) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) => !good(&text),
        Err(e) => e.kind() == std::io::ErrorKind::InvalidData,
    }
}

/// Sets the damaged file aside and writes `text` in its place.
fn replace(path: &Path, text: &str) -> Result<(), ConfigError> {
    let mut aside = path.as_os_str().to_owned();
    aside.push(".damaged");
    std::fs::copy(path, &aside).map_err(io(path))?;
    write(path, text)
}

/// If the configuration is damaged it goes back to the last good backup. Returns when that is from.
pub fn mend(path: &Path) -> Result<Option<u64>, ConfigError> {
    // A newer format isn't a damaged file.
    if !broken(path, |t| {
        !matches!(Config::parse(t), Err(ConfigError::Json(_)))
    }) {
        return Ok(None);
    }
    for copy in backups(path) {
        let Ok(text) = read(&folder(path).join(&copy.name)) else {
            continue;
        };
        if check(&text).is_ok() {
            replace(path, &text)?;
            return Ok(Some(copy.time));
        }
    }
    Ok(None)
}

/// Like `mend`, for a file written with `write_twice`. `true` if it was damaged.
pub fn mend_twin(path: &Path, good: impl Fn(&str) -> bool) -> Result<bool, ConfigError> {
    let copy = std::fs::read_to_string(twin(path)).ok().filter(|t| good(t));
    if broken(path, &good) {
        if let Some(text) = copy {
            replace(path, &text)?;
            return Ok(true);
        }
    } else if copy.is_none()
        && let Ok(text) = std::fs::read_to_string(path)
    {
        write(&twin(path), &text)?;
    }
    Ok(false)
}

/// A configuration the deck can really show.
fn check(text: &str) -> Result<Config, ConfigError> {
    let config = Config::parse(text)?;
    let pages = config.pages()?;
    let bad = |text: String| Err(ConfigError::Invalid(text));
    if !pages.iter().any(|(_, p)| !p.hidden) {
        return bad(tr!("at least one visible page is needed").into());
    }
    for (name, page) in &pages {
        if name.trim().is_empty() || name.chars().any(char::is_control) || name.len() > 100 {
            return bad(tr!("a page has an invalid name").into());
        }
        if !(1..=20).contains(&page.rows) || !(1..=20).contains(&page.cols) {
            return bad(tr!(
                "page {name} must have 1 to 20 rows and columns",
                name = name
            ));
        }
    }
    Ok(config)
}

/// Hash of the text: whoever saves must start from the latest version.
pub fn revision(text: &str) -> String {
    // FNV-1a: it's enough to notice a change, it doesn't have to resist anyone.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{hash:016x}")
}

pub fn read(path: &Path) -> Result<String, ConfigError> {
    std::fs::read_to_string(path).map_err(io(path))
}

/// Saves and returns the configuration with the new hash.
pub fn save(path: &Path, value: &Value, expected: &str) -> Result<(Config, String), ConfigError> {
    let old = read(path)?;
    if revision(&old) != expected {
        return Err(ConfigError::Stale);
    }
    let text = serde_json::to_string_pretty(value)?;
    let config = check(&text)?;
    if text != old {
        let last = backups(path).first().map_or(0, |b| b.time);
        if now().saturating_sub(last) >= EVERY_S {
            keep(path, &old)?;
        }
        write(path, &text)?;
    }
    Ok((config, revision(&text)))
}

/// Restores a backup. The current one becomes a backup in turn.
pub fn restore(path: &Path, name: &str) -> Result<Config, ConfigError> {
    let text = read_copy(path, name)?;
    let config = check(&text)?;
    keep(path, &read(path)?)?;
    write(path, &text)?;
    Ok(config)
}

/// A backup of the configuration as it is now. `false` if the last one is already the same.
pub fn keep_now(path: &Path) -> Result<bool, ConfigError> {
    let text = read(path)?;
    let last = backups(path).into_iter().next();
    if last.is_some_and(|b| read(&folder(path).join(b.name)).is_ok_and(|t| t == text)) {
        return Ok(false);
    }
    keep(path, &text)?;
    Ok(true)
}

/// The file of a backup that really exists.
fn copy_file(path: &Path, name: &str) -> Result<PathBuf, ConfigError> {
    if !backups(path).iter().any(|b| b.name == name) {
        return Err(ConfigError::Invalid(tr!("backup not found").into()));
    }
    Ok(folder(path).join(name))
}

pub fn read_copy(path: &Path, name: &str) -> Result<String, ConfigError> {
    read(&copy_file(path, name)?)
}

pub fn remove_copy(path: &Path, name: &str) -> Result<(), ConfigError> {
    let file = copy_file(path, name)?;
    std::fs::remove_file(&file).map_err(io(&file))
}

/// The backups from the most recent, each with what changes from the previous one.
pub fn history(path: &Path) -> Vec<Version> {
    let mut found: Vec<(Backup, Option<Value>)> = backups(path)
        .into_iter()
        .map(|b| {
            let text = read(&folder(path).join(&b.name)).ok();
            (b, text.and_then(|t| serde_json::from_str(&t).ok()))
        })
        .collect();
    let mut newer = Vec::with_capacity(found.len());
    while !found.is_empty() {
        let (copy, value) = found.remove(0);
        let before = found.first().and_then(|(_, v)| v.as_ref());
        let changes = value
            .as_ref()
            .zip(before)
            .map(|(new, old)| changes(old, new));
        newer.push(Version { copy, changes });
    }
    newer
}

/// The differences between two configurations, in words.
fn changes(old: &Value, new: &Value) -> Vec<String> {
    let empty = serde_json::Map::new();
    let pages = |v: &'_ Value| v.get("pages").and_then(Value::as_object).cloned();
    let (before, after) = (
        pages(old).unwrap_or_else(|| empty.clone()),
        pages(new).unwrap_or_else(|| empty.clone()),
    );
    let mut gone: Vec<&String> = before.keys().filter(|k| !after.contains_key(*k)).collect();
    let mut said = Vec::new();
    for (name, page) in &after {
        match before.get(name) {
            Some(same) if same == page => {}
            Some(_) => said.push(tr!("Page {name} changed", name = name)),
            // Same content under another name: it was renamed.
            None => match gone.iter().position(|k| before.get(*k) == Some(page)) {
                Some(i) => said.push(tr!(
                    "Page {old} is now {name}",
                    old = gone.remove(i),
                    name = name
                )),
                None => said.push(tr!("Page {name} added", name = name)),
            },
        }
    }
    said.extend(
        gone.iter()
            .map(|name| tr!("Page {name} removed", name = name)),
    );
    if said.is_empty() && !before.keys().eq(after.keys()) {
        said.push(tr!("Page order changed").into());
    }
    let keys = |v: &Value| {
        v.as_object()
            .map_or_else(Vec::new, |m| m.keys().cloned().collect())
    };
    let mut others: Vec<String> = keys(old);
    others.extend(keys(new));
    for key in others {
        if key == "pages" || old.get(&key) == new.get(&key) {
            continue;
        }
        let what = match key.as_str() {
            "active_page" => tr!("Start page changed"),
            "audio_categories" => tr!("Audio groups changed"),
            "hardware_faders" | "hardware_faders_count" => tr!("Faders changed"),
            "game_profiles" => tr!("Game profiles changed"),
            "top_bar" => tr!("Top bar changed"),
            _ => tr!("Other settings changed"),
        };
        if !said.iter().any(|s| s == what) {
            said.push(what.into());
        }
    }
    said
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn folder(path: &Path) -> PathBuf {
    path.with_file_name(FOLDER)
}

fn keep(path: &Path, text: &str) -> Result<(), ConfigError> {
    // Two backups in the same second don't overwrite each other.
    let mut time = now();
    while folder(path).join(format!("config-{time}.json")).exists() {
        time += 1;
    }
    write(&folder(path).join(format!("config-{time}.json")), text)?;
    for old in backups(path).iter().skip(KEEP) {
        let _ = std::fs::remove_file(folder(path).join(&old.name));
    }
    Ok(())
}

/// From the most recent.
pub fn backups(path: &Path) -> Vec<Backup> {
    let entries = std::fs::read_dir(folder(path))
        .into_iter()
        .flatten()
        .flatten();
    let mut found: Vec<Backup> = entries
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let time = name
                .strip_prefix("config-")?
                .strip_suffix(".json")?
                .parse()
                .ok()?;
            Some(Backup { name, time })
        })
        .collect();
    found.sort_by_key(|b| std::cmp::Reverse(b.time));
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(name: &str) -> Value {
        json!({"schema_version": 3, "futuro": 1, "pages": {name: {"rows": 2, "cols": 2, "buttons": []}}})
    }

    #[test]
    fn differences_are_put_into_words() {
        let old = json!({"pages": {"A": {"rows": 1}, "B": {"rows": 2}, "C": {}}, "top_bar": 1, "x": 1, "y": 1});
        let new = json!({"pages": {"A": {"rows": 3}, "D": {"rows": 9}, "C": {}}, "top_bar": 2, "x": 2,
            "hardware_faders": {}, "hardware_faders_count": 6});
        assert_eq!(
            changes(&old, &new),
            [
                "Page A changed",
                "Page D added",
                "Page B removed",
                "Top bar changed",
                "Other settings changed",
                "Faders changed",
            ]
        );
        let turned = json!({"pages": {"B": {"rows": 2}, "A": {"rows": 1}, "C": {}}, "top_bar": 1, "x": 1, "y": 1});
        assert_eq!(changes(&old, &turned), ["Page order changed"]);
        assert!(changes(&old, &old).is_empty());
    }

    #[test]
    fn a_damaged_file_goes_back_to_the_last_good_backup() {
        let dir = std::env::temp_dir().join(format!("nexus-mend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("config.json");
        write(&file, &page("Buona").to_string()).unwrap();
        assert_eq!(mend(&file).unwrap(), None);
        keep(&file, &page("Buona").to_string()).unwrap();
        keep(&file, "the latest backup is broken too").unwrap();
        // As after a blackout: the length is right, the content isn't.
        std::fs::write(&file, [0; 64]).unwrap();
        assert!(mend(&file).unwrap().is_some());
        assert!(Config::load(&file).unwrap().pages.contains_key("Buona"));
        assert_eq!(
            std::fs::read(dir.join("config.json.damaged")).unwrap(),
            [0; 64]
        );
        let newer = r#"{"schema_version": 99, "pages": {}}"#;
        std::fs::write(&file, newer).unwrap();
        assert_eq!(mend(&file).unwrap(), None);
        assert_eq!(read(&file).unwrap(), newer, "newer, not damaged");

        let small = dir.join("chiave.txt");
        let good = |t: &str| t.len() == 4;
        std::fs::write(&small, "abcd").unwrap();
        assert!(!mend_twin(&small, good).unwrap(), "only makes the copy");
        std::fs::write(&small, "").unwrap();
        assert!(mend_twin(&small, good).unwrap());
        assert_eq!(read(&small).unwrap(), "abcd");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn import_save_and_go_back() {
        let dir = std::env::temp_dir().join(format!("nexus-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (old, new) = (
            dir.join("python/config.json"),
            dir.join("nexus/config.json"),
        );
        std::fs::create_dir_all(dir.join("python/icons/apps")).unwrap();
        std::fs::write(dir.join("python/icons/apps/a.png"), "x").unwrap();
        std::fs::write(&old, page("Home").to_string()).unwrap();
        assert!(import(&old, &new).unwrap());
        assert!(dir.join("nexus/icons/apps/a.png").is_file());
        assert!(!import(&old, &new).unwrap(), "only the first time");

        let first = revision(&read(&new).unwrap());
        let (config, second) = save(&new, &page("Nuova"), &first).unwrap();
        assert!(config.pages.contains_key("Nuova") && config.extra.contains_key("futuro"));
        assert!(matches!(
            save(&new, &page("Altra"), &first),
            Err(ConfigError::Stale)
        ));
        assert!(matches!(
            save(&new, &json!({"pages": {}}), &second),
            Err(ConfigError::Invalid(_))
        ));
        save(&new, &page("Terza"), &second).unwrap();
        let copies = backups(&new);
        assert_eq!(copies.len(), 1, "close saves: a single backup");

        assert!(restore(&new, "../python/config.json").is_err());
        assert!(
            restore(&new, &copies[0].name)
                .unwrap()
                .pages
                .contains_key("Home")
        );
        assert_eq!(
            backups(&new).len(),
            2,
            "the discarded version can be restored too"
        );
        assert!(keep_now(&new).unwrap());
        assert!(!keep_now(&new).unwrap(), "same as the last one: not needed");
        let all = history(&new);
        assert_eq!(all.len(), 3);
        assert_eq!(all[2].changes, None);
        assert_eq!(
            all[1].changes.as_deref(),
            Some(&["Page Home is now Terza".to_owned()][..])
        );
        assert!(remove_copy(&new, "../config.json").is_err());
        remove_copy(&new, &all[0].copy.name).unwrap();
        assert_eq!(backups(&new).len(), 2);
        assert!(
            read_copy(&new, &all[1].copy.name)
                .unwrap()
                .contains("Terza")
        );
        assert!(
            read(&old).unwrap().contains("Home"),
            "l'app Python resta com'era"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
