//! 3D printers with Klipper, asked through Moonraker. Nexus only reads: no command ever goes to a
//! printer. It starts only if a page has one.

use crate::{LinkError, Shared, fail};
use futures_util::stream::FuturesUnordered;
use futures_util::{StreamExt, future::join_all, stream};
use nexus_text::tr;
use reqwest::{StatusCode, Url};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};

const EVERY: Duration = Duration::from_secs(5);
/// While they are all off.
const RETRY: Duration = Duration::from_secs(20);
/// Moonraker's own port, and that of its web page: some printers, like Elegoo's, open only this.
const PORTS: [u16; 2] = [7125, 80];
const QUESTION: &str = "/printer/objects/query?webhooks&print_stats&virtual_sdcard&display_status";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Off, or not on the network.
    #[default]
    Off,
    /// Moonraker wants a key or a trusted address.
    Denied,
    /// On, but Klipper isn't ready yet.
    Starting,
    Idle,
    Printing,
    Paused,
    Done,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Printer {
    pub phase: Phase,
    /// Only with a print in progress, paused or finished.
    pub percent: Option<u8>,
    /// Estimated minutes to the end.
    pub left: Option<u32>,
    pub file: String,
}

/// A printer found on the network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub name: String,
    pub address: String,
}

pub async fn run(shared: Arc<Shared>) {
    let mut needs = shared.needs.subscribe();
    loop {
        let wanted = needs.borrow_and_update().printers.clone();
        let mut lost_before = true;
        let watch = async {
            loop {
                let answers = join_all(wanted.iter().map(|a| read(&shared, a))).await;
                let lost = answers.iter().any(Option::is_none);
                let all_off = answers.iter().all(Option::is_none);
                shared.state.send_if_modified(|s| {
                    let now = wanted.iter().zip(answers).map(|(address, answer)| {
                        // A single lost answer is just the Wi-Fi.
                        let old = s.printers.get(address).filter(|_| !lost_before);
                        let now = answer.or_else(|| old.cloned()).unwrap_or_default();
                        (address.clone(), now)
                    });
                    let now: BTreeMap<_, _> = now.collect();
                    let different = s.printers != now;
                    s.printers = now;
                    different
                });
                lost_before = lost;
                if wanted.is_empty() {
                    std::future::pending::<()>().await;
                }
                sleep(if all_off { RETRY } else { EVERY }).await;
            }
        };
        // Other changes to the configuration must not start over.
        let changed = async {
            loop {
                if needs.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
                if needs.borrow_and_update().printers != wanted {
                    break;
                }
            }
        };
        tokio::select! { () = watch => {}, () = changed => {} }
    }
}

/// `192.168.1.30`, `printer.local:7125` or the address of its web page. Without a port, every one
/// where it could be.
fn places(address: &str) -> Vec<Url> {
    let address = address.trim();
    if address.contains("://") {
        let good = |url: &Url| matches!(url.scheme(), "http" | "https") && url.has_host();
        return Url::parse(address).ok().filter(good).into_iter().collect();
    }
    let Ok(url) = Url::parse(&format!("http://{address}")) else {
        return Vec::new();
    };
    // `:80` disappears from the parsed address, because it's the usual one.
    let host = address.split('/').next().unwrap_or_default();
    if url.port().is_some() || host.ends_with(":80") {
        return vec![url];
    }
    let with = |port| {
        let mut url = url.clone();
        url.set_port(Some(port)).ok().map(|()| url)
    };
    PORTS.into_iter().filter_map(with).collect()
}

/// `None`: it gives no answer.
async fn read(shared: &Shared, address: &str) -> Option<Printer> {
    let asked = places(address).into_iter().map(|url| ask(shared, url));
    let mut answers: FuturesUnordered<_> = asked.collect();
    // The first that answers: a closed port takes seconds to say so.
    while let Some(answer) = answers.next().await {
        if answer.is_some() {
            return answer;
        }
    }
    None
}

async fn ask(shared: &Shared, url: Url) -> Option<Printer> {
    let sent = shared.http.get(url.join(QUESTION).ok()?).send().await;
    let answer = sent.ok()?;
    let status = answer.status();
    // Other web pages can live at the same address: only Moonraker answers like this.
    let answer: Value = answer.json().await.ok()?;
    if !answer["result"].is_object() && !answer["error"].is_object() {
        return None;
    }
    let phase = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Phase::Denied,
        StatusCode::NOT_FOUND => return None,
        s if !s.is_success() => Phase::Starting,
        _ => return Some(understand(&answer["result"]["status"])),
    };
    Some(Printer {
        phase,
        ..Printer::default()
    })
}

fn understand(status: &Value) -> Printer {
    let print = &status["print_stats"];
    let phase = match (
        status["webhooks"]["state"].as_str(),
        print["state"].as_str(),
    ) {
        (Some("startup"), _) => Phase::Starting,
        (Some("shutdown" | "error"), _) | (_, Some("error")) => Phase::Failed,
        (_, Some("printing")) => Phase::Printing,
        (_, Some("paused")) => Phase::Paused,
        (_, Some("complete")) => Phase::Done,
        (_, Some("cancelled")) => Phase::Cancelled,
        _ => Phase::Idle,
    };
    // What the slicer wrote in the file when it's there, otherwise how much of the file is done.
    let done = ["display_status", "virtual_sdcard"]
        .iter()
        .find_map(|k| status[*k]["progress"].as_f64())
        .unwrap_or_default()
        .clamp(0.0, 1.0);
    let going = matches!(phase, Phase::Printing | Phase::Paused);
    let spent = print["print_duration"].as_f64().unwrap_or_default();
    let named = going || matches!(phase, Phase::Done | Phase::Cancelled | Phase::Failed);
    let file = print["filename"].as_str().filter(|_| named);
    let file = file.and_then(|f| f.rsplit('/').next()).unwrap_or_default();
    Printer {
        phase,
        percent: match phase {
            Phase::Done => Some(100),
            // 100 only when it's really finished.
            _ => going.then(|| (done * 100.0).floor().min(99.0) as u8),
        },
        // At the very beginning the estimate would be a random number.
        left: (phase == Phase::Printing && done >= 0.02 && spent >= 60.0)
            .then(|| (spent * (1.0 - done) / done / 60.0).ceil() as u32),
        file: file
            .strip_suffix(".gcode")
            .unwrap_or(file)
            .chars()
            .take(120)
            .collect(),
    }
}

/// Knocks once on every address of the home network, on the ports of Moonraker.
pub async fn find(shared: &Shared, home: Ipv4Addr) -> Result<Vec<Found>, LinkError> {
    if !home.is_private() {
        return fail(tr!("This PC is not on a home network"));
    }
    let [a, b, c, _] = home.octets();
    let near = (1..=254).map(|n| Ipv4Addr::new(a, b, c, n));
    let mut found: Vec<_> = stream::iter(near)
        .map(async |ip| {
            let [own, web] = PORTS.map(|port| who(shared, ip, port));
            let (own, web) = tokio::join!(own, web);
            Some((ip, own.or(web)?))
        })
        .buffer_unordered(64)
        .filter_map(async |f| f)
        .collect()
        .await;
    found.sort_unstable();
    let found = found.into_iter().map(|(ip, name)| Found {
        name,
        address: ip.to_string(),
    });
    Ok(found.collect())
}

/// The printer's name, `None` if there is no Moonraker there.
async fn who(shared: &Shared, ip: Ipv4Addr, port: u16) -> Option<String> {
    const KNOCK: Duration = Duration::from_millis(900);
    timeout(KNOCK, TcpStream::connect((ip, port)))
        .await
        .ok()?
        .ok()?;
    let url = format!("http://{ip}:{port}/printer/info");
    let answer = shared.http.get(url).send().await.ok()?;
    let status = answer.status();
    let answer: Value = answer.json().await.ok()?;
    let name = answer["result"]["hostname"].as_str();
    // Moonraker answers in its own way even when Klipper is stopped or a key is needed.
    let stopped = matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::SERVICE_UNAVAILABLE
    );
    let known = name.is_some() || (stopped && answer["error"]["message"].is_string());
    known.then(|| {
        let name = name
            .unwrap_or_default()
            .chars()
            .take(40)
            .collect::<String>();
        if name.is_empty() {
            tr!("3D printer").into()
        } else {
            name
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_address_can_be_written_in_many_ways() {
        let read = |a: &str| {
            let all = places(a).into_iter();
            all.map(|u| u.join("/x").map(String::from).unwrap_or_default())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            read("192.168.1.30"),
            "http://192.168.1.30:7125/x http://192.168.1.30/x"
        );
        assert_eq!(read(" neptune.local:80 "), "http://neptune.local/x");
        assert_eq!(read("10.0.0.2:7130/"), "http://10.0.0.2:7130/x");
        assert_eq!(
            read("http://192.168.1.30/#/dashboard"),
            "http://192.168.1.30/x"
        );
        assert_eq!(read("file://c/x"), "");
        assert_eq!(read(""), "");
    }

    #[test]
    fn what_klipper_says_becomes_a_phase() {
        let mut status = json!({"webhooks": {"state": "ready"},
            "print_stats": {"state": "printing", "filename": "deck/Case del deck.gcode", "print_duration": 3600.0},
            "display_status": {"progress": 0.64}, "virtual_sdcard": {"progress": 0.5}});
        let p = understand(&status);
        assert_eq!((p.phase, p.percent), (Phase::Printing, Some(64)));
        assert_eq!((p.left, p.file.as_str()), (Some(34), "Case del deck"));

        // Without the slicer's percentage, and never 100 before the end.
        status["display_status"] = json!({});
        status["virtual_sdcard"]["progress"] = json!(0.999);
        assert_eq!(understand(&status).percent, Some(99));
        status["virtual_sdcard"]["progress"] = json!(0.001);
        assert_eq!(understand(&status).left, None, "too early to say");

        status["print_stats"]["state"] = json!("complete");
        assert_eq!(understand(&status).percent, Some(100));
        status["print_stats"]["state"] = json!("standby");
        assert_eq!(
            understand(&status),
            Printer {
                phase: Phase::Idle,
                ..Printer::default()
            }
        );
        status["webhooks"]["state"] = json!("shutdown");
        assert_eq!(understand(&status).phase, Phase::Failed);
        assert_eq!(understand(&Value::Null).phase, Phase::Idle);
    }
}
