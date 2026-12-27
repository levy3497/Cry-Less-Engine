//! Generated ground. The component holds only the recipe; the drawn mesh, the
//! physics heightfield and `World::ground` all take their heights from it.

use crate::{Id, Pos, World};
use glam::Vec3;
use noise_functions::{Noise, OpenSimplex2};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// At this limit the mesh takes about 4 MB of GPU memory.
const MAX_CELLS: u32 = 256;
/// Cells along each side of a block, the piece that is drawn or left out whole.
pub(crate) const BLOCK: usize = 32;
const SIDE: usize = BLOCK + 1;
/// Corners of the cells of a block. In `Terrain::mesh`, its skirts follow them.
const CORNERS: usize = SIDE * SIDE;
/// Vertices of each block in `Terrain::mesh`.
pub(crate) const BLOCK_VERTICES: usize = CORNERS + 4 * SIDE;
/// Levels of detail: how many cells the side of a drawn cell spans.
pub(crate) const STEPS: [usize; 4] = [1, 2, 4, 8];
// shortcut: the oldest recipe leaves first; raise it if a game shows more terrains.
const REMEMBERED: usize = 64;

/// The boxes around the blocks of a terrain, from its center.
type Blocks = Rc<[[Vec3; 2]]>;

thread_local! {
    /// Blocks of the last recipes, so that `describe` and `query` make no heights.
    static BLOCKS: RefCell<Vec<(Terrain, Blocks)>> = const { RefCell::new(vec![]) };
}

/// Heights and colors of the game, one for each corner of the cells: there are
/// `cells + 1` corners along each side, all along +Z first, then along +X.
#[derive(Debug, Serialize, Deserialize)]
pub struct Map {
    /// Meters above `Pos`, from 0 to 500.
    pub heights: Vec<f32>,
    /// Red, green and blue from 0 to 1. Empty keeps the built-in colors.
    pub colors: Vec<[f32; 3]>,
}

impl Map {
    /// The heights, with the built-in colors.
    pub fn new(heights: Vec<f32>) -> Arc<Self> {
        Arc::new(Self {
            heights,
            colors: vec![],
        })
    }
}

/// Copies of one terrain share the map, and are told equal without reading it.
impl PartialEq for Map {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other) || (self.heights == other.heights && self.colors == other.colors)
    }
}

/// Solid ground centered on `Pos`, which is at its lowest level. `Shape` and
/// `Rotation` on the same object are ignored; `Color` tints it. Values out of
/// range panic with the field's name.
///
/// The same values give the same heights, bit for bit, on Windows and Linux:
/// the noise only adds and multiplies, and a test in CI pins the result on both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terrain {
    pub seed: i32,
    /// Side of the square, from 1 to 2000.
    pub size: f32,
    /// Cells along each side, from 1 to 256.
    pub cells: u32,
    /// Highest possible point above `Pos`, from 0 to 500.
    pub height: f32,
    /// Rough distance between the largest hills, from 1 to 10000.
    pub hills: f32,
    /// Layers of ever smaller hills, from 1 to 8.
    pub octaves: u32,
    /// Strength of each layer relative to the one before, from 0 to 1.
    pub roughness: f32,
    /// Where in the generated land the center sits, in meters along X and Z. Two
    /// squares of the same recipe side by side meet when each has its `Pos` here.
    #[serde(default)]
    pub origin: [f32; 2],
    /// Ground of the game, in place of the generated one. `seed`, `height`,
    /// `hills`, `octaves` and `roughness` then change nothing.
    // shortcut: `query` and saved games carry every corner; keep the map by name
    // if that gets too large.
    pub map: Option<Arc<Map>>,
}

impl Default for Terrain {
    fn default() -> Self {
        Self {
            seed: 1,
            size: 100.0,
            cells: 100,
            height: 10.0,
            hills: 50.0,
            octaves: 4,
            roughness: 0.4,
            origin: [0.0; 2],
            map: None,
        }
    }
}

/// Heights at the corners of the cells, all along +Z first, then along +X.
pub(crate) struct Heights {
    pub side: usize,
    pub values: Vec<f32>,
}

impl Terrain {
    #[track_caller]
    fn check(&self) {
        for (field, ok, range) in [
            ("size", (1.0..=2000.0).contains(&self.size), "1..=2000"),
            ("cells", (1..=MAX_CELLS).contains(&self.cells), "1..=256"),
            ("height", (0.0..=500.0).contains(&self.height), "0..=500"),
            ("hills", (1.0..=10000.0).contains(&self.hills), "1..=10000"),
            ("octaves", (1..=8).contains(&self.octaves), "1..=8"),
            ("roughness", (0.0..=1.0).contains(&self.roughness), "0..=1"),
        ] {
            // Not the whole terrain: a map would bury the message.
            assert!(ok, "Terrain: `{field}` must be {range}");
        }
        let Some(map) = &self.map else {
            return;
        };
        let corners = (self.cells as usize + 1).pow(2);
        let bad = map.heights.iter().position(|v| !(0.0..=500.0).contains(v));
        assert!(
            map.heights.len() == corners && bad.is_none(),
            "Terrain: `map.heights` must be {corners} values in 0..=500; there are {}{}",
            map.heights.len(),
            bad.map_or(String::new(), |i| format!(
                ", and number {i} is {}",
                map.heights[i]
            ))
        );
        assert!(
            map.colors.is_empty() || map.colors.len() == corners,
            "Terrain: `map.colors` must be empty or {corners} colors"
        );
    }

    /// From -1 to 1. The only place that knows the noise library.
    fn noise(&self, x: f32, z: f32) -> f32 {
        OpenSimplex2
            .fbm(self.octaves, self.roughness, 2.0)
            .seed(self.seed)
            .frequency(1.0 / self.hills)
            .sample2([x, z])
    }

    /// Distance from the center to a line of corners.
    fn line(&self, i: usize) -> f32 {
        (i as f32 / self.cells as f32 - 0.5) * self.size
    }

    /// Height of a corner above `Pos`.
    fn corner(&self, x: usize, z: usize) -> f32 {
        if let Some(map) = &self.map {
            return map.heights[x * (self.cells as usize + 1) + z];
        }
        self.generated(x as f32, z as f32)
    }

    /// The noise at a corner, which may be one past the sides.
    fn generated(&self, x: f32, z: f32) -> f32 {
        let at = |i: f32| (i / self.cells as f32 - 0.5) * self.size;
        let n = self.noise(at(x) + self.origin[0], at(z) + self.origin[1]);
        (n * 0.5 + 0.5).clamp(0.0, 1.0) * self.height
    }

    /// From the corner before to the one after along each axis. Generated land
    /// goes on past its sides, so two that meet light the same along the seam.
    fn slopes(&self, heights: &Heights, x: usize, z: usize) -> (Vec3, Vec3) {
        let last = heights.side - 1;
        if self.map.is_none() && (x == 0 || x == last || z == 0 || z == last) {
            let [x, z] = [x as f32, z as f32];
            let cell = 2.0 * self.size / self.cells as f32;
            let across = self.generated(x + 1.0, z) - self.generated(x - 1.0, z);
            let along = self.generated(x, z + 1.0) - self.generated(x, z - 1.0);
            return (Vec3::new(cell, across, 0.0), Vec3::new(0.0, along, cell));
        }
        let at = |x: usize, z: usize| self.point(heights, x * heights.side + z);
        let across = at((x + 1).min(last), z) - at(x.saturating_sub(1), z);
        let along = at(x, (z + 1).min(last)) - at(x, z.saturating_sub(1));
        (across, along)
    }

    #[track_caller]
    pub(crate) fn heights(&self) -> Heights {
        self.check();
        let side = self.cells as usize + 1;
        let values = (0..side * side)
            .map(|i| self.corner(i / side, i % side))
            .collect();
        Heights { side, values }
    }

    /// Height above `Pos` at a distance from the center; none outside.
    #[track_caller]
    fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        self.check();
        let last = self.cells as f32;
        let [x, z] = [x, z].map(|v| (v / self.size + 0.5) * last);
        if !(0.0..=last).contains(&x) || !(0.0..=last).contains(&z) {
            return None;
        }
        let [i, j] = [x, z].map(|v| (v as usize).min(self.cells as usize - 1));
        let (u, v) = (x - i as f32, z - j as f32);
        let at = |x, z| self.corner(i + x, j + z);
        let (along_x, along_z) = (at(1, 0), at(0, 1));
        // The two triangles of a cell, split as in `triangles`.
        Some(if u + v <= 1.0 {
            let base = at(0, 0);
            base + (along_x - base) * u + (along_z - base) * v
        } else {
            let base = at(1, 1);
            base + (along_z - base) * (1.0 - u) + (along_x - base) * (1.0 - v)
        })
    }

    /// Corners of every triangle, as indices into `Heights::values`. The split is
    /// the one of Parry's heightfield: from +Z to +X.
    fn triangles(&self) -> impl Iterator<Item = [usize; 3]> {
        let cells = self.cells as usize;
        let side = cells + 1;
        (0..cells * cells).flat_map(move |cell| {
            let here = cell / cells * side + cell % cells;
            let (along_x, along_z) = (here + side, here + 1);
            [[here, along_z, along_x], [along_z, along_x + 1, along_x]]
        })
    }

    fn point(&self, heights: &Heights, i: usize) -> Vec3 {
        let (x, z) = (i / heights.side, i % heights.side);
        Vec3::new(self.line(x), heights.values[i], self.line(z))
    }

    /// Triangles around the center, as `describe` projects them.
    pub(crate) fn faces(&self) -> impl Iterator<Item = [Vec3; 3]> {
        let heights = self.heights();
        self.triangles()
            .map(move |t| t.map(|i| self.point(&heights, i)))
    }

    /// First corner of every block, all along +Z first, then along +X.
    fn block_starts(&self) -> impl Iterator<Item = [usize; 2]> {
        let starts = || (0..self.cells as usize).step_by(BLOCK);
        starts().flat_map(move |x| starts().map(move |z| [x, z]))
    }

    /// The box around each block, in the order of `mesh`.
    #[track_caller]
    pub(crate) fn blocks(&self) -> Blocks {
        let known = BLOCKS.with_borrow(|all| {
            let found = all.iter().find(|(terrain, _)| terrain == self);
            found.map(|(_, blocks)| blocks.clone())
        });
        if let Some(blocks) = known {
            return blocks;
        }
        let heights = self.heights();
        let last = self.cells as usize;
        let blocks: Blocks = self
            .block_starts()
            .map(|[x, z]| {
                let (end_x, end_z) = ((x + BLOCK).min(last), (z + BLOCK).min(last));
                let (low, high) = (x..=end_x)
                    .flat_map(|x| &heights.values[x * heights.side..][z..=end_z])
                    .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                [
                    Vec3::new(self.line(x), low, self.line(z)),
                    Vec3::new(self.line(end_x), high, self.line(end_z)),
                ]
            })
            .collect();
        BLOCKS.with_borrow_mut(|all| {
            if all.len() == REMEMBERED {
                all.remove(0);
            }
            all.push((self.clone(), blocks.clone()));
        });
        blocks
    }

    /// Vertices as the renderer reads them, `BLOCK_VERTICES` for each block.
    /// Blocks repeat the corners that they share. One cut short by the end of the
    /// terrain repeats its last corners, so that `block_indices` serves them all.
    /// Under each side that joins another block hangs a skirt: it hides the crack
    /// between two levels of detail.
    pub(crate) fn mesh(&self) -> Vec<f32> {
        let heights = self.heights();
        let last = heights.side - 1;
        // What the built-in colors call the top.
        let top = match &self.map {
            Some(_) => heights.values.iter().copied().fold(0.0, f32::max),
            None => self.height,
        };
        let corners: Vec<[f32; crate::render::VERTEX_FLOATS]> = (0..heights.values.len())
            .map(|i| {
                let (x, z) = (i / heights.side, i % heights.side);
                let at = |x: usize, z: usize| self.point(&heights, x * heights.side + z);
                let (across, along) = self.slopes(&heights, x, z);
                let n = along.cross(across).normalize();
                let p = at(x, z);
                let given = self.map.as_ref().and_then(|map| map.colors.get(i));
                let [r, g, b] = given
                    .copied()
                    .unwrap_or_else(|| color(p.y / top.max(f32::EPSILON), n.y).to_array());
                [p.x, p.y, p.z, n.x, n.y, n.z, 0.0, 0.0, r, g, b, 1.0]
            })
            .collect();
        let mut out = vec![];
        for [x, z] in self.block_starts() {
            let index = |i: usize, j: usize| (x + i).min(last) * heights.side + (z + j).min(last);
            out.extend((0..CORNERS).flat_map(|i| corners[index(i / SIDE, i % SIDE)]));
            let outer = [x == 0, x + BLOCK >= last, z == 0, z + BLOCK >= last];
            for (side, outer) in outer.into_iter().enumerate() {
                let top: [_; SIDE] = std::array::from_fn(|k| {
                    let [i, j] = on_side(side, k);
                    corners[index(i, j)]
                });
                let length = last - [z, x][side / 2];
                // Also over the pinholes where a corner meets the middle of an edge.
                let margin = self.size / self.cells as f32 * 0.1;
                let depth = if outer {
                    0.0
                } else {
                    largest_gap(&top.map(|v| v[1])[..=length.min(BLOCK)]) + margin
                };
                for mut vertex in top {
                    vertex[1] -= depth;
                    out.extend(vertex);
                }
            }
        }
        out
    }
}

/// The place in its block of the corner `k` of a side: -X, +X, -Z and +Z.
fn on_side(side: usize, k: usize) -> [usize; 2] {
    [[0, k], [BLOCK, k], [k, 0], [k, BLOCK]][side]
}

/// The most that two levels of detail differ along a side with these heights.
fn largest_gap(heights: &[f32]) -> f32 {
    let last = heights.len() - 1;
    let gap = |i: usize| {
        let levels = STEPS.map(|step| {
            let from = i / step * step;
            let to = (from + step).min(last);
            let along = (i - from) as f32 / (to - from).max(1) as f32;
            heights[from] + (heights[to] - heights[from]) * along
        });
        levels.into_iter().fold(f32::MIN, f32::max) - levels.into_iter().fold(f32::MAX, f32::min)
    };
    // Between two corners every level is straight, so the most is at a corner.
    (0..=last).map(gap).fold(0.0, f32::max)
}

/// The triangles of a block and its skirts, and which of them each level draws.
/// Those of the ground are split as in `Terrain::triangles`.
pub(crate) fn block_indices() -> (Vec<u16>, [Range<u32>; 4]) {
    let mut out = vec![];
    let levels = STEPS.map(|step| {
        let start = out.len() as u32;
        let starts = || (0..BLOCK).step_by(step);
        for here in starts().flat_map(|x| starts().map(move |z| x * SIDE + z)) {
            let (along_x, along_z) = (here + step * SIDE, here + step);
            out.extend([here, along_z, along_x, along_z, along_x + step, along_x]);
        }
        for (side, k) in (0..4).flat_map(|side| starts().map(move |k| (side, k))) {
            let [a, b] = [k, k + step].map(|k| {
                let [i, j] = on_side(side, k);
                i * SIDE + j
            });
            let [under_a, under_b] = [k, k + step].map(|k| CORNERS + side * SIDE + k);
            // Facing away from the block, from where a crack is seen.
            let [a, b, under_a, under_b] = if matches!(side, 0 | 3) {
                [a, b, under_a, under_b]
            } else {
                [b, a, under_b, under_a]
            };
            out.extend([b, a, under_a, b, under_a, under_b]);
        }
        start..out.len() as u32
    });
    (out.into_iter().map(|i| i as u16).collect(), levels)
}

/// Grass low, dry grass higher, snow on top, and rock where it is steep.
/// `level` goes from 0 to 1; `up` is the vertical part of the normal.
fn color(level: f32, up: f32) -> Vec3 {
    let blend = |from: f32, to: f32, v: f32| ((v - from) / (to - from)).clamp(0.0, 1.0);
    let ground = Vec3::new(0.24, 0.42, 0.16)
        .lerp(Vec3::new(0.5, 0.46, 0.28), blend(0.35, 0.6, level))
        .lerp(Vec3::new(0.92, 0.94, 0.96), blend(0.7, 0.8, level));
    Vec3::new(0.4, 0.37, 0.34).lerp(ground, blend(0.7, 0.85, up))
}

impl World {
    /// Height of the terrain at a place, to put objects on it: the highest when
    /// several overlap, none outside. It works during setup; for other solids,
    /// use `ray`.
    #[track_caller]
    pub fn ground(&self, x: f32, z: f32) -> Option<f32> {
        self.each::<Terrain>()
            .into_iter()
            .filter_map(|(id, terrain)| {
                let Pos(at) = self.get(id)?;
                Some(at[1] + terrain.height_at(x - at[0], z - at[2])?)
            })
            .max_by(f32::total_cmp)
    }

    /// The box around a terrain.
    pub(crate) fn terrain_bounds(&self, id: Id) -> Option<[[f32; 3]; 2]> {
        let terrain = self.get::<Terrain>(id)?;
        let Pos([x, y, z]) = self.get(id)?;
        let half = terrain.size / 2.0;
        let (low, high) = terrain
            .blocks()
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), [low, high]| {
                (l.min(low.y), h.max(high.y))
            });
        Some([
            [x - half, y + low, z - half],
            [x + half, y + high, z + half],
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Collider, Game, Name, Shape, Walker};
    use serde_json::json;

    /// A steep and small land, off the origin, so every sign and axis matters.
    const LAND: Terrain = Terrain {
        seed: 7,
        size: 40.0,
        cells: 32,
        height: 8.0,
        hills: 18.0,
        octaves: 3,
        roughness: 0.4,
        origin: [0.0; 2],
        map: None,
    };
    const AT: [f32; 3] = [5.0, -2.0, 11.0];

    fn game(more: impl FnOnce(&mut World)) -> Game {
        Game::new()
            .setup(crate::lit)
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                w.spawn((Name("land".into()), Pos(AT), LAND));
                more(w);
            })
    }

    fn run(g: &mut Game, steps: u32) {
        g.handle(&json!({"op": "step", "n": steps}));
    }

    const FLOATS: usize = crate::render::VERTEX_FLOATS;

    /// Height of the drawn triangle over a place, from the vertices sent to the GPU.
    fn drawn(mesh: &[f32], x: f32, z: f32) -> f32 {
        let (indices, levels) = block_indices();
        let indices = &indices[..levels[0].end as usize];
        mesh.chunks(BLOCK_VERTICES * FLOATS)
            .flat_map(|block| indices.chunks(3).map(move |t| (block, t)))
            .find_map(|(block, t)| {
                let [a, b, c] =
                    [0, 1, 2].map(|i| Vec3::from_slice(&block[usize::from(t[i]) * FLOATS..]));
                let n = (b - a).cross(c - a);
                // A skirt, or past the end of the terrain in a block cut short.
                if n.y == 0.0 {
                    return None;
                }
                assert!(n.y > 0.0, "every triangle faces up");
                let p = Vec3::new(x, 0.0, z);
                let inside = [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|(from, to)| (*to - *from).cross(p - *from).y >= -1e-3);
                inside.then_some(a.y - (n.x * (x - a.x) + n.z * (z - a.z)) / n.y)
            })
            .unwrap()
    }

    #[test]
    fn drawn_physical_and_reported_heights_agree() {
        let mut g = game(|_| {});
        run(&mut g, 1);
        let mesh = LAND.mesh();
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for i in 0..400 {
            // Irregular steps reach both triangles of many cells.
            let x = (i as f32 * 0.618_034).fract() * 39.8 - 19.9;
            let z = (i as f32 * 0.754_878).fract() * 39.8 - 19.9;
            let ground = g.world.ground(x + AT[0], z + AT[2]).unwrap();
            let ray = |y| [x + AT[0], y, z + AT[2]];
            let hit = g.world.ray(ray(50.0), ray(-50.0), None).unwrap();
            assert_eq!(hit.id, Id(1));
            let seen = drawn(&mesh, x, z) + AT[1];
            assert!(
                (hit.point[1] - ground).abs() < 2e-3,
                "{x} {z}: {hit:?} {ground}"
            );
            assert!((seen - ground).abs() < 2e-3, "{x} {z}: {seen} {ground}");
            (low, high) = (low.min(ground), high.max(ground));
        }
        assert!(high - low > 3.0, "not a plain: {low} {high}");
        assert_eq!(g.world.ground(AT[0] + 20.1, AT[2]), None);
        assert_eq!(g.world.ground(f32::NAN, AT[2]), None);
    }

    /// 70 cells: two whole blocks along each side, and one cut short.
    const LARGE: Terrain = Terrain { cells: 70, ..LAND };

    #[test]
    fn two_squares_of_one_recipe_meet() {
        let east = Terrain {
            origin: [LAND.size, 0.0],
            ..LAND
        };
        let (west, east_heights) = (LAND.heights(), east.heights());
        let last = west.side - 1;
        for z in 0..west.side {
            let one = west.values[last * west.side + z];
            let other = east_heights.values[z];
            assert!((one - other).abs() < 1e-3, "{z}: {one} {other}");
            // The same light on both sides of the seam.
            let normal = |land: &Terrain, heights: &Heights, x| {
                let (across, along) = land.slopes(heights, x, z);
                along.cross(across).normalize()
            };
            let one = normal(&LAND, &west, last);
            let other = normal(&east, &east_heights, 0);
            assert!(one.distance(other) < 1e-3, "{z}: {one} {other}");
        }
    }

    #[test]
    fn a_map_of_the_game_gives_the_ground_and_the_colors() {
        // A ramp that climbs 1 m for each meter of +X, painted red.
        let heights = (0..25).map(|i| (i / 5) as f32).collect();
        let map = Map {
            heights,
            colors: vec![[1.0, 0.0, 0.0]; 25],
        };
        let ramp = Terrain {
            size: 4.0,
            cells: 4,
            map: Some(Arc::new(map)),
            ..Terrain::default()
        };
        assert_eq!(ramp.mesh()[8..11], [1.0, 0.0, 0.0]);
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                w.spawn((Pos::default(), ramp));
                let ball = Shape::Sphere(0.25);
                let at = Pos([0.0, 4.0, 0.0]);
                w.spawn((at, ball, Collider::from(ball), Body::new(1.0)));
            });
        assert_eq!(g.world.ground(-2.0, 0.0), Some(0.0));
        assert_eq!(g.world.ground(1.5, 1.0), Some(3.5));
        run(&mut g, 50);
        // It rolls down, toward -X, on top of the ramp.
        let Pos([x, y, _]) = g.world.get(Id(2)).unwrap();
        assert!(x < -0.1 && y > g.world.ground(x, 0.0).unwrap(), "{x} {y}");
    }

    #[test]
    #[should_panic(expected = "`map.heights` must be 25 values")]
    fn a_map_of_the_wrong_size_is_refused() {
        let ramp = Terrain {
            cells: 4,
            map: Some(Map::new(vec![0.0; 24])),
            ..Terrain::default()
        };
        ramp.heights();
    }

    #[test]
    fn blocks_join_without_a_gap_or_a_crease() {
        let mesh = LARGE.mesh();
        let heights = LARGE.heights();
        assert_eq!(mesh.len(), 9 * BLOCK_VERTICES * FLOATS);
        let mut shared = std::collections::BTreeMap::new();
        let ground = |(i, _): &(usize, &[f32])| i % BLOCK_VERTICES < CORNERS;
        for (i, vertex) in mesh.chunks(FLOATS).enumerate().filter(ground) {
            let [x, z] =
                [vertex[0], vertex[2]].map(|v| ((v / LARGE.size + 0.5) * 70.0).round() as usize);
            assert_eq!(vertex[1], heights.values[x * heights.side + z]);
            // The same place, normal and color in every block that has the corner.
            let (block, first) = *shared.entry((x, z)).or_insert((i / BLOCK_VERTICES, vertex));
            assert_eq!(
                first,
                vertex,
                "{x} {z} in {block} and {}",
                i / BLOCK_VERTICES
            );
        }
        assert_eq!(shared.len(), 71 * 71);
        for i in 0..200 {
            let x = (i as f32 * 0.618_034).fract() * 39.8 - 19.9;
            let z = (i as f32 * 0.754_878).fract() * 39.8 - 19.9;
            let ground = LARGE.height_at(x, z).unwrap();
            assert!((drawn(&mesh, x, z) - ground).abs() < 2e-3, "{x} {z}");
        }
    }

    /// Every pair of levels on every side that two blocks share, on the vertices
    /// that are drawn: the skirt of the higher one reaches down to the lower one.
    #[test]
    fn a_skirt_covers_the_crack_between_any_two_levels() {
        let mesh = LARGE.mesh();
        let blocks: Vec<_> = mesh.chunks(BLOCK_VERTICES * FLOATS).collect();
        let level = |heights: [f32; SIDE], step: usize, i: usize, last: usize| {
            let from = i / step * step;
            let to = (from + step).min(last);
            let along = (i - from) as f32 / (to - from).max(1) as f32;
            heights[from] + (heights[to] - heights[from]) * along
        };
        let mut widest = 0.0f32;
        for (here, there, side) in (0..9).flat_map(|b| [(b, b + 3, 1), (b, b + 1, 3)]) {
            let [next, across] = if side == 1 {
                [here / 3, here % 3]
            } else {
                [here % 3, here / 3]
            };
            if next == 2 {
                continue;
            }
            // The last block along each axis is cut short.
            let last = if across == 2 { 70 - 2 * BLOCK } else { BLOCK };
            let heights = |block: usize, side: usize, skirt: bool| -> [f32; SIDE] {
                std::array::from_fn(|k| {
                    let [i, j] = on_side(side, k);
                    let ground = i * SIDE + j;
                    let vertex = if skirt {
                        CORNERS + side * SIDE + k
                    } else {
                        ground
                    };
                    blocks[block][vertex * FLOATS + 1]
                })
            };
            for (own, own_side, other, other_side) in
                [(here, side, there, side - 1), (there, side - 1, here, side)]
            {
                for (a, b) in STEPS.iter().flat_map(|a| STEPS.map(|b| (*a, b))) {
                    for i in 0..=last {
                        let top = level(heights(own, own_side, false), a, i, last);
                        let bottom = level(heights(own, own_side, true), a, i, last);
                        let floor = level(heights(other, other_side, false), b, i, last);
                        assert!(
                            bottom < floor,
                            "{own} {other} {a} {b} {i}: {bottom} {floor}"
                        );
                        widest = widest.max(top - floor);
                    }
                }
            }
        }
        assert!(widest > 0.5, "nothing to cover: {widest}");
    }

    #[test]
    fn every_level_covers_its_block_and_its_skirts_face_out() {
        let (indices, levels) = block_indices();
        let mesh = LARGE.mesh();
        // The one in the middle has all its skirts.
        let block = &mesh[4 * BLOCK_VERTICES * FLOATS..][..BLOCK_VERTICES * FLOATS];
        let [low, high] = LARGE.blocks()[4];
        let middle = (low + high) / 2.0;
        for (level, step) in levels.into_iter().zip(STEPS) {
            let across = BLOCK / step;
            assert_eq!(level.len() / 3, across * across * 2 + across * 8);
            let (mut area, mut skirts) = (0.0, 0);
            for t in indices[level.start as usize..level.end as usize].chunks(3) {
                let [a, b, c] =
                    [0, 1, 2].map(|i| Vec3::from_slice(&block[usize::from(t[i]) * FLOATS..]));
                let n = (b - a).cross(c - a);
                if n.y == 0.0 {
                    let out = (a - middle) * Vec3::new(1.0, 0.0, 1.0);
                    assert!(n.dot(out) > 0.0, "step {step}: {a} {b} {c}");
                    skirts += 1;
                } else {
                    assert!(n.y > 0.0);
                    area += n.y / 2.0;
                }
            }
            let expected = (high.x - low.x) * (high.z - low.z);
            assert!(
                (area - expected).abs() < 0.01,
                "step {step}: {area} {expected}"
            );
            assert_eq!(skirts, across * 8);
        }
    }

    #[test]
    fn blocks_have_tight_boxes_that_are_made_once() {
        let blocks = LARGE.blocks();
        let mesh = LARGE.mesh();
        assert_eq!(blocks.len(), 9);
        for (block, vertices) in blocks.iter().zip(mesh.chunks(BLOCK_VERTICES * FLOATS)) {
            let points = || vertices.chunks(FLOATS).take(CORNERS).map(Vec3::from_slice);
            let low = points().fold(Vec3::MAX, Vec3::min);
            assert_eq!(*block, [low, points().fold(Vec3::MIN, Vec3::max)]);
        }
        assert!(Rc::ptr_eq(&blocks, &LARGE.blocks()));
        let other = Terrain { seed: 8, ..LARGE };
        assert_ne!(blocks, other.blocks());
        assert!(Rc::ptr_eq(&blocks, &LARGE.blocks()));
    }

    #[test]
    fn a_walker_climbs_and_descends_without_sinking_or_leaving_the_ground() {
        let start = [AT[0] - 18.0, AT[2] + 3.0];
        let mut g = game(|w| {
            // Lower, so that no slope is too steep to climb.
            let height = 4.0;
            w.set(Id(1), Terrain { height, ..LAND });
            let y = w.ground(start[0], start[1]).unwrap() + 1.2;
            let shape = Shape::Capsule {
                radius: 0.3,
                height: 1.8,
            };
            let walker = Walker {
                velocity: [3.0, 0.0, 0.0],
                grounded: false,
                step: 0.3,
                slope: 45.0,
                mass: 80.0,
            };
            w.spawn((
                Pos([start[0], y, start[1]]),
                shape,
                Collider::from(shape),
                walker,
            ));
        });
        run(&mut g, 30);
        let (mut up, mut down, mut last, mut airborne) = (0.0, 0.0, None, 0);
        for _ in 0..600 {
            run(&mut g, 1);
            let Pos([x, y, z]) = g.world.get(Id(2)).unwrap();
            let feet = y - 0.9;
            let gap = feet - g.world.ground(x, z).unwrap();
            // On a 45 degree slope the round foot touches beside its lowest point,
            // which is then 0.12 above the ground.
            assert!((-0.01..0.15).contains(&gap), "gap {gap} at {x} {z}");
            let step = feet - last.unwrap_or(feet);
            if step > 0.0 {
                up += step
            } else {
                down -= step
            }
            last = Some(feet);
            airborne += u32::from(!g.world.get::<Walker>(Id(2)).unwrap().grounded);
        }
        assert!(up > 1.0 && down > 1.0, "up {up}, down {down}");
        assert_eq!(airborne, 0);
    }

    #[test]
    fn a_ball_rolls_downhill_and_repeats_exactly() {
        let play = || {
            let mut g = game(|w| {
                let y = w.ground(AT[0] + 6.0, AT[2] - 4.0).unwrap() + 0.6;
                let ball = (
                    Shape::Sphere(0.5),
                    Collider::from(Shape::Sphere(0.5)),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                );
                w.spawn((Pos([AT[0] + 6.0, y, AT[2] - 4.0]), ball.0, ball.1, ball.2));
            });
            let before = g.world.get::<Pos>(Id(2)).unwrap().0;
            run(&mut g, 120);
            let after = g.world.get::<Pos>(Id(2)).unwrap().0;
            let ground = g.world.ground(after[0], after[2]).unwrap();
            assert!(after[1] < before[1] - 0.5, "{before:?} {after:?}");
            assert!(
                (0.4..1.0).contains(&(after[1] - ground)),
                "{after:?} {ground}"
            );
            g.handle(&json!({"op": "query"}))
        };
        assert_eq!(play(), play());
    }

    /// CI runs this on Windows and Linux, which proves the claim on `Terrain`.
    #[test]
    fn a_seed_gives_the_same_bits_everywhere() {
        let hash = |t: Terrain| {
            let bits = t
                .heights()
                .values
                .into_iter()
                .flat_map(|v| v.to_bits().to_le_bytes());
            bits.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
            })
        };
        let known = [(0, 0), (3, 17), (16, 9), (25, 30)].map(|(x, z)| LAND.corner(x, z));
        assert_eq!(known, [4.2887464, 5.461113, 1.994947, 4.8478346]);
        assert_eq!(hash(LAND), 6_493_609_099_668_287_664);
        assert_ne!(hash(LAND), hash(Terrain { seed: 8, ..LAND }));
    }

    #[test]
    fn text_replies_summarize_the_terrain() {
        let mut g = game(|_| {});
        let query = g.handle(&json!({"op": "query"}));
        let land = &query["objects"][0];
        assert_eq!(land["Terrain"]["seed"], 7);
        assert_eq!(land["bounds"][0][0], -15.0);
        let mut seen = g.handle(&json!({"op": "describe"}));
        let entry = &seen["objects"][0];
        assert_eq!(entry["terrain"][0], land["bounds"][0][1]);
        assert_eq!(entry["terrain"][1], land["bounds"][1][1]);
        assert_eq!(entry["view"], "partial");
        assert_eq!(seen["warnings"], json!([]));
        // The settings of the world have one size, whatever the terrain.
        for setting in ["camera", "effect", "shadows", "sky"] {
            seen[setting].take();
        }
        assert!(query.to_string().len() + seen.to_string().len() < 1000);
    }

    #[test]
    fn a_saved_terrain_comes_back() {
        let state = |g: &mut Game| {
            let ray = g.world.ray([8.0, 50.0, 6.0], [8.0, -50.0, 6.0], None);
            let ground = g.world.ground(8.0, 6.0).unwrap();
            assert!((ray.unwrap().point[1] - ground).abs() < 2e-3);
            (ground, g.handle(&json!({"op": "query"})))
        };
        let mut g = game(|_| {}).saves("test");
        g.world.save("a");
        run(&mut g, 1);
        let saved = state(&mut g);
        g.world.set(Id(1), Terrain { seed: 8, ..LAND });
        run(&mut g, 1);
        assert_ne!(state(&mut g).0, saved.0);
        g.world.load("a");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        assert_eq!(state(&mut g), saved);
    }

    #[test]
    fn a_changed_terrain_changes_the_collider() {
        let mut g = game(|_| {});
        run(&mut g, 1);
        g.world.set(
            Id(1),
            Terrain {
                height: 0.0,
                ..LAND
            },
        );
        run(&mut g, 1);
        let hit = g.world.ray([5.0, 9.0, 11.0], [5.0, -9.0, 11.0], None);
        assert_eq!(hit.unwrap().point[1], AT[1]);
    }

    #[test]
    #[should_panic(expected = "`cells` must be 1..=256")]
    fn a_terrain_too_large_for_memory_is_refused() {
        Terrain { cells: 257, ..LAND }.heights();
    }
}
