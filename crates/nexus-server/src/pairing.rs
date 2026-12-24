//! New phones: they show a code and wait for a yes from the Studio, on the PC.

use serde::Serialize;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::watch;

/// More isn't needed, and whoever is on the network can't fill the Studio with requests.
const WAITING_MAX: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Request {
    pub id: u64,
    pub ip: IpAddr,
    /// The same code on the phone and in the Studio: the right one gets approved.
    pub code: String,
    #[serde(skip)]
    approved: bool,
}

#[derive(Default)]
pub struct Pairing {
    next: AtomicU64,
    list: watch::Sender<Vec<Request>>,
}

impl Pairing {
    /// `None` if there are already too many. A phone has only one: the new one replaces the old.
    pub fn ask(&self, ip: IpAddr) -> Option<Waiting<'_>> {
        let mut random = [0u8; 4];
        getrandom::fill(&mut random).ok()?;
        let code = format!("{:04}", u32::from_le_bytes(random) % 10_000);
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let added = self.list.send_if_modified(|list| {
            if list.iter().filter(|r| r.ip != ip).count() >= WAITING_MAX {
                return false;
            }
            list.retain(|r| r.ip != ip);
            list.push(Request {
                id,
                ip,
                code: code.clone(),
                approved: false,
            });
            true
        });
        added.then(|| Waiting {
            pairing: self,
            id,
            code,
            list: self.list.subscribe(),
        })
    }

    pub fn answer(&self, id: u64, ok: bool) {
        self.list.send_if_modified(|list| {
            let before = list.len();
            match list.iter_mut().find(|r| r.id == id) {
                Some(request) if ok => request.approved = true,
                _ => list.retain(|r| r.id != id),
            }
            ok || list.len() != before
        });
    }

    pub fn subscribe(&self) -> watch::Receiver<Vec<Request>> {
        self.list.subscribe()
    }
}

/// Request in progress; if the phone leaves it disappears from the Studio too.
pub struct Waiting<'a> {
    pairing: &'a Pairing,
    id: u64,
    pub code: String,
    list: watch::Receiver<Vec<Request>>,
}

impl Waiting<'_> {
    /// The answer given by the Studio.
    pub async fn answer(&mut self) -> bool {
        let id = self.id;
        let done =
            |list: &Vec<Request>| list.iter().find(|r| r.id == id).is_none_or(|r| r.approved);
        match self.list.wait_for(done).await {
            Ok(list) => list.iter().any(|r| r.id == id),
            Err(_) => false,
        }
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.pairing.answer(self.id, false);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ip(last: u8) -> IpAddr {
        [192, 168, 1, last].into()
    }

    #[tokio::test]
    async fn only_the_approved_get_in() {
        let pairing = Pairing::default();
        let mut good = pairing.ask(ip(1)).unwrap();
        let mut bad = pairing.ask(ip(2)).unwrap();
        pairing.answer(good.id, true);
        pairing.answer(bad.id, false);
        assert!(good.answer().await);
        assert!(!bad.answer().await);
        drop((good, bad));
        assert!(pairing.subscribe().borrow().is_empty());
    }

    #[tokio::test]
    async fn one_request_per_phone_and_few_overall() {
        let pairing = Pairing::default();
        let mut old = pairing.ask(ip(1)).unwrap();
        let _new = pairing.ask(ip(1)).unwrap();
        assert!(!old.answer().await, "sostituita");
        let _others = (pairing.ask(ip(2)).unwrap(), pairing.ask(ip(3)).unwrap());
        assert!(pairing.ask(ip(4)).is_none());
        assert_eq!(pairing.subscribe().borrow().len(), 3);
    }
}
