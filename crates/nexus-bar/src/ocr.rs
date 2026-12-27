//! The text inside a piece of the screen, read by Windows on this PC.

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// The user cut nothing.
    GaveUp,
    /// There was no text.
    Nothing,
    /// Now on the clipboard.
    Text(String),
    /// Windows has no language to read with.
    NoLanguage,
}

/// The user cuts a piece of the screen, and its text is copied. It waits for them.
pub fn text() -> Read {
    let Some(piece) = crate::pick::piece() else {
        return Read::GaveUp;
    };
    match read(&piece) {
        Ok(text) if text.trim().is_empty() => Read::Nothing,
        Ok(text) => {
            if !crate::pick::copy(&text) {
                tracing::warn!("the clipboard is busy");
            }
            Read::Text(text)
        }
        Err(e) => {
            tracing::warn!("text not read: {e}");
            Read::NoLanguage
        }
    }
}

fn read(piece: &image::DynamicImage) -> windows::core::Result<String> {
    // SAFETY: on a thread of ours; the second time it changes nothing.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let most = OcrEngine::MaxImageDimension()?;
    let long = piece.width().max(piece.height());
    // Small letters are read better when they are bigger.
    let points = if long > most {
        piece.thumbnail(most, most)
    } else if long * 2 <= most.min(3000) {
        let (w, h) = (piece.width() * 2, piece.height() * 2);
        piece.resize_exact(w, h, image::imageops::FilterType::CatmullRom)
    } else {
        piece.clone()
    };
    let (w, h) = (points.width() as i32, points.height() as i32);
    let mut points = points.into_rgba8().into_raw();
    for point in points.as_chunks_mut::<4>().0 {
        point.swap(0, 2);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&points)?;
    let bytes = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&bytes, BitmapPixelFormat::Bgra8, w, h)?;
    let found = engine()?.RecognizeAsync(&bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in found.Lines()? {
        lines.push(line.Text()?.to_string_lossy());
    }
    Ok(lines.join("\n"))
}

/// In the languages of the user, or else in any that Windows can read.
fn engine() -> windows::core::Result<OcrEngine> {
    OcrEngine::TryCreateFromUserProfileLanguages().or_else(|e| {
        let first: Option<Language> = OcrEngine::AvailableRecognizerLanguages()?
            .into_iter()
            .next();
        OcrEngine::TryCreateFromLanguage(&first.ok_or(e)?)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A picture without letters has no text, and one with some is read.
    #[test]
    #[ignore = "needs a language of Windows, and NEXUS_OCR with a picture"]
    fn it_reads() {
        let empty = image::DynamicImage::new_rgba8(200, 80);
        assert_eq!(read(&empty).unwrap(), "");
        let picture = image::open(std::env::var("NEXUS_OCR").unwrap()).unwrap();
        println!("{}", read(&picture).unwrap());
    }
}
