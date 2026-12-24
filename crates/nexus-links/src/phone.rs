//! The phone's screen without the Nexus app, through Fully Kiosk's Remote Admin: with the screen
//! off the page is stopped and can't wake up by itself, while the Remote Admin keeps listening.
//!
//! Fully accepts the password only in clear in the address: whoever listens on the home network can
//! read it. The Nexus app doesn't need it, and is the recommended way.

use crate::{Link, LinkError, Secret, Shared, fail, network};
use nexus_text::tr;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::time::sleep;

const PORT: u16 = 2323;

pub async fn command(shared: &Shared, name: &str) -> Result<(), LinkError> {
    let done = send(shared, name).await;
    shared.phone.send_replace(match &done {
        Ok(()) => Link::Connected,
        Err(e) => Link::Failed(e.0.clone()),
    });
    done
}

async fn send(shared: &Shared, name: &str) -> Result<(), LinkError> {
    let Some(password) = shared.secrets.get(Secret::PhonePassword) else {
        return fail(tr!(
            "The Fully Remote Admin password is missing: enter it in Nexus Studio, Connections"
        ));
    };
    let Some(host) = shared.secrets.get(Secret::PhoneHost) else {
        return fail(tr!(
            "Phone address unknown: open the deck on the phone once"
        ));
    };
    let query = [("cmd", name), ("type", "json"), ("password", &password)];
    let sent = shared
        .http
        .get(format!("http://{host}:{PORT}/"))
        .query(&query)
        .send()
        .await;
    let answer = sent.map_err(|e| network(tr!("The phone"), &e))?;
    let good = answer.status().is_success();
    let value: Value = answer.json().await.unwrap_or_default();
    let status = value["statustext"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    if status.contains("login") || status.contains("password") {
        return fail(tr!("Wrong Remote Admin password"));
    }
    if good && value["status"] != "Error" {
        Ok(())
    } else {
        fail(tr!("Fully refused the command"))
    }
}

/// Turns on the screen when Nexus starts and when the PC wakes up.
pub async fn keep_awake(shared: Arc<Shared>) {
    const TICK: Duration = Duration::from_secs(5);
    loop {
        // Just turned on, the PC may not have Wi-Fi yet.
        for _ in 0..6 {
            // The app turns on by itself when it finds the PC again.
            if !shared.secrets.has(Secret::PhonePassword) || shared.screens.receiver_count() > 0 {
                break;
            }
            match command(&shared, "screenOn").await {
                Ok(()) => {
                    tracing::info!("phone screen turned on");
                    break;
                }
                Err(e) => tracing::info!("phone screen: {e}"),
            }
            sleep(TICK).await;
        }
        // During sleep the clock goes on and timers don't.
        loop {
            let before = SystemTime::now();
            sleep(TICK).await;
            if before
                .elapsed()
                .is_ok_and(|passed| passed > TICK + Duration::from_secs(20))
            {
                break;
            }
        }
    }
}
