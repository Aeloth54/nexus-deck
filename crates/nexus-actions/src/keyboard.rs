//! Keys and text sent to Windows. Games read the physical codes, apps the virtual ones: every key
//! carries both.

use crate::{ActionError, failed};
use nexus_text::tr;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// A shortcut: keys go down in order and up in reverse.
pub type Combo = Vec<u16>;
/// Physical code, and whether it's an extended key (arrows, right Ctrl and Alt).
pub type Scan = (u16, bool);

/// As in the Python app: `ctrl+shift+s`, several shortcuts separated by commas.
pub fn combos(text: &str) -> Result<Vec<Combo>, ActionError> {
    let parts = text.split(',').map(str::trim).filter(|p| !p.is_empty());
    let combos: Vec<Combo> = parts
        .map(|part| part.split('+').map(|key| virtual_key(key.trim())).collect())
        .collect::<Result<_, _>>()?;
    if combos.is_empty() {
        Err(ActionError::Empty)
    } else {
        Ok(combos)
    }
}

fn virtual_key(name: &str) -> Result<u16, ActionError> {
    let lower = name.to_lowercase();
    let key = match lower.as_str() {
        "ctrl" | "control" | "left ctrl" => VK_LCONTROL,
        "right ctrl" => VK_RCONTROL,
        "shift" | "maiusc" | "left shift" => VK_LSHIFT,
        "right shift" => VK_RSHIFT,
        "alt" | "left alt" => VK_LMENU,
        "alt gr" | "altgr" | "right alt" => VK_RMENU,
        "win" | "windows" | "left windows" | "cmd" | "meta" => VK_LWIN,
        "right windows" => VK_RWIN,
        "enter" | "return" | "invio" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" | "spazio" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" | "canc" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "end" | "fine" => VK_END,
        "page up" | "pageup" | "pgup" => VK_PRIOR,
        "page down" | "pagedown" | "pgdn" => VK_NEXT,
        "up" | "su" => VK_UP,
        "down" | "giu" | "giù" => VK_DOWN,
        "left" | "sinistra" => VK_LEFT,
        "right" | "destra" => VK_RIGHT,
        "caps lock" => VK_CAPITAL,
        "num lock" => VK_NUMLOCK,
        "scroll lock" => VK_SCROLL,
        "print screen" | "stamp" => VK_SNAPSHOT,
        "pause" => VK_PAUSE,
        "menu" => VK_APPS,
        "plus" => VK_OEM_PLUS,
        "minus" => VK_OEM_MINUS,
        "comma" => VK_OEM_COMMA,
        "volume up" => VK_VOLUME_UP,
        "volume down" => VK_VOLUME_DOWN,
        "volume mute" => VK_VOLUME_MUTE,
        "play/pause media" => VK_MEDIA_PLAY_PAUSE,
        "next track" => VK_MEDIA_NEXT_TRACK,
        "previous track" => VK_MEDIA_PREV_TRACK,
        "stop media" => VK_MEDIA_STOP,
        _ => {
            let number = lower.strip_prefix('f').and_then(|n| n.parse::<u16>().ok());
            if let Some(n @ 1..=24) = number {
                return Ok(VK_F1.0 + n - 1);
            }
            let mut chars = lower.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) => character(c),
                _ => None,
            }
            .ok_or_else(|| ActionError::BadKey(name.into()));
        }
    };
    Ok(key.0)
}

/// The key that types that character on the current keyboard.
fn character(c: char) -> Option<u16> {
    if c.is_ascii_alphanumeric() {
        return Some(c.to_ascii_uppercase() as u16);
    }
    let mut units = [0u16; 2];
    let [unit] = c.encode_utf16(&mut units) else {
        return None;
    };
    // SAFETY: no pointers.
    let found = unsafe { VkKeyScanW(*unit) };
    (found != -1).then_some(found as u16 & 0xFF)
}

/// Physical codes: the same on every keyboard, as games want them.
pub fn scans(text: &str) -> Result<Vec<Scan>, ActionError> {
    let lower = text.to_lowercase();
    let mut found = Vec::new();
    for token in lower.split([',', ' ']).filter(|t| !t.is_empty()) {
        if let Some(scan) = scan(token) {
            found.push(scan);
        } else {
            // "wsda" without spaces: one letter at a time.
            for c in token.chars() {
                let one = scan(c.encode_utf8(&mut [0; 4]));
                found.push(one.ok_or_else(|| ActionError::BadKey(token.into()))?);
            }
        }
    }
    if found.is_empty() {
        Err(ActionError::Empty)
    } else {
        Ok(found)
    }
}

fn scan(name: &str) -> Option<Scan> {
    const ROWS: [(&str, u16); 4] = [
        ("1234567890", 0x02),
        ("qwertyuiop", 0x10),
        ("asdfghjkl", 0x1E),
        ("zxcvbnm", 0x2C),
    ];
    let named = match name {
        "up" => (0x48, true),
        "down" => (0x50, true),
        "left" => (0x4B, true),
        "right" => (0x4D, true),
        "space" => (0x39, false),
        "enter" => (0x1C, false),
        "esc" => (0x01, false),
        "tab" => (0x0F, false),
        "ctrl" | "lctrl" => (0x1D, false),
        "rctrl" => (0x1D, true),
        "shift" | "lshift" => (0x2A, false),
        "rshift" => (0x36, false),
        "alt" | "lalt" => (0x38, false),
        "ralt" => (0x38, true),
        _ if name.len() == 1 => {
            let row = ROWS
                .iter()
                .find_map(|(row, first)| Some(first + row.find(name)? as u16));
            return row.map(|code| (code, false));
        }
        _ => return None,
    };
    Some(named)
}

fn input(key: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(key),
        wScan: scan,
        dwFlags: flags,
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

pub(crate) fn send(inputs: &[INPUT]) -> Result<(), ActionError> {
    // SAFETY: the declared size is the size of the structure.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(failed(tr!("Windows rejected the keys")))
    }
}

const UP: KEYBD_EVENT_FLAGS = KEYEVENTF_KEYUP;
/// `MapVirtualKeyW` doesn't tell for these: without it, the arrows count as the numeric keypad.
const EXTENDED: [VIRTUAL_KEY; 14] = [
    VK_UP,
    VK_DOWN,
    VK_LEFT,
    VK_RIGHT,
    VK_HOME,
    VK_END,
    VK_PRIOR,
    VK_NEXT,
    VK_INSERT,
    VK_DELETE,
    VK_RCONTROL,
    VK_RMENU,
    VK_LWIN,
    VK_RWIN,
];

/// A shortcut goes all at once: nothing can leave it half pressed.
fn combo_inputs(combo: &Combo) -> Vec<INPUT> {
    let key = |vk: u16, flags: KEYBD_EVENT_FLAGS| {
        // SAFETY: no pointers.
        let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) };
        let extended = if scan & 0xFF00 != 0 || EXTENDED.contains(&VIRTUAL_KEY(vk)) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            Default::default()
        };
        input(vk, scan as u16 & 0xFF, flags | extended)
    };
    let down = combo.iter().map(|vk| key(*vk, Default::default()));
    down.chain(combo.iter().rev().map(|vk| key(*vk, UP)))
        .collect()
}

pub fn press(combos: &[Combo]) -> Result<(), ActionError> {
    for combo in combos {
        send(&combo_inputs(combo))?;
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

pub fn press_scans(scans: &[Scan], hold: Duration, pause: Duration) -> Result<(), ActionError> {
    for (code, extended) in scans {
        let extended = if *extended {
            KEYEVENTF_EXTENDEDKEY
        } else {
            Default::default()
        };
        let flags = KEYEVENTF_SCANCODE | extended;
        let down = send(&[input(0, *code, flags)]);
        std::thread::sleep(hold);
        // Always released, even if the press went wrong.
        send(&[input(0, *code, flags | UP)])?;
        down?;
        std::thread::sleep(pause);
    }
    Ok(())
}

pub fn write(text: &str, pause: Duration) -> Result<(), ActionError> {
    for c in text.chars().filter(|c| *c != '\r') {
        let inputs = match c {
            '\n' => combo_inputs(&vec![VK_RETURN.0]),
            '\t' => combo_inputs(&vec![VK_TAB.0]),
            _ => {
                let units = c.encode_utf16(&mut [0; 2]).to_vec();
                let one = |flags| {
                    units
                        .iter()
                        .map(move |u| input(0, *u, KEYEVENTF_UNICODE | flags))
                };
                one(Default::default()).chain(one(UP)).collect()
            }
        };
        send(&inputs)?;
        std::thread::sleep(pause);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_can_be_read() {
        let ctrl_shift_s = vec![VK_LCONTROL.0, VK_LSHIFT.0, u16::from(b'S')];
        assert_eq!(combos("Ctrl + Shift+s").unwrap(), [ctrl_shift_s]);
        assert_eq!(combos("f13, win+d").unwrap().len(), 2);
        assert_eq!(combos("ctrl+boh"), Err(ActionError::BadKey("boh".into())));
        assert_eq!(combos(" , "), Err(ActionError::Empty));
    }

    #[test]
    fn every_pressed_key_is_released() {
        let inputs = combo_inputs(&combos("ctrl+alt+right").unwrap()[0]);
        // SAFETY: they are all keyboard events.
        let events: Vec<_> = inputs.iter().map(|i| unsafe { i.Anonymous.ki }).collect();
        assert_eq!(events.len(), 6);
        for (down, up) in events[..3].iter().zip(events[3..].iter().rev()) {
            assert_eq!((down.wVk, down.wScan), (up.wVk, up.wScan));
            assert!(!down.dwFlags.contains(UP) && up.dwFlags.contains(UP));
        }
        assert!(
            events[2].dwFlags.contains(KEYEVENTF_EXTENDEDKEY),
            "arrow keys are extended"
        );
        assert!(!events[0].dwFlags.contains(KEYEVENTF_EXTENDEDKEY));
    }

    #[test]
    fn keys_for_games_are_physical_codes() {
        assert_eq!(
            scans("W S, d").unwrap(),
            [(0x11, false), (0x1F, false), (0x20, false)]
        );
        assert_eq!(scans("wd").unwrap(), [(0x11, false), (0x20, false)]);
        assert_eq!(scans("up").unwrap(), [(0x48, true)]);
        assert_eq!(scans("0 m").unwrap(), [(0x0B, false), (0x32, false)]);
        assert!(scans("è").is_err());
    }

    /// F24 does nothing in any common program.
    #[test]
    #[ignore = "sends a real key to the PC"]
    fn a_key_really_arrives() {
        press(&combos("f24").unwrap()).unwrap();
        // SAFETY: no pointers.
        let state = unsafe { GetAsyncKeyState(i32::from(VK_F24.0)) };
        assert_eq!(state as u16, 1, "pressed and already released");
    }
}
