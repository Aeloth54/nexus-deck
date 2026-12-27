//! How much of the AI plans is used.
//!
//! Claude: asked to Claude Code, the program of Anthropic, with its own `/usage`: it uses no tokens,
//! counts what every app of the plan does, and its login is never read here. Antigravity: its
//! program answers on this PC.

use crate::engine::{Outcome, home};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// `session`, `week`, `day` or the name given by the program.
    pub name: String,
    /// From 0 to 100.
    pub used: f64,
    /// Seconds since 1970.
    pub reset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Plan {
    pub limits: Vec<Limit>,
    /// When it was read, in seconds since 1970.
    pub seen: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ai {
    pub claude: Option<Plan>,
    pub link: ClaudeLink,
    /// The status line that Nexus once added to Claude Code is still there.
    pub line: bool,
    pub antigravity: Option<Plan>,
}

/// How the last question to Claude Code went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaudeLink {
    /// There is no Claude Code here.
    Missing,
    Reading,
    On,
    /// No numbers: often it's signed out.
    Failed,
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

fn plan_file(name: &str) -> Outcome<PathBuf> {
    Ok(home()?.join(format!("ai-{name}.json")))
}

fn load(file: &Path) -> Option<Plan> {
    let mut plan: Plan = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    // Renewed in the meantime: what was read before doesn't count any more.
    let now = now();
    for limit in &mut plan.limits {
        if limit.reset.is_some_and(|r| r <= now) {
            (limit.used, limit.reset) = (0.0, None);
        }
    }
    Some(plan)
}

fn save(file: &Path, plan: &Plan) -> Outcome<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Several sessions can write together: each its own file, then the last one wins.
    let new = file.with_extension(format!("{}.new", std::process::id()));
    std::fs::write(&new, serde_json::to_vec(plan)?)?;
    Ok(std::fs::rename(new, file)?)
}

/// Waits for the PC: it blocks, at most a couple of seconds.
pub fn read() -> Ai {
    let link = claude();
    let claude = plan_file("claude").ok().and_then(|f| load(&f));
    let last = plan_file("antigravity").ok();
    let fresh = daemons().iter().find_map(antigravity);
    if let (Some(plan), Some(file)) = (&fresh, &last)
        && let Err(e) = save(file, plan)
    {
        tracing::debug!("Antigravity not saved: {e}");
    }
    Ai {
        claude,
        link,
        line: claude_folder().is_some_and(|f| has_line(&f)),
        antigravity: fresh.or_else(|| load(&last?)),
    }
}

// ---- Claude Code

const EVERY: Duration = Duration::from_secs(300);

/// Asks again every few minutes, without waiting for the answer: the numbers arrive in the file.
fn claude() -> ClaudeLink {
    static LAST: Mutex<Option<(Instant, ClaudeLink)>> = Mutex::new(None);
    let last = || LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let mut now = last();
    if let Some((when, how)) = *now
        && when.elapsed() < EVERY
    {
        return how;
    }
    let Some(program) = claude_program() else {
        return ClaudeLink::Missing;
    };
    // While it asks, what was known before still counts.
    let how = now.map_or(ClaudeLink::Reading, |(_, how)| how);
    *now = Some((Instant::now(), how));
    drop(now);
    std::thread::spawn(move || {
        let done = ask_claude(&program).and_then(|plan| save(&plan_file("claude")?, &plan));
        if let Err(e) = &done {
            tracing::debug!("limits of Claude: {e}");
        }
        let how = if done.is_ok() {
            ClaudeLink::On
        } else {
            ClaudeLink::Failed
        };
        *last() = Some((Instant::now(), how));
    });
    how
}

/// Where its installers put it, then where the terminal would find it.
pub fn claude_program() -> Option<PathBuf> {
    in_path("claude")
}

/// A command the user installed, also in the folder where some put themselves.
pub fn in_path(name: &str) -> Option<PathBuf> {
    let own = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".local/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    own.into_iter()
        .chain(std::env::split_paths(&path))
        .flat_map(|folder| ["exe", "cmd"].map(|kind| folder.join(format!("{name}.{kind}"))))
        .find(|file| file.is_file())
}

/// Starts it without a window and waits for its end.
pub fn ask(program: &Path, args: &[&str], patience: Duration) -> Outcome<Output> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut asked = Command::new(program)
        .args(args)
        .current_dir(home()?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()?;
    fn all(mut from: impl std::io::Read + Send + 'static) -> JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut said = Vec::new();
            let _ = from.read_to_end(&mut said);
            said
        })
    }
    let out = all(asked.stdout.take().ok_or("no answer")?);
    let errors = all(asked.stderr.take().ok_or("no answer")?);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = asked.try_wait()? {
            break status;
        }
        if start.elapsed() > patience {
            asked.kill()?;
            asked.wait()?;
            return Err("Claude Code doesn't answer".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    Ok(Output {
        status,
        stdout: out.join().map_err(|_| "no answer")?,
        stderr: errors.join().map_err(|_| "no answer")?,
    })
}

fn ask_claude(program: &Path) -> Outcome<Plan> {
    // Nothing of the user's settings, tools and history is needed.
    let args = [
        "-p",
        "/usage",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--tools",
        "",
    ];
    let said = ask(program, &args, Duration::from_secs(45))?.stdout;
    let limits = usage(&String::from_utf8_lossy(&said));
    if limits.is_empty() {
        return Err("Claude Code gives no numbers".into());
    }
    Ok(Plan {
        limits,
        seen: now(),
    })
}

/// A message on each line; one of them has the report.
fn usage(said: &str) -> Vec<Limit> {
    let lines = said.lines().filter_map(|l| serde_json::from_str(l).ok());
    let report = lines
        .map(|m: Value| m["usage_report"]["rate_limits"]["limits"].clone())
        .find(Value::is_array)
        .unwrap_or_default();
    let one = |l: &Value| {
        let kind = l["kind"].as_str()?;
        Some(Limit {
            name: match kind {
                "session" => "session".into(),
                "weekly_all" => "week".into(),
                other => other.replace('_', " "),
            },
            used: l["percent"].as_f64()?.clamp(0.0, 100.0),
            reset: l["resets_at"].as_str().and_then(seconds),
        })
    };
    report
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(one)
        .collect()
}

/// `nexus claude-status`, for who still has it as the status line of Claude Code: the numbers arrive
/// on the input, the text goes out.
pub fn status_line() -> Outcome<()> {
    let mut said = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut said)?;
    let limits = claude_limits(&serde_json::from_str(&said)?);
    // Before the first answer of a session there are none: the old ones stay.
    if !limits.is_empty() {
        let plan = Plan {
            limits,
            seen: now(),
        };
        save(&plan_file("claude")?, &plan)?;
        let short = |l: &Limit| {
            let name = if l.name == "session" { "5h" } else { "7d" };
            format!("{name} {:.0}%", l.used)
        };
        let text: Vec<_> = plan.limits.iter().map(short).collect();
        println!("{}", text.join(" · "));
    }
    Ok(())
}

fn claude_limits(said: &Value) -> Vec<Limit> {
    let one = |(key, name): (&str, &str)| {
        let window = &said["rate_limits"][key];
        Some(Limit {
            name: name.into(),
            used: window["used_percentage"].as_f64()?.clamp(0.0, 100.0),
            reset: window["resets_at"].as_f64().map(|s| s as u64),
        })
    };
    [("five_hour", "session"), ("seven_day", "week")]
        .into_iter()
        .filter_map(one)
        .collect()
}

fn claude_folder() -> Option<PathBuf> {
    let own = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let folder =
        own.or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".claude")))?;
    folder.is_dir().then_some(folder)
}

const COMMAND: &str = "claude-status";

fn settings(folder: &Path) -> Outcome<(String, Value)> {
    let text = match std::fs::read_to_string(folder.join("settings.json")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{\n}\n".into(),
        Err(e) => return Err(e.into()),
    };
    let value: Value = serde_json::from_str(&text)?;
    if !value.is_object() {
        return Err("the settings of Claude Code aren't readable".into());
    }
    Ok((text, value))
}

fn has_line(folder: &Path) -> bool {
    let command = |all: &Value| Some(all["statusLine"]["command"].as_str()?.ends_with(COMMAND));
    settings(folder).is_ok_and(|(_, all)| command(&all) == Some(true))
}

/// Takes away the status line that Nexus had added to the settings of Claude Code, only when asked
/// by whoever uses the PC. Nothing else in the file changes.
pub fn remove_line() -> Outcome<()> {
    unline(&claude_folder().ok_or("Claude Code isn't on this PC")?)
}

fn unline(folder: &Path) -> Outcome<()> {
    if !has_line(folder) {
        return Ok(());
    }
    let (text, mut wanted) = settings(folder)?;
    let line = wanted.as_object_mut().and_then(|o| o.remove("statusLine"));
    let ours = format!("\n  \"statusLine\": {}", line.unwrap_or_default());
    let new = if text.contains(&format!("{ours},")) {
        text.replacen(&format!("{ours},"), "", 1)
    } else {
        text.replacen(&ours, "", 1)
    };
    // The file is someone else's: it's written only if just that changed.
    if serde_json::from_str::<Value>(&new)? != wanted {
        return Err("the settings of Claude Code were changed by hand".into());
    }
    let file = folder.join("settings.json");
    let temporary = folder.join("settings.json.nexus");
    std::fs::write(&temporary, new)?;
    Ok(std::fs::rename(temporary, file)?)
}

// ---- Antigravity

struct Daemon {
    port: u16,
    token: String,
}

/// Its program writes here where it listens. The newest first.
fn daemons() -> Vec<Daemon> {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return Vec::new();
    };
    let folder = PathBuf::from(home).join(".gemini/antigravity/daemon");
    let mut found = Vec::new();
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.starts_with("hub_") || !name.ends_with(".json") {
            continue;
        }
        let said = std::fs::read(file.path()).ok();
        let said: Option<Value> = said.and_then(|t| serde_json::from_slice(&t).ok());
        let when = file.metadata().and_then(|m| m.modified()).ok();
        if let Some(said) = said
            && let Some(port) = said["httpPort"]
                .as_u64()
                .and_then(|p| u16::try_from(p).ok())
            && let Some(token) = said["csrfToken"].as_str()
        {
            let token = token.to_owned();
            found.push((when, Daemon { port, token }));
        }
    }
    found.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    found.into_iter().take(4).map(|(_, d)| d).collect()
}

fn antigravity(daemon: &Daemon) -> Option<Plan> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(1500))
        .no_proxy()
        .build()
        .ok()?;
    ["RetrieveUserQuotaSummary", "GetUserQuotaSummary"]
        .iter()
        .find_map(|method| {
            let service = "exa.language_server_pb.LanguageServerService";
            let answer = client
                .post(format!(
                    "http://127.0.0.1:{}/{service}/{method}",
                    daemon.port
                ))
                .header("Connect-Protocol-Version", "1")
                .header("X-Codeium-Csrf-Token", &daemon.token)
                .json(&serde_json::json!({}))
                .send()
                .ok()?;
            let limits = quota(&answer.error_for_status().ok()?.json().ok()?);
            (!limits.is_empty()).then(|| Plan {
                limits,
                seen: now(),
            })
        })
}

/// Only the limits of its own models: those of the others are bought elsewhere.
fn quota(said: &Value) -> Vec<Limit> {
    let inner = [&said["summary"], &said["response"]];
    let said = inner.into_iter().find(|v| v.is_object()).unwrap_or(said);
    let number = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok());
    let mut limits = Vec::new();
    for group in said["groups"].as_array().into_iter().flatten() {
        let of = group["displayName"]
            .as_str()
            .unwrap_or_default()
            .to_lowercase();
        if of.contains("claude") || of.contains("gpt") {
            continue;
        }
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            if bucket["disabled"] == true {
                continue;
            }
            let name = bucket["displayName"].as_str().unwrap_or("?");
            let low = name.to_lowercase();
            let name = match () {
                () if low.contains("week") => "week",
                () if ["five hour", "5h", "5 hour"]
                    .iter()
                    .any(|t| low.contains(t)) =>
                {
                    "session"
                }
                () if low.contains("day") || low.contains("daily") => "day",
                () => name,
            };
            // A missing number is a full plan, unless the amount is there: then it's zero.
            let left = number(&bucket["remainingFraction"]);
            let left = left.unwrap_or(if bucket["remainingAmount"].is_null() {
                1.0
            } else {
                0.0
            });
            limits.push(Limit {
                name: name.into(),
                used: ((1.0 - left) * 1000.0).round().clamp(0.0, 1000.0) / 10.0,
                reset: bucket["resetTime"].as_str().and_then(seconds),
            });
        }
    }
    limits
}

/// `2026-12-25T10:00:00Z`, or with `+00:00` at the end.
fn seconds(time: &str) -> Option<u64> {
    let part = |range: std::ops::Range<usize>| time.get(range)?.parse::<i64>().ok();
    if !time.ends_with('Z') && !time.ends_with("+00:00") {
        return None;
    }
    let (y, m, d) = (part(0..4)?, part(5..7)?, part(8..10)?);
    // Days since 1970, with the year that begins in March.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    u64::try_from(days * 86_400 + part(11..13)? * 3600 + part(14..16)? * 60 + part(17..19)?).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_claude_code_says() {
        let said = json!({ "model": {}, "rate_limits": {
            "five_hour": { "used_percentage": 23.5, "resets_at": 1_738_425_600 },
            "seven_day": { "used_percentage": 41, "resets_at": null } } });
        let limits = claude_limits(&said);
        assert_eq!(
            (limits[0].name.as_str(), limits[0].used, limits[0].reset),
            ("session", 23.5, Some(1_738_425_600))
        );
        assert_eq!(
            (limits[1].name.as_str(), limits[1].used, limits[1].reset),
            ("week", 41.0, None)
        );
        assert!(claude_limits(&json!({ "rate_limits": null })).is_empty());
    }

    #[test]
    fn what_antigravity_says() {
        let said = json!({ "response": { "groups": [
            { "displayName": "Gemini Models", "buckets": [
                { "displayName": "Weekly Limit", "remainingFraction": 0.67, "resetTime": "2026-12-28T06:30:00Z" },
                { "displayName": "Five Hour Limit" },
                { "displayName": "Old", "disabled": true }] },
            { "displayName": "Claude and GPT", "buckets": [{ "displayName": "Weekly Limit" }] }] } });
        let limits = quota(&said);
        assert_eq!(limits.len(), 2);
        assert_eq!(
            (limits[0].name.as_str(), limits[0].used, limits[0].reset),
            ("week", 33.0, Some(1_798_439_400))
        );
        assert_eq!((limits[1].name.as_str(), limits[1].used), ("session", 0.0));
    }

    #[test]
    fn a_renewed_limit_is_empty() {
        let file = std::env::temp_dir().join(format!("nexus-ai-{}.json", std::process::id()));
        let limit = |reset| Limit {
            name: "week".into(),
            used: 80.0,
            reset,
        };
        save(
            &file,
            &Plan {
                limits: vec![limit(Some(1000)), limit(Some(now() + 60))],
                seen: 900,
            },
        )
        .unwrap();
        let plan = load(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!([plan.limits[0].used, plan.limits[1].used], [0.0, 80.0]);
    }

    #[test]
    fn what_usage_says() {
        let report = json!({ "type": "assistant", "usage_report": { "rate_limits": { "limits": [
            { "kind": "session", "percent": 7, "resets_at": "2026-12-25T17:30:00+00:00" },
            { "kind": "weekly_all", "percent": 11, "resets_at": null },
            { "kind": "weekly_opus", "percent": 3 }] } } });
        let said = format!("{}\nnot json\n{report}\n", json!({ "type": "system" }));
        let limits = usage(&said);
        let names: Vec<_> = limits.iter().map(|l| (l.name.as_str(), l.used)).collect();
        assert_eq!(
            names,
            [("session", 7.0), ("week", 11.0), ("weekly opus", 3.0)]
        );
        assert_eq!(limits[0].reset, Some(1_798_219_800));
        assert!(usage("{\"usage_report\":{\"rate_limits\":null}}").is_empty());
    }

    #[test]
    #[ignore = "asks the Claude Code of this PC"]
    fn the_real_one() {
        println!("{:?}", ask_claude(&claude_program().unwrap()).unwrap());
    }

    #[test]
    fn only_the_status_line_goes_away() {
        let folder = std::env::temp_dir().join(format!("nexus-claude-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("settings.json");
        let line = r#"{"command":"C:/x/nexus.exe claude-status","type":"command"}"#;
        for (before, after) in [
            (
                format!("{{\n  \"statusLine\": {line},\n  \"z\": 1\n}}"),
                "{\n  \"z\": 1\n}",
            ),
            (format!("{{\n  \"statusLine\": {line}\n}}"), "{\n}"),
        ] {
            std::fs::write(&file, before).unwrap();
            assert!(has_line(&folder));
            unline(&folder).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), after);
        }
        for other in [r#"{"statusLine": {"command": "mine.sh"}}"#, "{oops"] {
            std::fs::write(&file, other).unwrap();
            assert!(!has_line(&folder));
            unline(&folder).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), other);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
