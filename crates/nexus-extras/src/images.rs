//! Pictures ready for the phone: small, in JPEG, with a name that can't be guessed.

use image::DynamicImage;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

type Entry = (String, Arc<Vec<u8>>);

pub struct Images {
    keep: usize,
    kept: Mutex<VecDeque<Entry>>,
}

impl Images {
    /// `keep`: how many pictures to keep in memory.
    pub fn new(keep: usize) -> Arc<Self> {
        Arc::new(Self {
            keep,
            kept: Mutex::default(),
        })
    }

    /// Shrinks, saves and returns the id. The oldest are dropped.
    pub fn put(&self, image: &DynamicImage, side: u32) -> Option<String> {
        let small = image.thumbnail(side, side).into_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 82)
            .encode_image(&small)
            .ok()?;
        let mut key = [0u8; 16];
        getrandom::fill(&mut key).ok()?;
        let id: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push_back((id.clone(), Arc::new(jpeg)));
        if kept.len() > self.keep {
            kept.pop_front();
        }
        Some(id)
    }

    pub fn get(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter()
            .find(|(key, _)| key == id)
            .map(|(_, jpeg)| jpeg.clone())
    }
}
