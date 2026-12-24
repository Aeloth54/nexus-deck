//! Temperatures and fans from the "Nexus Deck Sensors" service, installed separately: reading them
//! needs system privileges, which Nexus doesn't have. Whoever opens the pipe gets a reading in
//! JSON.

use crate::Live;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::watch;
use windows::Win32::Foundation::ERROR_PIPE_BUSY;
use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;

const PIPE: &str = r"\\.\pipe\NexusDeckSensors";
const EVERY: Duration = Duration::from_secs(2);
const MAX: u64 = 1 << 20;
/// Not a precise sensor: the right one for the processor, whichever it is.
pub const CPU: &str = "cpu_temp";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sensor {
    pub id: String,
    /// Kind of component: `Cpu`, `SuperIO`, `Storage`…
    #[serde(rename(deserialize = "hw"))]
    pub part: String,
    #[serde(rename(deserialize = "hwName"))]
    pub device: String,
    pub name: String,
    #[serde(rename(deserialize = "type"))]
    pub kind: Kind,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Temperature,
    /// Revolutions per minute.
    Fan,
    /// Fan power, in percent.
    Control,
}

#[derive(Deserialize)]
struct Reading {
    sensors: Vec<Sensor>,
}

fn parse(text: &[u8]) -> Option<Vec<Sensor>> {
    let reading: Reading = serde_json::from_slice(text).ok()?;
    let mut sensors = reading.sensors;
    // Drives also tell at what temperature to worry: those aren't measurements.
    sensors.retain(|s| {
        !(s.part == "Storage" && (s.name.starts_with("Warning") || s.name.starts_with("Critical")))
    });
    for s in &mut sensors {
        s.device = s.device.trim().to_owned();
    }
    Some(sensors)
}

/// Intel calls it "CPU Package", AMD "Core (Tctl/Tdie)". Zero isn't a real temperature.
fn cpu(sensors: &[Sensor]) -> Option<&Sensor> {
    let mut temps = sensors
        .iter()
        .filter(|s| s.part == "Cpu" && s.kind == Kind::Temperature && s.value > 0.0);
    let named = temps.clone().find(|s| {
        let name = s.name.to_lowercase();
        name == "cpu package" || name.contains("tctl")
    });
    named.or_else(|| temps.next())
}

/// All the PC's sensors. It blocks: the first reading may take a few seconds.
pub fn list() -> Option<Vec<Sensor>> {
    let open = || -> std::io::Result<File> {
        OpenOptions::new()
            .read(true)
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(PIPE)
    };
    let mut pipe = None;
    for _ in 0..10 {
        match open() {
            Ok(file) => pipe = Some(file),
            // It's answering someone else.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(_) => return None,
        }
        break;
    }
    let mut text = Vec::new();
    // After the reading the service hangs up, and Windows reports it as an error: the text counts.
    let _ = pipe?.take(MAX).read_to_end(&mut text);
    parse(&text)
}

pub(crate) fn run(live: &watch::Sender<Live>, wanted: &Mutex<BTreeSet<String>>) {
    let mut missing = false;
    loop {
        std::thread::sleep(EVERY);
        let wanted = wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if wanted.is_empty() || live.receiver_count() == 0 {
            continue;
        }
        let read = list();
        if read.is_none() && !missing {
            tracing::info!("the sensor service is not responding");
        }
        missing = read.is_none();
        let found = pick(&read.unwrap_or_default(), &wanted);
        live.send_if_modified(|l| crate::replace(&mut l.sensors, found));
        if missing {
            std::thread::sleep(Duration::from_secs(20));
        }
    }
}

fn pick(sensors: &[Sensor], wanted: &BTreeSet<String>) -> BTreeMap<String, (i64, Kind)> {
    let one = |id: &String| {
        let found = match id.as_str() {
            CPU => cpu(sensors),
            _ => sensors.iter().find(|s| s.id == *id),
        };
        found.map(|s| (id.clone(), (s.value.round() as i64, s.kind)))
    };
    wanted.iter().filter_map(one).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const READING: &str = r#"{"v":2,"driver":true,"error":"","sensors":[
        {"id":"/fan/0","hw":"SuperIO","hwName":"ITE","name":"CPU Fan","type":"Fan","value":1650.4},
        {"id":"/amdcpu/0/temperature/3","hw":"Cpu","hwName":"AMD","name":"CCD1 (Tdie)","type":"Temperature","value":36},
        {"id":"/amdcpu/0/temperature/2","hw":"Cpu","hwName":"AMD","name":"Core (Tctl/Tdie)","type":"Temperature","value":50.6},
        {"id":"/nvme/3/temperature/10","hw":"Storage","hwName":"X ","name":"Warning Temperature","type":"Temperature","value":82}]}"#;

    #[test]
    fn only_the_wanted_measures_are_kept() {
        let sensors = parse(READING.as_bytes()).unwrap();
        assert_eq!(sensors.len(), 3, "thresholds are not measures");
        let wanted = [CPU, "/fan/0", "/sparito"].map(str::to_owned).into();
        let found = pick(&sensors, &wanted);
        assert_eq!(found[CPU], (51, Kind::Temperature));
        assert_eq!(found["/fan/0"], (1650, Kind::Fan));
        assert_eq!(found.len(), 2);
        assert!(parse(b"{").is_none());
    }

    #[test]
    #[ignore = "reads this PC's real sensors"]
    fn real_sensors() {
        let sensors = list().unwrap();
        println!("{} sensors, CPU {:?}", sensors.len(), cpu(&sensors));
        assert!(cpu(&sensors).is_some());
    }
}
