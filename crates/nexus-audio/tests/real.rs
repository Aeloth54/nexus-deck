//! Tests with real Windows audio. They only touch the silent session opened by the test itself. Run
//! them by hand: `cargo test -p nexus-audio -- --ignored`.
#![allow(clippy::unwrap_used)]

use nexus_audio::{Audio, Channel, Habits, State, Target};
use std::{collections::HashMap, time::Duration};
use tokio::{sync::watch, time::timeout};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::Interface;

/// An audio session of this process, which plays nothing.
struct Silence {
    client: IAudioClient,
    volume: ISimpleAudioVolume,
}

impl Silence {
    fn open() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None)
                .unwrap();
            CoTaskMemFree(Some(format as *const _));
            let volume = client.GetService::<ISimpleAudioVolume>().unwrap();
            client.Start().unwrap();
            Self {
                client: client.cast().unwrap(),
                volume,
            }
        }
    }
    fn level(&self) -> f32 {
        unsafe { self.volume.GetMasterVolume().unwrap() }
    }
}

impl Drop for Silence {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

async fn until(state: &mut watch::Receiver<State>, what: &str, ok: impl Fn(&Channel) -> bool) {
    let wait = state.wait_for(|s| s.channels.get("prova").is_some_and(&ok));
    let found = timeout(Duration::from_secs(5), wait)
        .await
        .map(|r| r.is_ok());
    assert!(found == Ok(true), "{what}");
}

#[tokio::test]
#[ignore = "uses the PC's real audio"]
async fn the_volume_of_an_app_follows_the_channel() {
    let exe = std::env::current_exe().unwrap();
    let exe = exe.file_name().unwrap().to_str().unwrap().to_lowercase();
    let audio = Audio::start();
    let targets = [("prova".to_owned(), Target::Apps(vec![exe]))].into();
    audio.configure(targets, HashMap::new(), Habits::default());
    let mut state = audio.subscribe();

    // The value chosen with the app closed holds when it opens.
    until(&mut state, "no app running", |c| !c.active).await;
    audio.set("prova", 30);
    until(&mut state, "the value stays pending", |c| {
        c.level == Some(30) && !c.active
    })
    .await;
    let first = Silence::open();
    until(&mut state, "the new session is seen", |c| {
        c.level == Some(30) && c.active
    })
    .await;
    assert!((first.level() - 0.30).abs() < 0.005);

    audio.set("prova", 55);
    until(&mut state, "volume", |c| c.level == Some(55)).await;
    assert!((first.level() - 0.55).abs() < 0.005);
    audio.toggle_mute("prova");
    until(&mut state, "muto", |c| c.muted).await;
    audio.toggle_mute("prova");
    until(&mut state, "no longer muted", |c| !c.muted).await;

    // A change made elsewhere, for example in the Windows mixer, arrives by itself.
    unsafe { first.volume.SetMasterVolume(1.0, std::ptr::null()).unwrap() };
    until(&mut state, "outside change", |c| c.level == Some(100)).await;
}
