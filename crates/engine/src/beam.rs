//! Beams: the component and the lines it draws.

use glam::Vec3;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// A line of light from the object's `Pos` to `to`, that shines by itself in the
/// object's `Color` or a bluish white: a laser, lightning, an electric arc, a
/// twisted stream, flying shots. It casts no light or shadow: put a lamp with it.
/// With `Sky::bloom` it glows around. Remove it to end it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beam {
    /// Where it ends, in the world.
    pub to: [f32; 3],
    /// How thick, in metres.
    pub width: f32,
    /// The width at the end, as a share of `width`: 1 is even, 0 ends in a point.
    pub tip: f32,
    /// How broken the line is: 0 straight, 1 as lightning.
    pub jagged: f32,
    /// Short branches along it, up to 32.
    pub forks: u32,
    /// How many lines side by side, up to 16; they differ by `jagged` and `twist`.
    pub strands: u32,
    /// How far from the middle the lines wind around it, in metres.
    pub twist: f32,
    /// How many times they go around from end to end.
    pub turns: f32,
    /// How high the middle rises, in metres; below 0 it hangs.
    pub bend: f32,
    /// Length of each dash, with a gap as long, in metres; 0 is whole.
    pub dash: f32,
    /// Metres a second that dashes and windings move toward `to`.
    pub speed: f32,
    /// New jagged shapes a second; 0 keeps still.
    pub flicker: f32,
    /// How much it shines.
    pub glow: f32,
    /// Which jagged shape; the same number, the same shape.
    pub seed: u32,
    /// Shines through this picture, from `World::load_image` or `load_sheet`: a
    /// chain, arrows, energy. It repeats every `width` metres, with its top toward
    /// `to`, and moves with `speed`; what is see-through in it is left out.
    #[serde(default)]
    pub image: Option<crate::Picture>,
}

impl Default for Beam {
    /// A straight, even line.
    fn default() -> Self {
        Self {
            to: [0.0; 3],
            width: 0.08,
            tip: 1.0,
            jagged: 0.0,
            forks: 0,
            strands: 1,
            twist: 0.0,
            turns: 0.0,
            bend: 0.0,
            dash: 0.0,
            speed: 0.0,
            flicker: 0.0,
            glow: 3.0,
            seed: 0,
            image: None,
        }
    }
}

impl Beam {
    /// A bolt of lightning that strikes `to`.
    pub fn lightning(to: [f32; 3]) -> Self {
        Self {
            to,
            width: 0.15,
            tip: 0.3,
            jagged: 1.0,
            forks: 4,
            ..Default::default()
        }
    }

    /// The straight pieces of the beam that starts at `from`, `time` seconds into
    /// the game: both ends and how thick.
    pub(crate) fn pieces(&self, from: Vec3, time: f64) -> Vec<(Vec3, Vec3, f32)> {
        let to = Vec3::from(self.to);
        let along = (to - from).normalize_or(Vec3::NEG_Y);
        let length = from.distance(to);
        let jag = (time * f64::from(self.flicker.max(0.0))) as u64;
        let mut random = ChaCha8Rng::seed_from_u64((u64::from(self.seed) << 32) ^ jag);
        let curved = self.jagged > 0.0 || self.twist != 0.0 || self.bend != 0.0;
        let steps = if curved {
            ((self.turns.abs() * 16.0) as u32)
                .clamp(32, 256)
                .next_power_of_two()
        } else if self.tip != 1.0 {
            16
        } else {
            1
        };
        let thick = |t: f32| (self.width * (1.0 + (self.tip - 1.0) * t)).max(0.0);
        let (side, other) = along.any_orthonormal_pair();
        let strands = self.strands.clamp(1, 16);
        let moved = (time * f64::from(self.speed)) as f32;
        let mut out = vec![];
        let mut trunk = vec![];
        for strand in 0..strands {
            let rough = noise(&mut random, along, length, steps, self.jagged);
            let points: Vec<Vec3> = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    let turned = self.turns * (t - moved / length.max(0.001));
                    let angle = TAU * (turned + strand as f32 / strands as f32);
                    // Both ends stay in place.
                    let wide = self.twist * (t.min(1.0 - t) * 8.0).min(1.0);
                    from.lerp(to, t)
                        + Vec3::Y * (self.bend * (PI * t).sin())
                        + (side * angle.cos() + other * angle.sin()) * wide
                        + rough[i as usize]
                })
                .collect();
            let mut far = 0.0;
            for (i, pair) in points.windows(2).enumerate() {
                let t = (i as f32 + 0.5) / steps as f32;
                dashed(
                    &mut out,
                    [pair[0], pair[1]],
                    thick(t),
                    self.dash,
                    far - moved,
                );
                far += pair[0].distance(pair[1]);
            }
            if strand == 0 {
                trunk = points;
            }
        }
        let forks = self.forks.min(32);
        for fork in 0..forks {
            let t = (fork as f32 + 1.0) / (forks as f32 + 1.0);
            let start = trunk[(t * steps as f32) as usize];
            let rest = to - start;
            let way = aside(&mut random, rest.normalize_or(Vec3::NEG_Y));
            let end = start + rest * 0.3 + way * rest.length() * 0.25;
            let toward = (end - start).normalize_or(Vec3::NEG_Y);
            let rough = noise(&mut random, toward, start.distance(end), 8, self.jagged);
            let points: Vec<Vec3> = (0..=8)
                .map(|i| start.lerp(end, i as f32 / 8.0) + rough[i])
                .collect();
            out.extend(points.windows(2).map(|p| (p[0], p[1], thick(t) * 0.4)));
        }
        out
    }
}

/// A piece cut into the dashes that show of it; `far` is how far along it starts.
fn dashed(out: &mut Vec<(Vec3, Vec3, f32)>, [a, b]: [Vec3; 2], width: f32, dash: f32, far: f32) {
    let length = a.distance(b);
    if dash <= 0.0 {
        out.push((a, b, width));
        return;
    }
    // Dashes under a centimetre would be too many pieces.
    let dash = dash.max(0.01);
    let mut at = -far.rem_euclid(dash * 2.0);
    while at < length {
        let [start, end] = [at.max(0.0), (at + dash).min(length)];
        if end > start {
            out.push((a.lerp(b, start / length), a.lerp(b, end / length), width));
        }
        at += dash * 2.0;
    }
}

/// A direction across `along`.
fn aside(random: &mut ChaCha8Rng, along: Vec3) -> Vec3 {
    let (a, b) = along.any_orthonormal_pair();
    let turn = random.random_range(0.0..TAU);
    a * turn.cos() + b * turn.sin()
}

/// How far each of `steps + 1` points of a line moves aside: the line is halved
/// again and again, each half moved, and both ends stay. `steps` is a power of 2.
fn noise(random: &mut ChaCha8Rng, along: Vec3, length: f32, steps: u32, jagged: f32) -> Vec<Vec3> {
    let mut moved = vec![Vec3::ZERO; steps as usize + 1];
    if jagged <= 0.0 {
        return moved;
    }
    let mut span = steps as usize;
    while span > 1 {
        let part = length * span as f32 / steps as f32;
        for start in (0..steps as usize).step_by(span) {
            let by = part * random.random_range(0.05..0.22) * jagged;
            let between = (moved[start] + moved[start + span]) / 2.0;
            moved[start + span / 2] = between + aside(random, along) * by;
        }
        span /= 2;
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: Vec3 = Vec3::new(0.0, 10.0, 0.0);

    #[test]
    fn a_beam_goes_from_end_to_end_in_every_shape() {
        let to = [8.0, 10.0, 0.0];
        let plain = Beam {
            to,
            ..Default::default()
        };
        assert_eq!(plain.pieces(FROM, 0.0), [(FROM, Vec3::from(to), 0.08)]);
        let shapes = [
            Beam::lightning(to),
            Beam {
                twist: 0.5,
                turns: 3.0,
                strands: 2,
                ..plain
            },
            Beam { bend: 2.0, ..plain },
        ];
        for (beam, last) in shapes.into_iter().zip([31, 63, 31]) {
            let pieces = beam.pieces(FROM, 0.0);
            assert_eq!(pieces, beam.pieces(FROM, 0.0));
            assert!(pieces[0].0.distance(FROM) < 0.001);
            assert!(pieces[last].1.distance(Vec3::from(to)) < 0.001, "{beam:?}");
        }
    }

    #[test]
    fn dashes_move_and_lightning_flickers() {
        let dashes = Beam {
            to: [8.0, 10.0, 0.0],
            dash: 1.0,
            speed: 1.0,
            ..Default::default()
        };
        assert_eq!(dashes.pieces(FROM, 0.0).len(), 4);
        assert_ne!(dashes.pieces(FROM, 0.0), dashes.pieces(FROM, 0.5));
        let bolt = Beam {
            flicker: 10.0,
            ..Beam::lightning([0.0; 3])
        };
        assert_eq!(bolt.pieces(FROM, 0.0), bolt.pieces(FROM, 0.05));
        assert_ne!(bolt.pieces(FROM, 0.0), bolt.pieces(FROM, 0.2));
    }
}
