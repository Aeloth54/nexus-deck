//! The music goes down while someone talks in a call, then comes back.

use std::time::{Duration, Instant};

/// A voice is above this; the noise of an open line is not.
const LOUD: f32 = 0.015;
/// How long after the last word the music comes back.
const REST: Duration = Duration::from_millis(1400);
/// Two looks in a row: a single one may be a click.
const SURE: u8 = 2;
/// The part of the way for each look: down in a third of a second, up in one and a half.
const DOWN: f32 = 0.16;
const UP: f32 = 0.034;

/// Who talks, what goes down, and how far.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hush {
    /// Executables, lowercase.
    pub voices: Vec<String>,
    pub quiet: Vec<String>,
    /// Percent of the volume chosen for each.
    pub to: u8,
}

/// How much of its volume the music has now.
pub(crate) struct Ear {
    loud: u8,
    heard: Option<Instant>,
    /// From 0 (all the way down) to 1 (its own volume).
    high: f32,
}

impl Default for Ear {
    fn default() -> Self {
        Self {
            loud: 0,
            heard: None,
            high: 1.0,
        }
    }
}

impl Ear {
    pub fn is_down(&self) -> bool {
        self.high < 1.0
    }

    /// Volumes are multiplied by this.
    pub fn part(&self, to: u8) -> f32 {
        let low = f32::from(to.min(100)) / 100.0;
        low + (1.0 - low) * self.high
    }

    /// `peak`: how loud the voices are now. `true` if the volumes have to move.
    pub fn listen(&mut self, peak: f32, now: Instant) -> bool {
        self.loud = if peak > LOUD {
            self.loud.saturating_add(1)
        } else {
            0
        };
        if self.loud >= SURE {
            self.heard = Some(now);
        }
        let talking = self.heard.is_some_and(|t| now.duration_since(t) < REST);
        let before = self.high;
        self.high = if talking {
            (self.high - DOWN).max(0.0)
        } else {
            (self.high + UP).min(1.0)
        };
        before != self.high
    }

    /// Still on its way: the next look has to come soon.
    pub fn is_moving(&self) -> bool {
        self.high > 0.0 && self.high < 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_down_with_a_voice_and_comes_back() {
        let (mut ear, start) = (Ear::default(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(!ear.listen(0.0, at(0)));
        assert!(!ear.listen(0.5, at(50)), "a click is not a voice");
        assert!(!ear.listen(0.0, at(100)));
        for i in 0..12 {
            ear.listen(0.3, at(150 + i * 50));
        }
        assert_eq!(ear.part(30), 0.3);
        assert!(!ear.is_moving() && ear.is_down());
        // A breath between two words.
        assert!(!ear.listen(0.0, at(1500)));
        assert!(ear.listen(0.0, at(2200)));
        for i in 0..40 {
            ear.listen(0.0, at(2250 + i * 50));
        }
        assert!(!ear.is_down());
        assert_eq!(ear.part(30), 1.0);
    }
}
