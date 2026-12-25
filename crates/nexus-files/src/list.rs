//! The names on one disk, in files that Windows brings into memory only where they are read.

use crate::kind::{fold, score};
use memchr::memmem;
use memmap2::Mmap;
use std::collections::BinaryHeap;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

const FOLDER: u32 = 1 << 31;
/// Written last: without it the list was left half way.
const DONE: &str = "done";

/// Writes a list, one name after the other, without keeping it in memory.
pub struct Writer {
    dir: PathBuf,
    /// The names in lowercase, to look into, and as they are, to show.
    low: BufWriter<File>,
    names: BufWriter<File>,
    /// Where each name begins.
    starts: BufWriter<File>,
    /// The folder each one is in, and whether it is one.
    up: BufWriter<File>,
    /// For each folder, its name and its kind.
    folders: BufWriter<File>,
    at: u32,
    count: u32,
    many: u32,
}

impl Writer {
    /// `root` is the disk: it's the first name and the folder 0.
    pub fn new(dir: &Path, root: &str) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let open = |name| Ok::<_, io::Error>(BufWriter::new(File::create(dir.join(name))?));
        let mut new = Self {
            dir: dir.to_owned(),
            low: open("low")?,
            names: open("names")?,
            starts: open("starts")?,
            up: open("up")?,
            folders: open("folders")?,
            at: 0,
            count: 0,
            many: 0,
        };
        new.add(root, 0, Some(0))?;
        Ok(new)
    }

    /// `kind` only for a folder, which gets a number.
    pub fn add(&mut self, name: &str, above: u32, kind: Option<u8>) -> io::Result<u32> {
        let long = u32::try_from(name.len() + 1).map_err(io::Error::other)?;
        let next = self.at.checked_add(long).filter(|_| self.count < FOLDER);
        let next = next.ok_or_else(|| io::Error::other("too many names"))?;
        self.low.write_all(fold(name).as_bytes())?;
        self.low.write_all(&[0])?;
        self.names.write_all(name.as_bytes())?;
        self.names.write_all(&[0])?;
        self.starts.write_all(&self.at.to_le_bytes())?;
        let mark = if kind.is_some() { FOLDER } else { 0 };
        self.up.write_all(&(above | mark).to_le_bytes())?;
        let number = self.many;
        if let Some(kind) = kind {
            self.folders.write_all(&self.count.to_le_bytes())?;
            self.folders.write_all(&u32::from(kind).to_le_bytes())?;
            self.many += 1;
        }
        (self.at, self.count) = (next, self.count + 1);
        Ok(number)
    }

    pub fn finish(mut self) -> io::Result<PathBuf> {
        for file in [
            &mut self.low,
            &mut self.names,
            &mut self.starts,
            &mut self.up,
            &mut self.folders,
        ] {
            file.flush()?;
        }
        std::fs::write(self.dir.join(DONE), self.count.to_string())?;
        Ok(self.dir)
    }
}

pub fn is_whole(dir: &Path) -> bool {
    dir.join(DONE).exists()
}

pub struct List {
    low: Mmap,
    names: Mmap,
    starts: Mmap,
    up: Mmap,
    folders: Mmap,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hit {
    pub score: u32,
    pub path: String,
    pub folder: bool,
}

fn number(data: &[u8], at: usize) -> usize {
    let four = data.get(at * 4..at * 4 + 4).and_then(|b| b.try_into().ok());
    four.map_or(0, u32::from_le_bytes) as usize
}

impl List {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let map = |name| {
            let file = File::open(dir.join(name))?;
            // SAFETY: only Nexus writes these files, and never again once the list is whole.
            unsafe { Mmap::map(&file) }
        };
        Ok(Self {
            low: map("low")?,
            names: map("names")?,
            starts: map("starts")?,
            up: map("up")?,
            folders: map("folders")?,
        })
    }

    fn count(&self) -> usize {
        self.starts.len() / 4
    }

    fn range(&self, at: usize) -> std::ops::Range<usize> {
        let end = if at + 1 < self.count() {
            number(&self.starts, at + 1)
        } else {
            self.low.len()
        };
        number(&self.starts, at)..end.saturating_sub(1)
    }

    fn text<'a>(&self, data: &'a Mmap, at: usize) -> &'a str {
        let part = data.get(self.range(at)).unwrap_or_default();
        std::str::from_utf8(part).unwrap_or_default()
    }

    /// The name that has this place. It's not before `from`.
    fn holds(&self, place: usize, from: usize) -> usize {
        let (mut low, mut step) = (from, 1);
        while low + step < self.count() && number(&self.starts, low + step) <= place {
            low += step;
            step *= 2;
        }
        let mut high = (low + step).min(self.count());
        while low + 1 < high {
            let half = usize::midpoint(low, high);
            if number(&self.starts, half) <= place {
                low = half;
            } else {
                high = half;
            }
        }
        low
    }

    /// The folder it's in: its number, its place among the names and its kind.
    fn above(&self, at: usize) -> (usize, usize, u8) {
        let folder = number(&self.up, at) & !(FOLDER as usize);
        let kind = number(&self.folders, folder * 2 + 1);
        (folder, number(&self.folders, folder * 2), kind as u8)
    }

    fn path(&self, data: &Mmap, at: usize) -> String {
        let mut parts = vec![self.text(data, at)];
        let mut now = at;
        while now != 0 && parts.len() < 512 {
            now = self.above(now).1;
            parts.push(self.text(data, now));
        }
        parts.reverse();
        parts.join("\\")
    }

    /// The best `most` with all the words, that are already in lowercase. `stop` ends it early.
    pub fn search(&self, words: &[String], most: usize, stop: impl Fn() -> bool) -> Vec<Hit> {
        let mut words = words.to_vec();
        words.sort_by_key(|w| std::cmp::Reverse(w.len()));
        // The worst is on top. Between equals the shorter name comes first.
        let mut best: BinaryHeap<(u32, usize, usize)> = BinaryHeap::new();
        for (i, word) in words.iter().enumerate() {
            let finder = memmem::Finder::new(word.as_bytes());
            let (mut from, mut at, mut turns) = (0, 0, 0u32);
            while let Some(place) = self.low.get(from..).and_then(|d| finder.find(d)) {
                turns += 1;
                if turns.is_multiple_of(4096) && stop() {
                    return Vec::new();
                }
                at = self.holds(from + place, at);
                from = self.range(at).end + 1;
                let name = self.text(&self.low, at);
                // The disk itself, and those already found with the words before.
                if at == 0 || words[..i].iter().any(|w| name.contains(w.as_str())) {
                    continue;
                }
                let folder = number(&self.up, at) & FOLDER as usize != 0;
                let (_, inside, kind) = self.above(at);
                let above = || self.path(&self.low, inside);
                let Some(score) = score(name, &words, kind, folder, above) else {
                    continue;
                };
                let one = (score, name.len(), at);
                if best.len() < most {
                    best.push(one);
                } else if best.peek().is_some_and(|worst| one < *worst) {
                    best.pop();
                    best.push(one);
                }
            }
        }
        let hit = |(score, _, at)| Hit {
            score,
            path: self.path(&self.names, at),
            folder: number(&self.up, at) & FOLDER as usize != 0,
        };
        best.into_sorted_vec().into_iter().map(hit).collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_written_and_searched() {
        let dir = std::env::temp_dir().join(format!("nexus-list-{}", std::process::id()));
        let mut new = Writer::new(&dir, "D:").unwrap();
        let photos = new.add("Photos", 0, Some(0)).unwrap();
        let sea = new.add("Più Sea", photos, Some(0)).unwrap();
        new.add("IMG 1.jpg", sea, None).unwrap();
        new.add("Sea.txt", 0, None).unwrap();
        let cache = new.add("cache", 0, Some(2)).unwrap();
        new.add("sea.dat", cache, None).unwrap();
        assert!(!is_whole(&dir));
        new.finish().unwrap();
        assert!(is_whole(&dir));
        let list = List::open(&dir).unwrap();
        let find = |text: &str| {
            let words: Vec<String> = text.split(' ').map(fold).collect();
            let hits = list.search(&words, 10, || false).into_iter();
            hits.map(|h| h.path).collect::<Vec<_>>()
        };
        let all = ["D:\\Sea.txt", "D:\\Photos\\Più Sea", "D:\\cache\\sea.dat"];
        assert_eq!(find("SEA"), all);
        assert_eq!(find("img photos"), ["D:\\Photos\\Più Sea\\IMG 1.jpg"]);
        assert_eq!(find("jpg più"), ["D:\\Photos\\Più Sea\\IMG 1.jpg"]);
        assert!(find("d:").is_empty() && find("nothing").is_empty());
        assert_eq!(list.search(&["sea".into()], 1, || false).len(), 1);
        drop(list);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
