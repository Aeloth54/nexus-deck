//! Uploads the firmware to the Pico: `main.py` through MicroPython's raw REPL, or MicroPython
//! itself on a new Pico, which shows up as a USB drive.

use nexus_text::tr;
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FIRMWARE: &[u8] = include_bytes!("../firmware/main.py");
const CHUNK: usize = 256;
const WAIT: Duration = Duration::from_secs(5);

type Done<T> = Result<T, String>;

/// Version of the firmware inside Nexus.
pub fn version() -> &'static str {
    let text = std::str::from_utf8(FIRMWARE).unwrap_or_default();
    let line = text.lines().find_map(|l| l.strip_prefix("FW_VERSION = \""));
    line.and_then(|l| l.split('"').next()).unwrap_or("?")
}

struct Repl<'a, P> {
    port: &'a mut P,
    heard: Vec<u8>,
}

impl<P: Read + Write> Repl<'_, P> {
    fn write(&mut self, bytes: &[u8]) -> Done<()> {
        for piece in bytes.chunks(CHUNK) {
            self.port
                .write_all(piece)
                .map_err(|_| tr!("The Pico was disconnected"))?;
        }
        Ok(())
    }

    /// Everything up to and including `end`.
    fn until(&mut self, end: &[u8]) -> Done<Vec<u8>> {
        let limit = Instant::now() + WAIT;
        let mut chunk = [0u8; 256];
        loop {
            if let Some(at) = self.heard.windows(end.len()).position(|w| w == end) {
                return Ok(self.heard.drain(..at + end.len()).collect());
            }
            if Instant::now() > limit {
                return Err(tr!("The Pico stopped responding").into());
            }
            match self.port.read(&mut chunk) {
                Ok(0) => return Err(tr!("The Pico was disconnected").into()),
                Ok(n) => self.heard.extend(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(_) => return Err(tr!("The Pico was disconnected").into()),
            }
        }
    }

    /// Runs some Python on the Pico and returns what it wrote.
    fn run(&mut self, code: &str) -> Done<String> {
        self.write(code.as_bytes())?;
        self.write(b"\x04")?;
        self.until(b"OK")?;
        let said = self.until(b"\x04")?;
        let wrong = self.until(b"\x04")?;
        self.until(b">")?;
        let text = |b: &[u8]| String::from_utf8_lossy(&b[..b.len() - 1]).trim().to_owned();
        match text(&wrong) {
            w if w.is_empty() => Ok(text(&said)),
            w => Err(tr!(
                "Error on the Pico: {why}",
                why = w.lines().last().unwrap_or_default()
            )),
        }
    }
}

/// Writes the firmware next to the old one, checks it and only then swaps them.
pub fn write(port: &mut (impl Read + Write), firmware: &[u8], progress: impl Fn(u8)) -> Done<()> {
    let mut repl = Repl {
        port,
        heard: Vec::new(),
    };
    // Stops the running program and opens the raw REPL.
    repl.write(b"\r\x03\x03\r\x01")?;
    repl.until(b"raw REPL; CTRL-B to exit\r\n>").map_err(|_| {
        tr!("The Pico doesn't answer as MicroPython: if it's new, use \"Set up a new Pico\"")
    })?;
    let done = send(&mut repl, firmware, progress);
    // In any case it goes back to normal operation: `main.py` starts again.
    let _ = repl.write(b"\x02\x04");
    done
}

fn send<P: Read + Write>(repl: &mut Repl<P>, firmware: &[u8], progress: impl Fn(u8)) -> Done<()> {
    repl.run("f = open('main.py.new', 'wb')")?;
    for (n, piece) in firmware.chunks(CHUNK).enumerate() {
        let hex: String = piece.iter().map(|b| format!("\\x{b:02x}")).collect();
        repl.run(&format!("f.write(b'{hex}') and None"))?;
        progress((((n + 1) * CHUNK * 95) / firmware.len()).min(95) as u8);
    }
    repl.run("f.close()")?;
    let sum = repl.run(
        "import hashlib\nh = hashlib.sha256()\nwith open('main.py.new', 'rb') as f:\n b = f.read(512)\n while b:\n  h.update(b)\n  b = f.read(512)\nprint(''.join('%02x' % x for x in h.digest()))",
    )?;
    let wanted: String = Sha256::digest(firmware)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if sum != wanted {
        let _ = repl.run("import os\nos.remove('main.py.new')");
        return Err(
            tr!("The copy on the Pico doesn't match: nothing was changed, try again").into(),
        );
    }
    repl.run(
        "import os\nn = os.listdir()\nif 'main.py.bak' in n: os.remove('main.py.bak')\nif 'main.py' in n: os.rename('main.py', 'main.py.bak')\nos.rename('main.py.new', 'main.py')",
    )?;
    progress(100);
    Ok(())
}

/// The new Pico (plugged in while holding BOOTSEL) is a USB drive with this file.
pub fn new_pico() -> Option<PathBuf> {
    let drives = (b'D'..=b'Z').map(|l| PathBuf::from(format!("{}:\\", l as char)));
    drives.into_iter().find(|d| {
        std::fs::read_to_string(d.join("INFO_UF2.TXT"))
            .is_ok_and(|i| i.contains("RP2040") || i.contains("RPI-RP2"))
    })
}

/// MicroPython for the RP2040: 512-byte blocks with the code of the right board.
fn check(uf2: &[u8]) -> Done<()> {
    let word = |block: &[u8], at: usize| {
        u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
    };
    let good = |b: &[u8]| {
        b.starts_with(b"UF2\n") && (word(b, 8) & 0x2000 == 0 || word(b, 28) == 0xE48B_FF56)
    };
    if uf2.is_empty() || !uf2.len().is_multiple_of(512) || !uf2.chunks(512).all(good) {
        return Err(tr!("That file is not MicroPython for this board").into());
    }
    Ok(())
}

pub fn install(drive: &Path, uf2: &[u8]) -> Done<()> {
    check(uf2)?;
    match std::fs::write(drive.join("micropython.uf2"), uf2) {
        // When the copy ends the Pico restarts and the drive disappears: it may look like an error.
        Err(e) if drive.exists() => Err(tr!("Copy failed: {e}", e = e)),
        _ => Ok(()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fake MicroPython that understands only what we send.
    #[derive(Default)]
    pub struct Board {
        pub code: Vec<u8>,
        pub says: Vec<u8>,
        pub new: Vec<u8>,
        pub main: Vec<u8>,
        pub lossy: bool,
        raw: bool,
    }
    impl Read for Board {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            if self.says.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let n = self.says.len().min(into.len()).min(7);
            into[..n].copy_from_slice(&self.says[..n]);
            self.says.drain(..n);
            Ok(n)
        }
    }
    impl Write for Board {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            for &b in bytes {
                match b {
                    1 => {
                        self.raw = true;
                        self.code.clear();
                        self.says.extend(b"noise raw REPL; CTRL-B to exit\r\n>");
                    }
                    2 => self.raw = false,
                    4 if self.raw => {
                        let code =
                            String::from_utf8_lossy(&std::mem::take(&mut self.code)).into_owned();
                        let out = self.python(&code);
                        self.says.extend(format!("OK{out}\r\n\x04\x04>").bytes());
                    }
                    _ => self.code.push(b),
                }
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Board {
        fn python(&mut self, code: &str) -> String {
            if let Some(hex) = code.strip_prefix("f.write(b'") {
                let bytes = hex.trim_end_matches("') and None").split("\\x").skip(1);
                self.new
                    .extend(bytes.filter_map(|h| u8::from_str_radix(h, 16).ok()));
                if self.lossy {
                    self.new.pop();
                }
            } else if code.contains("sha256") {
                return Sha256::digest(&self.new)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
            } else if code.contains("os.rename") {
                self.main = std::mem::take(&mut self.new);
            }
            String::new()
        }
    }

    #[test]
    fn firmware_is_swapped_only_if_the_copy_is_right() {
        let mut board = Board::default();
        assert_eq!(write(&mut board, FIRMWARE, |_| {}), Ok(()));
        assert_eq!(board.main, FIRMWARE);
        let mut bad = Board {
            lossy: true,
            main: b"vecchio".into(),
            ..Board::default()
        };
        assert!(
            write(&mut bad, FIRMWARE, |_| {}).is_err_and(|e| e.contains("nothing was changed"))
        );
        assert_eq!(bad.main, b"vecchio");
        assert_eq!(version(), "4.2");
    }

    #[test]
    fn only_micropython_for_rp2040_is_accepted() {
        let mut block = vec![0u8; 512];
        block[..4].copy_from_slice(b"UF2\n");
        block[8..12].copy_from_slice(&0x2000u32.to_le_bytes());
        block[28..32].copy_from_slice(&0xE48B_FF56u32.to_le_bytes());
        assert_eq!(check(&block), Ok(()));
        block[28] = 0;
        assert!(check(&block).is_err() && check(b"UF2\n").is_err() && check(&[]).is_err());
    }
}
