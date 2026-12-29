//! What a wallpaper is like, for the themes that take after it.

use base64::Engine;
use image::DynamicImage;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Tones {
    /// Its main color and another one, bright, as `#rrggbb`. Nothing if it's gray.
    pub colors: Option<(String, String)>,
    /// A tiny picture of it, blurred and never bright: white can be read on it.
    pub pane: String,
}

const WIDE: u32 = 64;
const BLUR: f32 = 3.0;
/// The brightest a point of the picture can be.
const TOP: u8 = 115;
/// A darker picture gets brighter, or its glass would look like a plain dark color.
const LOW: u8 = 100;
const MOST_GAIN: f32 = 4.0;

impl Tones {
    pub fn of(picture: &[u8]) -> Option<Self> {
        Self::read(&image::load_from_memory(picture).ok()?)
    }

    pub fn of_file(file: &Path) -> Option<Self> {
        // Windows' own copy has no extension.
        let reader = image::ImageReader::open(file).ok()?;
        Self::read(&reader.with_guessed_format().ok()?.decode().ok()?)
    }

    fn read(picture: &DynamicImage) -> Option<Self> {
        let mut small = picture.thumbnail(WIDE, WIDE).blur(BLUR).into_rgb8();
        let most = small.pixels().flat_map(|p| p.0).max()?;
        let wanted = f32::from(most.clamp(LOW, TOP));
        let gain = (wanted / f32::from(most.max(1))).min(MOST_GAIN);
        for channel in small.pixels_mut().flat_map(|p| &mut p.0) {
            *channel = (f32::from(*channel) * gain) as u8;
        }
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88)
            .encode_image(&small)
            .ok()?;
        let text = base64::engine::general_purpose::STANDARD.encode(jpeg);
        Some(Self {
            colors: crate::media::colors(picture),
            pane: format!("data:image/jpeg;base64,{text}"),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn a_white_wallpaper_gets_dark_and_has_no_color() {
        let white = RgbImage::from_pixel(640, 360, Rgb([255, 255, 255]));
        let tones = Tones::read(&white.into()).unwrap();
        assert_eq!(tones.colors, None);
        let (_, data) = tones.pane.split_once(',').unwrap();
        let data = base64::engine::general_purpose::STANDARD.decode(data);
        let small = image::load_from_memory(&data.unwrap()).unwrap().into_rgb8();
        assert_eq!(small.dimensions(), (64, 36));
        assert!(small.pixels().flat_map(|p| p.0).all(|c| c <= TOP + 4));
        assert!(tones.pane.len() < 4000);
    }

    #[test]
    fn a_dark_wallpaper_can_be_seen_through_the_glass() {
        let dark = RgbImage::from_pixel(640, 360, Rgb([10, 20, 40]));
        let tones = Tones::read(&dark.into()).unwrap();
        let (_, data) = tones.pane.split_once(',').unwrap();
        let data = base64::engine::general_purpose::STANDARD.decode(data);
        let small = image::load_from_memory(&data.unwrap()).unwrap().into_rgb8();
        let blue = small.get_pixel(10, 10)[2];
        assert!((90..=110).contains(&blue), "{blue}");
    }

    #[test]
    fn a_wallpaper_gives_its_hue() {
        let red = RgbImage::from_pixel(640, 360, Rgb([200, 30, 20]));
        let (first, _) = Tones::read(&red.into()).unwrap().colors.unwrap();
        let part = |i: usize| u8::from_str_radix(&first[i..i + 2], 16).unwrap();
        assert!(part(1) > part(3) && part(1) > part(5), "{first}");
    }
}
