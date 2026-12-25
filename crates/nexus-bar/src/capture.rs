//! Who is recording from a microphone or a camera right now, asked to Windows itself: the newest
//! versions no longer write it where an app can read it.

use std::sync::{Arc, Mutex, PoisonError};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback,
    IMFSensorActivitiesReportCallback_Impl, IMFSensorActivityMonitor, MF_VERSION, MFSTARTUP_LITE,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, HRESULT, Interface, Ref, Result, implement, s, w};

type Pids = Arc<Mutex<Vec<u32>>>;

/// It belongs to the thread that made it.
pub(crate) struct Capture {
    devices: Option<IMMDeviceEnumerator>,
    /// It tells by itself when a camera starts and stops.
    monitor: Option<IMFSensorActivityMonitor>,
    filming: Pids,
}

impl Capture {
    pub fn new() -> Self {
        // SAFETY: once for this thread, which is ours.
        let devices = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        };
        let filming = Pids::default();
        let monitor = watch_cameras(filming.clone());
        if let Err(e) = &monitor {
            tracing::debug!("the cameras in use can't be read: {e}");
        }
        Self {
            devices: devices.ok(),
            monitor: monitor.ok(),
            filming,
        }
    }

    /// The executables listening to a microphone.
    pub fn listening(&self) -> Vec<String> {
        let mut pids = Vec::new();
        if let Some(devices) = &self.devices {
            let _ = recording(devices, &mut pids);
        }
        paths(pids)
    }

    /// The executables looking through a camera.
    pub fn filming(&self) -> Vec<String> {
        paths(
            self.filming
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        )
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(monitor) = &self.monitor {
            // SAFETY: started in `watch_cameras`.
            let _ = unsafe { monitor.Stop() };
        }
    }
}

fn paths(mut pids: Vec<u32>) -> Vec<String> {
    pids.sort_unstable();
    pids.dedup();
    let own = std::process::id();
    let others = pids.into_iter().filter(|pid| *pid != 0 && *pid != own);
    others
        .filter_map(nexus_apps::exe_of)
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn recording(devices: &IMMDeviceEnumerator, pids: &mut Vec<u32>) -> Result<()> {
    // SAFETY: COM calls on valid objects of this thread.
    unsafe {
        let list = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            // One microphone that doesn't answer must not hide the others.
            let _ = list.Item(i).and_then(|device| sessions(&device, pids));
        }
    }
    Ok(())
}

fn sessions(device: &IMMDevice, pids: &mut Vec<u32>) -> Result<()> {
    // SAFETY: COM calls on valid objects of this thread.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let session: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
            if session.GetState()? == AudioSessionStateActive {
                pids.push(session.GetProcessId()?);
            }
        }
    }
    Ok(())
}

fn watch_cameras(filming: Pids) -> Result<IMFSensorActivityMonitor> {
    type Create = unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *mut Option<IMFSensorActivityMonitor>,
    ) -> HRESULT;
    let told: IMFSensorActivitiesReportCallback = Cameras(filming).into();
    type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
    // SAFETY: the signatures are those of the documentation. The libraries are looked for only now,
    // because the editions of Windows without media features don't have them.
    unsafe {
        let library = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let startup = GetProcAddress(library, s!("MFStartup")).ok_or_else(Error::from_thread)?;
        let startup: Startup = std::mem::transmute(startup);
        startup(MF_VERSION, MFSTARTUP_LITE).ok()?;
        let name = w!("mfsensorgroup.dll");
        let library = LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let create = GetProcAddress(library, s!("MFCreateSensorActivityMonitor"))
            .ok_or_else(Error::from_thread)?;
        let create: Create = std::mem::transmute(create);
        let mut monitor = None;
        create(told.as_raw(), &raw mut monitor).ok()?;
        let monitor = monitor.ok_or_else(Error::empty)?;
        monitor.Start()?;
        Ok(monitor)
    }
}

#[implement(IMFSensorActivitiesReportCallback)]
struct Cameras(Pids);

impl IMFSensorActivitiesReportCallback_Impl for Cameras_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let mut pids = Vec::new();
        let report = report.ok()?;
        // SAFETY: COM calls on the objects Windows has just given.
        unsafe {
            for i in 0..report.GetCount()? {
                let camera = report.GetActivityReport(i)?;
                for n in 0..camera.GetProcessCount()? {
                    let process = camera.GetProcessActivity(n)?;
                    if process.GetStreamingState()?.as_bool() {
                        pids.push(process.GetProcessId()?);
                    }
                }
            }
        }
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = pids;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test -p nexus-bar real_capture -- --ignored --nocapture`: it records nothing.
    #[test]
    #[ignore = "shows which apps of this PC are recording"]
    #[allow(clippy::print_stdout)]
    fn real_capture() {
        let capture = Capture::new();
        println!(
            "cameras can be read: {:?}",
            watch_cameras(Pids::default()).map(|_| ())
        );
        std::thread::sleep(std::time::Duration::from_secs(1));
        let start = std::time::Instant::now();
        println!("listening: {:?}", capture.listening());
        println!("filming: {:?}, {:?}", capture.filming(), start.elapsed());
    }
}
