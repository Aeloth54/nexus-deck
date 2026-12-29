//! The Nexus executable. Without arguments it's the real program; with a command it's used from the
//! terminal.
#![windows_subsystem = "windows"]

mod ai;
mod ask;
mod autostart;
mod bar;
mod discover;
mod engine;
mod mcp;
mod phone;
mod speed;
mod tray;
mod updates;
mod voice;
mod widgets;

use engine::{Engine, Options, Outcome, PORT};
use nexus_config::Config;
use nexus_extras::dictation::Tell;
use nexus_server::Host;
use nexus_text::tr;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

const USAGE: &str = "Usage:
  nexus                       opens Nexus, with its icon next to the clock
  nexus run [options]         runs only the engine, from the terminal
    --lan                     for the phone too, not only on this PC
    --faders                  uses the Pico's faders
    --port N                  instead of 8100
    --config FILE             another configuration
    --settings FILE           another settings file
  nexus bar [--port N]        only the bar; reads its settings from the input, a line each time
  nexus claude-status         the status line of Claude Code: tells the bar how much is used
  nexus mcp [--port N]        for AI apps: tells them about this PC, if the user wants it
  nexus windows-snap-bar on   the panel of Windows for dragged windows: on or off
  nexus give-back-taskbar     shows the taskbar of Windows again, if the bar had hidden it
  nexus forget-autostart      no longer starts with Windows; for whoever uninstalls it
  nexus check-config [FILE]   reads the configuration and sums it up";

fn main() -> ExitCode {
    // Until the settings say otherwise.
    nexus_text::choose(None);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hidden = args == [tray::HIDDEN] || args == [tray::HIDDEN_BEFORE];
    // The page of the Studio to open: from the bar and from the widgets.
    let page = match args.as_slice() {
        [open, page] if open == tray::OPEN => Some(page.clone()),
        _ if args.is_empty() || hidden => std::env::var(tray::BACK).ok(),
        _ => None,
    };
    // SAFETY: nothing else runs yet. The programs opened from here must not get it.
    unsafe { std::env::remove_var(tray::BACK) };
    let windowed = args.is_empty() || hidden || page.is_some();
    let bar = args.first().is_some_and(|a| {
        let helpers = [
            nexus_bar::helper::ARGUMENT,
            nexus_bar::shell::ARGUMENT,
            nexus_bar::settings::ARGUMENT,
        ];
        a == "bar" || a == bar::GUARD || helpers.contains(&a.as_str())
    });
    nexus_bar::helper::allow();
    if !windowed && !bar && !["claude-status", "mcp"].contains(&args[0].as_str()) {
        // SAFETY: no pointers. Without a terminal nothing happens.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let result = match args.split_first() {
        _ if windowed => tray::run(hidden, page),
        Some((c, [])) if c == "claude-status" => ai::status_line(),
        Some((c, [])) if c == "give-back-taskbar" => {
            bar::restore();
            Ok(())
        }
        Some((c, [])) if c == "forget-autostart" => {
            autostart::set(Some(false));
            nexus_bar::post::send_to(false);
            Ok(())
        }
        Some((c, [on])) if c == "windows-snap-bar" => {
            nexus_bar::snapbar::switch(on == "on").map_err(Into::into)
        }
        Some((c, [])) if c == nexus_bar::helper::ARGUMENT => {
            nexus_bar::helper::run();
            Ok(())
        }
        Some((c, rest)) if c == nexus_bar::shell::ARGUMENT => {
            nexus_bar::shell::run(rest);
            Ok(())
        }
        Some((c, rest)) if c == nexus_bar::settings::ARGUMENT => {
            nexus_bar::settings::run(rest);
            Ok(())
        }
        Some((c, rest)) if c == bar::GUARD => bar::guard(rest),
        Some((c, [])) if c == "bar" => bar::run(PORT),
        Some((c, [flag, port])) if c == "bar" && flag == "--port" => {
            port.parse().map_err(Into::into).and_then(bar::run)
        }
        // From "Send to" of Explorer.
        Some((c, files)) if c == "send" => {
            phone::send(files);
            Ok(())
        }
        Some((c, [])) if c == "mcp" => mcp::run(PORT),
        Some((c, [flag, port])) if c == "mcp" && flag == "--port" => {
            port.parse().map_err(Into::into).and_then(mcp::run)
        }
        Some((c, rest)) if c == "run" => options(rest).and_then(start),
        Some((c, [])) if c == "check-config" => engine::python_config().and_then(|p| check(&p)),
        Some((c, [path])) if c == "check-config" => check(Path::new(path)),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if windowed => give_up(e.as_ref()),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Without a terminal the error can only be seen in a window.
fn hear(tongue: &str, tell: Tell) -> Box<dyn Send + Sync> {
    Box::new(nexus_extras::dictation::hear(tongue, tell))
}

/// Types what was dictated.
fn write(text: &str) -> Result<(), String> {
    let text = nexus_actions::Action::Text {
        text: text.to_owned(),
        pause: std::time::Duration::from_millis(2),
    };
    nexus_actions::run(&text).map_err(|e| e.to_string())
}

fn give_up(e: &(dyn std::error::Error + Send + Sync)) -> ! {
    tracing::error!("{e}");
    rfd::MessageDialog::new()
        .set_title("Nexus")
        .set_level(rfd::MessageLevel::Error)
        .set_description(tr!("Nexus can't start.\n\n{e}", e = e))
        .show();
    std::process::exit(1)
}

fn options(args: &[String]) -> Outcome<Options> {
    let (mut config, mut settings) = (None, None);
    let (mut port, mut lan, mut faders) = (PORT, false, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lan" => lan = true,
            "--faders" => faders = true,
            "--port" => port = args.next().ok_or(USAGE)?.parse()?,
            "--config" => config = Some(args.next().ok_or(USAGE)?.into()),
            "--settings" => settings = Some(args.next().ok_or(USAGE)?.into()),
            _ => return Err(USAGE.into()),
        }
    }
    Ok(Options {
        port,
        config: config.map_or_else(engine::own_config, Ok)?,
        settings: settings.map_or_else(
            || {
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(
                    engine::home()?.join("settings.json"),
                )
            },
            Ok,
        )?,
        lan: Some(lan),
        faders: Some(faders),
    })
}

#[tokio::main(worker_threads = 2)]
async fn start(options: Options) -> Outcome<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let port = options.port;
    let host = Host {
        ai: Box::new(mcp::link),
        hear: Box::new(hear),
        write: Box::new(write),
        hand: Box::new(phone::hand),
        received: Box::new(nexus_bar::post::folder),
        arrived: Box::new(phone::arrived),
        ..Host::default()
    };
    let engine = Engine::open(options, host).await?;
    println!("On this PC:   http://localhost:{port}/");
    println!("Studio:       http://localhost:{port}/studio.html");
    if let Some(address) = (engine.app.host.phone_address)() {
        println!("On the phone: {address}");
    }
    tokio::select! {
        served = engine.run() => served?,
        _ = tokio::signal::ctrl_c() => {}
    }
    Ok(())
}

fn check(path: &Path) -> Outcome<()> {
    let c = Config::load(path)?;
    println!("{} (format {})", path.display(), c.schema_version);
    let mut elements: BTreeMap<String, usize> = BTreeMap::new();
    let mut actions: BTreeMap<String, usize> = BTreeMap::new();
    for (name, page) in c.pages()? {
        let hidden = if page.hidden { ", hidden" } else { "" };
        let count = page.buttons.iter().flatten().count();
        println!(
            "  page {name}: {}x{}, {count} items{hidden}",
            page.cols, page.rows
        );
        for b in page.out_of_grid() {
            println!("    outside the grid: {}", b.name);
        }
        let folders: Vec<_> = page
            .buttons
            .iter()
            .flatten()
            .filter_map(|b| b.folder())
            .collect();
        let inside = folders.iter().flat_map(|f| f.buttons.iter().flatten());
        for b in page.buttons.iter().flatten().chain(inside) {
            *elements.entry(b.element_type.clone()).or_default() += 1;
            if b.element_type == "button" {
                *actions.entry(b.action_type.clone()).or_default() += 1;
                if let Err(e) = nexus_actions::plan(b) {
                    println!(
                        "    \"{}\" ({} {}): {e}",
                        b.name,
                        b.action_type,
                        if b.action_type == "system" {
                            &b.action_value
                        } else {
                            ""
                        }
                    );
                }
            }
        }
    }
    println!("  items: {elements:?}");
    println!("  button actions: {actions:?}");
    println!(
        "  audio categories: {:?}",
        c.audio_categories.keys().collect::<Vec<_>>()
    );
    println!(
        "  faders ({}): {:?}",
        c.hardware_faders_count, c.hardware_faders
    );
    Ok(())
}
