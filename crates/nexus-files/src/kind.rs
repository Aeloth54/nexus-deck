//! How much a folder matters: what the user made comes before what programs keep for themselves.

/// Of the user, of the programs, of Windows and of the caches.
pub const MINE: u8 = 0;
pub const PROGRAMS: u8 = 1;
pub const NOISE: u8 = 2;

/// Never listed: a great many files that nobody looks for by name.
pub fn skipped(low: &str) -> bool {
    [
        "node_modules",
        "winsxs",
        "$recycle.bin",
        "system volume information",
        "__pycache__",
        ".git",
    ]
    .contains(&low)
}

/// Of the folder `low` inside one that is `above`. `first`: it's right on the disk.
pub fn of(above: u8, low: &str, first: bool) -> u8 {
    let noise = low.starts_with(['.', '$', '~'])
        || ["appdata", "target", "obj", "cache", "temp", "tmp"].contains(&low)
        || low == "site-packages"
        || (first && ["windows", "programdata", "recovery", "windows.old"].contains(&low));
    let programs = ["steamapps", "steamlibrary", "xboxgames", "windowsapps"].contains(&low)
        || (first && low.starts_with("program files"));
    if noise {
        NOISE
    } else if programs {
        above.max(PROGRAMS)
    } else {
        above
    }
}

/// Lowercase, always as long as before: a place in one text is the same place in the other.
pub fn fold(text: &str) -> String {
    let one = |c: char| {
        let mut low = c.to_lowercase();
        match (low.next(), low.next()) {
            (Some(l), None) if l.len_utf8() == c.len_utf8() => l,
            _ => c,
        }
    };
    text.chars().map(one).collect()
}

/// The place of the file in the results: lower comes first. `None` if a word is missing.
/// `above` gives the folder, only if needed.
pub fn score(
    name: &str,
    words: &[String],
    kind: u8,
    folder: bool,
    above: impl FnOnce() -> String,
) -> Option<u32> {
    let mut score = u32::from(kind == NOISE) * 100 + u32::from(kind) * 4 + u32::from(!folder);
    if words.iter().any(|w| !name.contains(w.as_str())) {
        let above = above();
        let there = |w: &String| name.contains(w.as_str()) || above.contains(w.as_str());
        if !words.iter().all(there) {
            return None;
        }
        score += 5;
    }
    let stem = name
        .rsplit_once('.')
        .filter(|(s, _)| !folder && !s.is_empty())
        .map_or(name, |(s, _)| s);
    let whole = |text: &str| {
        let mut rest = text;
        words.iter().enumerate().all(|(i, w)| {
            let next = if i == 0 {
                Some(rest)
            } else {
                rest.strip_prefix(' ')
            };
            let next = next.and_then(|r| r.strip_prefix(w.as_str()));
            rest = next.unwrap_or(rest);
            next.is_some()
        }) && rest.is_empty()
    };
    let first = words.iter().find_map(|w| name.find(w.as_str()))?;
    score += if whole(name) || whole(stem) {
        0
    } else if first == 0 {
        10
    } else if !name[..first].ends_with(char::is_alphanumeric) {
        20
    } else {
        30
    };
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_matters_comes_first() {
        let words = |t: &str| t.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let on = |name: &str, w: &str, kind| score(name, &words(w), kind, false, String::new);
        assert!(on("invoice.pdf", "invoice", MINE) < on("invoice 2.pdf", "invoice", MINE));
        assert!(on("invoice 2.pdf", "invoice", MINE) < on("my invoice.pdf", "invoice", MINE));
        assert!(on("my invoice.pdf", "invoice", MINE) < on("reinvoice.pdf", "invoice", MINE));
        assert!(on("reinvoice.pdf", "invoice", MINE) < on("invoice.pdf", "invoice", NOISE));
        assert!(on("big invoice.pdf", "big invoice", MINE) < on("big invoices", "big", MINE));
        assert_eq!(on("invoice.pdf", "invoice sea", MINE), None);
        let there = score("photo.jpg", &words("photo sea"), MINE, false, || {
            "d:\\sea".to_owned()
        });
        assert!(there.is_some());
    }

    #[test]
    fn folders_have_a_kind() {
        assert_eq!(of(MINE, "windows", true), NOISE);
        assert_eq!(of(MINE, "windows", false), MINE);
        assert_eq!(of(MINE, "program files (x86)", true), PROGRAMS);
        assert_eq!(of(NOISE, "steamapps", false), NOISE);
        assert_eq!(fold("È Più İ"), "è più İ");
    }
}
