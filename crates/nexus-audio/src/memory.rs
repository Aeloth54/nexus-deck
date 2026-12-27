//! What is written down about volumes: the one of each app, to give it back on any output and after
//! a restart, and those of the apps lowered right now. Windows would keep them low if Nexus closed
//! at that moment.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CALM: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Notes {
    /// Executable, lowercase → its volume.
    pub levels: BTreeMap<String, u8>,
    /// The volume from before the voice.
    pub lowered: BTreeMap<String, u8>,
}

#[derive(Default)]
pub(crate) struct Memory {
    path: PathBuf,
    pub notes: Notes,
    written: Notes,
    since: Option<Instant>,
}

impl Memory {
    pub fn open(path: &Path) -> Self {
        let read = std::fs::read_to_string(path).ok();
        let mut notes: Notes = read
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let all = notes.levels.values_mut().chain(notes.lowered.values_mut());
        all.for_each(|level| *level = (*level).min(100));
        Self {
            path: path.to_owned(),
            written: notes.clone(),
            notes,
            since: None,
        }
    }

    pub fn is(&self, path: &Path) -> bool {
        self.path == path
    }

    /// How long until something has to be written; `None`: nothing to write.
    pub fn wait(&mut self, now: Instant) -> Option<Duration> {
        if self.notes == self.written {
            self.since = None;
            return None;
        }
        let since = *self.since.get_or_insert(now);
        let lowered = &self.written.lowered;
        // Something just lowered can't wait.
        let urgent = self
            .notes
            .lowered
            .iter()
            .any(|(app, level)| lowered.get(app) != Some(level));
        Some(if urgent {
            Duration::ZERO
        } else {
            CALM.saturating_sub(now.duration_since(since))
        })
    }

    pub fn write(&mut self) {
        self.since = None;
        if self.notes == self.written || self.path.as_os_str().is_empty() {
            return;
        }
        let new = self.path.with_extension("new");
        let done = serde_json::to_string(&self.notes)
            .map_err(std::io::Error::from)
            .and_then(|text| std::fs::write(&new, text))
            .and_then(|()| std::fs::rename(&new, &self.path));
        if let Err(e) = done {
            tracing::warn!("the volumes were not written: {e}");
        }
        // Even if it failed: it is tried again when they change.
        self.written.clone_from(&self.notes);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_lowered_app_is_written_at_once() {
        let folder = std::env::temp_dir().join(format!("nexus-volumes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("volumes.json");
        let (mut memory, now) = (Memory::open(&path), Instant::now());
        assert_eq!(memory.wait(now), None);
        memory.notes.levels.insert("a.exe".into(), 40);
        assert_eq!(memory.wait(now), Some(CALM));
        assert_eq!(memory.wait(now + CALM), Some(Duration::ZERO));
        memory.notes.lowered.insert("b.exe".into(), 80);
        assert_eq!(memory.wait(now), Some(Duration::ZERO));
        memory.write();
        assert_eq!(memory.wait(now), None);
        let again = Memory::open(&path);
        assert_eq!(again.notes, memory.notes);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
