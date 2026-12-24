//! The small photos to choose from on the phone: each one is made when it's asked for.

use crate::walls;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

const SIDE: u32 = 480;
/// How many to keep in memory: some tens of KB each.
const KEEP: usize = 400;

type Key = (PathBuf, Option<SystemTime>);

#[derive(Default)]
pub struct Thumbs {
    ids: HashMap<Key, String>,
    files: HashMap<String, PathBuf>,
    made: VecDeque<(String, Arc<Vec<u8>>)>,
}

impl Thumbs {
    /// A name that can't be guessed for every photo; a changed photo gets a new one.
    pub fn ids(&mut self, files: &[PathBuf]) -> Vec<String> {
        let id = |file: &PathBuf| {
            let date = file.metadata().and_then(|m| m.modified()).ok();
            let id = self.ids.entry((file.clone(), date));
            let id = id.or_insert_with(crate::new_id).clone();
            if !id.is_empty() {
                self.files.insert(id.clone(), file.clone());
            }
            id
        };
        files.iter().map(id).collect()
    }

    pub fn file(&self, id: &str) -> Option<&Path> {
        self.files.get(id).map(PathBuf::as_path)
    }
}

/// The JPEG of a photo. It blocks, but not whoever asks for another one.
pub fn jpeg(thumbs: &Mutex<Thumbs>, id: &str) -> Option<Arc<Vec<u8>>> {
    let lock = || thumbs.lock().unwrap_or_else(PoisonError::into_inner);
    let file = {
        let thumbs = lock();
        if let Some((_, made)) = thumbs.made.iter().find(|(k, _)| k == id) {
            return Some(made.clone());
        }
        thumbs.file(id)?.to_owned()
    };
    let image = walls::open(&file)
        .inspect_err(|e| tracing::warn!("wallpapers: {e}"))
        .ok()?;
    let made = Arc::new(walls::thumbnail(&image, SIDE)?);
    let mut thumbs = lock();
    thumbs.made.push_back((id.to_owned(), made.clone()));
    if thumbs.made.len() > KEEP {
        thumbs.made.pop_front();
    }
    Some(made)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_is_made_only_when_asked_for() {
        let folder = std::env::temp_dir().join(format!("nexus-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (good, bad) = (folder.join("a.png"), folder.join("b.png"));
        image::RgbImage::new(1920, 1080).save(&good).unwrap();
        std::fs::write(&bad, b"x").unwrap();
        let thumbs = Mutex::new(Thumbs::default());
        let files = [good.clone(), bad];
        let ids = thumbs.lock().unwrap().ids(&files);
        assert_eq!(thumbs.lock().unwrap().ids(&files), ids);
        assert!(thumbs.lock().unwrap().made.is_empty());
        assert_eq!(thumbs.lock().unwrap().file(&ids[0]), Some(good.as_path()));
        let small = image::load_from_memory(&jpeg(&thumbs, &ids[0]).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (480, 270));
        assert!(jpeg(&thumbs, &ids[1]).is_none());
        assert!(jpeg(&thumbs, "guessed").is_none());
        assert_eq!(thumbs.lock().unwrap().made.len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
