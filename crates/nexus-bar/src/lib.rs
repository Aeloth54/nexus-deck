//! What a taskbar needs from Windows: a strip of the screen of its own, and the open windows.

mod capture;
pub mod clips;
pub mod desks;
pub mod find;
pub mod ground;
pub mod guard;
pub mod helper;
pub mod live;
pub mod menu;
pub mod net;
pub mod notices;
mod one;
pub mod pick;
pub mod press;
mod reg;
pub mod remove;
pub mod rim;
pub mod run;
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
    Task, close, desktop, focus, full_screen, give_back, has_keyboard, icon, icon_file, launch,
    leave, list, minimize, recent, reveal, show_above, toggle, used, watch,
};
pub use tray::mouse_at;
