//! How long each app was used, day by day. Off until it's asked for; it stays in a file of this PC
//! and has no titles nor addresses, only which program was in front.

use crate::App;
use crate::api::{Answer, Shared, blocking, oops};
use axum::Json;
use axum::extract::{Query, State};
use nexus_apps::front;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::{Instant, sleep};

const LOOK: Duration = Duration::from_secs(5);
/// Without touching anything for this long, nobody is there.
const AWAY: Duration = Duration::from_secs(3 * 60);
const WRITE: Duration = Duration::from_secs(60);
const DAYS_MOST: usize = 400;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    /// Day → executable → seconds.
    days: BTreeMap<String, BTreeMap<String, u32>>,
    apps: BTreeMap<String, Known>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Known {
    name: String,
    path: PathBuf,
}

/// For the deck.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct Today {
    minutes: u32,
    /// The most used: name and minutes.
    top: Vec<(String, u32)>,
}

pub(crate) struct Hours {
    path: PathBuf,
    book: Mutex<Book>,
    today: watch::Sender<Option<Today>>,
}

impl Hours {
    pub fn open(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).ok();
        let book = text.and_then(|t| {
            serde_json::from_str(&t)
                .inspect_err(|e| {
                    tracing::warn!("the time at the PC can't be read: {e}");
                    // Kept for whoever wants to look at it.
                    let _ = std::fs::copy(&path, path.with_extension("damaged"));
                })
                .ok()
        });
        Self {
            path,
            book: Mutex::new(book.unwrap_or_default()),
            today: watch::Sender::new(None),
        }
    }

    pub fn today(&self) -> watch::Receiver<Option<Today>> {
        self.today.subscribe()
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) {
        let text = serde_json::to_string(&*self.book()).unwrap_or_default();
        if let Err(e) = nexus_config::store::write(&self.path, &text) {
            tracing::warn!("the time at the PC was not written: {e}");
        }
    }

    fn show(&self, day: Option<&str>) {
        let new = day.map(|day| self.book().today(day));
        self.today.send_if_modified(|old| {
            let different = *old != new;
            if different {
                *old = new;
            }
            different
        });
    }
}

impl Book {
    fn add(&mut self, day: &str, exe: &str, seconds: u32) {
        let app = self.days.entry(day.into()).or_default();
        *app.entry(exe.into()).or_default() += seconds;
        while self.days.len() > DAYS_MOST {
            self.days.pop_first();
        }
    }

    fn forget(&mut self, gone: &Gone) {
        match (&gone.exe, &gone.day) {
            (None, None) => *self = Self::default(),
            (None, Some(day)) => drop(self.days.remove(day)),
            (Some(exe), day) => {
                let on = |d: &String| day.as_ref().is_none_or(|day| day == d);
                for (_, apps) in self.days.iter_mut().filter(|(d, _)| on(d)) {
                    apps.remove(exe);
                }
                self.days.retain(|_, apps| !apps.is_empty());
                if day.is_none() {
                    self.apps.remove(exe);
                }
            }
        }
    }

    fn today(&self, day: &str) -> Today {
        let empty = BTreeMap::new();
        let apps = self.days.get(day).unwrap_or(&empty);
        let mut top: Vec<_> = apps.iter().filter(|(_, s)| **s >= 60).collect();
        top.sort_by_key(|(_, s)| std::cmp::Reverse(**s));
        let name = |exe: &String| match self.apps.get(exe) {
            Some(known) => known.name.clone(),
            None => exe.clone(),
        };
        Today {
            minutes: apps.values().sum::<u32>() / 60,
            top: top
                .into_iter()
                .take(5)
                .map(|(exe, s)| (name(exe), s / 60))
                .collect(),
        }
    }
}

/// Never ends. It does nothing until it's turned on.
pub(crate) async fn follow(app: Arc<App>) {
    let mut settings = app.desk.settings();
    let hours = &app.hours;
    let (mut last, mut written) = (None::<Instant>, Instant::now());
    let mut dirty = false;
    loop {
        let (on, awake) = {
            let now = settings.borrow_and_update();
            (now.hours, now.awake.is_some())
        };
        if !on || app.desk.apps.is_fake() {
            if std::mem::take(&mut dirty) {
                hours.write();
            }
            last = None;
            hours.show(None);
            if settings.changed().await.is_err() {
                return;
            }
            continue;
        }
        let day = front::today();
        // While Nexus itself keeps the screen on, that says nothing.
        let there = front::idle() < AWAY || (!awake && front::screen_held());
        let seen = if there { front::front() } else { None };
        // After a sleep of the PC the pause doesn't count.
        let passed = last
            .replace(Instant::now())
            .map_or(Duration::ZERO, |t| t.elapsed())
            .min(LOOK * 2);
        if let Some((exe, path)) = seen {
            let known = hours.book().apps.get(&exe).is_some_and(|k| k.path == path);
            if !known {
                let games = app.desk.apps.subscribe().borrow().games.clone();
                let game = games.iter().find(|g| g.exe == exe).map(|g| g.title.clone());
                let place = path.to_string_lossy().into_owned();
                let said = blocking(move || nexus_bar::described(&place)).await;
                let name = game
                    .or(said.ok().flatten())
                    .unwrap_or_else(|| exe.trim_end_matches(".exe").to_owned());
                hours.book().apps.insert(exe.clone(), Known { name, path });
            }
            hours
                .book()
                .add(&day, &exe, passed.as_secs_f32().round() as u32);
            dirty = true;
        }
        hours.show(Some(&day));
        if dirty && written.elapsed() >= WRITE {
            hours.write();
            written = Instant::now();
            dirty = false;
        }
        tokio::select! {
            () = sleep(LOOK) => {}
            done = settings.changed() => if done.is_err() { return },
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Between {
    from: String,
    to: String,
}

pub(crate) async fn look(State(app): Shared, Query(b): Query<Between>) -> Answer {
    let on = app.desk.settings().borrow().hours;
    let book = app.hours.book();
    let days: BTreeMap<_, _> = book
        .days
        .iter()
        .filter(|(day, _)| (b.from.as_str()..=b.to.as_str()).contains(&day.as_str()))
        .collect();
    let names: BTreeMap<_, _> = book.apps.iter().map(|(exe, k)| (exe, &k.name)).collect();
    let first = book.days.keys().next();
    Ok(Json(
        json!({ "on": on, "days": days, "names": names, "first": first }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct On {
    on: bool,
}

pub(crate) async fn set(State(app): Shared, Json(On { on }): Json<On>) -> Answer {
    app.desk.set_hours(on)?;
    Ok(Json(json!({})))
}

/// Without either, everything.
#[derive(Deserialize)]
pub(crate) struct Gone {
    exe: Option<String>,
    day: Option<String>,
}

pub(crate) async fn clear(State(app): Shared, Query(gone): Query<Gone>) -> Answer {
    app.hours.book().forget(&gone);
    app.hours.write();
    let day = front::today();
    let on = app.desk.settings().borrow().hours;
    app.hours.show(on.then_some(day.as_str()));
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub(crate) struct Whose {
    exe: String,
}

pub(crate) async fn icon(State(app): Shared, Query(Whose { exe }): Query<Whose>) -> Answer {
    let path = app.hours.book().apps.get(&exe).map(|k| k.path.clone());
    let path = path.ok_or_else(|| oops("Unknown app"))?;
    blocking(move || {
        Ok(Json(
            json!({ "icon": nexus_bar::icon(&path.to_string_lossy()) }),
        ))
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_add_up_and_old_ones_go() {
        let mut book = Book::default();
        for i in 0..DAYS_MOST + 5 {
            book.add(&format!("{:04}-01-01", 1000 + i), "a.exe", 1);
        }
        assert_eq!(book.days.len(), DAYS_MOST);
        assert!(!book.days.contains_key("1000-01-01"));
        let day = "2026-12-28";
        for _ in 0..30 {
            book.add(day, "a.exe", 5);
        }
        book.add(day, "b.exe", 3600);
        book.add(day, "c.exe", 10);
        let name = "App B".to_owned();
        let path = PathBuf::new();
        book.apps.insert("b.exe".into(), Known { name, path });
        let today = book.today(day);
        assert_eq!(today.minutes, 62);
        assert_eq!(today.top, [("App B".to_owned(), 60), ("a.exe".into(), 2)]);
        let gone = |exe: Option<&str>, day: Option<&str>| Gone {
            exe: exe.map(Into::into),
            day: day.map(Into::into),
        };
        book.forget(&gone(Some("b.exe"), None));
        assert_eq!(book.today(day).minutes, 2);
        assert!(!book.apps.contains_key("b.exe") && book.days.len() > 1);
        book.forget(&gone(None, Some(day)));
        assert!(!book.days.contains_key(day));
    }
}
