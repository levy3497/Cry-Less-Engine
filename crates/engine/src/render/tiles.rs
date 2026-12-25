//! Which lamps can reach each part of the screen, so that a pixel visits only those.

use glam::{Mat4, Vec3, Vec4Swizzles};

/// The parts across and down.
const GRID: [usize; 2] = [16, 9];

/// The place in the grid of a coordinate from -1 to 1.
fn part(at: f32, parts: usize) -> usize {
    (((at * 0.5 + 0.5) * parts as f32) as usize).min(parts - 1)
}

/// The columns and rows that the sphere of a lamp may cover, seen with `view`.
fn covered(view: Mat4, at: Vec3, range: f32) -> Option<[[usize; 2]; 2]> {
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    let mut behind = 0;
    // The box around the sphere, which covers no less than it.
    for corner in 0..8 {
        let side = |bit: i32| if corner & bit == 0 { -range } else { range };
        let p = view * (at + Vec3::new(side(1), side(2), side(4))).extend(1.0);
        if p.w <= 0.001 {
            behind += 1;
            continue;
        }
        let p = p.xy() / p.w;
        for i in 0..2 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    match behind {
        8 => return None,
        0 => {}
        // It goes through the plane of the eye: anywhere.
        _ => (low, high) = ([-1.0; 2], [1.0; 2]),
    }
    if (0..2).any(|i| high[i] < -1.0 || low[i] > 1.0) {
        return None;
    }
    // Rows count from the top, where y is 1.
    Some([
        [part(low[0], GRID[0]), part(high[0], GRID[0])],
        [part(-high[1], GRID[1]), part(-low[1], GRID[1])],
    ])
}

/// For `render.wgsl`: where the list of each part starts and how long it is, then
/// the lists, of the places of the lamps in `lamps`, each a centre and a range.
pub(super) fn tiles(view: Mat4, lamps: impl Iterator<Item = (Vec3, f32)>) -> Vec<u32> {
    let mut lists = vec![vec![]; GRID[0] * GRID[1]];
    for (i, (at, range)) in lamps.enumerate() {
        if let Some([columns, rows]) = covered(view, at, range) {
            for row in rows[0]..=rows[1] {
                for column in columns[0]..=columns[1] {
                    lists[row * GRID[0] + column].push(i as u32);
                }
            }
        }
    }
    let mut data = vec![];
    let mut start = (lists.len() * 2) as u32;
    for list in &lists {
        data.extend([start, list.len() as u32]);
        start += list.len() as u32;
    }
    data.extend(lists.concat());
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lit_point_on_screen_finds_its_lamp() {
        let view = glam::camera::rh::proj::directx::perspective(1.0, 1.6, 0.1, 100.0)
            * glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 4.0, 9.0), Vec3::ZERO, Vec3::Y);
        // Spread around and behind the eye, without a random source.
        let spread = |i: u32, step: f32, width: f32| (i as f32 * step).fract() * width;
        let lamps: Vec<_> = (0..300)
            .map(|i| {
                let at = Vec3::new(
                    spread(i, 0.618, 30.0) - 15.0,
                    spread(i, 0.414, 6.0) - 1.0,
                    spread(i, 0.732, 30.0) - 15.0,
                );
                (at, 0.2 + spread(i, 0.236, 3.0))
            })
            .collect();
        let data = tiles(view, lamps.iter().copied());
        let mut seen = 0;
        for (i, &(at, range)) in lamps.iter().enumerate() {
            for k in 0..64 {
                let way = Vec3::new(
                    spread(k, 0.618, 2.0) - 1.0,
                    spread(k, 0.414, 2.0) - 1.0,
                    spread(k, 0.732, 2.0) - 1.0,
                );
                let p = view * (at + way.normalize_or_zero() * range * 0.99).extend(1.0);
                if p.w <= 0.1 || p.x.abs() >= p.w || p.y.abs() >= p.w {
                    continue;
                }
                let tile = part(-p.y / p.w, GRID[1]) * GRID[0] + part(p.x / p.w, GRID[0]);
                let (start, count) = (data[tile * 2] as usize, data[tile * 2 + 1] as usize);
                assert!(data[start..start + count].contains(&(i as u32)), "lamp {i}");
                seen += 1;
            }
        }
        assert!(seen > 1000, "{seen}");
        // And it does cut: far from all lamps in each part.
        let listed = data.len() - GRID[0] * GRID[1] * 2;
        assert!(listed < 300 * GRID[0] * GRID[1] / 4, "{listed}");
    }
}
