//! Icons read by a program of its own. The shell of Windows keeps what it loads to draw them, tens
//! of MB for all the apps, until the program that asked ends: this one ends after a few seconds.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The argument that makes this program the helper.
pub const ARGUMENT: &str = "icons";
const IDLE: Duration = Duration::from_secs(8);

struct Helper {
    child: Child,
    ask: ChildStdin,
    answer: BufReader<ChildStdout>,
    used: Instant,
}

static ALLOWED: AtomicBool = AtomicBool::new(false);
static HELPER: Mutex<Option<Helper>> = Mutex::new(None);

/// Only the real program can start itself again as a helper.
pub fn allow() {
    ALLOWED.store(true, Ordering::Relaxed);
}

fn lock() -> MutexGuard<'static, Option<Helper>> {
    HELPER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The icon as a PNG file, empty if there is none. Nothing if the helper can't be used.
pub(crate) fn icon(path: &str) -> Option<Vec<u8>> {
    if !ALLOWED.load(Ordering::Relaxed) || path.contains(['\n', '\r']) {
        return None;
    }
    let mut helper = lock();
    if helper.is_none() {
        *helper = start();
        if helper.is_some() {
            std::thread::spawn(rest);
        }
    }
    let now = helper.as_mut()?;
    let made = exchange(&mut now.ask, &mut now.answer, path);
    now.used = Instant::now();
    if let Err(e) = &made {
        tracing::warn!("the icon helper stopped: {e}");
        end(helper.take());
    }
    made.ok()
}

fn exchange(ask: &mut impl Write, answer: &mut impl Read, path: &str) -> std::io::Result<Vec<u8>> {
    ask.write_all(format!("{path}\n").as_bytes())?;
    ask.flush()?;
    let mut length = [0; 4];
    answer.read_exact(&mut length)?;
    let mut png = vec![0; u32::from_le_bytes(length) as usize];
    answer.read_exact(&mut png)?;
    Ok(png)
}

fn start() -> Option<Helper> {
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg(ARGUMENT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .inspect_err(|e| tracing::warn!("no icon helper: {e}"))
        .ok()?;
    Some(Helper {
        ask: child.stdin.take()?,
        answer: BufReader::new(child.stdout.take()?),
        child,
        used: Instant::now(),
    })
}

/// Closes the helper once nobody uses it.
fn rest() {
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let mut helper = lock();
        match &*helper {
            Some(h) if h.used.elapsed() < IDLE => {}
            _ => return end(helper.take()),
        }
    }
}

fn end(helper: Option<Helper>) {
    if let Some(Helper { mut child, .. }) = helper {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The helper: a path for each line, and its picture back. It ends with whoever started it.
pub fn run() {
    let (paths, mut out) = (std::io::stdin().lock(), std::io::stdout().lock());
    serve(paths, &mut out, |path| {
        crate::tasks::draw(path).unwrap_or_default()
    });
}

fn serve(paths: impl BufRead, out: &mut impl Write, draw: impl Fn(&str) -> Vec<u8>) {
    for path in paths.lines().map_while(Result::ok) {
        let png = draw(&path);
        let sent = out
            .write_all(&(png.len() as u32).to_le_bytes())
            .and_then(|()| out.write_all(&png))
            .and_then(|()| out.flush());
        if sent.is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_path_gets_its_answer() {
        let mut out = Vec::new();
        serve("a\n\nbcd\n".as_bytes(), &mut out, |p| p.as_bytes().to_vec());
        assert_eq!(out, b"\x01\0\0\0a\0\0\0\0\x03\0\0\0bcd");
        let (mut asked, mut answers) = (Vec::new(), out.as_slice());
        for wanted in ["a", "", "bcd"] {
            let got = exchange(&mut asked, &mut answers, "x").unwrap();
            assert_eq!(got, wanted.as_bytes());
        }
        assert_eq!(asked, b"x\nx\nx\n");
        // Nobody answers any more.
        assert!(exchange(&mut asked, &mut answers, "x").is_err());
    }
}
