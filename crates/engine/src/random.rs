//! Random numbers that repeat: they come from a seed and are part of the saved
//! state, so the same seed and input always give the same game.

use crate::World;
use rand::distr::uniform::{SampleRange, SampleUniform};
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct Random(ChaCha8Rng);

impl Default for Random {
    fn default() -> Self {
        Self(ChaCha8Rng::seed_from_u64(0))
    }
}

impl World {
    /// Starts another sequence. Without it every run gets the same numbers.
    pub fn seed(&mut self, seed: u64) {
        self.random = Random(ChaCha8Rng::seed_from_u64(seed));
    }

    /// A number in the range: `random(1..=6)`, `random(-1.0..1.0)`. Panics when
    /// the range is empty.
    pub fn random<T: SampleUniform>(&mut self, range: impl SampleRange<T>) -> T {
        self.random.0.random_range(range)
    }

    /// True this often: 0 is never, 1 is always.
    pub fn chance(&mut self, probability: f64) -> bool {
        self.random.0.random_bool(probability.clamp(0.0, 1.0))
    }

    /// One of the items, each as likely as the others. None when there are none.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        items.choose(&mut self.random.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(w: &mut World) -> Vec<u32> {
        (0..50).map(|_| w.random(0..1000)).collect()
    }

    #[test]
    fn a_seed_repeats_its_numbers_and_another_one_does_not() {
        let mut w = World::default();
        let first = draw(&mut w);
        assert_eq!(first, draw(&mut World::default()));
        assert_ne!(first, draw(&mut w), "the sequence goes on");
        w.seed(7);
        let seven = draw(&mut w);
        assert_ne!(first, seven);
        w.seed(7);
        assert_eq!(seven, draw(&mut w));
    }

    #[test]
    fn numbers_stay_in_range_and_cover_it() {
        let mut w = World::default();
        let mut faces = [0; 6];
        for _ in 0..6000 {
            faces[w.random(1..=6usize) - 1] += 1;
            assert!((-1.0..1.0).contains(&w.random(-1.0..1.0f32)));
        }
        assert!(faces.iter().all(|n| (800..1200).contains(n)), "{faces:?}");
        let hits = (0..6000).filter(|_| w.chance(0.25)).count();
        assert!((1300..1700).contains(&hits), "{hits}");
        assert!(!w.chance(-1.0) && w.chance(2.0));
        let picked: Vec<_> = (0..50).filter_map(|_| w.pick(&['a', 'b'])).collect();
        assert!(picked.contains(&&'a') && picked.contains(&&'b'));
        assert_eq!(w.pick::<u8>(&[]), None);
    }
}
