//! Ways around the solids. The walkable floor is derived from the terrains and the
//! `Solid` objects and made again only when one of them changes. `rerecast` makes it
//! and stays behind this module; the search over it is ours. No threads and no hash order here: the
//! same solids and points give the same path.

use crate::physics::{EDGE, Form, Kind, STEP, kind};
use crate::{Id, Pos, Rotation, Shape, Terrain, Walker, World};
use glam::{Vec3, Vec3Swizzles};
use rapier3d::parry::shape::{Ball, Capsule, Cuboid};
use rerecast::{AreaType, BuildContoursFlags, DetailNavmesh, HeightfieldBuilder, TriMesh};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Cells along the radius of who walks.
const CELLS: f32 = 3.0;
/// Most cells along each side of the world.
// shortcut: past this the cells grow and narrow passages close; build in tiles
// when a game has a larger world.
const GRID: f32 = 1024.0;
/// Walkers climb slopes up to 45 degrees; the margin absorbs the rounding to cells.
const SLOPE: f32 = 40.0;
/// Radii from the floor to a point that still counts as being on it.
const REACH: f32 = 3.0;
const ARRIVED: f32 = 0.05;
const STEPS_PER_SECOND: f32 = 60.0;
/// Steps until a way is searched again although nothing asked for it: it notices a
/// shortcut that opened elsewhere and a walker moved straight up or down.
const REFRESH: u64 = 30;
/// Part of the distance to the goal that the goal may move without a new search.
const DRIFT: f32 = 0.1;

/// Takes a `Walker` to a point, around the solids. The engine sets the horizontal
/// velocity from `speed` and keeps the way until the goal, the floor or the walker
/// moves off it, so the game may change `to` and `speed` at any time; speed 0 waits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Follow {
    pub to: [f32; 3],
    /// Units per second.
    pub speed: f32,
    /// Set by the engine: the next points, up to the nearest place to `to`. Empty on
    /// arrival and when there is no way.
    pub path: Vec<[f32; 3]>,
    /// Set by the engine.
    pub arrived: bool,
    /// Saved with the rest, so that a loaded game searches in the same steps.
    route: Option<Route>,
}

/// What `Follow::path` was searched for.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Route {
    to: [f32; 3],
    /// Where the walker was, or the last turn it reached.
    start: [f32; 3],
    ground: u32,
    /// Counts the steps for the refresh. Not `World::tick`, which goes on in a pause.
    steps: u64,
}

impl Follow {
    pub fn new(to: [f32; 3], speed: f32) -> Self {
        Self {
            to,
            speed,
            ..Self::default()
        }
    }
}

type Solids = Vec<(Id, Form, [f32; 3], Rotation)>;

/// The floors made for the current solids, one for each size of who walks.
#[derive(Default)]
pub(crate) struct Navigation {
    solids: Solids,
    floors: Vec<([f32; 2], Option<Floor>)>,
    #[cfg(test)]
    searches: u32,
}

struct Floor {
    corners: Vec<Vec3>,
    /// The corners beside a wall: only there does a shortest way turn.
    turns: Vec<bool>,
    polygons: Vec<Polygon>,
    /// Polygons with the same number are connected.
    islands: Vec<usize>,
    /// Triangles that follow the real height, each with its polygon.
    surface: Vec<(usize, [Vec3; 3])>,
    /// Hash of the surface: tells one floor from another without a history.
    ground: u32,
}

/// Convex; the edges with a polygon on the other side.
type Polygon = Vec<Door>;

struct Door {
    to: usize,
    /// Corners at the left and at the right of who leaves.
    sides: [usize; 2],
}

fn solids(w: &World) -> Solids {
    w.each::<Shape>()
        .into_iter()
        .filter(|(id, _)| kind(w, *id) == Some(Kind::Solid) && w.get::<Terrain>(*id).is_none())
        .filter_map(|(id, shape)| {
            let turn = w.get::<Rotation>(id).unwrap_or_default();
            let pos = w.get::<Pos>(id)?.0;
            let size = match shape {
                Shape::Box(size) => size,
                Shape::Sphere(radius) => [radius; 3],
                Shape::Capsule { radius, height } => [radius, height, radius],
            };
            // It is nowhere, and NaN never equals itself: the floor would be made
            // again in every step.
            let known = [pos, size, turn.0];
            let known = known.as_flattened().iter().all(|v| v.is_finite());
            known.then_some((id, Form::Shape(shape), pos, turn))
        })
        .chain(w.each().into_iter().filter_map(|(id, terrain)| {
            let at = w.get::<Pos>(id)?.0;
            let known = at.iter().all(|v| v.is_finite());
            known.then_some((id, Form::Terrain(terrain), at, Rotation::default()))
        }))
        .collect()
}

fn triangles(solids: &Solids) -> TriMesh {
    let mut all = TriMesh::default();
    for (_, form, pos, turn) in solids {
        let shape = match form {
            Form::Shape(shape) => *shape,
            Form::Terrain(terrain) => {
                let corners = terrain.faces().flatten();
                let vertices: Vec<_> = corners
                    .map(|p| (p + Vec3::from(*pos)).to_array().into())
                    .collect();
                let count = vertices.len() as u32 / 3;
                all.extend(TriMesh {
                    vertices,
                    area_types: vec![AreaType::NOT_WALKABLE; count as usize],
                    indices: (0..count)
                        .map(|i| [i * 3, i * 3 + 1, i * 3 + 2].into())
                        .collect(),
                });
                continue;
            }
        };
        let (points, faces) = match shape {
            Shape::Box(size) => Cuboid::new(size.map(|v| v / 2.0).into()).to_trimesh(),
            Shape::Sphere(radius) => Ball::new(radius).to_trimesh(20, 20),
            Shape::Capsule { radius, height } => {
                Capsule::new_y((height / 2.0 - radius).max(0.0), radius).to_trimesh(20, 20)
            }
        };
        let place = |p: [f32; 3]| (turn.quat() * Vec3::from(p) + Vec3::from(*pos)).to_array();
        all.extend(TriMesh {
            vertices: points
                .iter()
                .map(|p| place([p.x, p.y, p.z]).into())
                .collect(),
            area_types: vec![AreaType::NOT_WALKABLE; faces.len()],
            indices: faces.into_iter().map(Into::into).collect(),
        });
    }
    all
}

/// None when nobody of this size fits anywhere.
fn build(
    solids: &Solids,
    radius: f32,
    height: f32,
) -> Result<Option<Floor>, Box<dyn std::error::Error>> {
    let mut solid = triangles(solids);
    solid.mark_walkable_triangles(SLOPE.to_radians());
    let Some(mut aabb) = solid.compute_aabb() else {
        return Ok(None);
    };
    aabb.min = aabb.min.max([-EDGE; 3].into());
    aabb.max = aabb.max.min([EDGE; 3].into());
    let side = (aabb.max.x - aabb.min.x).max(aabb.max.z - aabb.min.z);
    let cell = (radius / CELLS).max(side / GRID);
    // The library panics on a world without a single cell.
    if aabb.max.x - aabb.min.x < cell || aabb.max.z - aabb.min.z < cell {
        return Ok(None);
    }
    let rise = cell / 2.0;
    let headroom = (height / rise).ceil() as u16;
    // The steps a walker goes up, and at least two rises for each cell, so that the
    // steepest slope passes.
    let climb = ((STEP / rise) as u16).max(2);
    let mut field = HeightfieldBuilder {
        aabb,
        cell_size: cell,
        cell_height: rise,
    }
    .build()?;
    field.rasterize_triangles(&solid, climb)?;
    field.filter_walkable_low_height_spans(headroom);
    let mut open = field.into_compact(headroom, climb)?;
    // One more cell pays for the simplified outline.
    open.erode_walkable_area((radius / cell).ceil() as u16 + 1);
    open.build_distance_field();
    open.build_regions(0, 16, 400)?;
    let outline = open.build_contours(1.0, 0, BuildContoursFlags::default());
    let flat = outline.into_polygon_mesh(6)?;
    let detail = DetailNavmesh::new(&flat, &open, cell * 6.0, rise)?;

    let origin = Vec3::from(flat.aabb.min.to_array());
    let corners = flat.vertices.iter().map(|v| {
        let [x, y, z] = v.to_array().map(f32::from);
        origin + Vec3::new(x * cell, y * rise, z * cell)
    });
    let size = flat.max_vertices_per_polygon as usize;
    let mut turns = vec![false; flat.vertices.len()];
    let polygons = flat.polygons().zip(flat.polygon_neighbors.chunks(size));
    let polygons = polygons.map(|(around, others)| {
        let around: Vec<usize> = around.map(usize::from).collect();
        let mut doors = vec![];
        for (i, to) in (0..around.len()).zip(others) {
            let sides = [around[(i + 1) % around.len()], around[i]];
            let to = usize::from(*to);
            if to < flat.polygon_count() {
                doors.push(Door { to, sides });
            } else {
                for corner in sides {
                    turns[corner] = true;
                }
            }
        }
        doors
    });
    let polygons: Vec<Polygon> = polygons.collect();
    let mut islands = vec![usize::MAX; polygons.len()];
    for first in 0..polygons.len() {
        let mut open = vec![first];
        while let Some(i) = open.pop() {
            if islands[i] == usize::MAX {
                islands[i] = first;
                open.extend(polygons[i].iter().map(|door| door.to));
            }
        }
    }
    let mut surface = vec![];
    for (index, part) in detail.meshes.iter().enumerate() {
        let first = part.base_triangle_index as usize;
        for face in &detail.triangles[first..first + part.triangle_count as usize] {
            let corner = |v| detail.vertices[part.base_vertex_index as usize + usize::from(v)];
            surface.push((index, face.map(|v| Vec3::from(corner(v).to_array()))));
        }
    }
    let mut ground = crc32fast::Hasher::new();
    for value in surface.iter().flat_map(|(_, t)| t).flat_map(Vec3::to_array) {
        ground.update(&value.to_le_bytes());
    }
    Ok(Some(Floor {
        corners: corners.collect(),
        turns,
        polygons,
        islands,
        surface,
        ground: ground.finalize(),
    }))
}

/// The point of a triangle nearest to `at` as seen from above.
fn nearest(at: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let (ab, ac, ap) = ((b - a).xz(), (c - a).xz(), (at - a).xz());
    let area = ab.perp_dot(ac);
    let (v, w) = (ap.perp_dot(ac) / area, ab.perp_dot(ap) / area);
    if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
        return at.with_y(a.y + (b.y - a.y) * v + (c.y - a.y) * w);
    }
    [(a, b), (b, c), (c, a)]
        .map(|(p, q)| on_edge(at, p, q))
        .into_iter()
        .min_by(|p, q| flat_distance(at, *p).total_cmp(&flat_distance(at, *q)))
        .unwrap_or(a)
}

fn flat_distance(a: Vec3, b: Vec3) -> f32 {
    a.xz().distance(b.xz())
}

/// The point of an edge nearest to `at` as seen from above.
fn on_edge(at: Vec3, p: Vec3, q: Vec3) -> Vec3 {
    let edge = (q - p).xz();
    let along = (at - p).xz().dot(edge) / edge.length_squared();
    p + (q - p) * along.clamp(0.0, 1.0)
}

/// Positive when `c` is at the right of the way from `a` to `b`.
fn right_of(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    (b - a).xz().perp_dot((c - a).xz())
}

impl Floor {
    /// The polygon and the place on the floor for an object at `at`, which may be its
    /// center or in the middle of a jump: the height tells a bridge from the ground
    /// below it.
    fn place(&self, at: Vec3, radius: f32, height: f32) -> Option<(usize, Vec3)> {
        let score = |p: Vec3| {
            let (aside, above) = (flat_distance(at, p), at.y - p.y);
            let fits = aside <= radius * REACH && (-height / 2.0..=height * 2.0).contains(&above);
            // From the feet to the center, with a margin, every height is as good.
            let gap = (above - height * 0.6).max(height * -0.1 - above).max(0.0);
            fits.then(|| aside.hypot(gap))
        };
        self.surface
            .iter()
            .map(|(index, triangle)| (*index, nearest(at, *triangle)))
            .filter_map(|(index, p)| Some((score(p)?, index, p)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, index, p)| (index, p))
    }

    fn path(&self, from: Vec3, to: Vec3, radius: f32, height: f32) -> Option<Vec<[f32; 3]>> {
        let (first, start) = self.place(from, radius, height)?;
        let (goal, end) = self.place(to, radius, height)?;
        let points = self.search(first, start, goal, end)?;
        Some(points.into_iter().map(|p| p.to_array()).collect())
    }

    fn sides(&self, door: &Door) -> [Vec3; 2] {
        door.sides.map(|corner| self.corners[corner])
    }

    fn touches(&self, door: &Door, at: Vec3) -> bool {
        let [left, right] = self.sides(door);
        flat_distance(at, on_edge(at, left, right)) < 0.001
    }

    /// `first` and the polygons that share the point `at` with it.
    fn sharing(&self, first: usize, at: Vec3) -> Vec<usize> {
        let mut found = vec![first];
        let mut i = 0;
        while let Some(polygon) = found.get(i) {
            for door in &self.polygons[*polygon] {
                if self.touches(door, at) && !found.contains(&door.to) {
                    found.push(door.to);
                }
            }
            i += 1;
        }
        found
    }

    /// A* over the corners that see each other. It must be exact: with a longer way now
    /// and then, someone who asks again at each step can go back and forth forever.
    fn search(&self, first: usize, start: Vec3, goal: usize, end: Vec3) -> Option<Vec<Vec3>> {
        if self.islands[first] != self.islands[goal] {
            return None;
        }
        // The end and the start are numbered after the corners.
        let mut places = self.corners.clone();
        places.extend([end, start]);
        let (end_id, start_id) = (places.len() - 2, places.len() - 1);
        // The shortest known way to each place, and the place before it.
        let mut best = vec![(f32::INFINITY, start_id); places.len()];
        best[start_id].0 = 0.0;
        let mut done = vec![false; places.len()];
        let goals = self.sharing(goal, end);
        // Positive floats sort by their bits; ties go to the lower number.
        let mut open = BinaryHeap::from([Reverse((0, start_id, first))]);
        while let Some(Reverse((_, id, polygon))) = open.pop() {
            if id == end_id {
                let mut way = vec![end];
                let mut at = best[id].1;
                while at != start_id {
                    way.push(places[at]);
                    at = best[at].1;
                }
                way.reverse();
                return Some(way);
            }
            if std::mem::replace(&mut done[id], true) {
                continue;
            }
            let root = places[id];
            let mut sees = |to: usize, polygon: usize| {
                let walked = best[id].0 + flat_distance(root, places[to]);
                if walked < best[to].0 {
                    best[to] = (walked, id);
                    let total = walked + flat_distance(places[to], end);
                    open.push(Reverse((total.to_bits(), to, polygon)));
                }
            };
            // What is seen from here, through one door after the other.
            let mut views = vec![];
            for polygon in self.sharing(polygon, root) {
                if goals.contains(&polygon) {
                    sees(end_id, polygon);
                }
                // It is convex, so its own corners are always in sight.
                for corner in self.polygons[polygon].iter().flat_map(|door| door.sides) {
                    if self.turns[corner] {
                        sees(corner, polygon);
                    }
                }
                let doors = self.polygons[polygon].iter();
                let away = doors.filter(|door| !self.touches(door, root));
                views.extend(away.map(|door| (polygon, door, self.sides(door))));
            }
            while let Some((polygon, door, [mut left, mut right])) = views.pop() {
                let sides = self.sides(door);
                let inside = |p| right_of(root, left, p) >= 0.0 && right_of(root, p, right) >= 0.0;
                let seen = sides.map(inside);
                for (corner, seen) in door.sides.into_iter().zip(seen) {
                    if seen && self.turns[corner] {
                        sees(corner, polygon);
                    }
                }
                if right_of(root, left, sides[0]) > 0.0 {
                    left = sides[0];
                }
                if right_of(root, right, sides[1]) < 0.0 {
                    right = sides[1];
                }
                if right_of(root, left, right) <= 0.0 {
                    continue;
                }
                if goals.contains(&door.to)
                    && right_of(root, left, end) >= 0.0
                    && right_of(root, end, right) >= 0.0
                {
                    sees(end_id, door.to);
                }
                let doors = self.polygons[door.to].iter();
                let ahead = doors.filter(|next| next.to != polygon);
                views.extend(ahead.map(|next| (door.to, next, [left, right])));
            }
        }
        None
    }
}

impl World {
    /// The shortest way around the solids for an upright walker of this radius and
    /// height, as points on the floor: each turn and then the place nearest to `to`.
    /// None when there is no way, when the size is not positive, or when an end is more than three radii away from
    /// where the walker fits. Bodies, walkers and sensors are not in the way.
    pub fn path(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
        radius: f32,
        height: f32,
    ) -> Option<Vec<[f32; 3]>> {
        self.navigation.update(solids(self));
        self.navigation.path(from.into(), to.into(), radius, height)
    }
}

impl Navigation {
    fn update(&mut self, now: Solids) {
        if self.solids != now {
            self.floors.clear();
            self.solids = now;
        }
    }

    fn floor(&mut self, radius: f32, height: f32) -> Option<&Floor> {
        if !(radius > 0.0 && height > 0.0) {
            return None;
        }
        let size = [radius, height];
        let known = self.floors.iter().position(|(s, _)| *s == size);
        let index = known.unwrap_or_else(|| {
            let solids = &self.solids;
            // A young library: its panic must not end the game.
            let made = std::panic::catch_unwind(|| build(solids, radius, height));
            let floor = made.unwrap_or_else(|_| Err("panic".into()));
            let floor = floor.unwrap_or_else(|error| {
                eprintln!("no walkable floor for radius {radius} and height {height}: {error}");
                None
            });
            self.floors.push((size, floor));
            self.floors.len() - 1
        });
        self.floors[index].1.as_ref()
    }

    fn path(&mut self, from: Vec3, to: Vec3, radius: f32, height: f32) -> Option<Vec<[f32; 3]>> {
        #[cfg(test)]
        {
            self.searches += 1;
        }
        self.floor(radius, height)?.path(from, to, radius, height)
    }

    /// Hash of the floor for this size; 0 without one.
    fn ground(&mut self, radius: f32, height: f32) -> u32 {
        self.floor(radius, height).map_or(0, |floor| floor.ground)
    }
}

impl Follow {
    /// Whether the way still serves a walker at `here`. NaN never does.
    fn keeps(&self, route: &Route, here: Vec3) -> bool {
        let (to, start) = (Vec3::from(self.to), Vec3::from(route.start));
        let off = match self.path.first() {
            Some(next) => flat_distance(here, on_edge(here, start, Vec3::from(*next))),
            None if self.arrived => flat_distance(here, start),
            None => here.distance(start),
        };
        off <= ARRIVED && to.distance(route.to.into()) <= flat_distance(here, to) * DRIFT
    }
}

/// Runs after the game's systems and before physics.
pub(crate) fn step(w: &mut World) {
    let followers = w.each::<Follow>();
    if followers.is_empty() {
        return;
    }
    w.navigation.update(solids(w));
    for (id, mut follow) in followers {
        let (Some(mut walker), Some(Pos(at)), Some(shape)) =
            (w.get::<Walker>(id), w.get::<Pos>(id), w.get::<Shape>(id))
        else {
            continue;
        };
        let (radius, height) = match shape {
            Shape::Box([x, y, z]) => (x.hypot(z) / 2.0, y),
            Shape::Sphere(radius) => (radius, radius * 2.0),
            Shape::Capsule { radius, height } => (radius, height),
        };
        let here = Vec3::from(at);
        let ground = w.navigation.ground(radius, height);
        let steps = follow.route.as_ref().map_or(w.tick, |r| r.steps + 1);
        let due = (steps + id.0).is_multiple_of(REFRESH);
        let kept = follow
            .route
            .take()
            .filter(|route| !due && route.ground == ground && follow.keeps(route, here));
        let mut route = match kept {
            Some(route) => {
                if follow.arrived {
                    follow.path = vec![route.start];
                }
                route
            }
            None => {
                let to = follow.to;
                let path = w.navigation.path(here, to.into(), radius, height);
                follow.path = path.unwrap_or_default();
                Route {
                    to,
                    start: at,
                    ground,
                    steps,
                }
            }
        };
        route.steps = steps;
        let away = |p: &[f32; 3]| flat_distance(here, Vec3::from(*p));
        // A turn already reached; the last point is dropped only on arrival.
        let done = follow.path.iter().take_while(|p| away(p) < 0.01).count();
        let done = done.min(follow.path.len().saturating_sub(1));
        if let Some(turn) = follow.path.drain(..done).next_back() {
            route.start = turn;
        }
        follow.arrived = follow.path.len() == 1 && away(&follow.path[0]) < ARRIVED;
        if follow.arrived {
            route.start = follow.path[0];
            follow.path.clear();
        }
        follow.route = Some(route);
        let toward = follow.path.first().map_or(Vec3::ZERO, |next| {
            let way = (Vec3::from(*next) - here).with_y(0.0);
            // Does not go past the turn.
            way.normalize_or_zero() * follow.speed.min(way.length() * STEPS_PER_SECOND)
        });
        walker.velocity = [toward.x, walker.velocity[1], toward.z];
        w.set(id, walker);
        w.set(id, follow);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Game, Name, Solid};
    use serde_json::{Value, json};

    const SIZE: Shape = Shape::Capsule {
        radius: 0.4,
        height: 1.8,
    };

    fn block(w: &mut World, at: [f32; 3], size: [f32; 3]) -> Id {
        w.spawn((Pos(at), Shape::Box(size), Solid))
    }

    /// A floor of 20 by 20 cut by a wall at z = 0 with one gap, from x = 6 to x = 10.
    fn yard(w: &mut World) {
        block(w, [0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
        block(w, [-2.0, 1.0, 0.0], [16.0, 2.0, 0.4]);
    }

    fn walker(w: &mut World, at: [f32; 3], to: [f32; 3]) -> Id {
        let name = Name("walker".into());
        w.spawn((name, Pos(at), SIZE, Walker::default(), Follow::new(to, 4.0)))
    }

    fn step(g: &mut Game, n: u32) {
        g.handle(&json!({"op": "step", "n": n}));
    }

    fn seen(g: &mut Game) -> Value {
        g.handle(&json!({"op": "query", "name": "walker"}))["objects"][0].clone()
    }

    fn at(g: &Game, id: Id) -> [f32; 3] {
        g.world.get::<Pos>(id).unwrap().0
    }

    #[test]
    fn the_path_goes_around_a_wall_with_room_for_the_radius() {
        let mut w = World::default();
        yard(&mut w);
        let path = w.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 0.4, 1.8).unwrap();
        assert!(path.len() >= 2, "{path:?}");
        assert_eq!(
            [path.last().unwrap()[0], path.last().unwrap()[2]],
            [0.0, 5.0]
        );
        let mut from = Vec3::new(0.0, 0.0, -5.0);
        for next in &path {
            let next = Vec3::from(*next);
            assert!((-0.01..0.15).contains(&next.y), "{path:?}");
            for i in 0..=100 {
                let p = from.lerp(next, i as f32 / 100.0);
                let wall = Vec3::new(p.x.clamp(-10.0, 6.0), 0.0, p.z.clamp(-0.2, 0.2));
                assert!(flat_distance(p, wall) >= 0.39, "{p} in {path:?}");
            }
            from = next;
        }
        // Too wide for the gap, and too tall for a roof over it.
        assert_eq!(w.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 2.2, 1.8), None);
        block(&mut w, [8.0, 1.7, 0.0], [4.0, 0.2, 2.0]);
        assert_eq!(w.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 0.4, 1.8), None);
        assert!(
            w.path([0.0, 0.6, -5.0], [0.0, 0.6, 5.0], 0.4, 1.2)
                .is_some()
        );
    }

    #[test]
    fn there_is_no_path_through_a_closed_wall_or_off_the_floor() {
        let mut w = World::default();
        assert_eq!(w.path([0.0; 3], [1.0; 3], 0.4, 1.8), None, "empty world");
        yard(&mut w);
        assert_eq!(w.path([0.0, 0.9, -5.0], [0.0, 0.9, 30.0], 0.4, 1.8), None);
        assert_eq!(w.path([0.0, 0.9, -5.0], [f32::NAN; 3], 0.4, 1.8), None);
        let gate = block(&mut w, [8.0, 1.0, 0.0], [4.0, 2.0, 0.4]);
        assert_eq!(w.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 0.4, 1.8), None);
        w.despawn(gate);
        assert!(
            w.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 0.4, 1.8)
                .is_some()
        );
    }

    #[test]
    fn every_shape_blocks_and_rotation_counts() {
        let from = [0.0, 0.9, -5.0];
        let to = [0.0, 0.9, 5.0];
        let turns = |shape: Shape, turn: [f32; 3]| {
            let mut w = World::default();
            block(&mut w, [0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
            w.spawn((Pos([0.0, 1.0, 0.0]), shape, Rotation(turn), Solid));
            let path = w.path(from, to, 0.4, 1.8).unwrap();
            path.iter().map(|p| p[0].abs()).fold(0.0, f32::max)
        };
        assert!((1.3..2.2).contains(&turns(Shape::Sphere(1.0), [0.0; 3])));
        let post = Shape::Capsule {
            radius: 0.5,
            height: 2.0,
        };
        assert!((0.8..1.6).contains(&turns(post, [0.0; 3])));
        let plank = Shape::Box([0.2, 2.0, 8.0]);
        assert!(turns(plank, [0.0; 3]) < 1.2);
        assert!(turns(plank, [0.0, 90.0, 0.0]) > 4.3);
    }

    #[test]
    fn height_tells_a_bridge_from_the_ground_below() {
        let mut g = Game::new().setup(|w| {
            block(w, [0.0, -0.5, 0.0], [30.0, 1.0, 30.0]);
            // A bridge 3 above the ground, and a ramp of 30 degrees up to it.
            block(w, [0.0, 2.9, 0.0], [4.0, 0.2, 10.0]);
            let slope = Shape::Box([4.0, 0.2, 6.4]);
            let ramp = Rotation([-30.0, 0.0, 0.0]);
            w.spawn((Pos([0.0, 1.36, -7.65]), slope, ramp, Solid));
            walker(w, [0.0, 0.9, 0.0], [0.0, 3.9, 0.0]);
        });
        let path = g.world.path([8.0, 0.9, 0.0], [-8.0, 0.9, 0.0], 0.4, 1.8);
        assert_eq!(path.unwrap().len(), 1, "straight below the bridge");
        step(&mut g, 600);
        let up = at(&g, Id(4));
        assert!(up[1] > 3.8 && up[2].abs() < 0.1, "{up:?}");
        assert_eq!(seen(&mut g)["Follow"]["arrived"], true);
    }

    #[test]
    fn a_follower_waits_for_the_gate_and_replays_exactly() {
        let play = |open_at: u64| {
            let mut g = Game::new()
                .setup(|w| {
                    yard(w);
                    block(w, [8.0, 1.0, 0.0], [4.0, 2.0, 0.4]);
                    walker(w, [0.0, 0.9, -5.0], [0.0, 0.9, 5.0]);
                })
                .tick(move |w| {
                    if w.tick() == open_at {
                        w.despawn(Id(3));
                    }
                });
            let mut log = vec![];
            for _ in 0..30 {
                step(&mut g, 15);
                log.push(seen(&mut g));
            }
            (at(&g, Id(4)), log)
        };
        let (end, log) = play(60);
        assert_eq!(log[2]["Follow"]["path"], json!([]), "closed");
        assert_eq!(log[2]["Follow"]["arrived"], false);
        assert_eq!(log[2]["Follow"]["to"][2], 5.0);
        assert!(log[4]["Follow"]["path"].as_array().unwrap().len() >= 2);
        assert!(end[0].abs() < 0.1 && (end[2] - 5.0).abs() < 0.1, "{end:?}");
        assert_eq!(log[29]["Follow"]["arrived"], true);
        assert_eq!(play(60), (end, log));
        assert!(play(9999).0[2] < 0.0, "never opened");
    }

    #[test]
    fn a_loaded_game_follows_the_same_way_on_the_right_floor() {
        let mut g = Game::new().saves("test").setup(|w| {
            yard(w);
            block(w, [8.0, 1.0, 0.0], [4.0, 2.0, 0.4]);
            walker(w, [0.0, 0.9, -5.0], [0.0, 0.9, 5.0]);
        });
        let way = |g: &mut Game| g.world.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 0.4, 1.8);
        step(&mut g, 10);
        g.world.save("closed");
        step(&mut g, 1);
        let closed = seen(&mut g);
        g.world.despawn(Id(3));
        step(&mut g, 60);
        g.world.save("open");
        step(&mut g, 1);
        let open = seen(&mut g);
        assert!(!open["Follow"]["path"].as_array().unwrap().is_empty());
        step(&mut g, 60);
        let later = seen(&mut g);

        g.world.load("closed");
        step(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        assert_eq!(seen(&mut g), closed);
        assert_eq!(way(&mut g), None, "the floor of the open gate stayed");
        g.world.load("open");
        step(&mut g, 1);
        assert_eq!(seen(&mut g), open);
        assert!(way(&mut g).is_some(), "the floor of the closed gate stayed");
        step(&mut g, 60);
        assert_eq!(seen(&mut g), later);
    }

    #[test]
    fn a_new_wall_in_the_middle_changes_the_way() {
        let mut g = Game::new()
            .setup(|w| {
                block(w, [0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
                walker(w, [0.0, 0.9, -5.0], [0.0, 0.9, 5.0]);
            })
            .tick(|w| {
                if w.tick() == 30 {
                    block(w, [-2.0, 1.0, 0.0], [16.0, 2.0, 0.4]);
                }
            });
        step(&mut g, 29);
        assert_eq!(seen(&mut g)["Follow"]["path"].as_array().unwrap().len(), 1);
        step(&mut g, 2);
        assert!(seen(&mut g)["Follow"]["path"].as_array().unwrap().len() > 1);
        step(&mut g, 400);
        assert!((at(&g, Id(2))[2] - 5.0).abs() < 0.1);
    }

    #[test]
    fn the_floor_is_made_again_only_when_a_solid_changes() {
        let mut w = World::default();
        yard(&mut w);
        let look = |w: &mut World| w.path([0.0, 0.9, -5.0], [0.0, 0.9, 5.0], 0.4, 1.8);
        let way = look(&mut w);
        // A mark that only making the floor again removes.
        w.navigation.floors[0]
            .1
            .as_mut()
            .unwrap()
            .corners
            .push(Vec3::MAX);
        let marked = |w: &World| {
            w.navigation.floors[0]
                .1
                .as_ref()
                .unwrap()
                .corners
                .ends_with(&[Vec3::MAX])
        };
        let ball = w.spawn((Pos([3.0; 3]), Shape::Sphere(0.5), Body::default()));
        w.set(ball, Pos([4.0; 3]));
        assert_eq!(look(&mut w), way);
        assert!(marked(&w), "a body is not part of the map");
        for (pos, shape) in [(f32::NAN, 1.0), (0.0, f32::NAN)] {
            w.spawn((Pos([pos; 3]), Shape::Sphere(shape), Solid));
        }
        assert_eq!(look(&mut w), way);
        assert!(marked(&w), "a solid with NaN does not change the map");
        w.set(Id(2), Pos([-3.0, 1.0, 0.0]));
        assert_ne!(look(&mut w), way);
        assert!(!marked(&w));
    }

    /// Searches made while `n` steps run.
    fn searches(g: &mut Game, n: u32) -> u32 {
        let before = g.world.navigation.searches;
        step(g, n);
        g.world.navigation.searches - before
    }

    /// The walker is `Id(3)`: its refresh is due in the steps 27, 57, 87...
    fn walk() -> Game {
        Game::new().saves("test").setup(|w| {
            yard(w);
            walker(w, [0.0, 0.9, -5.0], [0.0, 0.9, 5.0]);
        })
    }

    #[test]
    fn a_way_is_searched_again_only_for_a_reason() {
        let mut g = walk();
        let id = Id(3);
        assert_eq!(searches(&mut g, 26), 1);
        assert_eq!(searches(&mut g, 30), 1, "the refresh");
        assert_eq!(searches(&mut g, 1), 1, "the refresh");

        let follow = |g: &Game| g.world.get::<Follow>(id).unwrap();
        let aim = |g: &mut Game, to| {
            let follow = Follow { to, ..follow(g) };
            g.world.set(id, follow);
        };
        aim(&mut g, [0.05, 0.9, 5.0]);
        assert_eq!(searches(&mut g, 1), 0, "a goal that hardly moved");
        aim(&mut g, [3.0, 0.9, 5.0]);
        assert_eq!(searches(&mut g, 5), 1, "a new goal");
        assert_eq!(follow(&g).path.last().unwrap()[0], 3.0);

        let [x, y, z] = at(&g, id);
        g.world.set(id, Pos([x - 0.5, y, z - 0.5]));
        assert_eq!(searches(&mut g, 5), 1, "a push");

        let extra = block(&mut g.world, [-6.0, 0.5, -6.0], [1.0; 3]);
        assert_eq!(searches(&mut g, 1), 1, "a new floor");
        g.world.despawn(extra);
        step(&mut g, 400);
        assert!(follow(&g).arrived);
        assert_eq!(searches(&mut g, 60), 2, "arrived, only the refresh");
        assert!(follow(&g).arrived);
        g.world.set(id, Pos([1.0, 0.9, 5.0]));
        step(&mut g, 1);
        assert!(!follow(&g).arrived && !follow(&g).path.is_empty());
        aim(&mut g, [0.0, 0.9, 30.0]);
        step(&mut g, 1);
        assert_eq!(searches(&mut g, 60), 2, "no way, only the refresh");
        assert!(!follow(&g).arrived && follow(&g).path.is_empty());
    }

    #[test]
    fn a_loaded_game_searches_in_the_same_steps() {
        let mut g = walk();
        // The goal drifts too little for a search, so the way is not the one that a
        // search in this step would find.
        let aim = |g: &mut Game| {
            let follow = g.world.get::<Follow>(Id(3)).unwrap();
            let to = [0.6, 0.9, 5.0];
            g.world.set(Id(3), Follow { to, ..follow });
        };
        step(&mut g, 5);
        aim(&mut g);
        g.world.save("drift");
        assert_eq!(searches(&mut g, 1), 0);
        let play = |g: &mut Game| {
            let mut log = vec![];
            for _ in 0..60 {
                log.push((searches(g, 1), seen(g)));
            }
            log
        };
        let first = play(&mut g);
        g.world.load("drift");
        step(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        assert_eq!(play(&mut g), first);
    }

    /// Repeatable numbers from 0 to 1.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }

        fn within(&mut self, low: f32, high: f32) -> f32 {
            low + (high - low) * self.roll()
        }
    }

    /// Which polygons connect through a shared edge, without asking the library.
    fn islands(floor: &Floor) -> Vec<usize> {
        let mut island: Vec<usize> = (0..floor.polygons.len()).collect();
        let points = |i: usize| {
            let faces = floor.surface.iter().filter(move |(p, _)| *p == i);
            faces.flat_map(|(_, t)| t.map(|v| v.to_array().map(f32::to_bits)))
        };
        let points: Vec<std::collections::BTreeSet<_>> =
            (0..island.len()).map(|i| points(i).collect()).collect();
        for i in 0..island.len() {
            for j in 0..i {
                if points[i].intersection(&points[j]).count() >= 2 {
                    let (from, to) = (island[i], island[j]);
                    island
                        .iter_mut()
                        .filter(|v| **v == from)
                        .for_each(|v| *v = to);
                }
            }
        }
        island
    }

    #[test]
    fn random_worlds_agree_with_an_independent_check() {
        let worlds = std::env::var("WORLDS").map_or(40, |n| n.parse().unwrap());
        let (mut found, mut closed, mut bad) = (0, 0, vec![]);
        for seed in 0..worlds {
            let mut d = Dice(seed * 7919 + 1);
            let mut w = World::default();
            let side = d.within(3.0, 16.0);
            block(&mut w, [0.0, -0.5, 0.0], [side, 1.0, side]);
            for _ in 0..(d.roll() * 24.0) as u32 {
                let half = side / 2.0;
                let pos = Pos([
                    d.within(-half, half),
                    d.within(-0.5, 3.0),
                    d.within(-half, half),
                ]);
                let shape = match (d.roll() * 4.0) as u32 {
                    0 => Shape::Sphere(d.within(0.1, 1.5)),
                    1 => Shape::Capsule {
                        radius: d.within(0.1, 1.0),
                        height: d.within(0.1, 3.0),
                    },
                    _ => Shape::Box([
                        d.within(0.05, 6.0),
                        d.within(0.05, 3.0),
                        d.within(0.05, 6.0),
                    ]),
                };
                let mut turn = || {
                    if d.roll() < 0.5 {
                        0.0
                    } else {
                        d.within(-180.0, 180.0)
                    }
                };
                let turn = Rotation([turn(), turn(), turn()]);
                w.spawn((pos, shape, turn, Solid));
            }
            let Some(floor) = build(&solids(&w), 0.4, 1.8).unwrap() else {
                continue;
            };
            let island = islands(&floor);
            for _ in 0..30 {
                let mut any = || {
                    Vec3::new(
                        d.within(-side, side) / 2.0,
                        d.within(0.0, 4.0),
                        d.within(-side, side) / 2.0,
                    )
                };
                let (from, to) = (any(), any());
                let (Some((a, start)), Some((b, _))) =
                    (floor.place(from, 0.4, 1.8), floor.place(to, 0.4, 1.8))
                else {
                    continue;
                };
                let there = floor.path(from, to, 0.4, 1.8);
                let back = floor.path(to, from, 0.4, 1.8);
                let joined = island[a] == island[b];
                if there.is_some() != joined || back.is_some() != joined {
                    bad.push(format!(
                        "{seed} {from} {to}: joined {joined} there {} back {}",
                        there.is_some(),
                        back.is_some()
                    ));
                    continue;
                }
                let (Some(there), Some(back)) = (there, back) else {
                    closed += 1;
                    continue;
                };
                found += 1;
                let long = |first: Vec3, path: &[[f32; 3]]| {
                    let mut at = first;
                    path.iter()
                        .map(|p| {
                            let p = Vec3::from(*p);
                            let l = flat_distance(at, p);
                            at = p;
                            l
                        })
                        .sum::<f32>()
                };
                let (l, m) = (
                    long(start, &there),
                    long(Vec3::from(*there.last().unwrap()), &back),
                );
                if (l - m).abs() > 0.02 {
                    bad.push(format!("{seed} {from} {to}: there {l} back {m}"));
                }
                // Walks it, asking again after each move as a follower does.
                let (mut here, mut moves) = (start, 0.0);
                while flat_distance(here, Vec3::from(*there.last().unwrap())) > 0.05 {
                    let up = Vec3::Y * 0.9;
                    let Some(way) = floor.path(here + up, to, 0.4, 1.8) else {
                        bad.push(format!("{seed} {from} {to}: lost at {here}"));
                        break;
                    };
                    let next = way.iter().map(|p| Vec3::from(*p));
                    let next = next.into_iter().find(|p| flat_distance(here, *p) >= 0.01);
                    let Some(next) = next else { break };
                    here = here.move_towards(next, 0.1);
                    moves += 0.1;
                    if moves > l * 1.5 + 1.0 {
                        bad.push(format!(
                            "{seed} {from} {to}: walks {moves} for {l}, at {here}"
                        ));
                        break;
                    }
                }
                let mut at = start;
                for p in &there {
                    let p = Vec3::from(*p);
                    for i in 0..=20 {
                        let q = at.lerp(p, i as f32 / 20.0);
                        let off = floor
                            .surface
                            .iter()
                            .map(|(_, t)| flat_distance(q, nearest(q, *t)))
                            .fold(f32::MAX, f32::min);
                        if off > 0.02 {
                            bad.push(format!(
                                "{seed} {from} {to}: leaves the floor by {off} at {q}"
                            ));
                        }
                    }
                    at = p;
                }
            }
        }
        assert!(
            bad.is_empty(),
            "{}",
            bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
        );
        assert!(found > worlds && closed > worlds / 8);
    }

    #[test]
    fn a_bad_map_never_stops_the_game() {
        let flat = |x, z| (Pos([0.0; 3]), Shape::Box([x, 0.2, z]), Rotation::default());
        let odd = [
            0.0,
            -1.0,
            1e-30,
            1e-4,
            0.05,
            0.13,
            0.4,
            5.0,
            1e4,
            1e9,
            f32::MAX,
            f32::INFINITY,
            f32::NAN,
        ];
        let mut maps = vec![];
        for x in odd {
            for z in odd {
                maps.push(vec![flat(x, z)]);
                maps.push(vec![flat(8.0, 8.0), flat(x, z)]);
            }
            maps.push(vec![(Pos([0.0; 3]), Shape::Sphere(x), Rotation::default())]);
            let shape = Shape::Capsule {
                radius: x,
                height: 1.0,
            };
            maps.push(vec![(Pos([0.0; 3]), shape, Rotation([90.0, 0.0, 0.0]))]);
            for pos in [[x, 0.0, 0.0], [0.0, x, 0.0], [-x, -x, -x]] {
                maps.push(vec![
                    flat(8.0, 8.0),
                    (Pos(pos), Shape::Box([2.0; 3]), Rotation([x; 3])),
                ]);
            }
        }
        // The same solid many times, and a stack of floors too close to each other.
        maps.push(vec![flat(8.0, 8.0); 50]);
        maps.push(
            (0..50)
                .map(|i| {
                    (
                        Pos([0.0, i as f32 * 0.01, 0.0]),
                        Shape::Box([4.0, 0.2, 4.0]),
                        Rotation::default(),
                    )
                })
                .collect(),
        );
        let mut failed = vec![];
        for (i, map) in maps.iter().enumerate() {
            for (radius, height) in [(0.4, 1.8), (1e-6, 1e-6), (0.4, 1e9), (1e9, 1.0)] {
                if i % 7 != 0 && radius != 0.4 {
                    continue;
                }
                let r = std::panic::catch_unwind(|| {
                    let mut w = World::default();
                    for m in map {
                        w.spawn((m.0, m.1, m.2, Solid));
                    }
                    let floor = build(&solids(&w), radius, height).map_err(|e| e.to_string())?;
                    if let Some(floor) = floor {
                        for to in [Vec3::ZERO, Vec3::splat(0.3), Vec3::MAX, Vec3::NAN] {
                            floor.path(Vec3::new(1.0, 0.9, 1.0), to, radius, height);
                        }
                    }
                    Ok::<_, String>(())
                });
                match r {
                    Ok(Ok(())) => (),
                    Ok(Err(e)) => failed.push(format!("ERR {e} {map:?} {radius} {height}")),
                    Err(_) => failed.push(format!("PANIC {map:?} {radius} {height}")),
                }
            }
        }
        assert!(
            failed.is_empty(),
            "{}",
            failed
                .iter()
                .take(40)
                .map(|f| f.chars().take(260).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    #[test]
    fn a_follower_takes_the_stairs_and_not_a_tall_edge() {
        // A platform 1.2 high; the stairs are far from the straight way.
        let play = |rise: f32| {
            let mut g = Game::new().setup(move |w| {
                block(w, [0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
                block(w, [0.0, 0.6, 5.0], [20.0, 1.2, 6.0]);
                let count = (1.2 / rise).round() as usize;
                for i in 1..count {
                    let top = rise * i as f32;
                    let z = 2.0 - (count - i) as f32 * 0.6 + 0.3;
                    block(w, [7.0, top / 2.0, z], [3.0, top, 0.6]);
                }
                walker(w, [-6.0, 0.9, -3.0], [-6.0, 2.1, 5.0]);
            });
            let id = g.world.each::<Follow>()[0].0;
            step(&mut g, 1200);
            (g.world.get::<Follow>(id).unwrap().arrived, at(&g, id))
        };
        let (arrived, end) = play(0.24);
        assert!(arrived && (end[1] - 2.1).abs() < 0.05, "{end:?}");
        let (arrived, end) = play(0.6);
        assert!(!arrived && end[1] < 1.0, "{end:?}");
    }

    #[test]
    fn a_follower_crosses_a_terrain_around_its_steep_hill() {
        // From above: how steep the ground is at a place, in degrees.
        let steep = |w: &World, x: f32, z: f32| {
            let y = |x, z| w.ground(x, z).unwrap();
            let (dx, dz) = (
                y(x + 0.05, z) - y(x - 0.05, z),
                y(x, z + 0.05) - y(x, z - 0.05),
            );
            (dx.hypot(dz) / 0.1).atan().to_degrees()
        };
        let land = Terrain {
            seed: 26,
            size: 30.0,
            cells: 30,
            height: 14.0,
            hills: 22.0,
            octaves: 1,
            ..Terrain::default()
        };
        let mut g = Game::new().setup(|w| {
            w.spawn((Pos([3.0, 1.0, 0.0]), land));
            let on = |w: &World, x| [x, w.ground(x, 0.0).unwrap() + 0.95, 0.0];
            let (from, to) = (on(w, -9.0), on(w, 15.0));
            walker(w, from, to);
        });
        let id = Id(2);
        let straight = (-90..=150).map(|x| steep(&g.world, x as f32 / 10.0, 0.0));
        assert!(straight.fold(0.0, f32::max) > 50.0);
        let mut steps = 0;
        while !g.world.get::<Follow>(id).unwrap().arrived {
            step(&mut g, 1);
            steps += 1;
            let [x, y, z] = at(&g, id);
            assert!(steps < 600, "stuck at {x} {y} {z}");
            let gap = y - 0.9 - g.world.ground(x, z).unwrap();
            assert!((-0.02..0.2).contains(&gap), "gap {gap} at {x} {z}");
            assert!(steep(&g.world, x, z) < 45.0, "{x} {z}");
        }
        assert!((at(&g, id)[0] - 15.0).abs() < 0.1);

        // The floor follows the terrain: without the hill the way is straight.
        let flat = Terrain {
            height: 0.0,
            ..land
        };
        g.world.set(Id(1), flat);
        let ends = [[-9.0, 1.9, 0.0], [15.0, 1.9, 0.0]];
        let way = |w: &mut World| w.path(ends[0], ends[1], 0.4, 1.8);
        assert_eq!(way(&mut g.world).unwrap().len(), 1);
        g.world.set(Id(1), Pos([3.0, 9.0, 0.0]));
        assert_eq!(way(&mut g.world), None);
    }
}
