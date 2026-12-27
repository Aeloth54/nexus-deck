//! Texts written often, each with a short word that calls it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ready {
    /// Such as `;mail`.
    pub key: String,
    pub text: String,
}

impl Ready {
    /// Letters in the longest word.
    pub const LONG: usize = 32;
    const MOST: usize = 300;
    const ROOM: usize = 20_000;

    /// Only those that can work, each word once. A word made only of letters would also be found
    /// inside the others: it gets a `;`.
    pub fn tidy(all: Vec<Self>) -> Vec<Self> {
        let mut seen = BTreeSet::new();
        let mut all: Vec<Self> = all
            .into_iter()
            .map(|t| {
                let key: String = t.key.split_whitespace().collect();
                let bare = key.chars().next().is_some_and(char::is_alphanumeric);
                let key = if bare { format!(";{key}") } else { key };
                Self {
                    key: key.chars().take(Self::LONG).collect(),
                    text: t.text.chars().take(Self::ROOM).collect(),
                }
            })
            .filter(|t| t.key.chars().count() > 1 && !t.text.is_empty())
            .filter(|t| seen.insert(t.key.clone()))
            .collect();
        all.truncate(Self::MOST);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_that_work() {
        let all = [
            ("mail", "a"),
            (";mail", "again"),
            (" ; x y ", "b"),
            (";", "c"),
            ("", "d"),
            ("#e", ""),
            ("#f", "f"),
        ];
        let all = all.map(|(key, text)| Ready {
            key: key.into(),
            text: text.into(),
        });
        let keys: Vec<_> = Ready::tidy(all.into()).into_iter().map(|t| t.key).collect();
        assert_eq!(keys, [";mail", ";xy", "#f"]);
    }
}
