//! What the user reads, in their language. The code holds the English text; `it.json` the Italian.
//!
//! A `#` starts a note for the translator, never shown: `tr!("Open#state")`.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

static ITALIAN: AtomicBool = AtomicBool::new(false);
static WORDS: OnceLock<HashMap<String, String>> = OnceLock::new();

/// The languages Nexus speaks.
pub const LANGUAGES: [&str; 2] = ["en", "it"];

/// `None`: the language of Windows.
pub fn choose(language: Option<&str>) {
    // SAFETY: no pointers. The low ten bits are the language, the others the country.
    let windows = || (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 0x10;
    let italian = language.map_or_else(windows, |chosen| chosen == "it");
    ITALIAN.store(italian, Ordering::Relaxed);
}

pub fn language() -> &'static str {
    match ITALIAN.load(Ordering::Relaxed) {
        true => "it",
        false => "en",
    }
}

fn words() -> &'static HashMap<String, String> {
    WORDS.get_or_init(|| serde_json::from_str(include_str!("../it.json")).unwrap_or_default())
}

pub fn text(key: &'static str) -> &'static str {
    let italian = ITALIAN.load(Ordering::Relaxed);
    match italian.then(|| words().get(key)).flatten() {
        Some(found) => found,
        None => key.split('#').next().unwrap_or(key),
    }
}

/// Replaces every `{name}` with its value, once: braces inside a value stay as they are.
pub fn fill(text: &str, values: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let found = after.split_once('}').and_then(|(name, after)| {
            let value = values.iter().find(|(n, _)| *n == name)?;
            Some((&value.1, after))
        });
        match found {
            Some((value, after)) => {
                out.push_str(value);
                rest = after;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// `tr!("Close")` is a `&'static str`, `tr!("Error {code}", code = 3)` a `String`.
#[macro_export]
macro_rules! tr {
    ($key:literal) => {
        $crate::text($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::fill($crate::text($key), &[$((stringify!($name), $value.to_string())),+])
    };
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    #[test]
    fn values_are_filled_in_once() {
        let values = [("a", "{b}".to_owned()), ("b", "2".to_owned())];
        assert_eq!(fill("{a} and {b}, {c}", &values), "{b} and 2, {c}");
    }

    fn sources(folder: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }

    fn holes(text: &str) -> BTreeSet<&str> {
        let parts = text.split('{').skip(1);
        parts.filter_map(|p| p.split('}').next()).collect()
    }

    /// Every text has its Italian, with the same values, and nothing is left over.
    #[test]
    fn nothing_is_missing_in_italian() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut files = Vec::new();
        for one in std::fs::read_dir(crates).unwrap() {
            let one = one.unwrap().path();
            if !one.ends_with("nexus-text") {
                sources(&one.join("src"), &mut files);
            }
        }
        let mut used = BTreeSet::new();
        for file in &files {
            for (at, _) in file.match_indices("tr!(") {
                // Not the end of `include_str!(`.
                if file[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let call = &file[at + 4..];
                let Some(body) = call.trim_start().strip_prefix('"') else {
                    continue;
                };
                let mut end = 0;
                let bytes = body.as_bytes();
                while bytes[end] != b'"' {
                    end += if bytes[end] == b'\\' { 2 } else { 1 };
                }
                let key: String = serde_json::from_str(&format!("\"{}\"", &body[..end])).unwrap();
                used.insert(key);
            }
        }
        assert!(used.len() > 100);
        let known: BTreeSet<String> = words().keys().cloned().collect();
        let missing: Vec<_> = used.difference(&known).collect();
        let extra: Vec<_> = known.difference(&used).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "missing {missing:#?}, unused {extra:#?}"
        );
        for (key, italian) in words() {
            assert_eq!(holes(key), holes(italian), "{key}");
        }
    }
}
