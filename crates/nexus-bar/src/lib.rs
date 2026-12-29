//! What a taskbar needs from Windows: a strip of the screen of its own, and the open windows.

mod capture;
pub mod clips;
pub mod desks;
pub mod dropper;
pub mod find;
pub mod glass;
pub mod ground;
pub mod guard;
pub mod helper;
pub mod jump;
pub mod lately;
pub mod live;
pub mod marks;
pub mod menu;
pub mod net;
pub mod notices;
pub mod ocr;
mod one;
mod over;
pub mod paint;
pub mod pick;
pub mod post;
pub mod press;
pub mod quick;
pub mod ready;
mod reg;
pub mod remove;
pub mod rim;
pub mod run;
pub mod scene;
pub mod session;
pub mod settings;
pub mod shell;
pub mod snap;
pub mod snapbar;
pub mod start;
mod strip;
pub mod taskbar;
mod tasks;
pub mod tray;
pub mod using;
pub mod wave;
pub mod win;

pub use one::{is_open, only_one, quit};
pub use strip::{Form, Strip, scale};
pub use tasks::{
    Move, Task, close, cover, described, desktop, every, focus, full_screen, give_back,
    has_keyboard, icon, icon_file, kill, launch, leave, list, minimize, recent, reveal, show_above,
    system, toggle, used, watch,
};
pub use tray::mouse_at;

/// The user takes the text of a piece of the screen, or a color, that is copied: what to tell them, or
/// why not. Nothing if they gave up.
pub fn taken(color: bool) -> Result<Option<String>, String> {
    use nexus_text::tr;
    if color {
        return Ok(dropper::color().map(|c| tr!("Copied: {what}", what = c)));
    }
    match ocr::text() {
        ocr::Read::GaveUp => Ok(None),
        ocr::Read::Nothing => Err(tr!("No text was found there").to_owned()),
        ocr::Read::NoLanguage => Err(tr!(
            "Windows can’t read text on this PC: add a language with text recognition in its settings"
        )
        .to_owned()),
        ocr::Read::Text(text) => {
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = line.chars().take(80).collect();
            let more = if short.len() < line.len() { "…" } else { "" };
            Ok(Some(tr!("Copied: {what}", what = format!("{short}{more}"))))
        }
    }
}
