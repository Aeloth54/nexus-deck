//! The notifications of Windows. A program without a package isn't told when one arrives, so the
//! list is read again every few seconds.

use serde::Serialize;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus as Access,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    /// The app, to open it.
    pub path: String,
    pub title: String,
    pub text: String,
    /// Milliseconds since 1970.
    pub when: i64,
}

/// Which reading is the current one: 0 when nobody wants them.
static TURN: AtomicU32 = AtomicU32::new(0);
static STARTS: AtomicU32 = AtomicU32::new(0);

/// `changed` receives the notifications, the newest first; nothing if Windows doesn't allow it.
pub fn start(changed: impl Fn(Option<Vec<Notice>>) + Send + 'static) {
    if TURN.load(Ordering::Relaxed) != 0 {
        return;
    }
    let turn = STARTS.fetch_add(1, Ordering::Relaxed) + 1;
    TURN.store(turn, Ordering::Relaxed);
    std::thread::spawn(move || {
        // SAFETY: no pointers; the thread is ours.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut sent = None;
        while TURN.load(Ordering::Relaxed) == turn {
            let now = match list() {
                Ok(list) => list,
                Err(e) => {
                    tracing::info!("notifications: {e}");
                    None
                }
            };
            if sent.as_ref() != Some(&now) {
                sent = Some(now.clone());
                changed(now);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

pub fn stop() {
    TURN.store(0, Ordering::Relaxed);
}

fn list() -> windows::core::Result<Option<Vec<Notice>>> {
    let listener = UserNotificationListener::Current()?;
    let mut access = listener.GetAccessStatus()?;
    if access == Access::Unspecified {
        access = listener.RequestAccessAsync()?.join()?;
    }
    if access != Access::Allowed {
        return Ok(None);
    }
    let all = listener.GetNotificationsAsync(NotificationKinds::Toast)?;
    let mut found: Vec<Notice> = all
        .join()?
        .into_iter()
        .filter_map(|n| read(&n).ok())
        .collect();
    {
        let mut gone = GONE.lock().unwrap_or_else(PoisonError::into_inner);
        gone.retain(|id| found.iter().any(|n| n.id == *id));
        found.retain(|n| !gone.contains(&n.id));
    }
    found.sort_by_key(|n| -n.when);
    found.truncate(50);
    Ok(Some(found))
}

fn read(notice: &UserNotification) -> windows::core::Result<Notice> {
    let kind = KnownNotificationBindings::ToastGeneric()?;
    let lines = notice.Notification()?.Visual()?.GetBinding(&kind)?;
    let lines = lines.GetTextElements()?.into_iter();
    let mut lines = lines.filter_map(|l| Some(l.Text().ok()?.to_string_lossy()));
    let title = lines.next().unwrap_or_default();
    let app = notice.AppInfo();
    let name = |app: &windows::ApplicationModel::AppInfo| app.DisplayInfo()?.DisplayName();
    Ok(Notice {
        id: notice.Id()?,
        app: app
            .as_ref()
            .ok()
            .and_then(|a| name(a).ok())
            .map(|n| n.to_string_lossy())
            .unwrap_or_default(),
        path: app
            .and_then(|a| a.AppUserModelId())
            .map(|id| format!("{}{}", crate::tasks::STORE, id.to_string_lossy()))
            .unwrap_or_default(),
        title,
        text: lines.collect::<Vec<_>>().join("\n"),
        // From tenths of a microsecond since 1601.
        when: notice.CreationTime()?.universal_time / 10_000 - 11_644_473_600_000,
    })
}

/// Those already removed here: Windows may still list them for a moment.
static GONE: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

/// Removes them also from Windows.
pub fn dismiss(ids: &[u32]) {
    let gone = || GONE.lock().unwrap_or_else(PoisonError::into_inner);
    gone().extend(ids);
    let listener = match UserNotificationListener::Current() {
        Ok(listener) => listener,
        Err(e) => return tracing::warn!("notifications not removed: {e}"),
    };
    for id in ids {
        // It may be gone already.
        if let Err(e) = listener.RemoveNotification(*id) {
            tracing::info!("notification not removed: {e}");
        }
    }
}
