//! Nexus as a program: tray icon and Studio window.

use crate::ask;
use crate::autostart;
use crate::engine::{Engine, Options, Outcome, PORT, home, own_config};
use crate::updates::Updates;
use nexus_server::Host;
use nexus_text::tr;
use std::fs::File;
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

/// Started by Windows: no window.
pub const HIDDEN: &str = "--hidden";
/// As it was up to 0.1.26: whoever starts with Windows still has this one.
pub const HIDDEN_BEFORE: &str = "--nascosto";

pub fn run(hidden: bool) -> Outcome<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    tauri::async_runtime::set(runtime.handle().clone());
    let app = tauri::Builder::default()
        // Or, with a window of this program in front, Windows would hide the keyboard and the mouse
        // from the hooks.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // A second start opens the Studio of the one already running.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| studio(app)))
        .manage(ask::Asking::default())
        .invoke_handler(tauri::generate_handler![
            ask::ask_state,
            ask::ask_shape,
            ask::ask_answer
        ])
        .setup(move |app| {
            // After the check above: a second start must not touch the log of the first.
            log_file();
            let (handle, asker) = (app.handle().clone(), app.handle().clone());
            let updates = Updates::default();
            let asked = updates.clone();
            let host = Host {
                update: Box::new(move |ask| asked.ask(ask)),
                autostart: Box::new(autostart::set),
                restart: Box::new(move || restart(&handle)),
                ai: Box::new(crate::mcp::link),
                ask: Box::new(move |question| ask::ask(&asker, question)),
                hear: Box::new(crate::hear),
                write: Box::new(crate::write),
                hand: Box::new(crate::phone::hand),
                received: Box::new(nexus_bar::post::folder),
                sharing: Box::new(nexus_bar::post::send_to),
                arrived: Box::new(crate::phone::arrived),
                installed: true,
                ..Host::default()
            };
            let engine = match open(host) {
                Ok(engine) => engine,
                Err(e) => crate::give_up(e.as_ref()),
            };
            if !engine.mended.is_empty() {
                let text = engine.mended.join("\n");
                // On another thread: Nexus starts anyway.
                std::thread::spawn(move || {
                    rfd::MessageDialog::new()
                        .set_title("Nexus")
                        .set_level(rfd::MessageLevel::Warning)
                        .set_description(text)
                        .show()
                });
            }
            app.manage(engine.app.clone());
            updates.watch(engine.app.clone());
            tauri::async_runtime::spawn(crate::bar::keep(engine.app.clone()));
            tauri::async_runtime::spawn(crate::bar::follow_texts(engine.app.clone()));
            tauri::async_runtime::spawn(async move {
                if let Err(e) = engine.run().await {
                    tracing::error!("server stopped: {e}");
                }
            });
            // Before the menu, which shows whether it's on.
            autostart::hurry();
            icon(app.handle())?;
            if !hidden {
                studio(app.handle());
            }
            Ok(())
        })
        .build(context())?;
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            crate::bar::close();
            if let Some(nexus) = app.try_state::<nexus_server::App>() {
                nexus.desk.audio.rest();
            }
        }
        // Closing the Studio doesn't turn off the deck.
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
        }
    });
    Ok(())
}

pub fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn open(host: Host) -> Outcome<Engine> {
    let options = Options {
        port: PORT,
        config: own_config()?,
        settings: home()?.join("settings.json"),
        lan: None,
        faders: None,
    };
    tauri::async_runtime::block_on(Engine::open(options, host))
}

fn restart(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        // The answer to the Studio leaves first.
        std::thread::sleep(std::time::Duration::from_millis(400));
        app.request_restart();
    });
}

fn studio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("studio") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let app = app.clone();
    // Creating a window from an event can hang: better outside.
    std::thread::spawn(move || {
        let Ok(url) = format!("http://localhost:{PORT}/studio.html").parse() else {
            return;
        };
        let made = WebviewWindowBuilder::new(&app, "studio", WebviewUrl::External(url))
            .title("Nexus Studio")
            .inner_size(1280.0, 800.0)
            .min_inner_size(960.0, 600.0)
            .background_color(tauri::window::Color(10, 12, 16, 255))
            // A program, not a page: no reload, print, find, zoom and developer tools. The Studio
            // makes the right-click menu.
            .browser_accelerator_keys(false)
            .zoom_hotkeys_enabled(false)
            .general_autofill_enabled(false)
            .devtools(false)
            // Or WebView2 would take every drag for a file from outside.
            .disable_drag_drop_handler()
            // Needed by "Paste": without it, WebView2 would ask for permission every time.
            .enable_clipboard_access()
            // The Studio stays on this PC: any other address opens in the browser.
            .on_navigation(|url| url.host_str() == Some("localhost"))
            .build();
        if let Err(e) = made {
            tracing::error!("Studio window not opened: {e}");
        }
    });
}

fn icon(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let start = CheckMenuItem::with_id(
        app,
        "autostart",
        tr!("Start with Windows"),
        true,
        autostart::set(None),
        None::<&str>,
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &item("studio", tr!("Open the Studio"))?,
            &item("deck", tr!("Open the deck in the browser"))?,
            &item("screen", tr!("Turn on the phone screen"))?,
            &PredefinedMenuItem::separator(app)?,
            &start,
            &PredefinedMenuItem::separator(app)?,
            &item("quit", tr!("Quit"))?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id("nexus")
        .tooltip("Nexus")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "studio" => studio(app),
            "deck" => {
                let deck = nexus_actions::Action::Open(format!("http://localhost:{PORT}/"));
                std::thread::spawn(move || nexus_actions::run(&deck));
            }
            "screen" => {
                let nexus = app
                    .state::<std::sync::Arc<nexus_server::App>>()
                    .inner()
                    .clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = nexus.desk.links.phone_screen(true).await {
                        tracing::warn!("phone screen: {e}");
                    }
                });
            }
            "autostart" => {
                let on = autostart::set(Some(!autostart::set(None)));
                let _ = start.set_checked(on);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                studio(tray.app_handle());
            }
        });
    if let Some(picture) = app.default_window_icon() {
        tray = tray.icon(picture.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Log of this run and of the previous one. Never the phone's key.
fn log_file() {
    let Ok(folder) = home() else { return };
    let _ = std::fs::create_dir_all(&folder);
    let file = folder.join("nexus.log");
    // Its name up to 0.1.26.
    let _ = std::fs::remove_file(folder.join("nexus-prima.log"));
    let _ = std::fs::rename(&file, folder.join("nexus-previous.log"));
    if let Ok(file) = File::create(file) {
        tracing_subscriber::fmt()
            .with_target(false)
            .with_ansi(false)
            .with_writer(Mutex::new(file))
            .init();
    }
}
