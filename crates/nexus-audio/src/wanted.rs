//! The values chosen from here: they also hold for apps that open later.
//!
//! An app may be in several channels, its own and its group's: the last one moved counts.

use crate::{Target, Targets};
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub level: Option<u8>,
    pub muted: Option<bool>,
}

#[derive(Default)]
pub(crate) struct Wanted(BTreeMap<String, Choice>);

fn apps(target: Option<&Target>) -> &[String] {
    match target {
        Some(Target::Apps(apps)) => apps,
        _ => &[],
    }
}

fn inside(small: &[String], big: &[String]) -> bool {
    small.iter().all(|a| big.contains(a))
}

impl Wanted {
    pub fn set_level(&mut self, targets: &Targets, id: &str, level: u8) {
        for choice in self.covered(targets, id) {
            choice.level = None;
        }
        self.0.entry(id.into()).or_default().level = Some(level);
    }

    pub fn set_muted(&mut self, targets: &Targets, id: &str, muted: bool) {
        for choice in self.covered(targets, id) {
            choice.muted = None;
        }
        self.0.entry(id.into()).or_default().muted = Some(muted);
    }

    /// Moving a group clears the choices made earlier on its single apps.
    fn covered<'a>(
        &'a mut self,
        targets: &'a Targets,
        id: &str,
    ) -> impl Iterator<Item = &'a mut Choice> {
        let mine = apps(targets.get(id));
        self.0
            .iter_mut()
            .filter(move |(other, _)| inside(apps(targets.get(*other)), mine))
            .map(|(_, choice)| choice)
    }

    /// What holds for these apps: the most specific choice first, then the group's.
    pub fn of(&self, targets: &Targets, wanted: &[String]) -> Choice {
        if wanted.is_empty() {
            return Choice::default();
        }
        let mut found: Vec<(usize, Choice)> = self
            .0
            .iter()
            .map(|(id, choice)| (apps(targets.get(id)), *choice))
            .filter(|(theirs, _)| inside(wanted, theirs))
            .map(|(theirs, choice)| (theirs.len(), choice))
            .collect();
        found.sort_by_key(|(size, _)| *size);
        Choice {
            level: found.iter().find_map(|(_, c)| c.level),
            muted: found.iter().find_map(|(_, c)| c.muted),
        }
    }

    /// The app was adjusted elsewhere: the choices that touch it no longer hold.
    pub fn forget(&mut self, targets: &Targets, app: &str) {
        self.0
            .retain(|id, _| !apps(targets.get(id)).iter().any(|a| a == app));
    }

    pub fn keep(&mut self, targets: &Targets) {
        self.0.retain(|id, _| targets.contains_key(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    fn targets() -> Targets {
        [
            ("browser", list(&["chrome", "firefox"])),
            ("app:chrome", list(&["chrome"])),
            ("app:firefox", list(&["firefox"])),
            ("vuoto", list(&[])),
        ]
        .map(|(id, apps)| (id.to_owned(), Target::Apps(apps)))
        .into()
    }

    #[test]
    fn the_single_app_wins_over_the_group() {
        let (t, mut w) = (targets(), Wanted::default());
        w.set_level(&t, "browser", 50);
        w.set_level(&t, "app:chrome", 20);
        assert_eq!(w.of(&t, &list(&["chrome"])).level, Some(20));
        assert_eq!(w.of(&t, &list(&["firefox"])).level, Some(50));
        assert_eq!(w.of(&t, &list(&["chrome", "firefox"])).level, Some(50));
    }

    #[test]
    fn moving_the_group_realigns_its_apps() {
        let (t, mut w) = (targets(), Wanted::default());
        w.set_level(&t, "app:chrome", 20);
        w.set_muted(&t, "app:chrome", true);
        w.set_level(&t, "browser", 70);
        let chrome = w.of(&t, &list(&["chrome"]));
        assert_eq!(chrome.level, Some(70));
        assert_eq!(chrome.muted, Some(true), "the volume does not unmute");
    }

    #[test]
    fn whatever_is_adjusted_elsewhere_loses_its_chosen_value() {
        let (t, mut w) = (targets(), Wanted::default());
        w.set_level(&t, "browser", 50);
        w.set_level(&t, "app:firefox", 30);
        w.forget(&t, "chrome");
        assert_eq!(w.of(&t, &list(&["chrome"])), Choice::default());
        assert_eq!(w.of(&t, &list(&["firefox"])).level, Some(30));
        assert_eq!(w.of(&t, &[]), Choice::default());
    }
}
