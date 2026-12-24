//! The front door: few connections for every device on the network, and whoever connects without
//! saying anything is closed. The PC itself has no limits.

use crate::access;
use axum::extract::connect_info::Connected;
use axum::serve::{IncomingStream, Listener};
use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Sleep, sleep};

/// A dashboard full of icons opens six at a time.
const EACH: usize = 24;
const ALL: usize = 128;
/// How long it may take to say the first thing.
const SPEAK: Duration = Duration::from_secs(10);

type Counts = Arc<Mutex<HashMap<IpAddr, usize>>>;

pub struct Gate {
    door: TcpListener,
    inside: Counts,
}

impl Gate {
    pub fn new(door: TcpListener) -> Self {
        Self {
            door,
            inside: Counts::default(),
        }
    }
}

/// A taken place, for as long as this value exists.
struct Place(Counts, IpAddr);

impl Place {
    fn take(counts: &Counts, ip: IpAddr) -> Option<Self> {
        let mut all = counts.lock().unwrap_or_else(PoisonError::into_inner);
        if all.values().sum::<usize>() >= ALL || all.get(&ip).is_some_and(|n| *n >= EACH) {
            return None;
        }
        *all.entry(ip).or_default() += 1;
        Some(Self(counts.clone(), ip))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = all.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.1);
            }
        }
    }
}

pub struct Guest {
    stream: TcpStream,
    _place: Option<Place>,
    /// Until it has said something.
    silent: Option<Pin<Box<Sleep>>>,
}

impl Listener for Gate {
    type Io = Guest;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Guest, SocketAddr) {
        loop {
            let (stream, peer) = Listener::accept(&mut self.door).await;
            let local = access::local(peer);
            let place = match local {
                true => None,
                // Dropping it closes it.
                false => match Place::take(&self.inside, peer.ip().to_canonical()) {
                    Some(place) => Some(place),
                    None => continue,
                },
            };
            let guest = Guest {
                stream,
                _place: place,
                silent: (!local).then(|| Box::pin(sleep(SPEAK))),
            };
            return (guest, peer);
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.door.local_addr()
    }
}

impl AsyncRead for Guest {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let read = Pin::new(&mut self.stream).poll_read(cx, buf);
        if read.is_ready() {
            self.silent = None;
        } else if let Some(wait) = &mut self.silent
            && wait.as_mut().poll(cx).is_ready()
        {
            return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
        }
        read
    }
}

impl AsyncWrite for Guest {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// Who is connected; `guard` passes it to the others as `ConnectInfo<SocketAddr>`.
#[derive(Clone, Copy)]
pub struct Peer(pub SocketAddr);

impl Connected<IncomingStream<'_, Gate>> for Peer {
    fn connect_info(stream: IncomingStream<'_, Gate>) -> Self {
        Self(*stream.remote_addr())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_single_device_does_not_take_all_the_places() {
        let counts = Counts::default();
        let ip = |n: u8| IpAddr::from([192, 168, 1, n]);
        let mut held: Vec<_> = (0..EACH).map(|_| Place::take(&counts, ip(1))).collect();
        assert!(held.iter().all(Option::is_some));
        assert!(Place::take(&counts, ip(1)).is_none());
        assert!(Place::take(&counts, ip(2)).is_some());
        held.pop();
        assert!(Place::take(&counts, ip(1)).is_some());
        drop(held);
        assert!(counts.lock().unwrap().is_empty());
    }
}
