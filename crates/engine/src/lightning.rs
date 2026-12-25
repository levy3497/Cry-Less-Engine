//! Lightning bolts: the component and the broken line it draws.

use glam::Vec3;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

/// A bolt of lightning from the object's `Pos` to `to`, a broken line with short
/// forks that shines by itself, in the object's `Color` or a bluish white. It casts
/// no light or shadow: flash a lamp with it. Change `seed` to make it jump; remove
/// it to end it. With `Sky::bloom` it glows around.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lightning {
    /// Where it strikes, in the world.
    pub to: [f32; 3],
    /// How thick the trunk is, in metres.
    pub width: f32,
    /// Which shape of bolt; the same number, the same bolt.
    pub seed: u32,
}

impl Default for Lightning {
    fn default() -> Self {
        Self {
            to: [0.0; 3],
            width: 0.15,
            seed: 0,
        }
    }
}

/// Times the line is halved, each half moved aside.
const HALVINGS: u32 = 5;

impl Lightning {
    /// The straight pieces of the bolt that starts at `from`: both ends and how
    /// thick. The first 32 are the trunk, in order.
    pub(crate) fn pieces(&self, from: Vec3) -> Vec<(Vec3, Vec3, f32)> {
        let mut random = ChaCha8Rng::seed_from_u64(self.seed.into());
        let to = Vec3::from(self.to);
        let trunk = broken(&mut random, from, to, HALVINGS);
        let width = self.width.max(0.0);
        let mut out: Vec<_> = trunk.windows(2).map(|p| (p[0], p[1], width)).collect();
        // A fork now and then, on toward the ground and to a side.
        for at in (4..trunk.len() - 4).step_by(6) {
            let rest = to - trunk[at];
            let side = aside(&mut random, rest.normalize_or(Vec3::NEG_Y));
            let end = trunk[at] + rest * 0.3 + side * rest.length() * 0.25;
            let fork = broken(&mut random, trunk[at], end, 3);
            out.extend(fork.windows(2).map(|p| (p[0], p[1], width * 0.4)));
        }
        out
    }
}

/// A direction across `along`.
fn aside(random: &mut ChaCha8Rng, along: Vec3) -> Vec3 {
    let (a, b) = along.any_orthonormal_pair();
    let turn = random.random_range(0.0..std::f32::consts::TAU);
    a * turn.cos() + b * turn.sin()
}

fn broken(random: &mut ChaCha8Rng, from: Vec3, to: Vec3, halvings: u32) -> Vec<Vec3> {
    let mut points = vec![from, to];
    for _ in 0..halvings {
        let mut next = vec![points[0]];
        for pair in points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let along = (b - a).normalize_or(Vec3::NEG_Y);
            let moved = a.distance(b) * random.random_range(0.05..0.22);
            next.push((a + b) / 2.0 + aside(random, along) * moved);
            next.push(b);
        }
        points = next;
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bolt_goes_from_end_to_end_and_repeats() {
        let bolt = Lightning {
            to: [2.0, 0.0, 1.0],
            ..Default::default()
        };
        let from = Vec3::new(0.0, 30.0, 0.0);
        let pieces = bolt.pieces(from);
        assert_eq!(pieces, bolt.pieces(from));
        assert_eq!(pieces[0].0, from);
        assert_eq!(pieces[31].1, Vec3::from(bolt.to));
        assert!(pieces[..32].windows(2).all(|p| p[0].1 == p[1].0));
        assert!(pieces.len() > 32, "forks");
        let other = Lightning { seed: 1, ..bolt };
        assert_ne!(pieces, other.pieces(from));
    }
}
