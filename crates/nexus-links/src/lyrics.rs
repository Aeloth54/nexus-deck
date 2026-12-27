//! The words of what is playing, from LRCLIB, which asks for no registration. It starts only if a
//! page or the desktop has the lyrics: title and artist of the track go out, nothing else.

use crate::Shared;
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

/// Skipping through tracks doesn't ask for each of them; the length also arrives late.
const CALM: Duration = Duration::from_millis(1200);
const KNOWN: usize = 40;
const LINES_MOST: usize = 600;
/// Versions of the same song differ by more than this, in seconds.
const NEAR: f64 = 4.0;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// In milliseconds, if known.
    pub length: Option<i64>,
}

impl Song {
    fn same(&self, other: &Self) -> bool {
        self.title == other.title && self.artist == other.artist
    }

    /// Something that may have words: not a film, nor an untitled sound.
    fn sings(&self) -> bool {
        let long = self.length.is_none_or(|l| (40_000..1_200_000).contains(&l));
        !self.title.trim().is_empty() && !self.artist.trim().is_empty() && long
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Lyrics {
    pub title: String,
    pub artist: String,
    /// When each line starts, in milliseconds. Empty: not found.
    pub lines: Vec<(i64, String)>,
    /// Whether those times are known.
    pub timed: bool,
}

pub(crate) async fn run(shared: Arc<Shared>) {
    let (mut needs, mut song) = (shared.needs.subscribe(), shared.song.subscribe());
    let mut known: VecDeque<Lyrics> = VecDeque::new();
    loop {
        let wanted = needs.borrow_and_update().lyrics;
        let now = song.borrow_and_update().clone();
        let now = now.filter(|s| wanted && s.sings());
        let is = |l: &Lyrics, s: &Song| l.title == s.title && l.artist == s.artist;
        let have = now
            .as_ref()
            .and_then(|s| known.iter().find(|l| is(l, s)).cloned());
        let missing = now.filter(|_| have.is_none());
        show(&shared, have);
        let changed = async {
            loop {
                tokio::select! {
                    done = needs.changed() => {
                        if done.is_err() { std::future::pending::<()>().await }
                        if needs.borrow_and_update().lyrics != wanted { return }
                    }
                    done = song.changed() => {
                        if done.is_err() { std::future::pending::<()>().await }
                        return;
                    }
                }
            }
        };
        let Some(mut asked) = missing else {
            changed.await;
            continue;
        };
        tokio::select! {
            () = changed => {}
            () = sleep(CALM) => {
                if let Some(later) = song.borrow().as_ref().filter(|s| s.same(&asked)) {
                    asked.length = later.length;
                }
                let found = find(&shared, &asked).await;
                if found.is_none() {
                    tracing::warn!("the lyrics did not arrive");
                }
                let failed = found.is_none();
                let mut found = found.unwrap_or_default();
                (found.title, found.artist) = (asked.title.clone(), asked.artist.clone());
                known.push_front(found);
                known.truncate(KNOWN);
                if failed {
                    // Shown as not found, and asked again the next time it plays.
                    show(&shared, known.pop_front());
                    while song.changed().await.is_ok() {
                        if song.borrow_and_update().as_ref().is_none_or(|s| !s.same(&asked)) { break }
                    }
                    song.mark_changed();
                }
            }
        }
    }
}

fn show(shared: &Shared, lyrics: Option<Lyrics>) {
    let lyrics = lyrics.map(Arc::new);
    shared.state.send_if_modified(|s| {
        let different = s.lyrics != lyrics;
        if different {
            s.lyrics = lyrics;
        }
        different
    });
}

/// `None`: the service didn't answer. Without lines: it doesn't have them.
async fn find(shared: &Shared, song: &Song) -> Option<Lyrics> {
    let mut last = Lyrics::default();
    for (artist, title) in names(song) {
        let query = [("track_name", title), ("artist_name", artist)];
        let sent = shared.http.get(&shared.services.lyrics).query(&query);
        let answer = sent.send().await.ok()?.error_for_status().ok()?;
        let all: Value = answer.json().await.ok()?;
        last = choose(all.as_array()?, song.length);
        if !last.lines.is_empty() {
            break;
        }
    }
    Some(last)
}

/// How the song may be called there: artist and title. Videos have both in the title.
fn names(song: &Song) -> Vec<(String, String)> {
    let title = plain(&song.title);
    let artist = song.artist.trim();
    let artist = artist.strip_suffix(" - Topic").unwrap_or(artist);
    let artist = artist.strip_suffix("VEVO").unwrap_or(artist).trim();
    // Only the first of many.
    let first = artist.split([',', ';']).next().unwrap_or(artist).trim();
    let mut all = vec![(first.to_owned(), title.clone())];
    if let Some((who, what)) = title.split_once(" - ") {
        let video = (who.trim().to_owned(), what.trim().to_owned());
        // A title that starts with its artist surely is one of those.
        let at = usize::from(!who.trim().eq_ignore_ascii_case(first));
        all.insert(at, video);
    }
    all
}

/// Without what players and video sites add to it.
fn plain(title: &str) -> String {
    const EXTRA: [&str; 14] = [
        "official", "video", "audio", "lyric", "visuali", "remaster", "feat", "ft.", "live", "hd",
        "hq", "4k", "with ", "prod",
    ];
    let extra = |part: &str| {
        let part = part.to_lowercase();
        EXTRA.iter().any(|e| part.contains(e))
    };
    let mut out = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(end) = rest[open..].find(close).map(|n| open + n) else {
            break;
        };
        out.push_str(&rest[..open]);
        if !extra(&rest[open + 1..end]) {
            out.push_str(&rest[open..=end]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    // "Song - Remastered 2011", but not "Artist - Song".
    if let Some((song, note)) = out.rsplit_once(" - ")
        && [
            "remaster",
            "live",
            "single version",
            "radio edit",
            "mono",
            "stereo",
        ]
        .iter()
        .any(|e| note.to_lowercase().contains(e))
    {
        out.truncate(song.len());
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// With times if possible, and as long as the song: another version would be out of step.
fn choose(all: &[Value], length: Option<i64>) -> Lyrics {
    let far = |v: &Value| {
        let wanted = length.map(|l| l as f64 / 1000.0);
        let theirs = v["duration"].as_f64();
        wanted.zip(theirs).map_or(0.0, |(a, b)| (a - b).abs())
    };
    let nearest = |key: &str, most: f64| {
        let with = all
            .iter()
            .filter(|v| v[key].as_str().is_some_and(|t| !t.trim().is_empty()) && far(v) <= most);
        with.min_by(|a, b| far(a).total_cmp(&far(b)))
            .and_then(|v| v[key].as_str())
    };
    if let Some(text) = nearest("syncedLyrics", NEAR) {
        let lines = timed(text);
        if !lines.is_empty() {
            return Lyrics {
                lines,
                timed: true,
                ..Lyrics::default()
            };
        }
    }
    let text = nearest("plainLyrics", f64::MAX).unwrap_or_default();
    let lines = text.lines().take(LINES_MOST).map(|l| (0, line(l)));
    Lyrics {
        lines: lines.collect(),
        ..Lyrics::default()
    }
}

fn line(text: &str) -> String {
    text.trim().chars().take(300).collect()
}

/// `[01:02.50]words`; a line that is repeated may have more than one time.
fn timed(text: &str) -> Vec<(i64, String)> {
    let mut found = Vec::new();
    for mut rest in text.lines().take(LINES_MOST).map(str::trim) {
        let mut at = Vec::new();
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(ms) = stamp
                .split_once(':')
                .and_then(|(m, s)| {
                    Some(m.parse::<u32>().ok()? as f64 * 60.0 + s.parse::<f64>().ok()?)
                })
                .filter(|s| s.is_finite() && *s >= 0.0)
            else {
                break;
            };
            at.push((ms * 1000.0) as i64);
            rest = after.trim_start();
        }
        found.extend(at.into_iter().map(|ms| (ms, line(rest))));
    }
    found.sort_by_key(|(ms, _)| *ms);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(artist: &str, title: &str) -> Song {
        Song {
            title: title.into(),
            artist: artist.into(),
            length: None,
        }
    }

    #[test]
    fn songs_and_videos_get_their_real_name() {
        let first = |a: &str, t: &str| names(&song(a, t)).remove(0);
        let is = |a: &str, t: &str| (a.to_owned(), t.to_owned());
        assert_eq!(
            first("The Band, Other", "A Song - Remastered 2011"),
            is("The Band", "A Song")
        );
        assert_eq!(
            first("The Band", "A Song (feat. Other) [Official Video]"),
            is("The Band", "A Song")
        );
        assert_eq!(
            first("The Band", "The Band - A Song (Official Audio)"),
            is("The Band", "A Song")
        );
        assert_eq!(
            first("The Band", "A Song (Part 2)"),
            is("The Band", "A Song (Part 2)")
        );
        let video = names(&song("Some Channel", "The Band - A Song"));
        assert_eq!(video[1], is("The Band", "A Song"));
        assert!(!song("", "A Song").sings());
        assert!(
            !Song {
                length: Some(7_200_000),
                ..song("Studio", "A Film")
            }
            .sings()
        );
    }

    #[test]
    fn the_version_as_long_as_the_song_wins() {
        let all = [
            json!({"duration": 200.0, "syncedLyrics": "[00:01.00]other", "plainLyrics": "other"}),
            json!({"duration": 121.0, "syncedLyrics": "[ar:x]\n[00:09.50][00:02.25]one\n[01:00]\n[00:04.00] two", "plainLyrics": "one"}),
            json!({"duration": 120.0, "syncedLyrics": null, "plainLyrics": "plain"}),
        ];
        let found = choose(&all, Some(120_000));
        let one = |ms: i64, t: &str| (ms, t.to_owned());
        assert!(found.timed);
        assert_eq!(
            found.lines,
            [
                one(2250, "one"),
                one(4000, "two"),
                one(9500, "one"),
                one(60_000, "")
            ]
        );
        // Too far: only the words, without the times of another version.
        let found = choose(&all[..1], Some(120_000));
        assert_eq!((found.timed, found.lines), (false, vec![one(0, "other")]));
        assert!(choose(&[], None).lines.is_empty());
    }
}
