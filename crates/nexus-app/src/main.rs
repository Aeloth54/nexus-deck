//! The Nexus executable. Without arguments it's the real program; with a command it's used from the
//! terminal.
#![windows_subsystem = "windows"]

mod autostart;
mod discover;
mod engine;
mod tray;
mod updates;

use engine::{Engine, Options, Outcome, PORT};
use nexus_config::Config;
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
  nexus check-config [FILE]   reads the configuration and sums it up";

fn main() -> ExitCode {
    // Until the settings say otherwise.
    nexus_text::choose(None);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hidden = args == [tray::HIDDEN] || args == [tray::HIDDEN_BEFORE];
    let windowed = args.is_empty() || hidden;
    if !windowed {
        // SAFETY: no pointers. Without a terminal nothing happens.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let result = match args.split_first() {
        _ if windowed => tray::run(hidden),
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
    let engine = Engine::open(options, Host::default()).await?;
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
