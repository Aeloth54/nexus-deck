//! How fast the internet is, with Cloudflare's servers: only random bytes go there, and only when
//! asked.

use reqwest::blocking::{Body, Client, Response};
use serde::Serialize;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const HOST: &str = "https://speed.cloudflare.com";
const STREAMS: usize = 4;
const PHASE: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Never,
    Ping,
    Down,
    Up,
    Done,
    /// Cloudflare wants a pause.
    Busy,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Speed {
    pub stage: Stage,
    /// Milliseconds.
    pub ping: Option<f64>,
    /// Megabits a second.
    pub down: Option<f64>,
    pub up: Option<f64>,
    /// Milliseconds since 1970, once done.
    pub when: u64,
}

static NOW: Mutex<Speed> = Mutex::new(Speed {
    stage: Stage::Never,
    ping: None,
    down: None,
    up: None,
    when: 0,
});
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn now() -> Speed {
    NOW.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// It starts and returns at once; `changed` is called at every step. One at a time.
pub fn start(changed: impl Fn() + Send + Sync + 'static) {
    if !RUNNING.swap(true, Ordering::Relaxed) {
        std::thread::spawn(move || {
            let tell = |speed: &Speed| {
                *NOW.lock().unwrap_or_else(PoisonError::into_inner) = speed.clone();
                changed();
            };
            measure(HOST, PHASE, &tell);
            RUNNING.store(false, Ordering::Relaxed);
        });
    }
}

fn measure(host: &str, phase: Duration, tell: &(dyn Fn(&Speed) + Sync)) -> Speed {
    let mut speed = Speed::default();
    let result = steps(host, phase, &mut speed, tell);
    speed.stage = match result {
        Ok(()) => Stage::Done,
        Err(stage) => stage,
    };
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    speed.when = since.map_or(0, |d| d.as_millis() as u64);
    tell(&speed);
    speed
}

fn check(answer: reqwest::Result<Response>) -> Result<Response, Stage> {
    let answer = answer.map_err(|e| {
        tracing::info!("speed test: {e}");
        Stage::Failed
    })?;
    match answer.status().as_u16() {
        200..300 => Ok(answer),
        // Better no number than a wrong one.
        403 | 429 => Err(Stage::Busy),
        _ => Err(Stage::Failed),
    }
}

fn steps(
    host: &str,
    phase: Duration,
    speed: &mut Speed,
    tell: &(dyn Fn(&Speed) + Sync),
) -> Result<(), Stage> {
    let client = Client::builder()
        .timeout(phase + Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| Stage::Failed)?;

    speed.stage = Stage::Ping;
    tell(speed);
    let mut times = Vec::new();
    for i in 0..10 {
        let start = Instant::now();
        let answer = check(client.get(format!("{host}/__down?bytes=0")).send())?;
        let time = start.elapsed().as_secs_f64() * 1000.0;
        // The time the server took for itself isn't distance.
        let work = answer.headers().get("server-timing");
        let work = work.and_then(|w| duration(w.to_str().ok()?)).unwrap_or(0.0);
        let _ = answer.bytes();
        // The first one also opens the connection.
        if i > 0 {
            times.push((time - work).max(0.1));
        }
    }
    times.sort_by(f64::total_cmp);
    speed.ping = Some(times[times.len() / 2]);

    speed.stage = Stage::Down;
    tell(speed);
    let down = flow(
        phase,
        |bytes, end| {
            let mut answer = check(client.get(format!("{host}/__down?bytes=50000000")).send())?;
            let mut some = vec![0; 64 * 1024];
            while Instant::now() < end {
                match answer.read(&mut some) {
                    Ok(0) => return Ok(()),
                    Ok(n) => bytes.fetch_add(n as u64, Ordering::Relaxed),
                    Err(_) => return Err(Stage::Failed),
                };
            }
            Ok(())
        },
        |mbps| {
            speed.down = Some(mbps);
            tell(speed);
        },
    )?;
    speed.down = Some(down);

    speed.stage = Stage::Up;
    tell(speed);
    let up = flow(
        phase,
        |bytes, end| {
            const SIZE: u64 = 8 * 1024 * 1024;
            let body = Counted {
                left: SIZE,
                bytes: bytes.clone(),
                end,
                seed: 7,
            };
            let sent = client
                .post(format!("{host}/__up"))
                .body(Body::sized(body, SIZE))
                .send();
            // Cut by `Counted` when the time is over.
            if Instant::now() >= end {
                Ok(())
            } else {
                check(sent).map(drop)
            }
        },
        |mbps| {
            speed.up = Some(mbps);
            tell(speed);
        },
    )?;
    speed.up = Some(up);
    Ok(())
}

/// `cfRequestDuration;dur=12.5`
fn duration(said: &str) -> Option<f64> {
    let number = said.split("dur=").nth(1)?;
    let end = number.find(|c: char| !c.is_ascii_digit() && c != '.');
    number[..end.unwrap_or(number.len())].parse().ok()
}

/// Several connections together for a while. Returns the megabits a second.
fn flow(
    phase: Duration,
    one: impl Fn(&std::sync::Arc<AtomicU64>, Instant) -> Result<(), Stage> + Sync,
    mut tell: impl FnMut(f64),
) -> Result<f64, Stage> {
    let bytes = std::sync::Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let end = start + phase;
    let wrong = Mutex::new(None);
    let stopped = || {
        wrong
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    };
    let rate = || bytes.load(Ordering::Relaxed) as f64 * 8.0 / start.elapsed().as_secs_f64() / 1e6;
    std::thread::scope(|all| {
        for _ in 0..STREAMS {
            all.spawn(|| {
                while Instant::now() < end && !stopped() {
                    if let Err(e) = one(&bytes, end) {
                        *wrong.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
                    }
                }
            });
        }
        while Instant::now() < end && !stopped() {
            std::thread::sleep(Duration::from_millis(250).min(phase / 4));
            tell(rate());
        }
        rate()
    });
    let rate = rate();
    match *wrong.lock().unwrap_or_else(PoisonError::into_inner) {
        Some(stage) => Err(stage),
        None => Ok(rate),
    }
}

/// Bytes that can't be compressed, counted as they leave.
struct Counted {
    left: u64,
    bytes: std::sync::Arc<AtomicU64>,
    end: Instant,
    seed: u64,
}

impl Read for Counted {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.end {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let n = to.len().min(self.left as usize);
        for part in to[..n].chunks_mut(8) {
            // A xorshift: fast and random enough.
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            part.copy_from_slice(&self.seed.to_le_bytes()[..part.len()]);
        }
        self.left -= n as u64;
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// A small server: `answer` for everything, with `size` bytes of body.
    fn server(status: &'static str, size: usize) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for client in server.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut client = client;
                    let mut some = [0; 65536];
                    let n = client.read(&mut some).unwrap_or(0);
                    let head = String::from_utf8_lossy(&some[..n]).into_owned();
                    let mut left = head
                        .to_lowercase()
                        .split("content-length: ")
                        .nth(1)
                        .and_then(|t| t.split("\r\n").next()?.parse::<usize>().ok())
                        .unwrap_or(0)
                        .saturating_sub(n - head.find("\r\n\r\n").map_or(n, |i| i + 4));
                    while left > 0 {
                        match client.read(&mut some) {
                            Ok(n) if n > 0 => left = left.saturating_sub(n),
                            _ => return,
                        }
                    }
                    let _ = write!(
                        client,
                        "HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {size}\r\n\r\n"
                    );
                    let _ = client.write_all(&vec![1; size]);
                });
            }
        });
        at
    }

    #[test]
    fn it_measures() {
        let steps = Mutex::new(Vec::new());
        let tell = |s: &Speed| steps.lock().unwrap().push(s.stage);
        let speed = measure(
            &server("200 OK", 200_000),
            Duration::from_millis(400),
            &tell,
        );
        assert_eq!(speed.stage, Stage::Done);
        assert!(speed.ping.unwrap() > 0.0 && speed.down.unwrap() > 1.0 && speed.up.unwrap() > 1.0);
        let mut steps = steps.into_inner().unwrap();
        steps.dedup();
        assert_eq!(steps, [Stage::Ping, Stage::Down, Stage::Up, Stage::Done]);
    }

    #[test]
    fn the_time_of_the_server() {
        assert_eq!(duration("cfRequestDuration;dur=12.5, x"), Some(12.5));
        assert_eq!(duration("cache;desc=hit"), None);
    }

    #[test]
    fn a_refusal_is_not_a_number() {
        let speed = measure(
            &server("429 Too Many", 0),
            Duration::from_millis(400),
            &|_| (),
        );
        assert_eq!((speed.stage, speed.down), (Stage::Busy, None));
        let speed = measure("http://127.0.0.1:1", Duration::from_millis(400), &|_| ());
        assert_eq!(speed.stage, Stage::Failed);
    }

    /// `cargo test -p nexus-app the_real_one -- --ignored --nocapture`
    #[test]
    #[ignore = "uses the internet"]
    fn the_real_one() {
        let speed = measure(HOST, Duration::from_secs(3), &|_| ());
        println!("{speed:?}");
        assert_eq!(speed.stage, Stage::Done);
    }
}
