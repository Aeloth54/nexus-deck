//! Keeps gaps in a fader's contact away from the volumes.
//!
//! When the ground side of a fader opens, its value shoots to the top and stays there until the
//! contact is back: for a moment, or for as long as the lever is pushed sideways. A lever moved by
//! hand passes through the values in between, even when it is fast.

use std::time::{Duration, Instant};

/// The gaps measured on a real board last up to 153 ms.
pub const WAIT: Duration = Duration::from_millis(250);
/// After a longer jump the volume goes there one point at a time: it can still be a gap.
const PACE: Duration = Duration::from_millis(20);
/// A longer step than this, between two readings, is a jump.
const JUMP: u8 = 25;
/// Where an open contact ends up. A shorter step is enough to be a jump there.
const TOP: u8 = 97;
const JUMP_TO_TOP: u8 = 4;
/// From here up the end of a real movement and a gap look the same: a top that lasts is believed.
const NEAR_TOP: u8 = 85;
/// Readings further apart than this are not one movement.
const MOVING: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, Default)]
pub struct Steady {
    good: Option<u8>,
    held: Option<Jump>,
    /// The last two steps, when they went up, and the time of the last one.
    rising: [u8; 2],
    last: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
struct Jump {
    /// Where the fader was. `None`: nobody knows, it was the first reading.
    from: Option<u8>,
    to: u8,
    since: Instant,
}

impl Steady {
    /// The value to use now, if there is one.
    pub fn read(&mut self, value: u8, now: Instant) -> Option<u8> {
        let from = self.held.map_or(self.good, |jump| jump.from);
        // While the volume is on its way, both ends are good: the contact is back, or the lever is
        // where the volume is now.
        if !jumps(self.good, value) || !jumps(from, value) || self.climbing(value, now) {
            self.follow(value, now);
            return Some(value);
        }
        // A gap that ends far from where it began: the time counts from here.
        let same = self.held.filter(|jump| (jump.to >= TOP) == (value >= TOP));
        self.held = Some(Jump {
            from,
            to: value,
            since: same.map_or(now, |jump| jump.since),
        });
        self.due(now)
    }

    fn follow(&mut self, value: u8, now: Instant) {
        let moving = self.last.is_some_and(|last| now - last <= MOVING);
        let up = self.good.map_or(0, |good| value.saturating_sub(good));
        self.rising = [if moving { self.rising[1] } else { 0 }, up];
        self.last = Some(now);
        self.held = None;
        self.good = Some(value);
    }

    /// The lever was already on its way to the top, about as fast as this last step.
    fn climbing(&self, value: u8, now: Instant) -> bool {
        let (Some(good), Some(last)) = (self.good, self.last) else {
            return false;
        };
        let step = value.saturating_sub(good);
        value >= TOP
            && self.held.is_none()
            && now - last <= MOVING
            && self.rising.iter().all(|&up| up.saturating_mul(2) >= step)
    }

    /// Follows a jump that lasted. The Pico is silent while the lever stands still, so this has to
    /// be asked now and then.
    pub fn due(&mut self, now: Instant) -> Option<u8> {
        let Jump { from, to, since } = self.held?;
        // An open contact, however long it lasts.
        if to >= TOP && from.is_some_and(|from| from < NEAR_TOP) {
            return None;
        }
        let late = now.duration_since(since).checked_sub(WAIT)?;
        let next = match self.good {
            None => to,
            Some(good) if late >= PACE => {
                // The next point waits its own turn.
                self.held = self.held.map(|jump| Jump {
                    since: now - WAIT,
                    ..jump
                });
                if to > good {
                    good + 1
                } else {
                    good.saturating_sub(1).max(to)
                }
            }
            Some(_) => return None,
        };
        if next == to {
            self.held = None;
        }
        self.good = Some(next);
        Some(next)
    }
}

fn jumps(from: Option<u8>, to: u8) -> bool {
    match from {
        // The first reading can fall in a gap too.
        None => to >= TOP,
        Some(from) => {
            let step = to.abs_diff(from);
            step > JUMP || (to >= TOP && to > from && step > JUMP_TO_TOP)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Readings as (ms, value), asking every 5 ms in between. Reports what reaches the volume.
    fn play(readings: &[(u64, u8)], until: u64) -> Vec<(u64, u8)> {
        let start = Instant::now();
        let mut fader = Steady::default();
        let mut out = Vec::new();
        for ms in 0..=until {
            let now = start + Duration::from_millis(ms);
            for (_, value) in readings.iter().filter(|r| r.0 == ms) {
                out.extend(fader.read(*value, now).map(|v| (ms, v)));
            }
            if ms % 5 == 0 {
                out.extend(fader.due(now).map(|v| (ms, v)));
            }
        }
        out
    }

    #[test]
    fn the_gaps_measured_on_the_board_never_reach_the_volume() {
        for gap in [9, 13, 17, 27, 40, 101, 118, 153] {
            for from in [0, 30, 60, 80] {
                // The edge of a gap can be read halfway.
                let half = from + (99 - from) / 2;
                let said = [
                    (0, from),
                    (100, half),
                    (102, 99),
                    (100 + gap, from + 2),
                    (400, from + 4),
                ];
                let out = play(&said, 1000);
                assert!(
                    out.iter().all(|o| o.1 <= half.min(from + JUMP)),
                    "{gap} ms from {from}: {out:?}"
                );
                assert_eq!(out.last(), Some(&(400, from + 4)));
            }
        }
    }

    #[test]
    fn many_gaps_in_a_row_do_not_add_up() {
        let mut said = vec![(0, 10)];
        for i in 1..20 {
            said.push((i * 60, 99));
            said.push((i * 60 + 40, 10));
        }
        assert!(play(&said, 2000).iter().all(|o| o.1 == 10));
    }

    #[test]
    fn a_fast_movement_is_followed_at_once() {
        for (length, every) in [(100, 10), (50, 5), (50, 10)] {
            for down in [false, true] {
                let said: Vec<_> = (0..=length / every)
                    .map(|i| {
                        let up = (i * every * 100 / length) as u8;
                        (i * every, if down { 100 - up } else { up })
                    })
                    .collect();
                let out = play(&said, 1000);
                let end = said[said.len() - 1].1;
                let last = out[out.len() - 1];
                assert_eq!(last.1, end);
                assert!(last.0 <= length + 300, "{out:?}");
                // Only a reading at the top waits: the first going down, the last going up.
                for reading in said.iter().filter(|r| r.1 < TOP) {
                    assert!(out.contains(reading), "{length} ms every {every}: {out:?}");
                }
            }
        }
    }

    #[test]
    fn a_jump_to_a_real_position_is_followed_one_point_at_a_time() {
        for (from, to) in [(5, 80), (90, 20)] {
            let out = play(&[(0, from), (100, to)], 3000);
            assert_eq!(out[0], (0, from));
            assert!(out[1].0 >= 350, "{out:?}");
            assert!(
                out.windows(2)
                    .all(|w| w[0].1.abs_diff(w[1].1) == 1 && w[1].0 - w[0].0 >= 20)
            );
            assert_eq!(out.last().map(|o| o.1), Some(to));
        }
    }

    #[test]
    fn a_lever_pushed_sideways_does_not_move_the_volume_however_long() {
        for from in [0, 32, 60, 84] {
            for gap in [300, 1500, 9000] {
                let said = [(0, from), (500, 99), (520, 100), (500 + gap, from + 1)];
                let out = play(&said, 10_000);
                assert_eq!(out, [(0, from), (500 + gap, from + 1)]);
            }
        }
    }

    #[test]
    fn a_gap_during_a_slow_movement_is_ignored_too() {
        let mut said: Vec<_> = (0..40).map(|i| (i * 20, 20 + i as u8)).collect();
        said.extend([(800, 99), (3000, 62), (3020, 63)]);
        let out = play(&said, 5000);
        assert!(out.iter().all(|o| o.1 <= 63), "{out:?}");
        assert_eq!(out.last(), Some(&(3020, 63)));
    }

    #[test]
    fn a_lever_moved_during_a_gap_is_found_again() {
        let out = play(&[(0, 20), (100, 99), (2000, 70)], 5000);
        assert!(out[1].0 >= 2250, "{out:?}");
        assert_eq!(out.last().map(|o| o.1), Some(70));
    }

    #[test]
    fn a_lever_that_moves_during_the_climb_is_followed_at_once() {
        let out = play(&[(0, 20), (100, 80), (800, 60), (850, 55)], 3000);
        assert_eq!(out[out.len() - 1], (850, 55));
    }

    #[test]
    fn a_gap_at_the_first_reading_is_not_believed() {
        assert_eq!(play(&[(0, 99), (120, 40)], 1000), [(120, 40)]);
        assert_eq!(play(&[(0, 100)], 1000), [(250, 100)]);
    }
}
