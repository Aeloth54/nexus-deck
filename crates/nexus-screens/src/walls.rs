//! Wallpapers: one per screen, the same on each, or a single one spread across all with the real
//! measures.

use crate::monitors::{Area, Monitor};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use nexus_config::{Place, View, WallSet};
use nexus_text::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{DWPOS_FILL, DesktopWallpaper, IDesktopWallpaper};
use windows::core::HSTRING;

/// The source of the groups that have a single one for all the screens.
pub const ALL: &str = "";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Puts back the earlier ones, if they still exist.
    Keep,
    Next,
}

/// The sources this group needs, with the screens connected now.
fn keys<'a>(set: &WallSet, monitors: &'a [Monitor]) -> Vec<&'a str> {
    if set.shared() {
        vec![ALL]
    } else {
        monitors.iter().map(|m| m.id.as_str()).collect()
    }
}

pub fn rotates(set: &WallSet, monitors: &[Monitor]) -> bool {
    let sources = keys(set, monitors).into_iter();
    let mut folders = sources.filter_map(|k| set.sources.get(k));
    set.minutes > 0 && folders.any(|s| Path::new(s).is_dir())
}

/// The photos of a source: those of the folder, or the picture itself.
pub fn photos(source: &Path) -> Vec<PathBuf> {
    if source.is_dir() {
        nexus_extras::images_in(source)
    } else {
        vec![source.to_owned()]
    }
}

/// Chooses a picture for every source, or for every screen if they show the same. `dice`: a random number each time; `bad`: photos that won't
/// open, to skip.
pub fn choose(
    set: &WallSet,
    monitors: &[Monitor],
    before: &BTreeMap<String, PathBuf>,
    step: Step,
    bad: &BTreeSet<PathBuf>,
    mut dice: impl FnMut() -> usize,
) -> BTreeMap<String, PathBuf> {
    let mut chosen: BTreeMap<String, PathBuf> = BTreeMap::new();
    for key in keys(set, monitors) {
        let Some(source) = set.sources.get(key).map(PathBuf::from) else {
            continue;
        };
        let files = photos(&source);
        // A group that had one photo per screen starts from one of those.
        let last = before
            .get(key)
            .or_else(|| before.values().next().filter(|_| key == ALL));
        let old = last.and_then(|b| files.iter().position(|f| f == b));
        let file = match (old, step) {
            (Some(old), Step::Keep) if !bad.contains(&files[old]) => files.get(old),
            _ => {
                let start = if set.shuffle {
                    dice() % files.len().max(1)
                } else {
                    old.map_or(0, |i| i + 1)
                };
                // Two screens with the same folder don't show the same photo, if possible.
                let from = |i: usize| files.get((start + i) % files.len().max(1));
                let new = |f: &&PathBuf| {
                    !bad.contains(*f)
                        && !chosen.values().any(|c| c == *f)
                        && (files.len() < 2 || old.and_then(|i| files.get(i)) != Some(f))
                };
                (0..files.len()).filter_map(from).find(new).or_else(|| {
                    (0..files.len())
                        .filter_map(from)
                        .find(|f| !bad.contains(*f))
                })
            }
        };
        if let Some(file) = file {
            chosen.insert(key.to_owned(), file.clone());
        }
    }
    if set.same && !set.span {
        let Some(file) = chosen.remove(ALL) else {
            return chosen;
        };
        // Each screen has its own copy, because each one places it in its own way.
        return monitors
            .iter()
            .map(|m| (m.id.clone(), file.clone()))
            .collect();
    }
    chosen
}

/// Opens a picture already upright: phone photos tell separately how they must be rotated.
pub fn open(file: &Path) -> Result<DynamicImage, String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let read = || -> image::ImageResult<DynamicImage> {
        let mut decoder = ImageReader::open(file)?
            .with_guessed_format()?
            .into_decoder()?;
        let turn = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(turn);
        Ok(image)
    };
    read().map_err(|e| tr!("\"{name}\" won't open: {e}", name = name, e = e))
}

/// The part of the photo visible in a space of `w` × `h`: it never goes beyond the edges.
fn frame(size: (f64, f64), (w, h): (f64, f64), view: View) -> [f64; 4] {
    // Pixels per millimeter: at size 1, the smallest that fills everything.
    let scale = (size.0 / w).min(size.1 / h) / view.zoom.clamp(1.0, 8.0);
    let (fw, fh) = (w * scale, h * scale);
    let start = |at: f64, side: f64, all: f64| (at * all - side / 2.0).min(all - side).max(0.0);
    [start(view.x, fw, size.0), start(view.y, fh, size.1), fw, fh]
}

/// How much space the screens take, gaps included.
fn around(places: &[Place]) -> Place {
    let low = |f: fn(&Place) -> f64| places.iter().map(f).fold(f64::INFINITY, f64::min);
    let high = |f: fn(&Place) -> f64| places.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (low(|p| p.x), low(|p| p.y));
    Place {
        x,
        y,
        w: high(Place::right) - x,
        h: high(Place::bottom) - y,
    }
}

/// The piece of picture of every screen.
fn pieces(size: (u32, u32), places: &[Place], view: View) -> Vec<[u32; 4]> {
    let Place { x, y, w, h } = around(places);
    let real = (f64::from(size.0), f64::from(size.1));
    let [left, top, wide, _] = frame(real, (w, h), view);
    let scale = wide / w;
    let piece = |p: &Place| {
        let start = |v: f64, max: u32| (v.max(0.0) as u32).min(max - 1);
        let px = start(left + (p.x - x) * scale, size.0);
        let py = start(top + (p.y - y) * scale, size.1);
        let side = |v: f64, max: u32| ((v * scale).round() as u32).clamp(1, max);
        [px, py, side(p.w, size.0 - px), side(p.h, size.1 - py)]
    };
    places.iter().map(piece).collect()
}

/// Crops the picture for every screen (with its number) and saves it at its resolution.
pub fn spread(
    image: &DynamicImage,
    screens: &[(usize, Area, Place)],
    view: View,
    folder: &Path,
    round: u32,
) -> Result<Vec<PathBuf>, String> {
    let error = |e: &dyn std::fmt::Display| tr!("Can't prepare the wallpaper: {e}", e = e);
    std::fs::create_dir_all(folder).map_err(|e| error(&e))?;
    let places: Vec<Place> = screens.iter().map(|(_, _, p)| *p).collect();
    let cuts = pieces((image.width(), image.height()), &places, view);
    let mut files = Vec::new();
    for ((n, area, _), [x, y, w, h]) in screens.iter().zip(cuts) {
        let (pw, ph) = (area.w.unsigned_abs(), area.h.unsigned_abs());
        let piece = image
            .crop_imm(x, y, w, h)
            .resize_exact(pw, ph, FilterType::CatmullRom)
            .into_rgb8();
        // A different name every time: with the same one, Windows may keep the old picture.
        let file = folder.join(format!("schermo-{n}-{}.jpg", round % 2));
        let mut data = Vec::new();
        JpegEncoder::new_with_quality(&mut data, 95)
            .encode_image(&piece)
            .map_err(|e| error(&e))?;
        std::fs::write(&file, data).map_err(|e| error(&e))?;
        files.push(file);
    }
    Ok(files)
}

/// The visible part, small: for the phone.
pub fn shown(image: &DynamicImage, places: &[Place], view: View) -> Option<Vec<u8>> {
    let all = around(places);
    let real = (f64::from(image.width()), f64::from(image.height()));
    let [x, y, w, h] = frame(real, (all.w, all.h), view).map(|v| v.round() as u32);
    thumbnail(&image.crop_imm(x, y, w.max(1), h.max(1)), 480)
}

pub fn thumbnail(image: &DynamicImage, side: u32) -> Option<Vec<u8>> {
    let small = if image.width().max(image.height()) > side {
        image.thumbnail(side, side).into_rgb8()
    } else {
        image.to_rgb8()
    };
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, 80)
        .encode_image(&small)
        .ok()?;
    Some(data)
}

/// Windows' wallpaper service. It must be requested every time: File Explorer may restart.
fn service() -> windows::core::Result<IDesktopWallpaper> {
    // SAFETY: COM is already set up on this thread.
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The name Windows uses for every connected screen.
fn known(service: &IDesktopWallpaper) -> windows::core::Result<Vec<String>> {
    let mut names = Vec::new();
    // SAFETY: the string belongs to Windows: it's copied, then freed only once.
    unsafe {
        for n in 0..service.GetMonitorDevicePathCount()? {
            let name = service.GetMonitorDevicePathAt(n)?;
            names.push(name.to_string().unwrap_or_default());
            CoTaskMemFree(Some(name.as_ptr().cast()));
        }
    }
    Ok(names)
}

pub fn set(files: &[(&str, &Path)]) -> Result<(), String> {
    let work = || -> windows::core::Result<()> {
        let service = service()?;
        let names = known(&service)?;
        // SAFETY: the strings live for the whole call.
        unsafe {
            service.SetPosition(DWPOS_FILL)?;
            for (id, file) in files {
                let Some(name) = names.iter().find(|n| n.eq_ignore_ascii_case(id)) else {
                    tracing::warn!("screen unknown to Windows wallpapers: {id}");
                    continue;
                };
                let path = file.to_string_lossy().replace('/', "\\");
                service.SetWallpaper(&HSTRING::from(name), &HSTRING::from(path))?;
            }
        }
        Ok(())
    };
    work().map_err(|e| tr!("Windows rejects the wallpaper: {why}", why = e.message()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::monitors::tests::desk;

    fn folder(name: &str, files: &[&str]) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("nexus-sfondi-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for file in files {
            std::fs::write(folder.join(file), b"x").unwrap();
        }
        folder
    }

    fn names(chosen: &BTreeMap<String, PathBuf>) -> Vec<String> {
        let name = |f: &PathBuf| f.file_name().unwrap().to_string_lossy().into_owned();
        chosen.values().map(name).collect()
    }

    #[test]
    fn screens_with_the_same_folder_show_different_photos() {
        let folder = folder("uguali", &["1.jpg", "2.jpg", "3.jpg", "4.jpg", "note.txt"]);
        let source = folder.to_string_lossy().into_owned();
        let monitors = desk();
        let mut set = WallSet {
            sources: monitors
                .iter()
                .map(|m| (m.id.clone(), source.clone()))
                .collect(),
            minutes: 10,
            ..Default::default()
        };
        assert!(rotates(&set, &monitors));
        let first = choose(
            &set,
            &monitors,
            &BTreeMap::new(),
            Step::Keep,
            &BTreeSet::new(),
            || 0,
        );
        // In alphabetical order: center, left, right; but the choice goes from left to right.
        assert_eq!(names(&first), ["2.jpg", "3.jpg", "1.jpg"]);
        assert_eq!(
            choose(&set, &monitors, &first, Step::Keep, &BTreeSet::new(), || 0),
            first
        );
        // A damaged photo is skipped, both among those in use and among the next ones.
        let bad: BTreeSet<_> = [folder.join("2.jpg")].into();
        for step in [Step::Keep, Step::Next] {
            let good = choose(&set, &monitors, &first, step, &bad, || 0);
            assert_eq!(good.len(), 3);
            assert!(!names(&good).contains(&"2.jpg".to_owned()));
        }
        let second = choose(&set, &monitors, &first, Step::Next, &BTreeSet::new(), || 0);
        assert!(second.iter().all(|(k, f)| first[k] != *f));
        set.shuffle = true;
        let mixed = choose(&set, &monitors, &second, Step::Next, &BTreeSet::new(), || 3);
        assert!(mixed.iter().all(|(k, f)| second[k] != *f));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_same_photo_goes_to_every_screen_and_back() {
        let folder = folder("stessa", &["1.jpg", "2.jpg", "3.jpg"]);
        let source = folder.to_string_lossy().into_owned();
        let monitors = desk();
        let mut set = WallSet {
            same: true,
            sources: [(ALL.to_owned(), source.clone())].into(),
            minutes: 10,
            ..Default::default()
        };
        assert!(rotates(&set, &monitors));
        let pick = |set: &WallSet, before: &_, step| {
            choose(set, &monitors, before, step, &BTreeSet::new(), || 0)
        };
        let first = pick(&set, &BTreeMap::new(), Step::Keep);
        assert_eq!(names(&first), ["1.jpg", "1.jpg", "1.jpg"]);
        assert!(monitors.iter().all(|m| first.contains_key(&m.id)));
        assert_eq!(pick(&set, &first, Step::Keep), first);
        let second = pick(&set, &first, Step::Next);
        assert_eq!(names(&second), ["2.jpg", "2.jpg", "2.jpg"]);
        // A photo chosen by hand is for all of them.
        let mut by_hand = second.clone();
        by_hand.insert(ALL.into(), folder.join("3.jpg"));
        let third = pick(&set, &by_hand, Step::Keep);
        assert_eq!(names(&third), ["3.jpg", "3.jpg", "3.jpg"]);

        // One per screen: whoever wants the same photo on all by hand keeps it.
        set.same = false;
        set.sources = monitors
            .iter()
            .map(|m| (m.id.clone(), source.clone()))
            .collect();
        assert_eq!(pick(&set, &third, Step::Keep), third);
        let apart = pick(&set, &BTreeMap::new(), Step::Keep);
        assert_eq!(apart.values().collect::<BTreeSet<_>>().len(), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_single_picture_or_an_empty_folder_cause_no_trouble() {
        let folder = folder("vuota", &[]);
        let monitors = desk();
        let mut set = WallSet {
            span: true,
            minutes: 5,
            sources: [(ALL.to_owned(), "C:\\foto.jpg".to_owned())].into(),
            ..Default::default()
        };
        assert!(!rotates(&set, &monitors));
        let one = choose(
            &set,
            &monitors,
            &BTreeMap::new(),
            Step::Next,
            &BTreeSet::new(),
            || 7,
        );
        assert_eq!(
            choose(&set, &monitors, &one, Step::Next, &BTreeSet::new(), || 7),
            one
        );
        set.sources
            .insert(ALL.into(), folder.to_string_lossy().into());
        assert!(choose(&set, &monitors, &one, Step::Next, &BTreeSet::new(), || 7).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_spread_picture_accounts_for_measures_and_gaps() {
        let places: Vec<Place> = desk().iter().map(|m| m.place).collect();
        // 1860 × 340 mm: here 2 pixels per millimeter, centered in height.
        let cuts = pieces((3720, 1000), &places, View::default());
        assert_eq!(
            cuts,
            [
                [0, 260, 1060, 580],
                [1060, 160, 1600, 680],
                [2660, 260, 1060, 580]
            ]
        );
        let mut far = places.clone();
        far[2].x += 100.0;
        let [.., last] = pieces((3920, 680), &far, View::default())[..] else {
            panic!()
        };
        assert_eq!(last, [2860, 100, 1060, 580]);
        // A tiny picture must not go beyond the edges.
        for [x, y, w, h] in pieces((3, 2), &places, View::default()) {
            assert!(w > 0 && h > 0 && x + w <= 3 && y + h <= 2);
        }
    }

    #[test]
    fn the_photo_moves_and_grows_but_always_covers_everything() {
        let place = [Place {
            x: 10.0,
            y: 10.0,
            w: 160.0,
            h: 90.0,
        }];
        let cut = |zoom, x, y| pieces((1600, 1200), &place, View { zoom, x, y })[0];
        assert_eq!(cut(1.0, 0.5, 0.5), [0, 150, 1600, 900]);
        assert_eq!(cut(1.0, 0.0, 0.0), [0, 0, 1600, 900], "in alto");
        assert_eq!(cut(1.0, 0.9, 1.0), [0, 300, 1600, 900], "in basso");
        assert_eq!(cut(2.0, 0.5, 0.5), [400, 375, 800, 450]);
        assert_eq!(cut(2.0, 9.0, -9.0), [800, 0, 800, 450]);
        assert_eq!(cut(0.1, 0.5, 0.5), cut(1.0, 0.5, 0.5), "never black edges");
        let small = shown(
            &DynamicImage::new_rgb8(1600, 1200),
            &place,
            View {
                zoom: 2.0,
                x: 0.5,
                y: 0.5,
            },
        );
        let small = image::load_from_memory(&small.unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (480, 270));
    }

    #[test]
    fn every_screen_gets_a_file_of_its_resolution() {
        let folder = folder("stesa", &[]);
        let image = DynamicImage::new_rgb8(1860, 340);
        let screens: Vec<_> = desk()
            .iter()
            // One tenth: here the proportion matters, not the work.
            .enumerate()
            .map(|(n, m)| {
                (
                    n,
                    Area {
                        w: m.area.w / 10,
                        h: m.area.h / 10,
                        ..m.area
                    },
                    m.place,
                )
            })
            .collect();
        let files = spread(&image, &screens, View::default(), &folder, 0).unwrap();
        let sizes: Vec<_> = files
            .iter()
            .map(|f| image::image_dimensions(f).unwrap())
            .collect();
        assert_eq!(sizes, [(192, 108), (344, 144), (192, 108)]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// It doesn't change the wallpaper: it only checks that the screen names are the same.
    #[test]
    #[ignore = "reads the real screens"]
    fn windows_names_the_screens_as_we_do() {
        crate::com();
        let known = known(&service().unwrap()).unwrap();
        for m in crate::monitors::list(&Default::default()) {
            assert!(
                known.iter().any(|k| k.eq_ignore_ascii_case(&m.id)),
                "{} {known:?}",
                m.id
            );
        }
    }
}
