//! The scenes that start by themselves: at a time, or when the PC is turned on.

use crate::App;
use nexus_apps::front;
use nexus_config::Scene;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

/// Nexus is among the first things Windows opens: before this the desktop isn't ready.
const DESKTOP: Duration = Duration::from_secs(20);
/// Opened later than this, Nexus was started by hand or after an update.
const TURNED_ON: Duration = Duration::from_secs(180);

fn due(scene: &Scene, time: &str, day: u8) -> bool {
    scene.at.as_deref() == Some(time) && (scene.days.is_empty() || scene.days.contains(&day))
}

/// Never ends. It does nothing while no scene has a time.
pub(crate) async fn follow(app: Arc<App>) {
    if app.desk.apps.is_fake() {
        return;
    }
    let mut settings = app.desk.settings();
    let first = |all: &[Scene]| all.iter().find(|s| s.boot).map(|s| s.id.clone());
    let boot = first(&settings.borrow().scenes);
    if let Some(id) = boot
        && front::signed_in().is_some_and(|ago| ago < TURNED_ON)
    {
        sleep(DESKTOP).await;
        start(&app, &id).await;
    }
    let mut last = front::clock().0;
    loop {
        let timed = settings
            .borrow_and_update()
            .scenes
            .iter()
            .any(|s| s.at.is_some());
        if !timed {
            if settings.changed().await.is_err() {
                return;
            }
            // Its own minute doesn't count: it was being written.
            last = front::clock().0;
            continue;
        }
        tokio::select! {
            // After a sleep of the PC it looks at the time of then: what was missed stays missed.
            () = sleep(Duration::from_secs(15)) => {}
            done = settings.changed() => if done.is_err() { return },
        }
        let (time, day) = front::clock();
        if time == last {
            continue;
        }
        let found = {
            let now = settings.borrow();
            let mut all = now.scenes.iter();
            all.find(|s| due(s, &time, day)).map(|s| s.id.clone())
        };
        last = time;
        if let Some(id) = found {
            start(&app, &id).await;
        }
    }
}

async fn start(app: &App, id: &str) {
    if let Err(e) = app.desk.start_scene(id, None).await {
        tracing::warn!("a scene didn't start by itself: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_at_its_time_and_on_its_days() {
        let mut scene = Scene::default();
        assert!(!due(&scene, "20:30", 0));
        scene.at = Some("20:30".into());
        assert!(due(&scene, "20:30", 6) && !due(&scene, "20:31", 6));
        scene.days = [0, 1].into();
        assert!(due(&scene, "20:30", 1) && !due(&scene, "20:30", 6));
    }
}
