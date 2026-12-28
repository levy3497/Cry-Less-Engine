//! Which lamps can reach each part of the screen, so that a pixel visits only those.

use glam::{Mat4, Vec3, Vec4Swizzles};

/// The parts across and down.
const GRID: [usize; 2] = [16, 9];
const PARTS: usize = GRID[0] * GRID[1];
/// The shells around the eye that each part of the screen is also cut in, each
/// twice as deep as the one before; `render.wgsl` has the same.
const SHELLS: usize = 8;

/// The shell of a point this far from the eye.
fn shell(away: f32) -> usize {
    (away.max(1.0).log2() as usize).min(SHELLS - 1)
}

/// The starts and lengths of `lists`, then the lists.
fn listed(lists: &[Vec<u32>]) -> Vec<u32> {
    let mut data = vec![];
    let mut start = (lists.len() * 2) as u32;
    for list in lists {
        data.extend([start, list.len() as u32]);
        start += list.len() as u32;
    }
    data.extend(lists.concat());
    data
}

/// The same as `layered`, with every one of `count` lamps in every list.
#[cfg(feature = "effects")]
pub(super) fn everywhere(count: u32) -> Vec<u32> {
    let lists = PARTS * (SHELLS + 1);
    let mut data: Vec<u32> = (0..lists).flat_map(|_| [lists as u32 * 2, count]).collect();
    data.extend(0..count);
    data
}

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
    let mut lists = vec![vec![]; PARTS];
    for (i, (at, range)) in lamps.enumerate() {
        if let Some([columns, rows]) = covered(view, at, range) {
            for row in rows[0]..=rows[1] {
                for column in columns[0]..=columns[1] {
                    lists[row * GRID[0] + column].push(i as u32);
                }
            }
        }
    }
    listed(&lists)
}

/// As `tiles`, for what lies between the eye and a surface, then one list for each
/// shell of each part, for the surface itself.
pub(super) fn layered(view: Mat4, eye: Vec3, lamps: impl Iterator<Item = (Vec3, f32)>) -> Vec<u32> {
    let mut lists = vec![vec![]; PARTS * (SHELLS + 1)];
    for (i, (at, range)) in lamps.enumerate() {
        if let Some([columns, rows]) = covered(view, at, range) {
            let away = eye.distance(at);
            // A little wider, for rounding.
            let reach = range * 1.001 + 0.01;
            for row in rows[0]..=rows[1] {
                for column in columns[0]..=columns[1] {
                    let part = row * GRID[0] + column;
                    lists[part].push(i as u32);
                    for k in shell(away - reach)..=shell(away + reach) {
                        lists[PARTS + part * SHELLS + k].push(i as u32);
                    }
                }
            }
        }
    }
    listed(&lists)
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
        let eye = Vec3::new(0.0, 4.0, 9.0);
        let data = layered(view, eye, lamps.iter().copied());
        let holds = |list: usize, i: usize| {
            let (start, count) = (data[list * 2] as usize, data[list * 2 + 1] as usize);
            data[start..start + count].contains(&(i as u32))
        };
        let (mut seen, mut near) = (0, 0);
        for (i, &(at, range)) in lamps.iter().enumerate() {
            for k in 0..64 {
                let way = Vec3::new(
                    spread(k, 0.618, 2.0) - 1.0,
                    spread(k, 0.414, 2.0) - 1.0,
                    spread(k, 0.732, 2.0) - 1.0,
                );
                let p = view * (at + way.normalize_or_zero() * range * 0.99).extend(1.0);
                let point = at + way.normalize_or_zero() * range * 0.99;
                if p.w <= 0.1 || p.x.abs() >= p.w || p.y.abs() >= p.w {
                    continue;
                }
                let tile = part(-p.y / p.w, GRID[1]) * GRID[0] + part(p.x / p.w, GRID[0]);
                assert!(holds(tile, i), "lamp {i}");
                let part = PARTS + tile * SHELLS + shell(eye.distance(point));
                assert!(holds(part, i), "lamp {i}");
                near += data[part * 2 + 1];
                seen += 1;
            }
        }
        assert!(seen > 1000, "{seen}");
        // And it does cut: far from all lamps in each part.
        let whole: u32 = (0..PARTS).map(|i| data[i * 2 + 1]).sum();
        assert!(whole < 300 * PARTS as u32 / 4, "{whole}");
        // The shells cut more.
        assert!(
            near / seen < whole / PARTS as u32 * 4,
            "{near} {seen} {whole}"
        );
    }
}
