use serde::Deserialize;

// Configuration uses millimetres. Simulation uses sixtieths of a millimetre.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    min: [i32; 2],
    max: [i32; 2],
    // Heights relative to the flat floor at min X and max X.
    heights: [i32; 2],
}
impl Surface {
    fn valid(&self) -> bool {
        (0..2).all(|i| {
            self.min[i] >= -1000000
                && self.max[i] <= 1000000
                && self.min[i] < self.max[i]
                && (0..=100000).contains(&self.heights[i])
        }) && (self.heights[1] - self.heights[0]).abs() <= self.max[0] - self.min[0]
    }
    fn height(&self, p: [i64; 2]) -> i64 {
        let lo = self.min.map(|v| 60 * i64::from(v));
        let hi = self.max.map(|v| 60 * i64::from(v));
        if (0..2).any(|i| p[i] < lo[i] || p[i] >= hi[i]) {
            return 0;
        }
        let [a, b] = self.heights.map(|v| 60 * i64::from(v));
        a + (b - a) * (p[0] - lo[0]) / (hi[0] - lo[0])
    }
}
fn floor(s: &[Surface], p: [i64; 2]) -> i64 {
    s.iter().map(|v| v.height(p)).max().unwrap_or(0)
}
pub fn valid(s: &[Surface], start: [i64; 2], y: f32) -> bool {
    s.len() <= 32
        && s.iter()
            .all(|v| v.valid() && v.heights.iter().all(|h| y + *h as f32 / 1000. <= 1000.))
        && floor(s, start) == 0
}
pub fn slide(s: &[Surface], mut p: [i64; 2], target: [i64; 2]) -> ([i64; 2], i64) {
    if s.is_empty() {
        return (target, 0);
    }
    let mut height = floor(s, p);
    for axis in 0..2 {
        while p[axis] != target[axis] {
            let mut next = p;
            next[axis] += (target[axis] - p[axis]).clamp(-60, 60);
            let h = floor(s, next);
            if h - height > 250 * 60 {
                break;
            }
            height = h;
            p = next;
        }
    }
    (p, height)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sweep_corner_and_slide() {
        let walls = [
            Surface {
                min: [100, -500],
                max: [101, 500],
                heights: [3000; 2],
            },
            Surface {
                min: [-500, 200],
                max: [500, 201],
                heights: [251; 2],
            },
        ];
        assert!(!valid(&walls, [6000, 0], 0.));
        assert_eq!(
            slide(&walls, [0; 2], [60000, 60000]),
            ([99 * 60, 199 * 60], 0)
        );
        assert_eq!(slide(&walls, [0; 2], [60000, -6000]), ([99 * 60, -6000], 0));
    }
    #[test]
    fn step_ramp_and_return() {
        let s = [Surface {
            min: [100, -10],
            max: [1100, 10],
            heights: [250, 750],
        }];
        assert!(valid(&s, [0; 2], 0.));
        let (p, h) = slide(&s, [0; 2], [36000, 0]);
        assert_eq!(h, 500 * 60);
        assert_eq!(slide(&s, p, [0; 2]), ([0; 2], 0));
    }
}
