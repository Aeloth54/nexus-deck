//! The thread that owns all the Core Audio objects.
//!
//! Windows' notifications arrive on other threads: they only queue an event.

use crate::hush::{Ear, Hush};
use crate::memory::Memory;
use crate::wanted::Wanted;
use crate::{Channel, Event, Habits, State, Target, Targets};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    IAudioMeterInformation,
};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{
    BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR, Result as WinResult, implement,
};

/// Signs the changes made from here, to recognize them when Windows sends them back.
const OURS: GUID = GUID::from_u128(0x6e65_7875_732d_7273_2d61_7564_696f_0001);

/// Undocumented interface, the same the Python app uses: it's the only way to change the default
/// output. If Microsoft removes it, `CoCreateInstance` fails and the log shows it.
#[allow(non_snake_case)]
mod policy {
    use windows::Win32::Media::Audio::ERole;
    use windows::core::{HRESULT, IUnknown, PCWSTR, interface};

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self) -> HRESULT;
        fn GetDeviceFormat(&self) -> HRESULT;
        fn ResetDeviceFormat(&self) -> HRESULT;
        fn SetDeviceFormat(&self) -> HRESULT;
        fn GetProcessingPeriod(&self) -> HRESULT;
        fn SetProcessingPeriod(&self) -> HRESULT;
        fn GetShareMode(&self) -> HRESULT;
        fn SetShareMode(&self) -> HRESULT;
        fn GetPropertyValue(&self) -> HRESULT;
        fn SetPropertyValue(&self) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
    }
}
use policy::IPolicyConfig;
const POLICY_CONFIG: GUID = GUID::from_u128(0x870a_f99c_171d_4f9e_af0d_e63d_f40c_2bc9);

pub(crate) fn run(
    inbox: &Receiver<Event>,
    notify: &Sender<Event>,
    publish: &watch::Sender<State>,
) -> WinResult<()> {
    // SAFETY: COM is initialized once on this thread, which owns all the objects.
    let devices: IMMDeviceEnumerator = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?
    };
    let watcher: IMMNotificationClient = DeviceWatcher(notify.clone()).into();
    unsafe { devices.RegisterEndpointNotificationCallback(&watcher)? };

    let mut engine = Engine {
        devices,
        notify: notify.clone(),
        targets: Targets::new(),
        aliases: HashMap::new(),
        master: None,
        mic: None,
        outputs: Vec::new(),
        managers: Vec::new(),
        sessions: Vec::new(),
        known: HashSet::new(),
        wanted: Wanted::default(),
        remember: false,
        memory: Memory::default(),
        hush: None,
        ear: Ear::default(),
        lowered: HashMap::new(),
    };
    engine.open_devices();

    loop {
        let first = match engine.wait() {
            Some(wait) => match inbox.recv_timeout(wait) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match inbox.recv() {
                Ok(event) => Some(event),
                Err(_) => break,
            },
        };
        engine.listen();
        if engine.memory.wait(Instant::now()) == Some(Duration::ZERO) {
            engine.memory.write();
        }
        // What is shown doesn't change by itself.
        let Some(first) = first else { continue };
        // Whatever is already queued is done in one go, and for a fader the last value counts.
        let batch: Vec<Event> = std::iter::once(first).chain(inbox.try_iter()).collect();
        let (mut reopen, mut rescan) = (false, false);
        for (i, event) in batch.iter().enumerate() {
            let done = match event {
                Event::Set(id, level) => {
                    let newer = |e: &Event| matches!(e, Event::Set(other, _) if other == id);
                    if batch[i + 1..].iter().any(newer) {
                        Ok(())
                    } else {
                        engine.set(id, *level)
                    }
                }
                Event::ToggleMute(id) => engine.mute(id, None),
                Event::Mute(id, muted) => engine.mute(id, Some(*muted)),
                Event::NextOutput => engine.next_output(),
                Event::UseOutput(id) => engine.use_output(id),
                Event::Configure(targets, aliases, habits) => {
                    engine.wanted.keep(targets);
                    engine.targets.clone_from(targets);
                    engine.aliases.clone_from(aliases);
                    engine.set_habits(habits);
                    Ok(())
                }
                Event::Rest(done) => {
                    engine.release();
                    engine.hush = None;
                    engine.memory.write();
                    let _ = done.send(());
                    Ok(())
                }
                Event::Playing => Ok(()),
                Event::Devices => {
                    reopen = true;
                    Ok(())
                }
                Event::Sessions => {
                    rescan = true;
                    Ok(())
                }
                Event::Changed(app) => {
                    // The user adjusted the app elsewhere: the value chosen from here no longer
                    // holds.
                    if let Some(app) = app {
                        engine.wanted.forget(&engine.targets, app);
                        engine.changed(app);
                    }
                    Ok(())
                }
            };
            if let Err(e) = done {
                tracing::warn!("audio command failed: {e}");
            }
        }
        if reopen {
            engine.open_devices();
        } else if rescan {
            engine.scan_sessions();
        }
        let now = engine.state();
        publish.send_if_modified(|old| {
            let changed = *old != now;
            if changed {
                *old = now;
            }
            changed
        });
    }
    unsafe {
        engine
            .devices
            .UnregisterEndpointNotificationCallback(&watcher)
    }
}

struct Engine {
    devices: IMMDeviceEnumerator,
    notify: Sender<Event>,
    targets: Targets,
    aliases: HashMap<String, String>,
    master: Option<Endpoint>,
    mic: Option<Endpoint>,
    /// Id and name.
    outputs: Vec<(String, String)>,
    managers: Vec<Manager>,
    sessions: Vec<Session>,
    known: HashSet<String>,
    wanted: Wanted,
    remember: bool,
    memory: Memory,
    hush: Option<Hush>,
    ear: Ear,
    /// The sessions lowered now, with their own volume.
    lowered: HashMap<String, f32>,
}

impl Engine {
    fn open_devices(&mut self) {
        self.master = self.endpoint(eRender);
        self.mic = self.endpoint(eCapture);
        // All the outputs, not only the default one: an app may be bound to another.
        self.sessions.clear();
        self.managers.clear();
        self.outputs.clear();
        match active(&self.devices, eRender) {
            Ok(found) => {
                for device in found {
                    if let (Ok(id), Ok(name)) = (device_id(&device), device_name(&device)) {
                        self.outputs.push((id, name));
                    }
                    match Manager::open(&device, &self.notify) {
                        Ok(manager) => self.managers.push(manager),
                        Err(e) => tracing::warn!("can't read the apps of an output: {e}"),
                    }
                }
            }
            Err(e) => tracing::warn!("can't read the audio outputs: {e}"),
        }
        self.scan_sessions();
    }

    fn endpoint(&self, flow: EDataFlow) -> Option<Endpoint> {
        // SAFETY: COM call on a valid object of this thread.
        let device = unsafe { self.devices.GetDefaultAudioEndpoint(flow, eConsole) }.ok()?;
        Endpoint::open(&device, &self.notify)
            .inspect_err(|e| tracing::warn!("can't open the audio device: {e}"))
            .ok()
    }

    fn scan_sessions(&mut self) {
        let mut sessions = Vec::new();
        for manager in &self.managers {
            if let Err(e) = manager.list(&self.notify, &mut sessions) {
                tracing::warn!("can't list the apps: {e}");
            }
        }
        self.sessions = sessions;
        for session in &self.sessions {
            if self.known.contains(&session.id) {
                continue;
            }
            let app = std::slice::from_ref(&session.app);
            let wanted = self.wanted.of(&self.targets, app);
            let notes = &mut self.memory.notes;
            // It closed while it was lowered: Windows gave it that volume again.
            let before = notes.lowered.remove(&session.app);
            let kept = notes.levels.get(&session.app).copied();
            let level = wanted.level.or(kept).or(before);
            if let Some(level) = level {
                let _ = session.set(level);
                if self.remember {
                    notes.levels.insert(session.app.clone(), level);
                }
            }
            let _ = wanted.muted.map(|m| session.mute(m));
        }
        self.known = self.sessions.iter().map(|s| s.id.clone()).collect();
        self.lowered.retain(|id, _| self.known.contains(id));
    }

    /// How long it can sleep; `None`: until something happens.
    fn wait(&mut self) -> Option<Duration> {
        let ear = if self.ear.is_moving() {
            Some(Duration::from_millis(50))
        } else {
            (self.ear.is_down() || self.is_in_call()).then_some(Duration::from_millis(100))
        };
        let memory = self.memory.wait(Instant::now());
        ear.into_iter().chain(memory).min()
    }

    fn is_in_call(&self) -> bool {
        let Some(hush) = &self.hush else { return false };
        self.of(&hush.voices).any(Session::is_playing)
    }

    fn set_habits(&mut self, habits: &Habits) {
        if self.hush != habits.hush {
            self.release();
            self.hush.clone_from(&habits.hush);
        }
        if !self.memory.is(&habits.file) {
            self.memory = Memory::open(&habits.file);
            // Nexus closed while these were lowered.
            let lowered = std::mem::take(&mut self.memory.notes.lowered);
            for session in &self.sessions {
                if let Some(level) = lowered.get(&session.app) {
                    let _ = session.set(*level);
                }
            }
            let open = |app: &str| self.sessions.iter().any(|s| s.app == app);
            let later = lowered.into_iter().filter(|(app, _)| !open(app));
            self.memory.notes.lowered = later.collect();
        }
        self.remember = habits.remember;
        if !self.remember {
            self.memory.notes.levels.clear();
        }
    }

    /// Lowers the music while someone talks. It costs nothing outside calls.
    fn listen(&mut self) {
        let Some(hush) = &self.hush else { return };
        if !self.ear.is_down() && !self.is_in_call() {
            return;
        }
        let voices = self.of(&hush.voices).filter(|s| s.is_playing());
        let peak = voices.map(Session::peak).fold(0.0, f32::max);
        let moved = self.ear.listen(peak, Instant::now());
        if !self.ear.is_down() {
            if moved {
                self.release();
            }
            return;
        }
        let part = self.ear.part(hush.to);
        for session in &self.sessions {
            if !hush.quiet.contains(&session.app) {
                continue;
            }
            let own = match self.lowered.get(&session.id) {
                Some(_) if !moved => continue,
                Some(own) => *own,
                None => {
                    let Ok(own) = session.level() else { continue };
                    self.lowered.insert(session.id.clone(), own);
                    let notes = &mut self.memory.notes.lowered;
                    notes.insert(session.app.clone(), percent(own));
                    own
                }
            };
            let _ = session.set_exactly(own * part);
        }
    }

    /// Everything back to its own volume, at once.
    fn release(&mut self) {
        for (id, own) in self.lowered.drain() {
            if let Some(session) = self.sessions.iter().find(|s| s.id == id) {
                let _ = session.set_exactly(own);
                self.memory.notes.lowered.remove(&session.app);
            }
        }
        self.ear = Ear::default();
    }

    /// The volume of a session as the user chose it, even while it is lowered.
    fn read(&self, session: &Session) -> WinResult<(u8, bool)> {
        let (level, muted) = session.read()?;
        let own = self.lowered.get(&session.id).map(|own| percent(*own));
        Ok((own.unwrap_or(level), muted))
    }

    /// An app was adjusted elsewhere: that is its volume now.
    fn changed(&mut self, app: &str) {
        for session in self.sessions.iter().filter(|s| s.app == app) {
            let Ok(level) = session.level() else { continue };
            if let Some(own) = self.lowered.get_mut(&session.id) {
                *own = level;
                let notes = &mut self.memory.notes.lowered;
                notes.insert(app.to_owned(), percent(level));
            }
            if self.remember {
                let notes = &mut self.memory.notes.levels;
                notes.insert(app.to_owned(), percent(level));
            }
        }
    }

    fn set_apps(&mut self, apps: &[String], level: u8) -> WinResult<()> {
        let mut done = Ok(());
        for session in self.sessions.iter().filter(|s| apps.contains(&s.app)) {
            let own = f32::from(level) / 100.0;
            let now = match (self.lowered.get_mut(&session.id), &self.hush) {
                (Some(old), Some(hush)) => {
                    *old = own;
                    let notes = &mut self.memory.notes.lowered;
                    notes.insert(session.app.clone(), level);
                    own * self.ear.part(hush.to)
                }
                _ => own,
            };
            done = done.and(session.set_exactly(now));
            if self.remember {
                let notes = &mut self.memory.notes.levels;
                notes.insert(session.app.clone(), level);
            }
        }
        done
    }

    fn of<'a>(&'a self, apps: &'a [String]) -> impl Iterator<Item = &'a Session> {
        self.sessions.iter().filter(move |s| apps.contains(&s.app))
    }

    fn set(&mut self, id: &str, level: u8) -> WinResult<()> {
        match self.targets.get(id) {
            Some(Target::Master) => self.master.as_ref().map_or(Ok(()), |e| e.set(level)),
            Some(Target::Mic) => self.mic.as_ref().map_or(Ok(()), |e| e.set(level)),
            Some(Target::Apps(apps)) => {
                let done = self.set_apps(&apps.clone(), level);
                self.wanted.set_level(&self.targets, id, level);
                done
            }
            None => Ok(()),
        }
    }

    /// `None`: the opposite of now.
    fn mute(&mut self, id: &str, muted: Option<bool>) -> WinResult<()> {
        match self.targets.get(id) {
            Some(Target::Master) => self.master.as_ref().map_or(Ok(()), |e| e.mute(muted)),
            Some(Target::Mic) => self.mic.as_ref().map_or(Ok(()), |e| e.mute(muted)),
            Some(Target::Apps(apps)) => {
                let muted = muted.unwrap_or_else(|| !self.apps_channel(apps).muted);
                let done = each(self.of(apps), |s| s.mute(muted));
                self.wanted.set_muted(&self.targets, id, muted);
                done
            }
            None => Ok(()),
        }
    }

    fn next_output(&mut self) -> WinResult<()> {
        let found = active(&self.devices, eRender)?;
        let ids = found.iter().map(device_id).collect::<WinResult<Vec<_>>>()?;
        let current = self.master.as_ref().map(|e| e.id.as_str());
        let at = ids.iter().position(|id| Some(id.as_str()) == current);
        let next = at.map_or(0, |i| (i + 1) % ids.len().max(1));
        match ids.get(next) {
            Some(id) if Some(id.as_str()) != current => make_default(id),
            _ => Ok(()),
        }
        // The new state arrives with Windows' notification.
    }

    fn use_output(&mut self, id: &str) -> WinResult<()> {
        let known = self.outputs.iter().any(|(o, _)| o == id);
        if known && self.master.as_ref().is_none_or(|e| e.id != id) {
            make_default(id)?;
        }
        Ok(())
    }

    fn apps_channel(&self, apps: &[String]) -> Channel {
        let wanted = self.wanted.of(&self.targets, apps);
        let read: Vec<(u8, bool)> = self.of(apps).filter_map(|s| self.read(s).ok()).collect();
        if read.is_empty() {
            return Channel {
                level: wanted.level,
                muted: wanted.muted.unwrap_or(false),
                active: false,
            };
        }
        let sum: usize = read.iter().map(|(level, _)| usize::from(*level)).sum();
        Channel {
            level: Some((sum as f32 / read.len() as f32).round() as u8),
            muted: read.iter().all(|(_, muted)| *muted),
            active: true,
        }
    }

    fn state(&self) -> State {
        let endpoint = |e: &Option<Endpoint>| {
            let read = e.as_ref().and_then(|e| e.read().ok());
            read.map_or_else(Channel::default, |(level, muted)| Channel {
                level: Some(level),
                muted,
                active: true,
            })
        };
        let channels = self
            .targets
            .iter()
            .map(|(id, target)| {
                let channel = match target {
                    Target::Master => endpoint(&self.master),
                    Target::Mic => endpoint(&self.mic),
                    Target::Apps(apps) => self.apps_channel(apps),
                };
                (id.clone(), channel)
            })
            .collect();
        let name = |e: &Option<Endpoint>| {
            let e = e.as_ref()?;
            let alias = self
                .aliases
                .get(&e.id)
                .or_else(|| self.aliases.get(&e.name));
            Some(alias.unwrap_or(&e.name).clone())
        };
        State {
            channels,
            output: name(&self.master),
            mic: name(&self.mic),
            output_id: self.master.as_ref().map(|e| e.id.clone()),
            outputs: self
                .outputs
                .iter()
                .map(|(id, name)| {
                    let alias = self.aliases.get(id).or_else(|| self.aliases.get(name));
                    (id.clone(), alias.unwrap_or(name).clone())
                })
                .collect(),
        }
    }
}

/// On all of them, even if one doesn't answer: the first error is reported.
fn each<T>(all: impl Iterator<Item = T>, act: impl Fn(T) -> WinResult<()>) -> WinResult<()> {
    all.map(act).fold(Ok(()), WinResult::and)
}

fn percent(scalar: f32) -> u8 {
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Copies a string allocated by COM and frees it.
fn take(text: PWSTR) -> String {
    // SAFETY: `text` comes from a successful COM call, which hands over its ownership.
    unsafe {
        let owned = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.as_ptr() as *const _));
        owned
    }
}

fn device_id(device: &IMMDevice) -> WinResult<String> {
    Ok(take(unsafe { device.GetId()? }))
}

fn active(devices: &IMMDeviceEnumerator, flow: EDataFlow) -> WinResult<Vec<IMMDevice>> {
    // SAFETY: COM calls on valid objects of this thread.
    unsafe {
        let list = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?).map(|i| list.Item(i)).collect()
    }
}

fn device_name(device: &IMMDevice) -> WinResult<String> {
    // SAFETY: COM calls on valid objects of this thread.
    unsafe {
        let properties = device.OpenPropertyStore(STGM_READ)?;
        Ok(properties.GetValue(&PKEY_Device_FriendlyName)?.to_string())
    }
}

/// Default output for every use: normal, multimedia and communications.
fn make_default(id: &str) -> WinResult<()> {
    let id = HSTRING::from(id);
    // SAFETY: `id` lives for the whole call; the method signature is the one Windows uses.
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        for role in [eConsole, eMultimedia, eCommunications] {
            policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}

/// Default output or input.
struct Endpoint {
    id: String,
    name: String,
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Endpoint {
    fn open(device: &IMMDevice, notify: &Sender<Event>) -> WinResult<Self> {
        let id = device_id(device)?;
        // SAFETY: COM calls on valid objects of this thread.
        unsafe {
            let name = device_name(device)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioEndpointVolumeCallback = EndpointWatcher(notify.clone()).into();
            volume.RegisterControlChangeNotify(&callback)?;
            Ok(Self {
                id,
                name,
                volume,
                callback,
            })
        }
    }

    fn read(&self) -> WinResult<(u8, bool)> {
        unsafe {
            Ok((
                percent(self.volume.GetMasterVolumeLevelScalar()?),
                self.volume.GetMute()?.as_bool(),
            ))
        }
    }

    fn set(&self, level: u8) -> WinResult<()> {
        unsafe {
            self.volume
                .SetMasterVolumeLevelScalar(f32::from(level) / 100.0, &OURS)
        }
    }

    /// `None`: the opposite of now.
    fn mute(&self, muted: Option<bool>) -> WinResult<()> {
        unsafe {
            let muted = match muted {
                Some(muted) => muted,
                None => !self.volume.GetMute()?.as_bool(),
            };
            self.volume.SetMute(muted, &OURS)
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        // SAFETY: the same callback registered in `open`.
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.callback) };
    }
}

/// The apps playing on an output.
struct Manager {
    manager: IAudioSessionManager2,
    callback: IAudioSessionNotification,
}

impl Manager {
    fn open(device: &IMMDevice, notify: &Sender<Event>) -> WinResult<Self> {
        // SAFETY: COM calls on valid objects of this thread.
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioSessionNotification = NewSessionWatcher(notify.clone()).into();
            manager.RegisterSessionNotification(&callback)?;
            Ok(Self { manager, callback })
        }
    }

    /// It must be called at least once: only afterwards does Windows send notices about new apps.
    fn list(&self, notify: &Sender<Event>, into: &mut Vec<Session>) -> WinResult<()> {
        unsafe {
            let list = self.manager.GetSessionEnumerator()?;
            for i in 0..list.GetCount()? {
                let control: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
                if control.GetState()? != AudioSessionStateExpired
                    && let Some(session) = Session::open(control, notify)
                {
                    into.push(session);
                }
            }
        }
        Ok(())
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        // SAFETY: the same callback registered in `open`.
        let _ = unsafe { self.manager.UnregisterSessionNotification(&self.callback) };
    }
}

struct Session {
    id: String,
    /// Executable, lowercase.
    app: String,
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
    callback: IAudioSessionEvents,
}

impl Session {
    /// `None` for system sounds and for processes that can't be read.
    fn open(control: IAudioSessionControl2, notify: &Sender<Event>) -> Option<Self> {
        // SAFETY: COM calls on valid objects of this thread.
        unsafe {
            let app = executable(control.GetProcessId().ok()?)?;
            let id = take(control.GetSessionInstanceIdentifier().ok()?);
            let volume: ISimpleAudioVolume = control.cast().ok()?;
            let watcher = SessionWatcher {
                notify: notify.clone(),
                app: app.clone(),
            };
            let callback: IAudioSessionEvents = watcher.into();
            control.RegisterAudioSessionNotification(&callback).ok()?;
            Some(Self {
                id,
                app,
                meter: control.cast().ok(),
                control,
                volume,
                callback,
            })
        }
    }

    fn read(&self) -> WinResult<(u8, bool)> {
        unsafe {
            Ok((
                percent(self.volume.GetMasterVolume()?),
                self.volume.GetMute()?.as_bool(),
            ))
        }
    }

    fn set(&self, level: u8) -> WinResult<()> {
        self.set_exactly(f32::from(level) / 100.0)
    }

    fn set_exactly(&self, level: f32) -> WinResult<()> {
        unsafe { self.volume.SetMasterVolume(level.clamp(0.0, 1.0), &OURS) }
    }

    fn level(&self) -> WinResult<f32> {
        unsafe { self.volume.GetMasterVolume() }
    }

    fn is_playing(&self) -> bool {
        // SAFETY: COM call on a valid object of this thread.
        unsafe { self.control.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)
    }

    /// How loud it is now, from 0 to 1.
    fn peak(&self) -> f32 {
        // SAFETY: as above.
        let peak = |m: &IAudioMeterInformation| unsafe { m.GetPeakValue() }.ok();
        self.meter.as_ref().and_then(peak).unwrap_or(0.0)
    }

    fn mute(&self, muted: bool) -> WinResult<()> {
        unsafe { self.volume.SetMute(muted, &OURS) }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the same callback registered in `open`.
        let _ = unsafe {
            self.control
                .UnregisterAudioSessionNotification(&self.callback)
        };
    }
}

fn executable(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the handle is closed right away; `length` tells how big `buffer` is.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        read.ok()?;
    }
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    Some(path.rsplit('\\').next()?.to_lowercase())
}

#[implement(IAudioEndpointVolumeCallback)]
struct EndpointWatcher(Sender<Event>);

impl IAudioEndpointVolumeCallback_Impl for EndpointWatcher_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> WinResult<()> {
        // SAFETY: Windows passes a pointer valid for the duration of the call.
        if unsafe { data.as_ref() }.is_some_and(|d| d.guidEventContext != OURS) {
            let _ = self.0.send(Event::Changed(None));
        }
        Ok(())
    }
}

#[implement(IAudioSessionNotification)]
struct NewSessionWatcher(Sender<Event>);

impl IAudioSessionNotification_Impl for NewSessionWatcher_Impl {
    fn OnSessionCreated(&self, _: windows::core::Ref<IAudioSessionControl>) -> WinResult<()> {
        let _ = self.0.send(Event::Sessions);
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
struct SessionWatcher {
    notify: Sender<Event>,
    app: String,
}

impl IAudioSessionEvents_Impl for SessionWatcher_Impl {
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, context: *const GUID) -> WinResult<()> {
        // SAFETY: null pointer, or valid for the duration of the call.
        if unsafe { context.as_ref() } != Some(&OURS) {
            let _ = self.notify.send(Event::Changed(Some(self.app.clone())));
        }
        Ok(())
    }
    fn OnStateChanged(&self, state: AudioSessionState) -> WinResult<()> {
        let _ = self.notify.send(if state == AudioSessionStateExpired {
            Event::Sessions
        } else {
            Event::Playing
        });
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> WinResult<()> {
        let _ = self.notify.send(Event::Sessions);
        Ok(())
    }
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> WinResult<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> WinResult<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(
        &self,
        _: u32,
        _: *const f32,
        _: u32,
        _: *const GUID,
    ) -> WinResult<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> WinResult<()> {
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceWatcher(Sender<Event>);

impl IMMNotificationClient_Impl for DeviceWatcher_Impl {
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> WinResult<()> {
        if role == eConsole {
            let _ = self.0.send(Event::Devices);
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> WinResult<()> {
        let _ = self.0.send(Event::Devices);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> WinResult<()> {
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn an_unresponsive_app_does_not_stop_the_others() {
        let heard = std::cell::RefCell::new(Vec::new());
        let done = each([1, 2, 3].into_iter(), |app| {
            heard.borrow_mut().push(app);
            if app == 1 {
                Err(windows::Win32::Foundation::E_FAIL.into())
            } else {
                Ok(())
            }
        });
        assert!(done.is_err());
        assert_eq!(heard.into_inner(), [1, 2, 3]);
    }

    /// Sets as default the output that already is: it tests the interface without changing
    /// anything.
    #[test]
    #[ignore = "uses the PC's real audio"]
    fn the_default_output_can_be_set() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let current =
                || device_id(&devices.GetDefaultAudioEndpoint(eRender, eConsole).unwrap());
            let before = current().unwrap();
            make_default(&before).unwrap();
            assert_eq!(current().unwrap(), before);
        }
    }
}
