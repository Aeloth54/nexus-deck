//! Nexus as a program: tray icon and Studio window.

use crate::ask;
use crate::autostart;
use crate::engine::{Engine, Options, Outcome, PORT, home, own_config};
use crate::updates::Updates;
use nexus_server::Host;
use nexus_text::tr;
use std::fs::File;
use std::sync::{Arc, Mutex};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Started by Windows: no window.
pub const HIDDEN: &str = "--hidden";
/// As it was up to 0.1.26: whoever starts with Windows still has this one.
pub const HIDDEN_BEFORE: &str = "--nascosto";

/// Opens the Studio on a page, such as `scenes`.
pub const OPEN: &str = "open";

/// What the menu shows as on or off. It also changes elsewhere: in the Studio, in Windows.
struct Checks {
    start: CheckMenuItem<tauri::Wry>,
    bar: CheckMenuItem<tauri::Wry>,
}

fn refresh(app: &AppHandle) {
    let (Some(checks), Some(nexus)) = (
        app.try_state::<Checks>(),
        app.try_state::<Arc<nexus_server::App>>(),
    ) else {
        return;
    };
    let _ = checks.start.set_checked(autostart::set(None));
    let _ = checks
        .bar
        .set_checked(nexus.desk.settings().borrow().bar.on);
}

/// The page of the Studio that was open when Nexus restarted by itself.
pub const BACK: &str = "NEXUS_BACK";

pub fn run(hidden: bool, page: Option<String>) -> Outcome<()> {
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
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            let page = args.iter().position(|a| a == OPEN);
            studio(
                app,
                page.and_then(|at| args.get(at + 1)).map(String::as_str),
            );
        }))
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
            let menu = app.handle().clone();
            let updates = Updates::default();
            let asked = updates.clone();
            let host = Host {
                update: Box::new(move |ask| asked.ask(ask)),
                autostart: Box::new(move |on| {
                    let now = autostart::set(on);
                    if on.is_some() {
                        refresh(&menu);
                    }
                    now
                }),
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
            // Its entry in "Send to" points to where the program is: it may have moved.
            if engine.app.desk.settings().borrow().share {
                std::thread::spawn(|| nexus_bar::post::send_to(true));
            }
            let (menu, mut settings) = (app.handle().clone(), engine.app.desk.settings());
            tauri::async_runtime::spawn(async move {
                while settings.changed().await.is_ok() {
                    refresh(&menu);
                }
            });
            tauri::async_runtime::spawn(crate::bar::keep(engine.app.clone()));
            tauri::async_runtime::spawn(crate::bar::follow_theme(engine.app.clone()));
            let (dressed, mut theme) = (app.handle().clone(), engine.app.desk.theme());
            tauri::async_runtime::spawn(async move {
                while theme.changed().await.is_ok() {
                    let now = theme.borrow_and_update().clone();
                    let (theme, back) = title(&now);
                    if let Some(window) = dressed.get_webview_window("studio") {
                        let _ = window.set_theme(Some(theme));
                        let _ = window.set_background_color(Some(back));
                        glaze(&window, now.is_glass());
                    }
                }
            });
            tauri::async_runtime::spawn(crate::bar::follow_texts(engine.app.clone()));
            tauri::async_runtime::spawn(async move {
                if let Err(e) = engine.run().await {
                    tracing::error!("server stopped: {e}");
                }
            });
            // Before the menu, which shows whether it's on.
            autostart::hurry();
            icon(app.handle())?;
            if !hidden || page.is_some() {
                studio(app.handle(), page.as_deref());
            }
            Ok(())
        })
        .build(context())?;
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            crate::bar::close();
            if let Some(nexus) = app.try_state::<Arc<nexus_server::App>>() {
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
        // It was in front: it comes back on the same page, even if Nexus had started hidden.
        let shown = app.get_webview_window("studio");
        if let Some(window) = shown.filter(|w| w.is_visible().unwrap_or(false)) {
            let page = window.url().ok();
            let page = page.as_ref().and_then(|u| u.fragment()).unwrap_or("pages");
            // SAFETY: on Windows the environment can be changed while other threads read it.
            unsafe { std::env::set_var(BACK, page) };
        }
        app.request_restart();
    });
}

/// `page`: where to go, as after the # of its address. Without one it stays where it was.
/// The title of the Studio, and what is behind its page until it's drawn.
fn title(worn: &nexus_core::theme::Worn) -> (tauri::Theme, tauri::window::Color) {
    let theme = if worn.light {
        tauri::Theme::Light
    } else {
        tauri::Theme::Dark
    };
    if worn.is_glass() {
        return (theme, tauri::window::Color(0, 0, 0, 0));
    }
    let [_, r, g, b] = worn.native[0].to_be_bytes();
    (theme, tauri::window::Color(r, g, b, 255))
}

/// Windows blurs what is behind the Studio.
fn glaze(window: &WebviewWindow, on: bool) {
    if let Some(handle) = crate::bar::raw(window) {
        let _ = window.run_on_main_thread(move || nexus_bar::glass::behind(handle, on));
    }
}

fn studio(app: &AppHandle, page: Option<&str>) {
    let known = |c: char| c.is_ascii_alphanumeric() || "-/".contains(c);
    let page = page.filter(|p| p.len() < 80 && p.chars().all(known));
    let page = page.unwrap_or_default().to_owned();
    if let Some(window) = app.get_webview_window("studio") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if !page.is_empty() {
            let _ = window.eval(format!("location.hash = '{page}'"));
        }
        return;
    }
    let app = app.clone();
    // Creating a window from an event can hang: better outside.
    std::thread::spawn(move || {
        let Ok(url) = format!("http://localhost:{PORT}/studio.html#{page}").parse() else {
            return;
        };
        let engine = app.state::<Arc<nexus_server::App>>();
        let worn = engine.desk.theme().borrow().clone();
        let (theme, back) = title(&worn);
        let made = WebviewWindowBuilder::new(&app, "studio", WebviewUrl::External(url))
            .title("Nexus Studio")
            .inner_size(1280.0, 800.0)
            .min_inner_size(960.0, 500.0)
            .theme(Some(theme))
            .background_color(back)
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
        match made {
            Ok(window) if worn.is_glass() => glaze(&window, true),
            Ok(_) => {}
            Err(e) => tracing::error!("Studio window not opened: {e}"),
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
    let bar = CheckMenuItem::with_id(app, "bar", tr!("Show the bar"), true, false, None::<&str>)?;
    app.manage(Checks {
        start: start.clone(),
        bar: bar.clone(),
    });
    refresh(app);
    let menu = Menu::with_items(
        app,
        &[
            &item("studio", tr!("Open the Studio"))?,
            &item("deck", tr!("Open the deck in the browser"))?,
            &item("screen", tr!("Turn on the phone screen"))?,
            &PredefinedMenuItem::separator(app)?,
            &bar,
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
            "studio" => studio(app, None),
            "deck" => {
                let deck = nexus_actions::Action::Open(format!("http://localhost:{PORT}/"));
                std::thread::spawn(move || nexus_actions::run(&deck));
            }
            "screen" => {
                let nexus = app.state::<Arc<nexus_server::App>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = nexus.desk.links.phone_screen(true).await {
                        tracing::warn!("phone screen: {e}");
                    }
                });
            }
            "autostart" => {
                autostart::set(Some(!autostart::set(None)));
                refresh(app);
            }
            "bar" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let nexus = app.state::<Arc<nexus_server::App>>();
                    let mut bar = nexus.desk.settings().borrow().bar.clone();
                    bar.on = !bar.on;
                    if let Err(e) = nexus.desk.set_bar(bar) {
                        tracing::error!("the bar stays as it was: {e}");
                    }
                    refresh(&app);
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // Just before the menu opens.
            if let TrayIconEvent::Enter { .. } | TrayIconEvent::Click { .. } = event {
                refresh(tray.app_handle());
            }
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                studio(tray.app_handle(), None);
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
