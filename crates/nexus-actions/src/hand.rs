//! The mouse and the keyboard moved from the phone.

use crate::{ActionError, keyboard};
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hand {
    /// How far, not where.
    Move(i32, i32),
    /// `true`: it goes down.
    Button(Side, bool),
    /// Right and down, 120 for each step of a wheel.
    Roll(i32, i32),
    Type(String),
    /// As in the actions: `ctrl+c`.
    Keys(String),
}

pub fn act(hand: &Hand) -> Result<(), ActionError> {
    match hand {
        Hand::Move(x, y) => mouse(*x, *y, 0, MOUSEEVENTF_MOVE),
        Hand::Button(side, down) => {
            let what = match (side, down) {
                (Side::Left, true) => MOUSEEVENTF_LEFTDOWN,
                (Side::Left, false) => MOUSEEVENTF_LEFTUP,
                (Side::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                (Side::Right, false) => MOUSEEVENTF_RIGHTUP,
                (Side::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                (Side::Middle, false) => MOUSEEVENTF_MIDDLEUP,
            };
            // If the user swapped the buttons, Windows would swap these too.
            mouse(0, 0, 0, swapped(what))
        }
        Hand::Roll(x, y) => {
            if *y != 0 {
                mouse(0, 0, -y, MOUSEEVENTF_WHEEL)?;
            }
            if *x != 0 {
                mouse(0, 0, *x, MOUSEEVENTF_HWHEEL)?;
            }
            Ok(())
        }
        Hand::Type(text) => keyboard::write(text, Duration::from_millis(1)),
        Hand::Keys(keys) => keyboard::press(&keyboard::combos(keys)?),
    }
}

fn swapped(what: MOUSE_EVENT_FLAGS) -> MOUSE_EVENT_FLAGS {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // SAFETY: no pointers.
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } == 0 {
        return what;
    }
    match what {
        MOUSEEVENTF_LEFTDOWN => MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_LEFTUP => MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_RIGHTDOWN => MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_RIGHTUP => MOUSEEVENTF_LEFTUP,
        other => other,
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> Result<(), ActionError> {
    let mi = MOUSEINPUT {
        dx,
        dy,
        mouseData: data as u32,
        dwFlags: flags,
        ..Default::default()
    };
    keyboard::send(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }])
}
