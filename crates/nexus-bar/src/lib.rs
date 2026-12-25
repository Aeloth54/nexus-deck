//! What a taskbar needs from Windows: a strip of the screen of its own, and the open windows.

pub mod find;
pub mod menu;
pub mod net;
pub mod notices;
mod one;
pub mod rim;
pub mod run;
pub mod snap;
pub mod snapbar;
pub mod start;
mod strip;
pub mod taskbar;
mod tasks;
pub mod tray;
pub mod win;

pub use one::{only_one, quit};
pub use strip::{Form, Strip, scale};
pub use tasks::{
    Task, close, desktop, focus, has_keyboard, icon, launch, leave, minimize, reveal, toggle, watch,
};
pub use tray::mouse_at;
