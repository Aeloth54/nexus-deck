//! Reads iCalendar files (RFC 5545), the ones behind the links of Google, Outlook and Apple:
//! appointments, those that repeat, and the time zones written in the file itself.

use std::collections::{BTreeMap, BTreeSet};

const DAY: i64 = 86_400;

/// Times are in seconds since 1970, UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub start: i64,
    pub end: i64,
    /// All day long: from midnight to midnight on this PC.
    pub day: bool,
    pub title: String,
    pub place: String,
    /// What is written in it, on more lines.
    pub notes: String,
}

/// The appointments between two moments. `local` turns the hands of this PC's clock into UTC.
/// `None`: it isn't a calendar.
pub fn read(text: &str, from: i64, to: i64, local: &dyn Fn(i64) -> i64) -> Option<Vec<Found>> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text
        .get(..15)
        .is_some_and(|t| t.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
    {
        return None;
    }
    let (events, zones) = parts(text);
    let clock = Clock {
        zones: zones
            .into_iter()
            .map(|(name, list)| (name, shifts(&list, to + 2 * DAY)))
            .collect(),
        local,
    };
    // The single times of a series that were moved or called off.
    let mut moved: BTreeMap<&str, BTreeSet<i64>> = BTreeMap::new();
    for event in &events {
        if let Some(at) = event.time("RECURRENCE-ID") {
            let uid = event.value("UID").unwrap_or_default();
            moved.entry(uid).or_default().insert(clock.utc(&at));
        }
    }
    let mut found = Vec::new();
    for event in &events {
        let known = event.value("UID").and_then(|uid| moved.get(uid));
        if event
            .value("STATUS")
            .is_none_or(|s| !s.eq_ignore_ascii_case("CANCELLED"))
        {
            event.happens(&clock, (from, to), known, &mut found);
        }
    }
    found.sort_by_key(|e| (e.start, !e.day, e.end));
    Some(found)
}

#[derive(Debug)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

#[derive(Debug, Default)]
struct Block(Vec<Prop>);

/// What a clock on the wall says, in seconds since 1970 as if it were UTC, and where that wall is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Time {
    wall: i64,
    day: bool,
    zone: Zone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Zone {
    Utc,
    Local,
    Named(String),
}

/// When the hands move, by the clock on the wall, and the distance from UTC from then on.
type Shifts = Vec<(i64, i64)>;

struct Clock<'a> {
    zones: BTreeMap<String, Shifts>,
    local: &'a dyn Fn(i64) -> i64,
}

impl Clock<'_> {
    fn utc(&self, time: &Time) -> i64 {
        self.at(time.wall, &time.zone)
    }

    fn at(&self, wall: i64, zone: &Zone) -> i64 {
        match zone {
            Zone::Utc => wall,
            Zone::Local => (self.local)(wall),
            Zone::Named(name) => match self.zones.get(name).filter(|s| !s.is_empty()) {
                Some(shifts) => {
                    let after = shifts.partition_point(|(at, _)| *at <= wall);
                    wall - shifts[after.saturating_sub(1)].1
                }
                None if ["UTC", "GMT"].iter().any(|n| name.ends_with(n)) => wall,
                // Every file should explain its zones: most likely it's the one of this PC.
                None => (self.local)(wall),
            },
        }
    }
}

/// The events and, for each time zone, its periods.
fn parts(text: &str) -> (Vec<Block>, BTreeMap<String, Vec<Block>>) {
    let (mut events, mut zones) = (Vec::new(), BTreeMap::new());
    let mut open: Vec<(String, Block)> = Vec::new();
    let mut periods = Vec::new();
    // A long line goes on in the next one, which begins with a space.
    let text = text.replace("\r\n", "\n");
    let text = text.replace("\n ", "").replace("\n\t", "");
    for prop in text.lines().filter_map(prop) {
        match prop.name.as_str() {
            "BEGIN" => open.push((prop.value.to_uppercase(), Block::default())),
            "END" => {
                let Some((kind, block)) = open.pop() else {
                    continue;
                };
                match kind.as_str() {
                    "VEVENT" => events.push(block),
                    "STANDARD" | "DAYLIGHT" => periods.push(block),
                    "VTIMEZONE" => {
                        let name = block.value("TZID").unwrap_or_default().to_owned();
                        zones.insert(name, std::mem::take(&mut periods));
                    }
                    _ => {}
                }
            }
            _ => {
                if let Some((_, block)) = open.last_mut() {
                    block.0.push(prop);
                }
            }
        }
    }
    (events, zones)
}

/// `NAME;PARAM=value;PARAM="a:b":value`
fn prop(line: &str) -> Option<Prop> {
    let mut quoted = false;
    let mut outside = |c: char, wanted: char| {
        quoted ^= c == '"';
        c == wanted && !quoted
    };
    let colon = line.find(|c| outside(c, ':'))?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut quoted = false;
    let mut pieces = head.split(|c| {
        quoted ^= c == '"';
        c == ';' && !quoted
    });
    let name = pieces.next()?.to_uppercase();
    let params = pieces.filter_map(|p| {
        let (key, value) = p.split_once('=')?;
        Some((key.to_uppercase(), value.trim_matches('"').to_owned()))
    });
    Some(Prop {
        name,
        params: params.collect(),
        value: value.to_owned(),
    })
}

fn plain(text: &str) -> String {
    unfold(text).replace('\n', " ").trim().to_owned()
}

/// `20261225`, `20261225T093000` or the same with a `Z`: seconds, whether it's a whole day, whether
/// it's UTC.
fn moment(text: &str) -> Option<(i64, bool, bool)> {
    let text = text.trim();
    let number = |at: std::ops::Range<usize>| text.get(at)?.parse::<i64>().ok();
    let (y, m, d) = (number(0..4)?, number(4..6)?, number(6..8)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let date = days(y, m, d) * DAY;
    if text.len() == 8 {
        return Some((date, true, false));
    }
    let (h, min, s) = (number(9..11)?, number(11..13)?, number(13..15).unwrap_or(0));
    let valid = (0..24).contains(&h) && (0..60).contains(&min) && (0..=60).contains(&s);
    valid.then(|| (date + h * 3600 + min * 60 + s, false, text.ends_with('Z')))
}

impl Prop {
    /// One time, or several separated by commas.
    fn times(&self) -> impl Iterator<Item = Time> {
        let zone = self.params.iter().find(|(k, _)| k == "TZID");
        let zone = zone.map_or(Zone::Local, |(_, z)| Zone::Named(z.clone()));
        self.value.split(',').filter_map(move |text| {
            // A period in RDATE: only its beginning.
            let (wall, day, utc) = moment(text.split('/').next()?)?;
            let zone = match (day, utc) {
                (true, _) => Zone::Local,
                (_, true) => Zone::Utc,
                _ => zone.clone(),
            };
            Some(Time { wall, day, zone })
        })
    }
}

impl Block {
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> {
        self.0.iter().filter(move |p| p.name == name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        let prop = self.0.iter().find(|p| p.name == name)?;
        Some(prop.value.trim())
    }

    fn time(&self, name: &str) -> Option<Time> {
        self.all(name).next()?.times().next()
    }

    /// Adds every time it happens between the two moments.
    fn happens(
        &self,
        clock: &Clock,
        (from, to): (i64, i64),
        moved: Option<&BTreeSet<i64>>,
        found: &mut Vec<Found>,
    ) {
        let Some(start) = self.time("DTSTART") else {
            return;
        };
        let length = match (
            self.time("DTEND"),
            self.value("DURATION").and_then(duration),
        ) {
            (Some(end), _) if start.day => end.wall - start.wall,
            (Some(end), _) => clock.utc(&end) - clock.utc(&start),
            (None, Some(length)) => length,
            (None, None) => 0,
        };
        let length = length.max(if start.day { DAY } else { 0 });
        let single = self.value("RECURRENCE-ID").is_some();
        let mut walls = vec![start.wall];
        if !single {
            if let Some(rule) = self.value("RRULE").and_then(Rule::read) {
                let over = |wall: i64| match rule.until {
                    None => false,
                    Some((until, true, _)) => wall.div_euclid(DAY) > until.div_euclid(DAY),
                    Some((until, _, true)) => clock.at(wall, &start.zone) > until,
                    Some((until, _, false)) => wall > until,
                };
                let window = (from - length - 2 * DAY, to + 2 * DAY);
                walls = rule.walls(start.wall, window, over);
            }
            let more = self.all("RDATE").flat_map(Prop::times);
            // In the zone of the event, which is nearly always the same.
            walls.extend(more.filter(|t| t.zone == start.zone).map(|t| t.wall));
        }
        let off = self.all("EXDATE").flat_map(Prop::times);
        let off: BTreeSet<i64> = off.map(|t| clock.utc(&t)).collect();
        let text = |name| plain(self.value(name).unwrap_or_default());
        let (title, place) = (text("SUMMARY"), text("LOCATION"));
        let notes = notes(&unfold(self.value("DESCRIPTION").unwrap_or_default()));
        let mut seen = BTreeSet::new();
        for wall in walls {
            let begins = clock.at(wall, &start.zone);
            let gone = off.contains(&begins)
                || (!single && moved.is_some_and(|m| m.contains(&begins)))
                || !seen.insert(begins);
            let ends = match start.day {
                // A day can last 23 or 25 hours.
                true => clock.at(wall + length, &start.zone),
                false => begins + length,
            };
            if !gone && begins < to && (ends > from || begins >= from) {
                found.push(Found {
                    start: begins,
                    end: ends,
                    day: start.day,
                    title: title.clone(),
                    place: place.clone(),
                    notes: notes.clone(),
                });
            }
        }
    }
}

/// The longest notes: some meetings bring pages of legal text.
const NOTES_MAX: usize = 1200;

/// `\\n`, `\\,` and `\\\\` as they were written.
fn unfold(text: &str) -> String {
    let mut out = String::new();
    let mut all = text.chars();
    while let Some(c) = all.next() {
        match c {
            '\\' => match all.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

/// Notes without the marks of a web page, which many calendars leave in them, and not too long.
pub(crate) fn notes(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let (before, tag) = rest.split_at(at);
        out.push_str(before);
        let named = tag[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match tag.find('>').filter(|_| named) {
            Some(end) => {
                let name = tag[1..end].trim_start_matches('/').to_lowercase();
                let breaks = ["br", "p", "div", "li", "tr", "h1", "h2", "h3"];
                let name = name.split(|c: char| !c.is_ascii_alphanumeric()).next();
                // `<https://…>`, as Outlook writes links, is not a mark.
                if tag[1..].starts_with("http") {
                    out.push_str(&tag[..=end]);
                } else if name.is_some_and(|n| breaks.contains(&n)) {
                    out.push('\n');
                }
                rest = &tag[end + 1..];
            }
            None => {
                out.push('<');
                rest = &tag[1..];
            }
        }
    }
    out.push_str(rest);
    for (code, sign) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        out = out.replace(code, sign);
    }
    let mut lines: Vec<&str> = Vec::new();
    for line in out.lines().map(str::trim) {
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    let text = lines.join("\n");
    let text = text.trim();
    match text.char_indices().nth(NOTES_MAX) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// `P1DT2H30M`
fn duration(text: &str) -> Option<i64> {
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.trim_start_matches('+')),
    };
    let (mut total, mut number) = (0i64, 0i64);
    for c in text.strip_prefix('P')?.chars() {
        let unit = match c {
            '0'..='9' => {
                number = number.checked_mul(10)? + i64::from(c as u32 - '0' as u32);
                continue;
            }
            'T' => continue,
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(number.checked_mul(unit)?)?;
        number = 0;
    }
    Some(sign * total)
}

/// When the hands move in a zone, up to a moment.
fn shifts(periods: &[Block], to: i64) -> Shifts {
    let offset = |block: &Block, name: &str| -> Option<i64> {
        let text = block.value(name)?;
        let (sign, digits) = match text.split_at_checked(1)? {
            ("-", rest) => (-1, rest),
            ("+", rest) => (1, rest),
            _ => (1, text),
        };
        let part = |at: std::ops::Range<usize>| digits.get(at)?.parse::<i64>().ok();
        Some(sign * (part(0..2)? * 3600 + part(2..4)? * 60 + part(4..6).unwrap_or(0)))
    };
    let mut all = Shifts::new();
    for period in periods {
        let (Some(start), Some(new)) = (period.time("DTSTART"), offset(period, "TZOFFSETTO"))
        else {
            continue;
        };
        let old = offset(period, "TZOFFSETFROM").unwrap_or(new);
        let mut walls = vec![start.wall];
        if let Some(rule) = period.value("RRULE").and_then(Rule::read) {
            let over = |wall: i64| rule.until.is_some_and(|(u, _, _)| wall - old > u);
            // The one in use now may have begun long ago, but nobody looks so far back.
            walls = rule.walls(start.wall, (to - 1200 * DAY, to), over);
        }
        walls.extend(period.all("RDATE").flat_map(Prop::times).map(|t| t.wall));
        all.extend(walls.into_iter().map(|wall| (wall, new)));
    }
    all.sort_unstable();
    all
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug)]
struct Rule {
    every: Every,
    interval: i64,
    count: Option<usize>,
    /// Seconds, whether it's a whole day, whether it's UTC.
    until: Option<(i64, bool, bool)>,
    /// Which one in the month or in the year (0: all of them) and the day of the week, from Monday.
    weekdays: Vec<(i64, i64)>,
    /// From 1, or from the end if negative.
    month_days: Vec<i64>,
    months: Vec<i64>,
    /// Which ones to keep among those of each period.
    places: Vec<i64>,
    /// The day the week begins.
    first: i64,
}

fn weekday(text: &str) -> Option<i64> {
    let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    names.iter().position(|n| *n == text).map(|n| n as i64)
}

impl Rule {
    /// `None` for what no calendar uses, such as every hour: only the first time is shown.
    fn read(text: &str) -> Option<Self> {
        let text = text.to_uppercase();
        let parts: BTreeMap<&str, &str> =
            text.split(';').filter_map(|p| p.split_once('=')).collect();
        let list = |key: &str| parts.get(key).copied().unwrap_or_default().split(',');
        let numbers = |key: &str| list(key).filter_map(|n| n.trim().parse().ok()).collect();
        Some(Self {
            every: match *parts.get("FREQ")? {
                "DAILY" => Every::Day,
                "WEEKLY" => Every::Week,
                "MONTHLY" => Every::Month,
                "YEARLY" => Every::Year,
                _ => return None,
            },
            interval: list("INTERVAL").next()?.parse().unwrap_or(1).clamp(1, 1000),
            count: parts.get("COUNT").and_then(|n| n.parse().ok()),
            until: parts.get("UNTIL").and_then(|t| moment(t)),
            weekdays: list("BYDAY")
                .filter_map(|day| {
                    let (which, name) = day.split_at_checked(day.len().checked_sub(2)?)?;
                    let which = match which {
                        "" => 0,
                        n => n.parse().ok()?,
                    };
                    Some((which, weekday(name)?))
                })
                .collect(),
            month_days: numbers("BYMONTHDAY"),
            months: numbers("BYMONTH"),
            places: numbers("BYSETPOS"),
            first: parts.get("WKST").and_then(|d| weekday(d)).unwrap_or(0),
        })
    }

    /// Every time by the clock on the wall, in order. The first one is always there, even before the
    /// window; the others before it may be missing.
    fn walls(&self, start: i64, (from, to): (i64, i64), over: impl Fn(i64) -> bool) -> Vec<i64> {
        let (first, time) = (start.div_euclid(DAY), start.rem_euclid(DAY));
        let (year, month, _) = date(first);
        // With a number of times they must all be counted; otherwise it skips to the window.
        let longest = match self.every {
            Every::Day => 1,
            Every::Week => 7,
            Every::Month => 31,
            Every::Year => 366,
        };
        let skipped = (from.div_euclid(DAY) - first) / (longest * self.interval) - 1;
        let mut step = match self.count {
            Some(_) => 0,
            None => skipped.max(0),
        };
        let mut all = vec![start];
        loop {
            let ahead = step * self.interval;
            let (begins, mut days) = match self.every {
                Every::Day => (first + ahead, vec![first + ahead]),
                Every::Week => {
                    let week = first - (day_of(first) - self.first).rem_euclid(7) + ahead * 7;
                    let mut days = vec![day_of(first)];
                    if !self.weekdays.is_empty() {
                        days = self.weekdays.iter().map(|(_, d)| *d).collect();
                    }
                    let day = |d: i64| week + (d - self.first).rem_euclid(7);
                    (week, days.into_iter().map(day).collect())
                }
                Every::Month => {
                    let at = year * 12 + month - 1 + ahead;
                    let begins = days(at.div_euclid(12), at.rem_euclid(12) + 1, 1);
                    (begins, self.of_month(begins, first))
                }
                Every::Year => {
                    let year = year + ahead;
                    let begins = days(year, 1, 1);
                    let whole = self.months.is_empty()
                        && self.month_days.is_empty()
                        && !self.weekdays.is_empty();
                    let found = if whole {
                        self.in_span(begins, days(year + 1, 1, 1) - begins)
                    } else {
                        let own = [month];
                        let months = match (&self.months[..], &self.month_days[..]) {
                            ([], []) => &own[..],
                            ([], _) => &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12][..],
                            (months, _) => months,
                        };
                        let months = months.iter().filter(|m| (1..=12).contains(*m));
                        let days = months.flat_map(|m| self.of_month(days(year, *m, 1), first));
                        days.collect()
                    };
                    (begins, found)
                }
            };
            if begins * DAY > to {
                return all;
            }
            days.retain(|day| self.allows(*day));
            days.sort_unstable();
            days.dedup();
            if !self.places.is_empty() {
                let count = days.len() as i64;
                let places = self.places.iter();
                let mut kept: Vec<i64> = places
                    .map(|p| if *p < 0 { count + p } else { p - 1 })
                    .filter_map(|at| days.get(usize::try_from(at).ok()?).copied())
                    .collect();
                kept.sort_unstable();
                days = kept;
            }
            for day in days.into_iter().filter(|d| *d > first) {
                let wall = day * DAY + time;
                if wall > to || over(wall) || self.count.is_some_and(|c| all.len() >= c) {
                    return all;
                }
                all.push(wall);
            }
            step += 1;
        }
    }

    /// The limits that hold for every kind of rule.
    fn allows(&self, day: i64) -> bool {
        let (_, month, number) = date(day);
        let in_month = self.months.is_empty() || self.months.contains(&month);
        if self.every != Every::Day {
            return in_month;
        }
        let weekday = |(_, d): &(i64, i64)| *d == day_of(day);
        in_month
            && (self.weekdays.is_empty() || self.weekdays.iter().any(weekday))
            && (self.month_days.is_empty() || self.month_days.contains(&number))
    }

    /// `begins`: the first of the month. `start`: the first day of the event.
    fn of_month(&self, begins: i64, start: i64) -> Vec<i64> {
        let (year, month, _) = date(begins);
        let next = match month {
            12 => days(year + 1, 1, 1),
            _ => days(year, month + 1, 1),
        };
        let length = next - begins;
        let inside = |n: &i64| (1..=length).contains(n);
        if self.month_days.is_empty() && !self.weekdays.is_empty() {
            return self.in_span(begins, length);
        }
        let own = [date(start).2];
        let numbers = match &self.month_days[..] {
            [] => &own[..],
            list => list,
        };
        let numbers = numbers
            .iter()
            .map(|n| if *n < 0 { length + 1 + n } else { *n });
        let days = numbers.filter(inside).map(|n| begins + n - 1);
        days.filter(|day| {
            let same = |(_, d): &(i64, i64)| *d == day_of(*day);
            self.weekdays.is_empty() || self.weekdays.iter().any(same)
        })
        .collect()
    }

    /// The days of the week wanted in a month or in a year.
    fn in_span(&self, begins: i64, length: i64) -> Vec<i64> {
        let mut found = Vec::new();
        for (which, weekday) in &self.weekdays {
            let first = begins + (weekday - day_of(begins)).rem_euclid(7);
            let all: Vec<i64> = (first..begins + length).step_by(7).collect();
            let at = match which {
                0 => {
                    found.extend(all);
                    continue;
                }
                n if *n < 0 => all.len() as i64 + n,
                n => n - 1,
            };
            found.extend(usize::try_from(at).ok().and_then(|at| all.get(at)));
        }
        found
    }
}

/// From Monday.
fn day_of(day: i64) -> i64 {
    // 1 January 1970 was a Thursday.
    (day + 3).rem_euclid(7)
}

/// Days since 1970 of a date.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    // Years from March, so that the leap day comes last.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y.rem_euclid(400);
    let of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The date of a day since 1970.
pub fn date(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let of_era = day.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let (d, m) = (of_year - (153 * month + 2) / 5 + 1, (month + 2) % 12 + 1);
    (year + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const ROME: &str = "BEGIN:VTIMEZONE\r\nTZID:Europe/Rome\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nDTSTART:19700329T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nDTSTART:19701025T030000\r\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n";

    fn at(text: &str) -> i64 {
        moment(text).unwrap().0
    }

    fn say(seconds: i64) -> String {
        let (y, m, d) = date(seconds.div_euclid(DAY));
        let s = seconds.rem_euclid(DAY);
        format!("{y:04}{m:02}{d:02}T{:02}{:02}", s / 3600, s % 3600 / 60)
    }

    /// The beginnings in UTC. This PC is one hour ahead all year.
    fn starts(events: &str, from: &str, to: &str) -> Vec<String> {
        let text = format!("BEGIN:VCALENDAR\r\n{ROME}{events}END:VCALENDAR\r\n");
        let found = read(&text, at(from), at(to), &|wall| wall - 3600).unwrap();
        found.into_iter().map(|e| say(e.start)).collect()
    }

    fn rule(start: &str, rule: &str, from: &str, to: &str) -> Vec<String> {
        let event = format!("BEGIN:VEVENT\r\nDTSTART:{start}Z\r\nRRULE:{rule}\r\nEND:VEVENT\r\n");
        let all = starts(&event, from, to).into_iter();
        all.map(|s| s[..8].to_owned()).collect()
    }

    #[test]
    fn dates_go_there_and_back() {
        assert_eq!((days(1970, 1, 1), days(2000, 3, 1)), (0, 11_017));
        for day in (-200_000..200_000).step_by(37) {
            let (y, m, d) = date(day);
            assert_eq!(days(y, m, d), day);
        }
        assert_eq!(day_of(days(2026, 12, 25)), 4, "a Friday");
    }

    #[test]
    fn one_appointment() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nSUMMARY;LANGUAGE=it:Riunione\\, piano\n  terra\nLOCATION;ALTREP=\"http://a:1/;b\":Sala A\\nedificio\nDESCRIPTION:Uno\\, due\\n<b>Tre</b><br>4 < 5 &amp; <https://x.example/a>\nDTSTART:20261225T090000Z\nDURATION:PT1H30M\nBEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT\nEND:VCALENDAR";
        let found = read(text, at("20261201"), at("20270101"), &|w| w).unwrap();
        let start = at("20261225T090000");
        assert_eq!(
            found,
            [Found {
                start,
                end: start + 5400,
                day: false,
                title: "Riunione, piano terra".into(),
                place: "Sala A edificio".into(),
                notes: "Uno, due\nTre\n4 < 5 & <https://x.example/a>".into(),
            }]
        );
        assert_eq!(
            read(text, at("20260101"), at("20260201"), &|w| w).unwrap(),
            []
        );
        let long = notes(&"è ".repeat(2000));
        assert!(long.ends_with("è…") && long.chars().count() <= NOTES_MAX + 1);
        assert_eq!(notes("<p>a</p>\n\n\n<p>b</p> <"), "a\n\nb\n<");
        assert!(read("<!DOCTYPE html><html>", 0, 1, &|w| w).is_none());
    }

    #[test]
    fn the_hour_stays_the_same_when_the_hands_move() {
        let event = "BEGIN:VEVENT\r\nUID:1\r\nDTSTART;TZID=Europe/Rome:20261018T100000\r\nDTEND;TZID=Europe/Rome:20261018T110000\r\nRRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\n";
        assert_eq!(
            starts(event, "20261017", "20261103"),
            ["20261018T0800", "20261025T0900", "20261101T0900"]
        );
    }

    #[test]
    fn whole_days_begin_at_midnight_here() {
        let event = "BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227\r\nEND:VEVENT\r\n";
        // It's there also when it began before the window.
        assert_eq!(starts(event, "20261226", "20261230"), ["20261223T2300"]);
        assert!(starts(event, "20261227", "20261230").is_empty());
    }

    #[test]
    fn times_moved_or_called_off() {
        let event = "BEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261201T080000Z\r\nRRULE:FREQ=DAILY;COUNT=5\r\nEXDATE:20261202T080000Z\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20261203T080000Z\r\nDTSTART:20261203T150000Z\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20261204T080000Z\r\nSTATUS:CANCELLED\r\nDTSTART:20261204T080000Z\r\nEND:VEVENT\r\n";
        assert_eq!(
            starts(event, "20261201", "20270101"),
            ["20261201T0800", "20261203T1500", "20261205T0800"]
        );
    }

    #[test]
    fn rules() {
        let year = |start, r| rule(start, r, "20260101", "20270101");
        assert_eq!(
            year(
                "20260105T080000",
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;COUNT=4"
            ),
            ["20260105", "20260107", "20260119", "20260121"]
        );
        // The last working day of the month.
        assert_eq!(
            year(
                "20260130T080000",
                "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;UNTIL=20260401T000000Z"
            ),
            ["20260130", "20260227", "20260331"]
        );
        assert_eq!(
            year("20260113T080000", "FREQ=MONTHLY;BYDAY=2TU;UNTIL=20260310"),
            ["20260113", "20260210", "20260310"]
        );
        // Months without that day are skipped.
        assert_eq!(
            year("20260131T080000", "FREQ=MONTHLY;COUNT=3"),
            ["20260131", "20260331", "20260531"]
        );
        assert_eq!(year("19900704T080000", "FREQ=YEARLY"), ["20260704"]);
        assert_eq!(
            year("20260101T080000", "FREQ=YEARLY;BYMONTHDAY=-1;BYMONTH=2,6"),
            ["20260101", "20260228", "20260630"]
        );
        assert_eq!(year("20240229T080000", "FREQ=YEARLY"), Vec::<String>::new());
        assert_eq!(year("20260301T080000", "FREQ=HOURLY"), ["20260301"]);
        // A daily one from long ago: only what can be seen.
        assert_eq!(
            rule(
                "20000101T080000",
                "FREQ=DAILY;INTERVAL=3",
                "20261224",
                "20261230"
            ),
            ["20261225", "20261228"]
        );
        assert_eq!(
            year("20260101T080000", "FREQ=MONTHLY;BYMONTH=2;BYMONTHDAY=30"),
            ["20260101"]
        );
    }

    #[test]
    fn odd_files_do_no_harm() {
        for event in [
            "BEGIN:VEVENT\r\nDTSTART:99999999T999999Z\r\nEND:VEVENT\r\n",
            "END:VEVENT\r\nEND:X\r\nBEGIN:VEVENT\r\nDTSTART:\r\nRRULE:FREQ=\r\nEND:VEVENT\r\n",
            "BEGIN:VEVENT\r\nDTSTART:2026é101\r\nDURATION:P99999999999999999999D\r\nEND:VEVENT\r\n",
            "BEGIN:VEVENT\r\nDTSTART:00010101\r\nRRULE:FREQ=DAILY;INTERVAL=-4;BYDAY=é,X\r\nEXDATE:é\r\n",
        ] {
            starts(event, "20260101", "20260201");
        }
    }
}
