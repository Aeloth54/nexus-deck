//! `nexus mcp`: what an AI app starts to talk to Nexus. It carries each line of its input to the
//! engine and writes the answer; the tools are in `nexus-server/src/mcp.rs`.
//!
//! And how those apps get to know it: with their own command, never touching their files.

use crate::ai;
use crate::engine::Outcome;
use nexus_server::{AiApp, AiLink};
use nexus_text::tr;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

pub fn run(port: u16) -> Outcome<()> {
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .no_proxy()
        .build()?;
    let mut out = std::io::stdout().lock();
    let mut app = String::new();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = carry(&http, port, line, &mut app) {
            writeln!(out, "{answer}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// `None`: nothing to answer.
fn carry(
    http: &reqwest::blocking::Client,
    port: u16,
    line: String,
    app: &mut String,
) -> Option<Value> {
    let Ok(asked) = serde_json::from_str::<Value>(&line) else {
        let error = json!({ "code": -32700, "message": "Not JSON" });
        return Some(json!({ "jsonrpc": "2.0", "id": null, "error": error }));
    };
    // Said once, at the start: the questions on the screen say who is asking.
    if let Some(name) = asked["params"]["clientInfo"]["name"].as_str() {
        *app = name
            .chars()
            .filter(char::is_ascii_graphic)
            .take(60)
            .collect();
    }
    let sent = http
        .post(format!("http://127.0.0.1:{port}/mcp"))
        .header("content-type", "application/json")
        .header(nexus_server::AI_APP, app.as_str())
        .body(line)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(|answer| answer.bytes());
    let id = asked.get("id")?;
    let read = sent.ok().and_then(|b| serde_json::from_slice(&b).ok());
    Some(read.unwrap_or_else(|| {
        let message = "Nexus isn't running on this PC: ask the user to open it, then try again";
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } })
    }))
}

// ---- The apps

const NAME: &str = "nexus";
const PATIENCE: Duration = Duration::from_secs(40);

/// Whether that app knows Nexus; `Some` connects or disconnects it, for all its projects.
pub fn link(app: AiApp, connect: Option<bool>) -> Result<AiLink, String> {
    let Some(program) = program(app) else {
        return Ok(AiLink::Missing);
    };
    let ask = |args: &[&str]| ask(app, &program, args);
    // The others have only one place.
    let user: &[&str] = match app {
        AiApp::Claude => &["--scope", "user"],
        _ => &[],
    };
    let with = |verb: &str, rest: &[&str]| ask(&[&["mcp", verb], user, rest].concat());
    if connect.is_some() {
        // An older one could point elsewhere.
        with("remove", &[NAME])?;
    }
    if connect == Some(true) {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let me = me.display().to_string();
        let done = with("add", &[NAME, "--", &me, "mcp"])?;
        if !done.status.success() {
            let why = String::from_utf8_lossy(&done.stderr);
            return Err(tr!("{app} says: {why}", app = name(app), why = why.trim()));
        }
    }
    let knows = match app {
        AiApp::Antigravity => {
            let all = ask(&["mcp", "list"])?.stdout;
            let all = String::from_utf8_lossy(&all).into_owned();
            all.split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|word| word == NAME)
        }
        _ => ask(&["mcp", "get", NAME])?.status.success(),
    };
    Ok(if knows { AiLink::On } else { AiLink::Off })
}

fn name(app: AiApp) -> &'static str {
    match app {
        AiApp::Claude => "Claude Code",
        AiApp::Codex => "Codex",
        AiApp::Antigravity => "Antigravity",
    }
}

fn program(app: AiApp) -> Option<PathBuf> {
    match app {
        AiApp::Claude => ai::claude_program(),
        AiApp::Codex => nexus_links::in_path("codex"),
        AiApp::Antigravity => nexus_links::in_path("agy"),
    }
}

fn ask(app: AiApp, program: &Path, args: &[&str]) -> Result<Output, String> {
    ai::ask(program, args, PATIENCE).map_err(|e| {
        tracing::warn!("{}: {e}", name(app));
        tr!("{app} doesn't answer", app = name(app))
    })
}
