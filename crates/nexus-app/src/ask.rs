//! The question on the screen when an AI app wants to change something. Only its own window can
//! answer: there is no address of Nexus that says yes.

use crate::engine::PORT;
use nexus_config::Screens;
use nexus_server::{Answered, Question};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;

/// Shorter than the patience of the AI apps, which starts at a minute.
const PATIENCE: Duration = Duration::from_secs(45);
const LABEL: &str = "ask";
/// In points, with the shadow around.
const WIDTH: f64 = 500.0;

#[derive(Default)]
pub struct Asking(Mutex<Option<(Question, oneshot::Sender<bool>)>>);

impl Asking {
    fn put(&self, new: Option<(Question, oneshot::Sender<bool>)>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = new;
    }
}

/// Takes the question away, also when the AI app stops waiting.
struct Shown(AppHandle);

impl Drop for Shown {
    fn drop(&mut self) {
        self.0.state::<Asking>().put(None);
        if let Some(window) = self.0.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    }
}

pub fn ask(app: &AppHandle, question: Question) -> Answered {
    let app = app.clone();
    Box::pin(async move {
        let (answer, said) = oneshot::channel();
        app.state::<Asking>().put(Some((question, answer)));
        let _shown = Shown(app.clone());
        // Creating a window can take a while.
        let made = tokio::task::spawn_blocking(move || open(&app)).await;
        if !matches!(made, Ok(true)) {
            return None;
        }
        tokio::time::timeout(PATIENCE, said).await.ok()?.ok()
    })
}

fn open(app: &AppHandle) -> bool {
    let Ok(url) = format!("http://localhost:{PORT}/ask.html").parse() else {
        return false;
    };
    let made = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("Nexus")
        .inner_size(WIDTH, 200.0)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        // It doesn't take the keyboard: what is being typed can't say yes.
        .focusable(false)
        .transparent(true)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .general_autofill_enabled(false)
        .devtools(false)
        .on_navigation(|url| url.host_str() == Some("localhost"))
        .build();
    made.inspect_err(|e| tracing::error!("question not shown: {e}"))
        .is_ok()
}

#[tauri::command]
pub fn ask_state(asking: State<'_, Asking>) -> Option<Question> {
    let now = asking.0.lock().unwrap_or_else(PoisonError::into_inner);
    now.as_ref().map(|(question, _)| question.clone())
}

/// The page is drawn, this tall in points: now it can be seen.
#[tauri::command]
pub async fn ask_shape(window: WebviewWindow, height: f64) {
    let screens = nexus_screens::monitors(&Screens::default());
    let Some(screen) = screens.iter().find(|m| m.primary).or(screens.first()) else {
        return;
    };
    let (area, scale) = (screen.area, screen.scale.max(1.0));
    let w = (WIDTH * scale) as i32;
    let h = ((height.clamp(80.0, 4000.0) * scale) as i32).min(area.h * 3 / 4);
    let at = [area.x + (area.w - w) / 2, area.y + area.h / 8, w, h];
    if let Some(handle) = crate::bar::raw(&window) {
        nexus_bar::show_above(handle, at);
    }
}

#[tauri::command]
pub fn ask_answer(asking: State<'_, Asking>, yes: bool) {
    let mut now = asking.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, answer)) = now.take() {
        let _ = answer.send(yes);
    }
}
