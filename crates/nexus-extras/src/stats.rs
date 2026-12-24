//! CPU, memory and NVIDIA graphics card, once a second.

use crate::Live;
use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};
use std::time::Duration;
use tokio::sync::watch;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    /// Percentages from 0 to 100.
    pub cpu: Option<u8>,
    pub ram: Option<u8>,
    pub gpu: Option<u8>,
    /// Degrees.
    pub gpu_temp: Option<u8>,
}

pub fn run(live: &watch::Sender<Live>) {
    let nvml = Nvml::init()
        .inspect_err(|e| tracing::info!("no graphics card data: {e}"))
        .ok();
    let gpu = nvml.as_ref().and_then(|n| n.device_by_index(0).ok());
    let mut before = None;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if live.receiver_count() == 0 {
            before = None;
            continue;
        }
        let now = cpu_times();
        let cpu = before.zip(now).and_then(|(a, b)| busy(a, b));
        before = now;
        let stats = Stats {
            cpu,
            ram: memory(),
            gpu: gpu
                .as_ref()
                .and_then(|g| g.utilization_rates().ok())
                .map(|u| u.gpu.min(100) as u8),
            gpu_temp: gpu
                .as_ref()
                .and_then(|g| g.temperature(TemperatureSensor::Gpu).ok())
                .map(|t| t.min(255) as u8),
        };
        live.send_if_modified(|l| crate::replace(&mut l.stats, Some(stats)));
    }
}

/// Idle time and total time of all the cores.
fn cpu_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: three pointers valid for the duration of the call.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    // Kernel time already includes the idle one.
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

fn busy(before: (u64, u64), now: (u64, u64)) -> Option<u8> {
    let total = now.1.checked_sub(before.1).filter(|t| *t > 0)?;
    let idle = now.0.saturating_sub(before.0).min(total);
    Some(((total - idle) * 100).div_ceil(total) as u8)
}

fn memory() -> Option<u8> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure declares its size, as required.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.dwMemoryLoad.min(100) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_is_the_part_that_is_not_idle() {
        assert_eq!(busy((100, 1000), (175, 1100)), Some(25));
        assert_eq!(busy((100, 1000), (200, 1100)), Some(0));
        assert_eq!(busy((100, 1000), (100, 1000)), None, "no time passed");
    }
}
