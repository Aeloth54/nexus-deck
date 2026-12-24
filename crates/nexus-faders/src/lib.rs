//! Physical faders: the Pico over USB serial, one JSON line per message (firmware 4.2).

pub mod flash;

use nexus_text::tr;
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// The Pico is recognized only by its USB code: the description changes from PC to PC.
const PICO: u16 = 0x2E8A;
/// With MicroPython. Other boards and tools carry the same vendor too.
const MICROPYTHON: u16 = 0x0005;
const RETRY: Duration = Duration::from_secs(2);
/// Stops what runs on the Pico and restarts `main.py`, reading the saved calibration again.
const RESTART: &[u8] = b"\x03\x02\r\n\x04";
const LINE_MAX: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    /// The engine started without faders.
    #[default]
    Off,
    Missing,
    /// The port is there but another program uses it, for example the Python app.
    Busy,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub link: Link,
    pub firmware: String,
    pub calibrating: bool,
    /// Position of every fader, from 0 to 100.
    pub positions: Vec<Option<u8>>,
    /// The last firmware upload.
    pub flash: Option<Flash>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Flash {
    pub percent: u8,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calibrate {
    Start,
    /// Saves the ends reached by every fader.
    Finish,
    /// Restarts the Pico, which takes back the earlier calibration.
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Count(usize),
    /// Updates the firmware. With MicroPython inside: first sets up a new Pico.
    Flash(Option<Vec<u8>>),
    Calibrate(Calibrate),
}

#[derive(Clone)]
pub struct Faders {
    commands: Sender<Command>,
    status: watch::Receiver<Status>,
}

impl Faders {
    /// Looks for the Pico and calls `moved(fader, value)` at every movement.
    pub fn start(count: usize, moved: impl Fn(usize, u8) + Send + 'static) -> Self {
        let (faders, mut worker) = channel(count, moved);
        std::thread::Builder::new()
            .name("fader".into())
            .spawn(move || {
                while worker.connect() {
                    std::thread::sleep(RETRY)
                }
            })
            .map(drop)
            .unwrap_or_else(|e| tracing::error!("fader thread not started: {e}"));
        faders
    }

    /// No faders: it opens no ports.
    pub fn off(count: usize) -> Self {
        let (faders, worker) = channel(count, |_, _| {});
        worker.status.send_modify(|s| s.link = Link::Off);
        faders
    }

    pub fn set_count(&self, count: usize) {
        let _ = self.commands.send(Command::Count(count));
    }

    pub fn calibrate(&self, step: Calibrate) {
        let _ = self.commands.send(Command::Calibrate(step));
    }

    /// The result is read in `Status::flash`.
    pub fn flash(&self, micropython: Option<Vec<u8>>) {
        let _ = self.commands.send(Command::Flash(micropython));
    }

    pub fn subscribe(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }
}

fn channel<F: Fn(usize, u8)>(count: usize, moved: F) -> (Faders, Worker<F>) {
    let (commands, inbox) = mpsc::channel();
    let first = Status {
        link: Link::Missing,
        positions: vec![None; count],
        ..Status::default()
    };
    let (status, watching) = watch::channel(first);
    (
        Faders {
            commands,
            status: watching,
        },
        Worker {
            count,
            moved,
            inbox,
            status,
            install: None,
        },
    )
}

#[derive(Debug, Deserialize)]
struct Packet {
    fader: Option<usize>,
    value: Option<f32>,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    fw: String,
    count: Option<usize>,
    active: Option<bool>,
}

struct Worker<F> {
    count: usize,
    moved: F,
    inbox: Receiver<Command>,
    status: watch::Sender<Status>,
    /// New Pico just set up: the firmware must be uploaded by this moment.
    install: Option<Instant>,
}

impl<F: Fn(usize, u8)> Worker<F> {
    /// One connection attempt, which lasts as long as the Pico stays plugged in. `false` = nobody
    /// uses the faders any more.
    fn connect(&mut self) -> bool {
        // Commands given while the Pico was missing no longer count, except the number of faders.
        loop {
            match self.inbox.try_recv() {
                Ok(Command::Count(n)) => self.resize(n),
                Ok(Command::Calibrate(_)) => {}
                Ok(Command::Flash(None)) => {
                    self.flashed(Err(tr!("The Pico is not connected").into()))
                }
                Ok(Command::Flash(Some(uf2))) => self.prepare(&uf2),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return false,
            }
        }
        let port = serialport::available_ports().unwrap_or_default().into_iter().find(|p| {
            matches!(&p.port_type, serialport::SerialPortType::UsbPort(usb) if (usb.vid, usb.pid) == (PICO, MICROPYTHON))
        });
        let Some(port) = port else {
            if self.install.is_some_and(|limit| Instant::now() > limit) {
                self.install = None;
                self.flashed(Err(tr!(
                    "The Pico didn't restart: unplug it and plug it back in"
                )
                .into()));
            }
            self.link(Link::Missing);
            return true;
        };
        let opened = serialport::new(&port.port_name, 115_200)
            .timeout(Duration::from_millis(20))
            .dtr_on_open(true)
            .open();
        match opened {
            Ok(mut serial) => {
                tracing::info!("faders connected on {}", port.port_name);
                let _ = serial.write_request_to_send(true);
                if self.install.take().is_some() {
                    self.write_firmware(&mut serial);
                }
                let ended = self.pump(&mut serial);
                tracing::info!("faders disconnected: {ended}");
                self.link(Link::Missing);
            }
            Err(e) => {
                tracing::debug!("can't open {}: {e}", port.port_name);
                self.link(Link::Busy);
            }
        }
        true
    }

    fn link(&self, link: Link) {
        self.status.send_if_modified(|s| {
            let changed = s.link != link;
            if changed {
                *s = Status {
                    link,
                    flash: s.flash.take(),
                    positions: vec![None; s.positions.len()],
                    ..Status::default()
                };
            }
            changed
        });
    }

    fn flashed(&self, result: Result<(), String>) {
        if let Err(e) = &result {
            tracing::error!("Pico firmware: {e}");
        }
        self.status.send_modify(|s| {
            s.flash = Some(Flash {
                percent: 100,
                done: true,
                error: result.err(),
            })
        });
    }

    fn progress(&self, percent: u8) {
        self.status.send_modify(|s| {
            s.flash = Some(Flash {
                percent,
                ..Flash::default()
            })
        });
    }

    fn write_firmware(&self, port: &mut (impl Read + Write)) {
        self.progress(0);
        let result = flash::write(port, flash::FIRMWARE, |p| self.progress(p));
        self.flashed(result);
    }

    fn prepare(&mut self, uf2: &[u8]) {
        self.progress(0);
        let drive = flash::new_pico().ok_or(
            tr!("No new Pico found: unplug it, then plug it in while holding BOOTSEL").to_owned(),
        );
        match drive.and_then(|d| flash::install(&d, uf2)) {
            Ok(()) => self.install = Some(Instant::now() + Duration::from_secs(40)),
            Err(e) => self.flashed(Err(e)),
        }
    }

    fn resize(&mut self, count: usize) {
        self.count = count;
        self.status.send_modify(|s| s.positions.resize(count, None));
    }

    fn pump(&mut self, port: &mut (impl Read + Write)) -> std::io::Error {
        let mut line = Vec::new();
        let mut chunk = [0u8; 256];
        // The number of faders is corrected only once: if the Pico doesn't accept it, don't insist.
        let mut asked = false;
        if let Err(e) = port.write_all(RESTART) {
            return e;
        }
        loop {
            while let Ok(command) = self.inbox.try_recv() {
                let bytes: Vec<u8> = match command {
                    Command::Count(n) => {
                        self.resize(n);
                        count_command(n)
                    }
                    // A Pico already working already has MicroPython.
                    Command::Flash(_) => {
                        self.write_firmware(port);
                        continue;
                    }
                    Command::Calibrate(Calibrate::Start) => {
                        b"{\"cmd\":\"calibrate_start\"}\n".into()
                    }
                    Command::Calibrate(Calibrate::Finish) => {
                        b"{\"cmd\":\"calibrate_stop\"}\n".into()
                    }
                    Command::Calibrate(Calibrate::Cancel) => {
                        self.status.send_modify(|s| s.calibrating = false);
                        RESTART.into()
                    }
                };
                if let Err(e) = port.write_all(&bytes) {
                    return e;
                }
            }
            let read = match port.read(&mut chunk) {
                Ok(0) => return ErrorKind::UnexpectedEof.into(),
                Ok(n) => n,
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    continue;
                }
                Err(e) => return e,
            };
            for &byte in &chunk[..read] {
                if byte != b'\n' {
                    if line.len() < LINE_MAX {
                        line.push(byte);
                    }
                    continue;
                }
                if let Ok(packet) = serde_json::from_slice::<Packet>(&line)
                    && self.packet(&packet)
                    && !std::mem::replace(&mut asked, true)
                    && let Err(e) = port.write_all(&count_command(self.count))
                {
                    return e;
                }
                line.clear();
            }
        }
    }

    /// Returns `true` if the Pico has a number of faders different from the chosen one.
    fn packet(&self, packet: &Packet) -> bool {
        if let (Some(fader), Some(value)) = (packet.fader, packet.value) {
            // During calibration the ends keep changing: the values mean nothing.
            if fader < self.count && value.is_finite() && !self.status.borrow().calibrating {
                let value = (value.clamp(0.0, 1.0) * 100.0).round() as u8;
                (self.moved)(fader, value);
                self.status.send_modify(|s| {
                    s.link = Link::Connected;
                    s.positions[fader] = Some(value);
                });
            }
        } else if packet.kind == "init" {
            self.status.send_modify(|s| {
                s.link = Link::Connected;
                s.firmware.clone_from(&packet.fw);
            });
            return packet.count.is_some_and(|n| n != self.count);
        } else if packet.kind == "calibrating" {
            self.status
                .send_modify(|s| s.calibrating = packet.active == Some(true));
        }
        false
    }
}

fn count_command(count: usize) -> Vec<u8> {
    format!("{{\"cmd\":\"set_num_faders\",\"count\":{count}}}\n").into_bytes()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    /// A fake Pico: at every read it gives the next piece, then it unplugs.
    struct Pico {
        says: VecDeque<Vec<u8>>,
        heard: Vec<u8>,
    }
    impl Read for Pico {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let Some(piece) = self.says.pop_front() else {
                return Ok(0);
            };
            if piece.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            into[..piece.len()].copy_from_slice(&piece);
            Ok(piece.len())
        }
    }
    impl Write for Pico {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.heard.extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Makes the fake Pico talk and reports movements, final state and bytes received by the Pico.
    fn talk(count: usize, says: &[&str], before: &[Command]) -> (Vec<(usize, u8)>, Status, String) {
        let moves = Rc::new(RefCell::new(Vec::new()));
        let seen = moves.clone();
        let (faders, mut worker) = channel(count, move |f, v| seen.borrow_mut().push((f, v)));
        for command in before {
            faders.commands.send(command.clone()).unwrap();
        }
        let says = says.iter().map(|s| s.as_bytes().to_vec()).collect();
        let mut pico = Pico {
            says,
            heard: Vec::new(),
        };
        worker.pump(&mut pico);
        let status = faders.status.borrow().clone();
        (
            moves.take(),
            status,
            String::from_utf8(pico.heard[RESTART.len()..].to_vec()).unwrap(),
        )
    }

    const INIT5: &str =
        "{\"type\": \"init\", \"fw\": \"4.1\", \"mode\": \"multiplexer\", \"count\": 5}\r\n";

    #[test]
    fn movements_arrive_even_in_pieces_and_among_foreign_lines() {
        let says = [
            "MicroPython v1.28\r\n>>> \r\n",
            INIT5,
            "{\"fader\": 2, \"pin\": null, \"va",
            "",
            "lue\": 0.505}\r\n{\"fader\": 0, \"pin\": null, \"value\": 1.000}\r\n",
            "{\"fader\": 9, \"value\": 0.5}\n{rotto}\n",
        ];
        let (moves, status, heard) = talk(5, &says, &[]);
        assert_eq!(moves, [(2, 51), (0, 100)]);
        assert_eq!(status.link, Link::Connected);
        assert_eq!(status.firmware, "4.1");
        assert_eq!(status.positions, [Some(100), None, Some(51), None, None]);
        assert_eq!(
            heard, "",
            "with the right number the Pico's memory is not rewritten"
        );
    }

    #[test]
    fn the_number_of_faders_is_corrected_only_once() {
        let (_, status, heard) = talk(6, &[INIT5, INIT5], &[]);
        assert_eq!(heard, "{\"cmd\":\"set_num_faders\",\"count\":6}\n");
        assert_eq!(status.positions.len(), 6);
    }

    #[test]
    fn volumes_stand_still_during_calibration() {
        let says = [
            "{\"type\": \"calibrating\", \"active\": true}\n{\"fader\": 1, \"value\": 0.9}\n",
            "{\"type\": \"calibrating\", \"active\": false}\n{\"fader\": 1, \"value\": 0.2}\n",
        ];
        let (moves, status, heard) = talk(5, &says, &[Command::Calibrate(Calibrate::Start)]);
        assert_eq!(moves, [(1, 20)]);
        assert!(!status.calibrating);
        assert_eq!(heard, "{\"cmd\":\"calibrate_start\"}\n");
    }
}
