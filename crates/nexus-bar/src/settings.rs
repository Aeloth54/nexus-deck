//! Everything that can be set in Windows, for the search: the pages of its settings with what is
//! inside, and the control panel. Reading it takes about a second and some memory: it's done by a
//! program of its own, that ends right away.

use crate::tasks::text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::process::{Command, Stdio};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SHLoadIndirectString,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::HSTRING;

/// The argument that makes this program read them.
pub const ARGUMENT: &str = "windows-settings";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Setting {
    pub name: String,
    /// What to open.
    pub path: String,
}

/// It blocks, for about a second.
pub fn all() -> Vec<Setting> {
    let read = || {
        let me = std::env::current_exe().ok()?;
        let mut command = Command::new(me);
        let command = command.arg(ARGUMENT).stdin(Stdio::null());
        serde_json::from_slice(&command.output().ok()?.stdout).ok()
    };
    read().unwrap_or_default()
}

/// Whether it's a task of the control panel: Windows finds them only by looking in their folder.
pub(crate) fn is_task(path: &str) -> bool {
    path.starts_with("shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}")
}

/// Opens a task of the control panel. What does it is loaded in a program of its own.
pub(crate) fn open(path: &str) -> bool {
    let start = || {
        let me = std::env::current_exe().ok()?;
        let child = Command::new(me).args([ARGUMENT, path]).spawn().ok()?;
        // SAFETY: a number. What it opens can come to the front.
        let _ = unsafe { AllowSetForegroundWindow(child.id()) };
        Some(child)
    };
    let child = start();
    child.is_some_and(|mut c| c.wait().is_ok_and(|end| end.success()))
}

/// The program that reads them, or that opens the one it's given.
pub fn run(args: &[String]) {
    // SAFETY: nothing else uses this thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if let Some(path) = args.first() {
        let one = tasks().into_iter().find(|(_, s)| s.path == *path);
        if !one.is_some_and(|(item, _)| crate::shell::start(&item)) {
            std::process::exit(1);
        }
        return;
    }
    let panel = tasks().into_iter().map(|(_, s)| s);
    let all: BTreeSet<Setting> = pages().into_iter().chain(panel).collect();
    if let Ok(text) = serde_json::to_string(&all) {
        println!("{text}");
    }
}

/// A text of Windows: `@{…}` and `@file,-1` are places where the real one is.
pub(crate) fn said(name: &str) -> String {
    let mut room = [0u16; 512];
    if !name.starts_with('@') {
        return name.to_owned();
    }
    // SAFETY: the room says how long it is.
    let done = unsafe { SHLoadIndirectString(&HSTRING::from(name), &mut room, None) };
    let long = room.iter().position(|c| *c == 0).unwrap_or(0);
    done.map(|()| String::from_utf16_lossy(&room[..long]))
        .unwrap_or_default()
}

/// The tasks of the control panel, each with its name and where it is.
fn tasks() -> Vec<(IShellItem, Setting)> {
    let mut found = Vec::new();
    // SAFETY: the pointers live for the whole call; what Windows returns frees itself.
    unsafe {
        let place = HSTRING::from("shell:::{ED7BA470-8E54-465E-825C-99712043E01C}");
        let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&place, None) else {
            return found;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return found;
        };
        loop {
            let mut one = [None];
            let _ = items.Next(&mut one, None);
            let [Some(item)] = one else { return found };
            let get = |how| item.GetDisplayName(how).ok().and_then(|t| text(t));
            if let (Some(name), Some(path)) =
                (get(SIGDN_NORMALDISPLAY), get(SIGDN_DESKTOPABSOLUTEPARSING))
            {
                let path = format!("shell:{path}");
                found.push((item, Setting { name, path }));
            }
        }
    }
}

/// The list that the settings of Windows search in. If one day it's elsewhere there are fewer results.
fn pages() -> Vec<Setting> {
    let home = std::env::var("WINDIR").unwrap_or_default();
    let folder = format!("{home}\\ImmersiveControlPanel\\Settings");
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    // More than one: they differ little.
    let first = files
        .filter(|f| {
            let name = f.file_name();
            name.to_string_lossy().starts_with("AllSystemSettings")
        })
        .max_by_key(|f| f.metadata().map(|m| m.len()).unwrap_or(0));
    let text = first.and_then(|f| std::fs::read_to_string(f.path()).ok());
    text.map(|t| listed(&t, said)).unwrap_or_default()
}

fn listed(text: &str, said: impl Fn(&str) -> String) -> Vec<Setting> {
    let parts = text.split("<SearchableContent").skip(1);
    let one = |part: &str| {
        let page = part.split("<Path>").skip(1).find_map(|path| {
            let path = path.split("</Path>").next()?;
            // From the outside in: the last page is the one to open.
            let mut pages = path.rsplit("<Node Type=\"Page\">");
            let page = pages.find_map(|p| p.split_once("</Node>"))?.0;
            place(page.strip_prefix("SettingsPage")?)
        })?;
        let name = part.split_once("<Description>")?.1.split_once('<')?.0;
        let name = said(&name.replace("&amp;", "&"));
        (!name.is_empty()).then(|| Setting {
            name,
            path: format!("ms-settings:{page}"),
        })
    };
    let all: BTreeSet<Setting> = parts.filter_map(one).collect();
    all.into_iter().collect()
}

/// The address of a page.
fn place(page: &str) -> Option<&'static str> {
    Some(match page {
        "PowerAndBattery" => "powersleep",
        "DevicesTouchpad" => "devices-touchpad",
        "AdvancedSystemSettings" => "developers",
        "EaseOfAccessNarratorNS" | "EaseOfAccessNarrator" => "easeofaccess-narrator",
        "DevicesPen" => "pen",
        "Start" | "Start2" => "personalization-start",
        "PCSystemDisplay" | "PCSystemDisplayRemote" => "display",
        "Taskbar" => "taskbar",
        "StorageSenseStorageOverview" => "storagesense",
        "TimeRegionLanguage" | "TimeRegionKeyboard" => "regionlanguage",
        "SignInOptions" | "PasskeysManagement" => "signinoptions",
        "TimeRegionDateTime" => "dateandtime",
        "EaseOfAccessMagnifier" => "easeofaccess-magnifier",
        "EaseOfAccessKeyboard" => "easeofaccess-keyboard",
        "PrivacyHumanPresence" => "presence",
        "About" => "about",
        "EaseOfAccessMousePointer" => "easeofaccess-mousepointer",
        "EaseOfAccessTextCursor" => "easeofaccess-cursor",
        "AppsNotifications" => "notifications",
        "MultiTasking" => "multitasking",
        "PCSystemDeviceSettings" | "DevicesMouse" => "mousetouchpad",
        "LockScreen" | "LockScreenOld" => "lockscreen",
        "TimeRegionSpelling" | "PersonalizationTextInput" | "DevicesKeyboard" => "typing",
        "RestoreMusUpdate" => "windowsupdate",
        "RestoreRestore" => "recovery",
        "RestoreOneBackup" => "backup",
        "EaseOfAccessMouse" => "easeofaccess-mouse",
        "PrivacyGeneral" => "privacy",
        "RationalizedSearchSettings" | "SearchPermissionsAndHistory" => "search-permissions",
        "SearchIndex" => "cortana-windowssearch",
        "DevicesTouch" => "devices-touch",
        "Colors" | "Colors2" => "colors",
        "PrivacyPersonalization" => "privacy-speechtyping",
        "Audio" => "sound",
        "Speech" => "speech",
        "NetworkManageAdapterOptions" => "network-advancedsettings",
        "PrivacyWebcam" => "privacy-webcam",
        "WorkAccess" | "NetworkWorkplace" => "workplace",
        "PrivacyLocation" => "privacy-location",
        "PrivacyMicrophone" => "privacy-microphone",
        "AppsDefaults" => "defaultapps",
        "GameDVR" => "gaming-gamedvr",
        "GameMode" => "gaming-gamemode",
        "GameBar" => "gaming-gamebar",
        "PrivacyBroadFileSystemAccess" => "privacy-broadfilesystemaccess",
        "PrivacyDownloadsFolder" => "privacy-downloadsfolder",
        "PrivacyDocuments" => "privacy-documents",
        "PrivacyPictures" => "privacy-pictures",
        "PrivacyVideos" => "privacy-videos",
        "PrivacyMusicLibrary" => "privacy-musiclibrary",
        "PrivacyNotifications" => "privacy-notifications",
        "PrivacyRadios" => "privacy-radios",
        "PrivacySIUFSettings" => "privacy-feedback",
        "PrivacyContacts" => "privacy-contacts",
        "PrivacyCalendar" => "privacy-calendar",
        "PrivacyPhoneCall" => "privacy-phonecalls",
        "PrivacyCallHistory" => "privacy-callhistory",
        "PrivacyEmail" => "privacy-email",
        "PrivacyTasks" => "privacy-tasks",
        "PrivacyMessaging" => "privacy-messaging",
        "PrivacyAccountInfo" => "privacy-accountinfo",
        "PrivacyAppDiagnostics" | "PrivacyAppDiagnostics2" => "privacy-appdiagnostics",
        "PrivacyActivityHistory" => "privacy-activityhistory",
        "PrivacySpeech" => "privacy-speech",
        "PrivacyBackgroundApps" => "privacy-backgroundapps",
        "AccountsSync" => "sync",
        "AccountsUsers" | "OtherUsers" => "otherusers",
        "YourFamilyGroup" => "family-group",
        "AccountsPicture" => "yourinfo",
        "AccountsEmailApp" => "emailandaccounts",
        "DevicesPrinters" => "printers",
        "Usb" => "usb",
        "NetworkProxy" => "network-proxy",
        "NetworkAirplaneMode" => "network-airplanemode",
        "NetworkWiFi" => "network-wifi",
        "NetworkVPN" => "network-vpn",
        "NetworkEthernet" => "network-ethernet",
        "NetworkDialup" => "network-dialup",
        "NetworkMobileHotspot" => "network-mobilehotspot",
        "NetworkMobileBroadband" => "network-cellular",
        "EaseOfAccessVisualEffects" => "easeofaccess-visualeffects",
        "EaseOfAccessClosedCaptioning" => "easeofaccess-closedcaptioning",
        "EaseOfAccessAudio" | "EaseOfAccessHearingAids" => "easeofaccess-audio",
        "EaseOfAccessColorFilter" => "easeofaccess-colorfilter",
        "EaseOfAccessTextSize" | "EaseOfAccessReadingAssist" => "easeofaccess-display",
        "EaseOfAccessHighContrast" => "easeofaccess-highcontrast",
        "EaseOfAccessSpeechRecognition" => "easeofaccess-speechrecognition",
        "EaseOfAccessEyeGaze" => "easeofaccess-eyecontrol",
        "Maps" => "maps",
        "Activate" => "activation",
        "Video" => "videoplayback",
        "Background" | "Background2" => "personalization-background",
        "Clipboard" => "clipboard",
        "Troubleshoot" => "troubleshoot",
        "PCSystemAutoPlay" => "autoplay",
        "DevicesCameras" => "camera",
        "Devices" | "PCSystemDevices" => "connecteddevices",
        "PCSystemBluetooth" => "bluetooth",
        "DevicesMobileDevices" => "mobile-devices",
        "AdvancedApps" | "InstalledApps" | "AppUpdates" => "appsfeatures",
        "AppsForWebsites" => "appsforwebsites",
        "OptionalFeatures" | "SystemComponents" => "optionalfeatures",
        "FindMyDevice" => "findmydevice",
        "Fonts" => "fonts",
        "SharedExperiences" | "SharedExperiences2" => "crossdevice",
        "SecurityDeviceProtection"
        | "SecurityVirusThreat"
        | "WindowsDefender"
        | "AppBrowserProtection" => "windowsdefender",
        "RemoteDesktop" => "remotedesktop",
        "DeviceEncryption" | "DeviceEncryption2" => "deviceencryption",
        "Flights" => "windowsinsider",
        "Focus" => "quiethours",
        "Startup" => "startupapps",
        "Themes" => "themes",
        "Personalization60813048" => "personalization",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_in_the_list_of_windows() {
        let one = |page: &str, name: &str| {
            format!(
                "<SearchableContent A=\"b\"><Path><Node Type=\"Page\">SettingsPageDevices</Node><Node Type=\"Page\">{page}</Node><Node Type=\"Group\">x</Node></Path><Description>{name}</Description></SearchableContent>"
            )
        };
        let text = [
            one("SettingsPageUsb", "@one"),
            one("SettingsPageUsb", "@one"),
            one("SettingsPageNew", "@two"),
            one("SettingsPageAudio", "@none"),
        ]
        .concat();
        let found = listed(&text, |n| match n {
            "@none" => String::new(),
            n => n[1..].to_owned(),
        });
        let usb = Setting {
            name: "one".into(),
            path: "ms-settings:usb".into(),
        };
        assert_eq!(found, [usb]);
        assert_eq!(said("as it is"), "as it is");
    }
}
