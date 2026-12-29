//! What is playing, from Windows' media controls. All by notices, without polling.

use crate::{Images, Live};
use image::{DynamicImage, GenericImageView};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Result as WinResult;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub cover: Option<String>,
    /// Dominant color of the cover, readable on dark.
    pub accent: Option<String>,
    /// The one that goes with it.
    pub second: Option<String>,
    pub time: Option<Timeline>,
}

/// In milliseconds. While playing it's the time at which the track would have started, so the
/// position doesn't have to be sent all the time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Timeline {
    Running { started: i64, length: i64 },
    Still { position: i64, length: i64 },
}

impl Timeline {
    /// Position now and duration.
    pub fn now(self) -> (i64, i64) {
        match self {
            Self::Running { started, length } => ((now() - started).clamp(0, length), length),
            Self::Still { position, length } => (position.clamp(0, length), length),
        }
    }

    /// Players round it: under a second and a half it's not a jump.
    fn same(self, other: Self) -> bool {
        match (self, other) {
            (
                Self::Running {
                    started: a,
                    length: m,
                },
                Self::Running {
                    started: b,
                    length: n,
                },
            ) => m == n && (a - b).abs() < 1500,
            _ => self == other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Toggle,
    Next,
    Previous,
}

pub enum Event {
    Command(MediaCommand),
    /// A player was opened or closed.
    Sessions,
    Changed,
}

const COVER_SIDE: u32 = 320;
const COVER_BYTES_MAX: u64 = 8 * 1024 * 1024;
/// Some players publish the cover late.
const COVER_RETRY: Duration = Duration::from_secs(3);
const COVER_GIVE_UP: Duration = Duration::from_secs(20);

pub fn run(
    inbox: &Receiver<Event>,
    notify: &Sender<Event>,
    live: &watch::Sender<Live>,
    images: &Images,
) -> WinResult<()> {
    // SAFETY: COM is initialized once on this thread.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let manager = Manager::RequestAsync()?.join()?;
    let tell = notify.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tell.send(Event::Sessions);
        Ok(())
    }))?;

    let mut watched = watch_all(&manager, notify);
    let mut last_app = String::new();
    let mut covers = Covers::default();
    loop {
        let session = pick(&watched, &last_app);
        if let Some(s) = session {
            last_app.clone_from(&s.app);
        }
        let mut media = session.and_then(|s| read(&s.session, &s.app, &mut covers, images).ok());
        live.send_if_modified(|l| {
            if let (Some(old), Some(new)) = (&l.media, &mut media)
                && let (Some(a), Some(b)) = (old.time, new.time)
                && a.same(b)
            {
                new.time = old.time;
            }
            crate::replace(&mut l.media, media)
        });

        let first = if covers.pending() {
            match inbox.recv_timeout(COVER_RETRY) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        } else {
            match inbox.recv() {
                Ok(event) => Some(event),
                Err(_) => return Ok(()),
            }
        };
        // A track change sends many notices together: wait a moment and read once.
        if matches!(first, Some(Event::Changed | Event::Sessions)) {
            std::thread::sleep(Duration::from_millis(60));
        }
        let mut sessions = false;
        for event in first.into_iter().chain(inbox.try_iter()) {
            match event {
                Event::Command(command) => {
                    if let Some(s) = pick(&watched, &last_app)
                        && let Err(e) = send(&s.session, command)
                    {
                        tracing::warn!("the player is not responding: {e}");
                    }
                }
                Event::Sessions => sessions = true,
                Event::Changed => {}
            }
        }
        if sessions {
            watched = watch_all(&manager, notify);
        }
    }
}

fn send(session: &Session, command: MediaCommand) -> WinResult<()> {
    match command {
        MediaCommand::Toggle => session.TryTogglePlayPauseAsync(),
        MediaCommand::Next => session.TrySkipNextAsync(),
        MediaCommand::Previous => session.TrySkipPreviousAsync(),
    }?
    .join()
    .map(drop)
}

struct Watched {
    session: Session,
    /// Id of the app, lowercase.
    app: String,
    current: bool,
    tokens: [i64; 3],
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn watch_all(manager: &Manager, notify: &Sender<Event>) -> Vec<Watched> {
    let app = |s: &Session| {
        s.SourceAppUserModelId()
            .map(|id| id.to_string_lossy().to_lowercase())
    };
    let current = manager
        .GetCurrentSession()
        .and_then(|s| app(&s))
        .unwrap_or_default();
    let Ok(sessions) = manager.GetSessions() else {
        return Vec::new();
    };
    let watch = |session: Session| -> WinResult<Watched> {
        let tell = || {
            let notify = notify.clone();
            move || {
                let _ = notify.send(Event::Changed);
                Ok(())
            }
        };
        let (a, b, c) = (tell(), tell(), tell());
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        let app = app(&session)?;
        Ok(Watched {
            current: app == current,
            session,
            app,
            tokens,
        })
    };
    sessions.into_iter().filter_map(|s| watch(s).ok()).collect()
}

fn playing(session: &Session) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .is_ok_and(|s| s == Playback::Playing)
}

/// Spotify if it's playing, then whoever is playing. If all is silent the last one used stays:
/// after a pause the tap resumes the same player and not, for example, a browser tab.
fn pick<'a>(watched: &'a [Watched], last: &str) -> Option<&'a Watched> {
    let rank = |w: &Watched| {
        let spotify = w.app.contains("spotify");
        (
            playing(&w.session),
            spotify && playing(&w.session),
            w.app == last,
            spotify,
            w.current,
        )
    };
    watched.iter().max_by_key(|w| rank(w))
}

fn read(session: &Session, app: &str, covers: &mut Covers, images: &Images) -> WinResult<Media> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = properties.Title()?.to_string_lossy();
    let artist = properties.Artist()?.to_string_lossy();
    let playing = playing(session);
    let (cover, colors) = covers.of(&format!("{app}\n{title}\n{artist}"), &properties, images);
    Ok(Media {
        title,
        artist,
        playing,
        cover,
        accent: colors.as_ref().map(|(first, _)| first.clone()),
        second: colors.map(|(_, second)| second),
        time: timeline(session, playing).ok().flatten(),
    })
}

fn timeline(session: &Session, playing: bool) -> WinResult<Option<Timeline>> {
    let t = session.GetTimelineProperties()?;
    let start = t.StartTime()?.whole_millis();
    let length = t.EndTime()?.whole_millis() - start;
    let position = t.Position()?.whole_millis() - start;
    let read_at = t.LastUpdatedTime()?.unix_millis();
    if length <= 0 || read_at <= 0 {
        return Ok(None);
    }
    Ok(Some(if playing {
        Timeline::Running {
            started: read_at - position,
            length,
        }
    } else {
        Timeline::Still { position, length }
    }))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

type Colors = (String, String);
type Cover = (Option<String>, Option<Colors>);

/// The covers of the latest tracks: going back doesn't read them again.
#[derive(Default)]
struct Covers {
    known: VecDeque<(String, Cover)>,
    /// Track without a cover, and since when it's been awaited.
    waiting: Option<(String, Instant)>,
}

impl Covers {
    fn pending(&self) -> bool {
        self.waiting
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() < COVER_GIVE_UP)
    }

    fn of(&mut self, song: &str, properties: &Properties, images: &Images) -> Cover {
        if let Some((_, cover)) = self.known.iter().find(|(s, _)| s == song) {
            self.waiting = None;
            return cover.clone();
        }
        if let Some(image) = thumbnail(properties) {
            let image = without_bars(image);
            if let Some(id) = images.put(&image, COVER_SIDE) {
                let cover = (Some(id), colors(&image));
                self.known.push_back((song.into(), cover.clone()));
                if self.known.len() > 12 {
                    self.known.pop_front();
                }
                self.waiting = None;
                return cover;
            }
        }
        if self.waiting.as_ref().is_none_or(|(s, _)| s != song) {
            self.waiting = Some((song.into(), Instant::now()));
        }
        (None, None)
    }
}

fn thumbnail(properties: &Properties) -> Option<DynamicImage> {
    let stream = properties
        .Thumbnail()
        .ok()?
        .OpenReadAsync()
        .ok()?
        .join()
        .ok()?;
    let size = stream
        .Size()
        .ok()
        .filter(|s| (1..=COVER_BYTES_MAX).contains(s))? as u32;
    let buffer = Buffer::Create(size).ok()?;
    let read = stream
        .ReadAsync(&buffer, size, InputStreamOptions::ReadAhead)
        .ok()?
        .join()
        .ok()?;
    let mut bytes = vec![0; read.Length().ok()? as usize];
    DataReader::FromBuffer(&read)
        .ok()?
        .ReadBytes(&mut bytes)
        .ok()?;
    image::load_from_memory(&bytes).ok()
}

/// Spotify sometimes puts the square cover between two black bars.
fn without_bars(image: DynamicImage) -> DynamicImage {
    let (w, h) = image.dimensions();
    let dark = |x: u32, y: u32| image.get_pixel(x, y).0[..3].iter().all(|c| *c <= 12);
    let empty = |x: u32| (0..h).step_by(4).all(|y| dark(x, y));
    let left = (0..w).take_while(|x| empty(*x)).count() as u32;
    let right = (0..w).rev().take_while(|x| empty(*x)).count() as u32;
    let inner = w.saturating_sub(left + right);
    if left + right == 0 || inner * 5 < w * 2 {
        image
    } else {
        image.crop_imm(left, 0, inner, h)
    }
}

/// The most present vivid color, lightened as needed, and another one: the second of the cover, or
/// one close to the first. `None` if the cover is gray.
pub(crate) fn colors(image: &DynamicImage) -> Option<Colors> {
    let mut hues = [(0f32, 0f32, 0f32); 24];
    for pixel in image.thumbnail(48, 48).into_rgb8().pixels() {
        let [r, g, b] = pixel.0.map(|c| f32::from(c) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (value, delta) = (max, max - min);
        if value <= 0.2 || delta / max <= 0.25 {
            continue;
        }
        let hue = if max == r {
            ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        let weight = delta / max * (0.35 + value);
        let slot = &mut hues[(hue * 4.0) as usize % 24];
        *slot = (
            slot.0 + weight,
            slot.1 + weight * hue,
            slot.2 + weight * delta / max,
        );
    }
    let most = |a: &(usize, _), b: &(usize, _)| {
        let of = |i: usize| hues[i].0;
        of(a.0).total_cmp(&of(b.0))
    };
    let (at, (weight, hue, saturation)) = hues.into_iter().enumerate().max_by(most)?;
    if weight < 8.0 {
        return None;
    }
    // Far enough to be seen as another color.
    let far = |i: usize| i.abs_diff(at).min(24 - i.abs_diff(at)) >= 3;
    let other = hues.into_iter().enumerate().filter(|(i, _)| far(*i));
    let other = other.max_by(most).map(|(_, slot)| slot);
    let first = (hue / weight, saturation / weight);
    let second = match other {
        Some((w, hue, saturation)) if w >= weight * 0.2 && w >= 8.0 => (hue / w, saturation / w),
        _ => (first.0 + 0.8, first.1),
    };
    Some((hex(first), hex(second)))
}

fn hex((hue, saturation): (f32, f32)) -> String {
    let (saturation, value) = (saturation.min(0.62), 0.92);
    let channel = |n: f32| {
        let k = (n + hue).rem_euclid(6.0);
        let c = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
        (c * 255.0).round() as u8
    };
    let [r, g, b] = [5.0, 3.0, 1.0].map(channel);
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Only reads: it sends no commands to the player.
    #[test]
    #[ignore = "reads the PC's real player"]
    fn real_music() {
        let (extras, _, inbox) = crate::Extras::parts();
        let (live, covers, notify) = (
            extras.live.clone(),
            extras.covers.clone(),
            extras.media.clone(),
        );
        std::thread::spawn(move || run(&inbox, &notify, &live, &covers));
        std::thread::sleep(Duration::from_secs(2));
        let media = extras.live.borrow().media.clone();
        let cover = media
            .as_ref()
            .and_then(|m| extras.image(m.cover.as_ref()?))
            .map(|c| c.len());
        println!("{media:?}, cover {cover:?} bytes");
    }
    use image::{Rgb, RgbImage};

    #[test]
    fn black_bands_go_and_the_color_stays() {
        let cover = RgbImage::from_fn(100, 60, |x, _| {
            if (20..80).contains(&x) {
                Rgb([200, 30, 30])
            } else {
                Rgb([0, 0, 0])
            }
        });
        let cover = without_bars(cover.into());
        assert_eq!(cover.dimensions(), (60, 60));
        let (color, second) = colors(&cover).unwrap();
        assert_ne!(color, second);
        let red = u8::from_str_radix(&color[1..3], 16).unwrap();
        let green = u8::from_str_radix(&color[3..5], 16).unwrap();
        assert!(red > 220 && green < 120, "{color}");
        let gray = RgbImage::from_pixel(60, 60, Rgb([90, 90, 90]));
        assert_eq!(colors(&gray.into()), None);
        let two = RgbImage::from_fn(60, 60, |x, _| {
            if x < 40 {
                Rgb([30, 60, 200])
            } else {
                Rgb([230, 200, 20])
            }
        });
        let (blue, yellow) = colors(&two.into()).unwrap();
        let part = |c: &str, at: usize| u8::from_str_radix(&c[at..at + 2], 16).unwrap();
        assert!(
            part(&blue, 5) > 220 && part(&yellow, 5) < 120,
            "{blue} {yellow}"
        );
    }

    #[test]
    fn the_position_advances_by_itself() {
        let song = Timeline::Running {
            started: now() - 5_000,
            length: 60_000,
        };
        let (position, length) = song.now();
        assert!((5_000..5_500).contains(&position) && length == 60_000);
        assert!(song.same(Timeline::Running {
            started: now() - 5_900,
            length: 60_000
        }));
        assert!(!song.same(Timeline::Running {
            started: now() - 30_000,
            length: 60_000
        }));
    }
}
