//! What a button does. `plan` decides (without effects, so it's easy to test), `run` carries it
//! out.

pub mod hand;
mod keyboard;

pub use keyboard::{Combo, Scan};
use nexus_text::tr;

use nexus_config::Button;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Like a double click: file, link, folder or web address.
    Open(String),
    /// Command line for `cmd`.
    Shell(String),
    PowerShell(String),
    Lock,
    ToggleMasterMute,
    ToggleMicMute,
    NextOutput,
    MediaToggle,
    MediaNext,
    MediaPrevious,
    /// Microphone off or on, without toggling.
    MuteMic(bool),
    Keys(Vec<Combo>),
    GameKeys {
        scans: Vec<Scan>,
        hold: Duration,
        pause: Duration,
    },
    Text {
        text: String,
        pause: Duration,
    },
    /// Changes page on the deck that was tapped.
    Page(String),
    CloseGame,
    /// A tap on a Home Assistant entity, or one specific command of it.
    Home {
        entity: String,
        service: Option<String>,
        data: Option<serde_json::Value>,
    },
    Obs(String),
    SpotifyLike,
    /// Opens the recently played list on the deck.
    SpotifyList,
    SpotifyPlay(String),
    PhoneScreen(bool),
    /// Changes the pictures of the wallpaper group in use right away.
    NextWallpaper,
    /// Switches to a wallpaper group, by its id.
    Wallpapers(String),
    Sleep,
    Shutdown,
    Restart,
    SignOut,
    EmptyBin,
    MonitorOff,
    /// The PC stays awake, or can sleep again.
    KeepAwake,
    /// Starts a scene, by its id.
    Scene(String),
    /// Copies the text inside a piece of the screen.
    ScreenText,
    /// Copies a color of the screen.
    ScreenColor,
    ToggleWifi,
    ToggleBluetooth,
    Chain(Vec<Step>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// A wrong step doesn't stop the others.
    pub action: Result<Action, ActionError>,
    pub wait: Duration,
}

impl Action {
    /// Types into the window in front.
    pub fn types(&self) -> bool {
        match self {
            Self::Keys(_) | Self::GameKeys { .. } | Self::Text { .. } => true,
            Self::Chain(steps) => steps.iter().flat_map(|s| &s.action).any(Self::types),
            _ => false,
        }
    }

    /// The commands for the home, also inside a macro: item, service and data.
    pub fn homes(&self) -> Vec<(&str, Option<&str>, Option<&serde_json::Value>)> {
        match self {
            Self::Home {
                entity,
                service,
                data,
            } => vec![(entity, service.as_deref(), data.as_ref())],
            Self::Chain(steps) => steps
                .iter()
                .flat_map(|s| &s.action)
                .flat_map(Self::homes)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// An action like this, also inside a macro.
    pub fn has(&self, wanted: &Action) -> bool {
        match self {
            Self::Chain(steps) => steps.iter().flat_map(|s| &s.action).any(|a| a.has(wanted)),
            _ => self == wanted,
        }
    }

    /// Asks for a second tap.
    pub fn needs_confirm(&self) -> bool {
        match self {
            Self::Sleep
            | Self::Shutdown
            | Self::Restart
            | Self::SignOut
            | Self::EmptyBin
            | Self::CloseGame => true,
            Self::Chain(steps) => steps
                .iter()
                .flat_map(|s| &s.action)
                .any(Self::needs_confirm),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActionError {
    #[error("{}", tr!("This button has no action"))]
    Empty,
    #[error("{}", tr!("Not available in Nexus yet"))]
    Unsupported,
    #[error("{}", tr!("Invalid address"))]
    BadUrl,
    #[error("{}", tr!("Folder not found"))]
    NoFolder,
    #[error("{}", tr!("Unknown key: {key}", key = .0))]
    BadKey(String),
    #[error("{}", tr!("No game is running"))]
    NoGame,
    #[error("{}", tr!("The command failed (code {code})", code = .0))]
    ExitCode(i32),
    /// Already written for the user.
    #[error("{0}")]
    Link(String),
    #[error("{}", tr!("Failed: {why}", why = .0))]
    Failed(String),
}

pub fn plan(button: &Button) -> Result<Action, ActionError> {
    let value = button.action_value.trim();
    let bare = value.trim_matches('"');
    let kind = button.action_type.as_str();
    if matches!(kind, "cycle_audio_device" | "toggle_default_audio") {
        return Ok(Action::NextOutput);
    }
    if matches!(kind, "sequence" | "action_chain") {
        return chain(
            button
                .extra
                .get("steps")
                .and_then(|s| s.as_array())
                .map_or(&[], Vec::as_slice),
        );
    }
    let millis = |key: &str, default: u64| {
        let found = button
            .extra
            .get(key)
            .and_then(|v| v.as_f64())
            .map(|v| v.clamp(0.0, 2000.0) as u64);
        Duration::from_millis(found.unwrap_or(default))
    };
    if matches!(
        kind,
        "toggle_mic_mute" | "mute_mic" | "set_mic_mute" | "mic_mute"
    ) {
        return Ok(match value.to_lowercase().as_str() {
            "mute" | "1" | "true" | "on" => Action::MuteMic(true),
            "unmute" | "0" | "false" | "off" => Action::MuteMic(false),
            _ => Action::ToggleMicMute,
        });
    }
    // A Home Assistant command may concern more than one item.
    if value.is_empty() && !(kind == "home_assistant" && button.text("service").is_some()) {
        return Err(ActionError::Empty);
    }
    match kind {
        // A Steam game chosen in the Studio.
        "exe"
            if bare
                .strip_prefix("steam://rungameid/")
                .is_some_and(|id| id.parse::<u64>().is_ok()) =>
        {
            Ok(Action::Open(bare.into()))
        }
        // An app of the store.
        "exe"
            if bare
                .strip_prefix("shell:AppsFolder\\")
                .is_some_and(|id| id.contains('!') && !id.contains(['\\', '/', '"', ' '])) =>
        {
            Ok(Action::Open(bare.into()))
        }
        "exe" if Path::new(bare).is_file() => Ok(Action::Open(bare.into())),
        "exe" | "cmd" => Ok(Action::Shell(value.into())),
        "powershell" => Ok(Action::PowerShell(value.into())),
        "url" | "open_url" => {
            let lower = bare.to_lowercase();
            if lower.starts_with("https://") || lower.starts_with("http://") {
                Ok(Action::Open(bare.into()))
            } else if !lower.contains(':') && !bare.contains(char::is_whitespace) {
                Ok(Action::Open(format!("https://{bare}")))
            } else {
                Err(ActionError::BadUrl)
            }
        }
        "open_folder" if Path::new(bare).is_dir() => Ok(Action::Open(bare.into())),
        "open_folder" => Err(ActionError::NoFolder),
        "wallpapers" if value == "next" => Ok(Action::NextWallpaper),
        "wallpapers" => Ok(Action::Wallpapers(value.into())),
        "scene" => Ok(Action::Scene(value.into())),
        "keys" => keyboard::combos(value).map(Action::Keys),
        "game_keys" | "stratagem" | "directinput" | "scancode_key" => Ok(Action::GameKeys {
            scans: keyboard::scans(value)?,
            hold: millis("gameHold", 40),
            pause: millis("gameDelay", 35),
        }),
        // The text is typed as it is, spaces included.
        "type_text" => Ok(Action::Text {
            text: button.action_value.clone(),
            pause: millis("typingDelay", 10),
        }),
        "change_page" => Ok(Action::Page(value.into())),
        "home_assistant" => Ok(Action::Home {
            entity: value.into(),
            service: button.text("service").map(str::to_owned),
            data: button.extra.get("data").filter(|d| d.is_object()).cloned(),
        }),
        "obs" => Ok(Action::Obs(value.into())),
        "spotify_play" => Ok(Action::SpotifyPlay(value.into())),
        "system" => match value {
            "task_manager" => Ok(Action::Open("taskmgr.exe".into())),
            "settings" => Ok(Action::Open("ms-settings:".into())),
            "file_explorer" | "explorer" => Ok(Action::Open("explorer.exe".into())),
            "lock" => Ok(Action::Lock),
            "toggle_master_mute" => Ok(Action::ToggleMasterMute),
            "toggle_mic_mute" => Ok(Action::ToggleMicMute),
            "spotify_like" => Ok(Action::SpotifyLike),
            "spotify_recent" => Ok(Action::SpotifyList),
            "screen_on" => Ok(Action::PhoneScreen(true)),
            "screen_off" => Ok(Action::PhoneScreen(false)),
            "close_game" => Ok(Action::CloseGame),
            "sleep" => Ok(Action::Sleep),
            "shutdown" => Ok(Action::Shutdown),
            "restart" => Ok(Action::Restart),
            "sign_out" => Ok(Action::SignOut),
            "empty_recycle_bin" => Ok(Action::EmptyBin),
            "monitor_off" => Ok(Action::MonitorOff),
            "keep_awake" => Ok(Action::KeepAwake),
            "screen_text" => Ok(Action::ScreenText),
            "screen_color" => Ok(Action::ScreenColor),
            "toggle_wifi" => Ok(Action::ToggleWifi),
            "toggle_bluetooth" => Ok(Action::ToggleBluetooth),
            "screenshot" => keyboard::combos("win+shift+s").map(Action::Keys),
            "show_desktop" => keyboard::combos("win+d").map(Action::Keys),
            "media_play_pause" => Ok(Action::MediaToggle),
            "media_next" => Ok(Action::MediaNext),
            "media_prev" => Ok(Action::MediaPrevious),
            _ => Err(ActionError::Unsupported),
        },
        _ => Err(ActionError::Unsupported),
    }
}

const STEPS_MAX: usize = 100;

fn chain(steps: &[serde_json::Value]) -> Result<Action, ActionError> {
    let steps: Vec<Step> = steps
        .iter()
        .take(STEPS_MAX)
        .filter_map(Button::step)
        .map(|b| {
            let wait = b
                .extra
                .get("delay")
                .or_else(|| b.extra.get("delay_ms"))
                .and_then(|v| v.as_f64());
            Step {
                action: match plan(&b) {
                    // A macro inside a macro might never end.
                    Ok(Action::Chain(_)) => Err(ActionError::Unsupported),
                    other => other,
                },
                wait: Duration::from_millis(wait.unwrap_or(50.0).clamp(0.0, 60_000.0) as u64),
            }
        })
        .collect();
    if steps.is_empty() {
        Err(ActionError::Empty)
    } else {
        Ok(Action::Chain(steps))
    }
}

/// Runs the action. Those on audio, music, games and pages are handled by whoever holds them. It
/// may take a few seconds: call it off the server's threads.
pub fn run(action: &Action) -> Result<(), ActionError> {
    match action {
        Action::Open(target) => open(target),
        Action::Shell(line) => shell(line),
        Action::PowerShell(script) => powershell(script),
        Action::Lock => lock(),
        Action::Keys(combos) => keyboard::press(combos),
        Action::GameKeys { scans, hold, pause } => keyboard::press_scans(scans, *hold, *pause),
        Action::Text { text, pause } => keyboard::write(text, *pause),
        Action::Sleep => sleep(),
        Action::Shutdown => power("/s"),
        Action::Restart => power("/r"),
        Action::SignOut => power("/l"),
        Action::EmptyBin => empty_bin(),
        Action::MonitorOff => monitor_off(),
        Action::ToggleWifi
        | Action::ToggleBluetooth
        | Action::ToggleMasterMute
        | Action::MuteMic(_)
        | Action::Page(_)
        | Action::CloseGame
        | Action::Home { .. }
        | Action::Obs(_)
        | Action::SpotifyLike
        | Action::SpotifyList
        | Action::SpotifyPlay(_)
        | Action::NextWallpaper
        | Action::Wallpapers(_)
        | Action::PhoneScreen(_)
        | Action::KeepAwake
        | Action::Scene(_)
        | Action::ScreenText
        | Action::ScreenColor
        | Action::Chain(_)
        | Action::ToggleMicMute
        | Action::NextOutput
        | Action::MediaToggle
        | Action::MediaNext
        | Action::MediaPrevious => Err(ActionError::Unsupported),
    }
}

fn failed(e: impl std::fmt::Display) -> ActionError {
    ActionError::Failed(e.to_string())
}

/// The folder a file starts from. A shortcut already has its own.
fn folder_of(target: &str) -> Option<&Path> {
    let file = Path::new(target);
    let link = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    file.parent()
        .filter(|_| !link && file.is_absolute() && file.is_file())
}

/// Whether a program of this PC opens the addresses that start like this.
pub fn opens(scheme: &str) -> bool {
    use windows::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW,
    };
    use windows::core::HSTRING;
    let mut size = 0;
    let scheme = HSTRING::from(scheme);
    // SAFETY: without a buffer it only writes the size.
    let _ = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_FRIENDLYAPPNAME,
            &scheme,
            None,
            None,
            &mut size,
        )
    };
    size > 1
}

fn open(target: &str) -> Result<(), ActionError> {
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    use windows::core::{HSTRING, w};
    // As from File Explorer: many programs look for their files in the folder they start from.
    let folder = folder_of(target).map(HSTRING::from).unwrap_or_default();
    let target = HSTRING::from(target);
    // SAFETY: the strings live for the whole call and end with a zero.
    let code = unsafe { ShellExecuteW(None, w!("open"), &target, None, &folder, SW_SHOWNORMAL) };
    // By ShellExecute's contract, above 32 it succeeded.
    if code.0 as usize > 32 {
        Ok(())
    } else {
        Err(failed(tr!("code {code}", code = code.0 as usize)))
    }
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn shell(line: &str) -> Result<(), ActionError> {
    use std::os::windows::process::CommandExt;
    // `/S /C "..."` passes the line as it is, quotes included.
    std::process::Command::new("cmd")
        .raw_arg(format!("/D /S /C \"{line}\""))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(failed)
        .and_then(watch)
}

/// An error usually comes right away; what stays open isn't waited for any longer.
fn watch(mut child: std::process::Child) -> Result<(), ActionError> {
    for _ in 0..30 {
        match child.try_wait().map_err(failed)? {
            Some(status) if status.success() => return Ok(()),
            // 9009: cmd doesn't know the command.
            Some(status) if status.code() == Some(9009) => {
                return Err(failed(tr!("program not found")));
            }
            Some(status) => return Err(ActionError::ExitCode(status.code().unwrap_or(-1))),
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Ok(())
}

fn powershell(script: &str) -> Result<(), ActionError> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(failed)
        .and_then(watch)
}

fn power(option: &str) -> Result<(), ActionError> {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new("shutdown");
    command.arg(option).creation_flags(CREATE_NO_WINDOW);
    if option != "/l" {
        command.args(["/t", "0"]);
    }
    command.spawn().map_err(failed).and_then(watch)
}

fn sleep() -> Result<(), ActionError> {
    // SAFETY: no pointers.
    let done = unsafe { windows::Win32::System::Power::SetSuspendState(0, 0, 0) };
    if done != 0 {
        Ok(())
    } else {
        Err(failed(tr!("Windows won't go to sleep")))
    }
}

fn empty_bin() -> Result<(), ActionError> {
    use windows::Win32::UI::Shell::*;
    let quiet = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    // SAFETY: no window and no path: every recycle bin.
    unsafe { SHEmptyRecycleBinW(None, None, quiet) }.map_err(failed)
}

fn monitor_off() -> Result<(), ActionError> {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let off = (WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
    // SAFETY: the message carries no pointers. `Post`: a hung window doesn't stop Nexus.
    unsafe { PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, off.0, off.1) }.map_err(failed)
}

fn lock() -> Result<(), ActionError> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn LockWorkStation() -> i32;
    }
    // SAFETY: no arguments.
    if unsafe { LockWorkStation() } != 0 {
        Ok(())
    } else {
        Err(failed(tr!("lock refused")))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn button(kind: &str, value: &str) -> Button {
        nexus_config::Button {
            action_type: kind.into(),
            action_value: value.into(),
            name: String::new(),
            icon: String::new(),
            element_type: "button".into(),
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            extra: Default::default(),
        }
    }

    #[test]
    fn an_existing_file_opens_the_rest_goes_to_the_shell() {
        let exe = std::env::current_exe().unwrap().display().to_string();
        assert_eq!(
            plan(&button("exe", &format!("\"{exe}\""))),
            Ok(Action::Open(exe))
        );
        assert_eq!(
            plan(&button("exe", "start spotify")),
            Ok(Action::Shell("start spotify".into()))
        );
    }

    #[test]
    fn a_web_address_cannot_launch_programs() {
        assert_eq!(
            plan(&button("url", "example.com")),
            Ok(Action::Open("https://example.com".into()))
        );
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "C:\\x.exe",
            "ms-settings:",
        ] {
            assert_eq!(plan(&button("url", bad)), Err(ActionError::BadUrl), "{bad}");
        }
    }

    #[test]
    fn shutdown_asks_for_confirmation_even_inside_a_macro() {
        for power in [
            "shutdown",
            "restart",
            "sleep",
            "sign_out",
            "empty_recycle_bin",
            "close_game",
        ] {
            assert!(
                plan(&button("system", power)).unwrap().needs_confirm(),
                "{power}"
            );
        }
        assert!(!plan(&button("system", "lock")).unwrap().needs_confirm());
        let mut chain = button("sequence", "");
        let steps = serde_json::json!([
            {"type": "keys", "value": "ctrl+s", "delay": 500},
            {"type": "keys", "value": "boh"},
            {"type": "system", "value": "shutdown"}
        ]);
        chain.extra.insert("steps".into(), steps);
        let action = plan(&chain).unwrap();
        assert!(action.needs_confirm());
        let Action::Chain(steps) = action else {
            panic!()
        };
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].wait, Duration::from_millis(500));
        assert_eq!(steps[1].action, Err(ActionError::BadKey("boh".into())));
    }

    #[test]
    fn a_wrong_command_is_reported() {
        assert_eq!(run(&Action::Shell("exit 0".into())), Ok(()));
        assert_eq!(
            run(&Action::Shell("exit 3".into())),
            Err(ActionError::ExitCode(3))
        );
    }

    #[test]
    fn empty_and_not_done_yet_are_different() {
        assert_eq!(plan(&button("exe", " ")), Err(ActionError::Empty));
        assert_eq!(
            plan(&button("system", "night_light")),
            Err(ActionError::Unsupported)
        );
    }
}
