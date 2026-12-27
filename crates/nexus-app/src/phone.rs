//! What a phone does on this PC: things it gives, and its touchpad. And the other way round, "Send
//! to" of Explorer.

use crate::engine::PORT;
use nexus_actions::Action;
use nexus_bar::post;
use nexus_server::{Arrived, Hand};
use nexus_text::tr;
use serde_json::{Value, json};
use std::time::Duration;

pub fn hand(hand: &Hand) -> Result<(), String> {
    nexus_actions::hand::act(hand).map_err(|e| e.to_string())
}

pub fn arrived(what: Arrived) -> Result<(), String> {
    match what {
        Arrived::Link(link) => {
            nexus_actions::run(&Action::Open(link)).map_err(|e| e.to_string())?
        }
        Arrived::Text(text) => {
            if !nexus_bar::pick::copy(&text) {
                return Err(tr!("The clipboard of the PC is busy: try again").into());
            }
            let line: Vec<_> = text.split_whitespace().take(40).collect();
            post::tell(tr!("Copied from the phone"), &line.join(" "), None);
        }
        Arrived::File(file) => {
            post::mark(&file);
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
            post::tell(
                tr!("Arrived from the phone"),
                &name.unwrap_or_default(),
                file.parent(),
            );
        }
    }
    Ok(())
}

/// The files chosen in Explorer. How it went is a notice: there is no window.
pub fn send(files: &[String]) {
    let ask = || -> Result<Option<String>, String> {
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let answer: Value = client
            .post(format!("http://127.0.0.1:{PORT}/api/phone/send"))
            .json(&json!({ "files": files }))
            .send()
            .and_then(|a| a.json())
            .map_err(|_| tr!("Nexus isn't running").to_owned())?;
        match answer["error"].as_str() {
            Some(e) => Err(e.to_owned()),
            None => Ok(answer["said"].as_str().map(str::to_owned)),
        }
    };
    match ask() {
        Ok(Some(said)) => post::tell(&said, &names(files), None),
        Ok(None) => {}
        Err(e) => post::tell(tr!("Nothing was sent to the phone"), &e, None),
    }
}

fn names(files: &[String]) -> String {
    let name = |f: &String| {
        let path = std::path::Path::new(f);
        path.file_name().map(|n| n.to_string_lossy().into_owned())
    };
    files.iter().filter_map(name).collect::<Vec<_>>().join(", ")
}
