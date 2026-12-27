//! Calendars: those of Home Assistant, and the private links of Google, Outlook, Apple and others.
//! They are only read. A link is like a password: it stays with the secrets and never goes out to
//! the pages.

use crate::{Link, LinkError, Secret, Shared, fail, home, ics, network};
use nexus_text::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::{
    SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime,
};

const EVERY: Duration = Duration::from_secs(10 * 60);
const RETRY: Duration = Duration::from_secs(2 * 60);
/// Years of appointments take their time to arrive.
const PATIENCE: Duration = Duration::from_secs(45);
const FILE_MAX: usize = 30 * 1024 * 1024;
const DAY: i64 = 86_400;
/// How many days can be seen, back and ahead.
const BACK: i64 = 62;
const AHEAD: i64 = 400;
/// More than anybody has: it's what every page keeps in memory.
const EVENTS_MAX: usize = 3000;
const CALENDARS_MAX: usize = 20;

/// A connected calendar, as it's kept among the secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Calendar {
    id: String,
    name: String,
    color: String,
    from: Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    /// An entity.
    Home(String),
    Link(String),
}

/// The same for the Studio, without the link.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Connected {
    pub id: String,
    pub name: String,
    pub color: String,
    /// The entity of Home Assistant.
    pub home: Option<String>,
    /// Only the site of the link.
    pub site: Option<String>,
    #[serde(skip)]
    pub link: Link,
}

/// What the Studio writes: with an `id` it's one already there, and only its name and color change.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub id: Option<String>,
    pub name: String,
    pub color: String,
    pub home: Option<String>,
    pub link: Option<String>,
}

/// An appointment. Times are in milliseconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Event {
    pub start: i64,
    pub end: i64,
    /// All day long.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub day: bool,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub place: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    pub calendar: String,
    pub color: String,
}

fn saved(shared: &Shared) -> Vec<Calendar> {
    let text = shared.secrets.get(Secret::Calendars).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn list(shared: &Shared) -> Vec<Connected> {
    let state = shared.state.borrow();
    let view = |c: Calendar| Connected {
        link: state.calendars.get(&c.id).cloned().unwrap_or_default(),
        site: match &c.from {
            Source::Link(url) => reqwest::Url::parse(url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned)),
            Source::Home(_) => None,
        },
        home: match c.from {
            Source::Home(entity) => Some(entity),
            Source::Link(_) => None,
        },
        id: c.id,
        name: c.name,
        color: c.color,
    };
    saved(shared).into_iter().map(view).collect()
}

/// Replaces the list. Whatever is wrong, nothing changes.
pub fn save(shared: &Shared, wanted: Vec<Wanted>) -> Result<(), LinkError> {
    let old = saved(shared);
    if wanted.len() > CALENDARS_MAX {
        return fail(tr!("Too many calendars"));
    }
    let mut new: Vec<Calendar> = Vec::new();
    for one in wanted {
        let known = one
            .id
            .and_then(|id| old.iter().find(|c| c.id == id).cloned());
        let from = match (known.as_ref(), one.home, one.link) {
            (Some(known), _, _) => known.from.clone(),
            (_, Some(entity), _) if home::is_calendar(&entity) => Source::Home(entity),
            (_, _, Some(link)) => Source::Link(address(&link)?),
            _ => return fail(tr!("Invalid value")),
        };
        if new.iter().any(|c| c.from == from) {
            return fail(tr!("This calendar is already connected"));
        }
        let name: String = one.name.trim().chars().take(60).collect();
        let color = one.color.strip_prefix('#').unwrap_or_default();
        if color.len() != 6 || !color.chars().all(|c| c.is_ascii_hexdigit()) {
            return fail(tr!("Invalid value"));
        }
        new.push(Calendar {
            id: known.map_or_else(new_id, |k| Ok(k.id))?,
            name: match name.is_empty() {
                true => tr!("Calendar").into(),
                false => name,
            },
            color: format!("#{color}"),
            from,
        });
    }
    let text = match new.is_empty() {
        true => String::new(),
        false => serde_json::to_string(&new).map_err(|e| LinkError(e.to_string()))?,
    };
    shared.secrets.set(Secret::Calendars, &text)?;
    shared.changed.send_modify(|n| *n += 1);
    Ok(())
}

fn new_id() -> Result<String, LinkError> {
    let mut key = [0u8; 8];
    getrandom::fill(&mut key).map_err(|e| LinkError(e.to_string()))?;
    Ok(key.iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks a link. `webcal` is the name calendars give to an ordinary page.
fn address(link: &str) -> Result<String, LinkError> {
    let link = link.trim();
    let https = ["webcal://", "webcals://"].iter().find_map(|start| {
        let head = link.get(..start.len())?;
        let same = head.eq_ignore_ascii_case(start);
        same.then(|| format!("https://{}", &link[start.len()..]))
    });
    let link = https.unwrap_or_else(|| link.to_owned());
    match reqwest::Url::parse(&link) {
        Ok(url)
            if link.len() <= 4096 && matches!(url.scheme(), "http" | "https") && url.has_host() =>
        {
            Ok(url.into())
        }
        _ => fail(tr!(
            "This isn't a calendar link: it begins with https:// or webcal://"
        )),
    }
}

/// Reads all of them again and again. Those that don't answer keep what they had.
pub async fn run(shared: Arc<Shared>) {
    let mut changed = shared.changed.subscribe();
    let mut known: BTreeMap<String, Vec<ics::Found>> = BTreeMap::new();
    loop {
        changed.borrow_and_update();
        let all = saved(&shared);
        known.retain(|id, _| all.iter().any(|c| c.id == *id));
        shared.state.send_if_modified(|s| {
            let before = s.calendars.len();
            s.calendars.retain(|id, _| all.iter().any(|c| c.id == *id));
            for c in &all {
                s.calendars.entry(c.id.clone()).or_insert(Link::Connecting);
            }
            before != s.calendars.len()
        });
        show(&shared, &all, &known);
        let now = now();
        let window = (now - BACK * DAY, now + AHEAD * DAY);
        let reads = all.iter().map(|c| read(&shared, &c.from, window));
        let answers = tokio::select! {
            answers = futures_util::future::join_all(reads) => answers,
            // The list is already another one.
            r = changed.changed() => match r {
                Ok(()) => continue,
                Err(_) => return,
            },
        };
        let mut missing = false;
        let mut links = BTreeMap::new();
        for (calendar, answer) in all.iter().zip(answers) {
            let link = match answer {
                Ok(events) => {
                    known.insert(calendar.id.clone(), events);
                    Link::Connected
                }
                Err(e) => {
                    // Without its link, which is a secret.
                    tracing::warn!("calendar not read: {e}");
                    missing = true;
                    Link::Failed(e.0)
                }
            };
            links.insert(calendar.id.clone(), link);
        }
        shared.state.send_if_modified(|s| {
            let different = s.calendars != links;
            s.calendars = links;
            different
        });
        show(&shared, &all, &known);
        let wait = async {
            match all.is_empty() {
                true => std::future::pending().await,
                false => sleep(if missing { RETRY } else { EVERY }).await,
            }
        };
        tokio::select! {
            r = changed.changed() => if r.is_err() { return },
            () = wait => {}
        }
    }
}

fn show(shared: &Shared, all: &[Calendar], known: &BTreeMap<String, Vec<ics::Found>>) {
    let mut events = Vec::new();
    for calendar in all {
        let found = known.get(&calendar.id).into_iter().flatten();
        events.extend(found.map(|e| Event {
            start: e.start * 1000,
            end: e.end * 1000,
            day: e.day,
            title: e.title.clone(),
            place: e.place.clone(),
            notes: e.notes.clone(),
            calendar: calendar.name.clone(),
            color: calendar.color.clone(),
        }));
    }
    events.sort_by_key(|e| (e.start, !e.day, e.end));
    events.truncate(EVENTS_MAX);
    shared.state.send_if_modified(|s| {
        let different = *s.events != events;
        if different {
            s.events = Arc::new(events);
        }
        different
    });
}

fn now() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs() as i64)
}

async fn read(
    shared: &Shared,
    from: &Source,
    window: (i64, i64),
) -> Result<Vec<ics::Found>, LinkError> {
    match from {
        Source::Home(entity) => home::events(shared, entity, window).await,
        Source::Link(url) => {
            let text = fetch(shared, url).await?;
            let read = move || ics::read(&text, window.0, window.1, &utc);
            let found = tokio::task::spawn_blocking(read).await;
            found.map_err(|e| LinkError(e.to_string()))?.ok_or_else(|| {
                LinkError(
                    tr!("This link opens a page, not a calendar: copy the one in iCal format")
                        .into(),
                )
            })
        }
    }
}

async fn fetch(shared: &Shared, url: &str) -> Result<String, LinkError> {
    let lost = |e: reqwest::Error| network(tr!("The calendar"), &e);
    let sent = shared.http.get(url).timeout(PATIENCE).send().await;
    let mut answer = sent.map_err(lost)?;
    if !answer.status().is_success() {
        let code = answer.status().as_u16();
        return match code {
            401 | 403 | 404 | 410 => fail(tr!(
                "This link doesn't work any more: copy it again from your calendar"
            )),
            _ => fail(tr!("The calendar answered with error {code}", code = code)),
        };
    }
    let mut data = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(lost)? {
        data.extend_from_slice(&chunk);
        if data.len() > FILE_MAX {
            return fail(tr!("This calendar is too big"));
        }
    }
    Ok(String::from_utf8_lossy(&data).into_owned())
}

/// Seconds as Windows writes them.
fn written(at: i64) -> SYSTEMTIME {
    let (y, m, d) = ics::date(at.div_euclid(DAY));
    let second = at.rem_euclid(DAY);
    SYSTEMTIME {
        wYear: u16::try_from(y).unwrap_or(1970),
        wMonth: m as u16,
        wDay: d as u16,
        wHour: (second / 3600) as u16,
        wMinute: (second % 3600 / 60) as u16,
        wSecond: (second % 60) as u16,
        ..Default::default()
    }
}

/// `Friday 2026-12-25 09:00` on the clock of this PC, or without the time. From milliseconds.
pub fn local_time(ms: i64, day: bool) -> String {
    let utc = written(ms.div_euclid(1000));
    let mut here = SYSTEMTIME::default();
    // SAFETY: Windows reads the first structure and writes the second.
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut here) }.is_err() {
        here = utc;
    }
    let names = [
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
    ];
    let (y, m, d) = (here.wYear, here.wMonth, here.wDay);
    // The first of January 1970 was a Thursday.
    let name = names[ics::days(y.into(), m.into(), d.into()).rem_euclid(7) as usize];
    let date = format!("{name} {y}-{m:02}-{d:02}");
    if day {
        return date;
    }
    format!("{date} {:02}:{:02}", here.wHour, here.wMinute)
}

/// From the clock of this PC to UTC, with the rules of that year.
pub(crate) fn utc(wall: i64) -> i64 {
    let local = written(wall);
    let mut utc = SYSTEMTIME::default();
    // SAFETY: Windows reads the first structure and writes the second.
    if unsafe { TzSpecificLocalTimeToSystemTime(None, &local, &mut utc) }.is_err() {
        return wall;
    }
    let day = ics::days(utc.wYear.into(), utc.wMonth.into(), utc.wDay.into());
    let hour = i64::from(utc.wHour) * 3600 + i64::from(utc.wMinute) * 60;
    day * DAY + hour + i64::from(utc.wSecond)
}

/// `2026-12-25T09:00:00+01:00`, or `2026-12-25` for a whole day.
pub(crate) fn iso(text: &str) -> Option<(i64, bool)> {
    let number = |at: std::ops::Range<usize>| text.get(at)?.parse::<i64>().ok();
    let date = ics::days(number(0..4)?, number(5..7)?, number(8..10)?) * DAY;
    if text.len() == 10 {
        return Some((utc(date), true));
    }
    let wall = date + number(11..13)? * 3600 + number(14..16)? * 60 + number(17..19).unwrap_or(0);
    let rest = text
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let part = |at: std::ops::Range<usize>| rest.get(at)?.parse::<i64>().ok();
    let away = || Some(part(1..3)? * 3600 + part(4..6).or_else(|| part(3..5))? * 60);
    let at = match rest.chars().next() {
        None => utc(wall),
        Some('+') => wall - away()?,
        Some('-') => wall + away()?,
        Some(_) => wall,
    };
    Some((at, false))
}

pub(crate) fn to_iso(at: i64) -> String {
    let (y, m, d) = ics::date(at.div_euclid(DAY));
    let s = at.rem_euclid(DAY);
    let (h, min, s) = (s / 3600, s % 3600 / 60, s % 60);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

/// An appointment as Home Assistant tells it.
pub(crate) fn from_home(v: &Value) -> Option<ics::Found> {
    let time = |v: &Value| iso(v["dateTime"].as_str().or(v["date"].as_str())?);
    let (start, day) = time(&v["start"])?;
    let text = |key: &str| v[key].as_str().unwrap_or_default().trim().to_owned();
    Some(ics::Found {
        start,
        end: time(&v["end"]).map_or(start, |(end, _)| end.max(start)),
        day,
        title: text("summary"),
        place: text("location"),
        notes: ics::notes(&text("description")),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn times_are_those_of_this_pc() {
        // Noon, wherever this PC is.
        let noon = utc((ics::days(2026, 12, 25)) * DAY + 12 * 3600) * 1000;
        assert_eq!(local_time(noon, false), "Friday 2026-12-25 12:00");
        assert_eq!(local_time(noon, true), "Friday 2026-12-25");
    }

    #[test]
    fn links_are_checked() {
        assert_eq!(
            address(" webcal://p1.example/published/2/x ").unwrap(),
            "https://p1.example/published/2/x"
        );
        assert!(address("file:///c:/x.ics").is_err());
        assert!(address("calendario").is_err());
        assert!(address("è:").is_err());
    }

    #[test]
    fn times_with_their_distance() {
        let at = iso("2026-12-25T09:00:00+01:00").unwrap();
        assert_eq!(
            (to_iso(at.0).as_str(), at.1),
            ("2026-12-25T08:00:00Z", false)
        );
        assert_eq!(iso("2026-12-25T08:00:00.000Z").unwrap(), at);
        assert_eq!(iso("2026-12-25T03:00:00-0500").unwrap(), at);
        assert_eq!(
            iso("2026-12-25").unwrap(),
            (utc(ics::days(2026, 12, 25) * DAY), true)
        );
        assert!(iso("ieri").is_none());
        // Never more than a day away, wherever this PC is.
        assert!((utc(at.0) - at.0).abs() < DAY);
    }
}
