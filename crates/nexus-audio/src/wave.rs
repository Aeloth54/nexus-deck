//! What can be heard now, as bars to draw: from the lowest notes to the highest. Nothing is kept.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};

/// Enough for a widget as wide as a big screen.
pub const BANDS: usize = 384;
pub type Heard = [u8; BANDS];

/// How many samples are looked at together.
const LOOK: usize = 4096;
/// With silence after them, the notes in between can be read too: a power of two.
const ROOM: usize = LOOK * 2;
const PACE: Duration = Duration::from_millis(33);
/// How often to check whether the device in use is still that one.
const AGAIN: Duration = Duration::from_secs(2);
/// From the quietest sound that can be seen to the loudest, in decibels.
const QUIET: f32 = -72.0;
const LOUD: f32 = -14.0;
/// How fast a bar comes down, each time.
const FALL: f32 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// What comes out of the speakers.
    Output,
    /// Windows shows that the microphone is in use.
    Microphone,
}

/// It listens for as long as this exists.
pub struct Ear(Arc<AtomicBool>);

impl Drop for Ear {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Tells what it hears about 30 times a second, and nothing while there is silence.
pub fn listen(source: Source, mut tell: impl FnMut(&Heard) + Send + 'static) -> Ear {
    let stop = Arc::new(AtomicBool::new(false));
    let over = stop.clone();
    let run = move || {
        // SAFETY: no pointers; it applies to this thread, which ends with it.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        while !over.load(Ordering::Relaxed) {
            if let Err(e) = hear(source, &over, &mut tell) {
                tracing::debug!("{source:?} can't be heard: {e}");
            }
            tell(&[0; BANDS]);
            for _ in 0..10 {
                if !over.load(Ordering::Relaxed) {
                    std::thread::sleep(PACE);
                }
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("wave".into()).spawn(run) {
        tracing::error!("the sound can't be heard: {e}");
    }
    Ear(stop)
}

/// Returns when the device changes, or when it's told to stop.
fn hear(
    source: Source,
    over: &AtomicBool,
    tell: &mut impl FnMut(&Heard),
) -> windows::core::Result<()> {
    let (flow, flags) = match source {
        Source::Output => (eRender, AUDCLNT_STREAMFLAGS_LOOPBACK),
        Source::Microphone => (eCapture, 0),
    };
    // SAFETY: COM calls on objects of this thread. The format is read before it's freed.
    let (devices, id, client, capture, channels, rate) = unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(flow, eConsole)?;
        let id = name(&device);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (channels, rate, bits) = (
            (*format).nChannels as usize,
            (*format).nSamplesPerSec,
            (*format).wBitsPerSample,
        );
        // A fifth of a second of room.
        let ready = client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, format, None);
        CoTaskMemFree(Some(format.cast_const().cast()));
        ready?;
        // The mixer of Windows works in 32 bit decimals.
        if bits != 32 || channels == 0 {
            return Err(windows::core::Error::empty());
        }
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        (devices, id, client, capture, channels, rate)
    };
    let lens = Lens::new();
    let mut last = vec![0f32; LOOK];
    let mut bars = [0f32; BANDS];
    let mut asked = Instant::now();
    let mut told = false;
    let done = loop {
        std::thread::sleep(PACE);
        if over.load(Ordering::Relaxed) {
            break Ok(());
        }
        // Without sound the output sends nothing at all.
        let mut heard = false;
        if let Err(e) = take(&capture, channels, &mut last, &mut heard) {
            break Err(e);
        }
        // The bars come down by themselves.
        let level = if heard {
            spectrum(&lens, &last, rate)
        } else {
            last.fill(0.0);
            [0.0; BANDS]
        };
        follow(&mut bars, &level);
        let now = bars.map(|b| b as u8);
        let silent = now == [0; BANDS];
        if !silent || told {
            tell(&now);
        }
        told = !silent;
        if asked.elapsed() > AGAIN {
            asked = Instant::now();
            // SAFETY: as above.
            let now = unsafe { devices.GetDefaultAudioEndpoint(flow, eConsole) };
            if now.is_ok_and(|d| name(&d) != id) {
                break Ok(());
            }
        }
    };
    // SAFETY: as above.
    let _ = unsafe { client.Stop() };
    done
}

fn name(device: &IMMDevice) -> String {
    // SAFETY: Windows gives a text of its own, freed after it's copied.
    unsafe {
        let Ok(id) = device.GetId() else {
            return String::new();
        };
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        text
    }
}

/// Adds the new samples at the end of `last`, all the channels together.
fn take(
    capture: &IAudioCaptureClient,
    channels: usize,
    last: &mut Vec<f32>,
    heard: &mut bool,
) -> windows::core::Result<()> {
    // SAFETY: the samples are read before they are given back, and there are as many as Windows
    // says.
    unsafe {
        while capture.GetNextPacketSize()? > 0 {
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            *heard = true;
            let count = frames as usize;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                last.extend(std::iter::repeat_n(0.0, count));
            } else {
                let all = std::slice::from_raw_parts(data.cast::<f32>(), count * channels);
                let mixed = all.chunks_exact(channels);
                last.extend(mixed.map(|f| f.iter().sum::<f32>() / channels as f32));
            }
            capture.ReleaseBuffer(frames)?;
        }
    }
    last.drain(..last.len() - LOOK);
    Ok(())
}

/// A bar goes up at once and comes down slowly.
fn follow(bars: &mut [f32; BANDS], now: &[f32; BANDS]) {
    for (bar, now) in bars.iter_mut().zip(now) {
        *bar = now.max(*bar - FALL).max(0.0);
    }
}

/// What is the same every time.
struct Lens {
    /// The ends fade out, or their cut would be heard as other notes.
    fade: Vec<f32>,
    /// Sines and cosines.
    turns: Vec<(f32, f32)>,
}

impl Lens {
    fn new() -> Self {
        let step = |all: usize| std::f32::consts::TAU / all as f32;
        let fade = (0..LOOK).map(|i| 0.5 - 0.5 * (step(LOOK) * i as f32).cos());
        let turns = (0..ROOM / 2).map(|i| (-step(ROOM) * i as f32).sin_cos());
        Self {
            fade: fade.collect(),
            turns: turns.collect(),
        }
    }
}

/// How loud each band is, from 0 to 100.
fn spectrum(lens: &Lens, samples: &[f32], rate: u32) -> [f32; BANDS] {
    const LOW: f32 = 45.0;
    const HIGH: f32 = 14_000.0;
    let n = ROOM;
    let mut re: Vec<f32> = samples.iter().zip(&lens.fade).map(|(s, f)| s * f).collect();
    re.resize(n, 0.0);
    let mut im = vec![0f32; n];
    transform(&mut re, &mut im, &lens.turns);
    let step = rate as f32 / n as f32;
    let edge = |band: usize| LOW * (HIGH / LOW).powf(band as f32 / BANDS as f32) / step;
    let loud = |i: usize| re[i].hypot(im[i]);
    std::array::from_fn(|band| {
        let (low, high) = (edge(band), edge(band + 1));
        let most = if high - low < 1.0 {
            // Low notes: more bands than values, so this one is between two of them.
            let at = f32::midpoint(low, high).clamp(1.0, (n / 2 - 2) as f32);
            let i = at as usize;
            loud(i) + (loud(i + 1) - loud(i)) * at.fract()
        } else {
            let from = (low as usize).clamp(1, n / 2 - 1);
            let to = (high as usize).clamp(from + 1, n / 2);
            (from..to).map(loud).fold(0f32, f32::max)
        };
        // A pure note at full volume is 0 dB. High notes are always weaker: they get some help.
        let level = 20.0 * (most * 4.0 / samples.len() as f32).max(1e-9).log10();
        let help = band as f32 / BANDS as f32 * 18.0;
        if level < QUIET {
            return 0.0;
        }
        ((level + help - QUIET) / (LOUD - QUIET) * 100.0).clamp(0.0, 100.0)
    })
}

/// The fast Fourier transform, in place. As many values as a power of two, and half as many turns.
fn transform(re: &mut [f32], im: &mut [f32], turns: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        for start in (0..n).step_by(size) {
            for k in 0..size / 2 {
                let (sin, cos) = turns[k * (n / size)];
                let (a, b) = (start + k, start + k + size / 2);
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_in_its_place() {
        let lens = Lens::new();
        let note = |hz: f32, loud: f32| -> Vec<f32> {
            let step = std::f32::consts::TAU * hz / 48_000.0;
            (0..LOOK).map(|i| (step * i as f32).sin() * loud).collect()
        };
        let top = |bars: [f32; BANDS]| {
            let all = bars.iter().enumerate();
            all.max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i)
        };
        let low = top(spectrum(&lens, &note(110.0, 0.1), 48_000));
        let high = top(spectrum(&lens, &note(5000.0, 0.1), 48_000));
        let at = |hz: f32| (hz / 45.0).ln() / (14_000f32 / 45.0).ln() * BANDS as f32;
        for (found, hz) in [(low, 110.0), (high, 5000.0)] {
            let off = found.map(|f| (f as f32 - at(hz)).abs());
            assert!(off < Some(4.0), "{hz}: {found:?}");
        }
        // No steps among the low notes, where there are more bands than values.
        let bars = spectrum(&lens, &note(110.0, 0.1), 48_000);
        let low = &bars[..BANDS / 4];
        assert!(
            low.windows(3)
                .all(|w| w[0] == 0.0 || w[0] != w[1] || w[1] != w[2])
        );
        assert_eq!(spectrum(&lens, &vec![0.0; LOOK], 48_000), [0.0; BANDS]);
        let loud = |v| {
            spectrum(&lens, &note(440.0, v), 48_000)
                .into_iter()
                .fold(0.0, f32::max)
        };
        assert!(loud(0.05) > loud(0.005) + 20.0);
        let mut bars = [50.0; BANDS];
        follow(&mut bars, &[0.0; BANDS]);
        assert_eq!(bars, [50.0 - FALL; BANDS]);
    }

    /// `cargo test -p nexus-audio real_wave -- --ignored --nocapture`: it only listens.
    #[test]
    #[ignore = "listens to the output of this PC"]
    #[allow(clippy::print_stdout)]
    fn real_wave() {
        let _ear = listen(Source::Output, |now| println!("{now:?}"));
        std::thread::sleep(Duration::from_secs(2));
    }
}
