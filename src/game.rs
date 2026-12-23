//! Directions and the fixed 60 Hz clock shared by every controller.
use serde::Deserialize;
use std::time::Duration;

const HZ: u128 = 60;
const NANOS: u128 = 1_000_000_000;
const MAX_CATCH_UP: u128 = 8;
pub const MAX_BATCH: u32 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Direction {
    #[serde(rename = "neutral")]
    Neutral,
    W,
    A,
    S,
    D,
    WA,
    WD,
    SA,
    SD,
}

impl Direction {
    pub fn axes(self) -> [i32; 2] {
        match self {
            Direction::Neutral => [0, 0],
            Direction::W => [0, -1],
            Direction::A => [-1, 0],
            Direction::S => [0, 1],
            Direction::D => [1, 0],
            Direction::WA => [-1, -1],
            Direction::WD => [1, -1],
            Direction::SA => [-1, 1],
            Direction::SD => [1, 1],
        }
    }
    /// One axis, for scenes without diagonal movement: the horizontal one wins.
    pub fn straight(self) -> Self {
        match self {
            Direction::WA | Direction::SA => Direction::A,
            Direction::WD | Direction::SD => Direction::D,
            other => other,
        }
    }
}
#[derive(Default)]
pub(crate) struct Clock {
    fraction: u128,
}

impl Clock {
    pub(crate) fn steps(&mut self, elapsed: Duration) -> u32 {
        let ticks = self.fraction + elapsed.as_nanos() * HZ;
        self.fraction = ticks % NANOS;
        (ticks / NANOS).min(MAX_CATCH_UP) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_up_caps_whole_steps_and_retains_only_the_fraction() {
        let mut clock = Clock::default();
        assert_eq!(clock.steps(Duration::from_millis(1_010)), 8);
        assert_eq!(clock.steps(Duration::from_millis(6)), 0);
        assert_eq!(clock.steps(Duration::from_millis(1)), 1);
        assert_eq!(clock.steps(Duration::ZERO), 0);
    }
}
