//! `nexus mcp`: what an AI app starts to talk to Nexus. It carries each line of its input to the
//! engine and writes the answer; the tools are in `nexus-server/src/mcp.rs`.
//!
//! And how Claude Code gets to know it: with its own command, never touching its files.

use crate::ai;
use crate::engine::Outcome;
use nexus_server::AiLink;
use nexus_text::tr;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::Output;
use std::time::Duration;

pub fn run(port: u16) -> Outcome<()> {
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .no_proxy()
        .build()?;
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = carry(&http, port, line) {
            writeln!(out, "{answer}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// `None`: nothing to answer.
fn carry(http: &reqwest::blocking::Client, port: u16, line: String) -> Option<Value> {
    let Ok(asked) = serde_json::from_str::<Value>(&line) else {
        let error = json!({ "code": -32700, "message": "Not JSON" });
        return Some(json!({ "jsonrpc": "2.0", "id": null, "error": error }));
    };
    let sent = http
        .post(format!("http://127.0.0.1:{port}/mcp"))
        .header("content-type", "application/json")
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

// ---- Claude Code

const NAME: &str = "nexus";
const PATIENCE: Duration = Duration::from_secs(40);

/// Whether Claude Code knows Nexus; `Some` connects or disconnects it, for all its projects.
pub fn claude(connect: Option<bool>) -> Result<AiLink, String> {
    let Some(program) = ai::claude_program() else {
        return Ok(AiLink::Missing);
    };
    let ask = |args: &[&str]| ask(&program, args);
    let forget = || ask(&["mcp", "remove", "--scope", "user", NAME]);
    match connect {
        None => {}
        Some(false) => {
            forget()?;
        }
        Some(true) => {
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            let me = me.display().to_string();
            // An older one could point elsewhere.
            forget()?;
            let done = ask(&["mcp", "add", "--scope", "user", NAME, "--", &me, "mcp"])?;
            if !done.status.success() {
                let why = String::from_utf8_lossy(&done.stderr);
                return Err(tr!("Claude Code says: {why}", why = why.trim()));
            }
        }
    }
    let knows = ask(&["mcp", "get", NAME])?.status.success();
    Ok(if knows { AiLink::On } else { AiLink::Off })
}

fn ask(program: &Path, args: &[&str]) -> Result<Output, String> {
    ai::ask(program, args, PATIENCE).map_err(|e| {
        tracing::warn!("Claude Code: {e}");
        tr!("Claude Code doesn't answer").to_owned()
    })
}
