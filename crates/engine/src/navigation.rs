//! Ways around the solids. The walkable floor is derived from the terrains and the
//! `Solid` objects in square tiles, and only the tiles around what changed are made
//! again. `rerecast` makes each tile, without joining them, and stays behind this module; the search over it is ours. No hash order here, and threads only make
//! tiles that do not read each other: the same solids and points give the same path.

use crate::physics::{Collider, EDGE, Form, Kind, STEP, form, kind};
use crate::{Id, Pos, Rotation, Solid, Terrain, Walker, World, threads};
use glam::{Mat3, Vec3, Vec3Swizzles};
use rapier3d::parry::shape::{Ball, Capsule, Cuboid, Cylinder};
use rerecast::{AreaType, BuildContoursFlags, DetailNavmesh, HeightfieldBuilder, TriMesh};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::error::Error;

/// Cells along the radius of who walks.
const CELLS: f32 = 3.0;
/// Cells along each side of a tile.
const TILE: i32 = 64;
/// Most cells along each side of the world.
// shortcut: past this the cells grow and narrow passages close; make tiles only near
// the walkers when a game has a larger world.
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
/// Changes of the solids until the floor for a size that nobody asks for is dropped.
const FORGET: u32 = 600;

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
    /// Keeps this far, between centers, from the other walkers: it steers aside as
    /// they come near, each passing by its own right. 0 steers around none.
    #[serde(default)]
    pub avoid: f32,
    /// Keeps this far, between centers, from the other walkers: it steers aside as
    /// they come near, each passing by its own right. 0 steers around none.
    #[serde(default)]
    pub avoid: f32,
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

/// A solid as it stands in the world.
type Wall = (Form, [f32; 3], Rotation);
/// Column and row of a tile, counted from the origin of the world.
type Place = [i32; 2];

/// The floors made for the current solids, one for each size of who walks.
#[derive(Default)]
pub(crate) struct Navigation {
    solids: Vec<Wall>,
    /// The objects `solids` came from; none when it must be read again.
    walls: Option<BTreeSet<Id>>,
    floors: Vec<([f32; 2], Option<Floor>, Tiles)>,
    /// `World::multithread`.
    multithread: bool,
    #[cfg(test)]
    searches: u32,
}

/// The tiles of one floor. Each depends only on the solids around it, so a floor
/// changed bit by bit is equal to one made at once.
#[derive(Default)]
struct Tiles {
    cell: f32,
    multithread: bool,
    made: BTreeMap<Place, Tile>,
    /// Changes of the solids since the floor was joined.
    behind: u32,
    #[cfg(test)]
    built: u32,
}

#[derive(Default)]
struct Tile {
    solids: Vec<Wall>,
    /// Hash of the surface: tells one floor from another without a history.
    ground: u32,
    /// Columns and rows from the origin of the world, and the height.
    corners: Vec<([i32; 2], f32)>,
    /// Around each polygon: a corner, and the polygon across the edge to the next one.
    polygons: Vec<Vec<(usize, Option<usize>)>>,
    surface: Vec<(usize, [Vec3; 3])>,
}

/// An edge of a polygon that lies on the border of its tile.
struct Side {
    polygon: usize,
    /// Row or column and corner of both ends, the lower first.
    ends: [(i32, usize); 2],
    /// The one who leaves has the lower end at the left.
    low_left: bool,
    /// Row or column and height, sorted.
    heights: Vec<(f32, f32)>,
    linked: Vec<[(i32, usize); 2]>,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
struct Floor {
    corners: Vec<Vec3>,
    /// The corners beside a wall: only there does a shortest way turn.
    turns: Vec<bool>,
    polygons: Vec<Polygon>,
    /// Polygons with the same number are connected.
    islands: Vec<usize>,
    /// Triangles that follow the real height, each with its polygon.
    surface: Vec<(usize, [Vec3; 3])>,
    /// Side of a tile.
    side: f32,
    grounds: BTreeMap<Place, u32>,
}

/// Convex; the edges with a polygon on the other side.
type Polygon = Vec<Door>;

#[cfg_attr(test, derive(Debug, PartialEq))]
struct Door {
    to: usize,
    /// Corners at the left and at the right of who leaves.
    sides: [usize; 2],
}

fn solids(w: &World) -> Vec<Wall> {
    w.each::<Collider>()
        .into_iter()
        .filter(|(id, _)| kind(w, *id) == Some(Kind::Solid) && w.get::<Terrain>(*id).is_none())
        .filter_map(|(id, collider)| {
            let turn = w.get::<Rotation>(id).unwrap_or_default();
            let pos = w.get::<Pos>(id)?.0;
            // It is nowhere, and NaN never equals itself: the floor would be made
            // again in every step.
            let known = [pos, turn.0];
            let known = known.as_flattened().iter().all(|v| v.is_finite());
            Some((form(w, collider).filter(|_| known)?, pos, turn))
        })
        .chain(w.each().into_iter().filter_map(|(id, terrain)| {
            let at = w.get::<Pos>(id)?.0;
            let known = at.iter().all(|v| v.is_finite());
            known.then_some((Form::Terrain(terrain), at, Rotation::default()))
        }))
        .collect()
}

/// A box around a solid, inside the limits of the world.
fn bounds((form, pos, turn): &Wall) -> [Vec3; 2] {
    let pos = Vec3::from(*pos);
    let (low, high) = match form {
        Form::Collider(_) | Form::Model { .. } => {
            let [low, high] = local(form);
            let (center, half) = ((low + high) / 2.0, (high - low) / 2.0);
            let axes = Mat3::from_quat(turn.quat());
            let center = pos + axes * center;
            let half = axes.x_axis.abs() * half.x
                + axes.y_axis.abs() * half.y
                + axes.z_axis.abs() * half.z;
            (center - half, center + half)
        }
        Form::Terrain(terrain) => {
            let half = Vec3::new(terrain.size, 0.0, terrain.size) / 2.0;
            (pos - half, pos + half.with_y(terrain.height))
        }
    };
    [low.max(Vec3::splat(-EDGE)), high.min(Vec3::splat(EDGE))]
}

/// The box around a collider before it is turned and put in place.
fn local(form: &Form) -> [Vec3; 2] {
    let half = match form {
        &Form::Collider(Collider::Box(size)) => Vec3::from(size) / 2.0,
        &Form::Collider(Collider::Sphere(radius)) => Vec3::splat(radius),
        &Form::Collider(Collider::Capsule { radius, height }) => {
            Vec3::new(radius, radius.max(height / 2.0), radius)
        }
        &Form::Collider(Collider::Cylinder { radius, height }) => {
            Vec3::new(radius, height / 2.0, radius)
        }
        &Form::Model {
            ref triangles,
            scale,
            offset,
            ..
        } => {
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            for p in Form::corners(triangles, scale, offset) {
                let p = Vec3::new(p.x, p.y, p.z);
                (low, high) = (low.min(p), high.max(p));
            }
            return [low, high];
        }
        Form::Collider(_) | Form::Terrain(_) => Vec3::ZERO,
    };
    [-half, half]
}

// shortcut: a hull blocks paths as its mesh does; wrap it when a path goes through.
fn triangles((form, pos, turn): &Wall) -> Vec<[Vec3; 3]> {
    let pos = Vec3::from(*pos);
    let turn = turn.quat();
    let (points, faces) = match form {
        Form::Terrain(terrain) => return terrain.faces().map(|t| t.map(|p| p + pos)).collect(),
        &Form::Model {
            ref triangles,
            scale,
            offset,
            ..
        } => {
            let points = Form::corners(triangles, scale, offset);
            let faces = (0..points.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
            let faces = faces.collect();
            (points, faces)
        }
        &Form::Collider(Collider::Box(size)) => {
            Cuboid::new(size.map(|v| v / 2.0).into()).to_trimesh()
        }
        &Form::Collider(Collider::Sphere(radius)) => Ball::new(radius).to_trimesh(20, 20),
        &Form::Collider(Collider::Capsule { radius, height }) => {
            Capsule::new_y((height / 2.0 - radius).max(0.0), radius).to_trimesh(20, 20)
        }
        &Form::Collider(Collider::Cylinder { radius, height }) => {
            Cylinder::new(height / 2.0, radius).to_trimesh(20)
        }
        Form::Collider(_) => return vec![],
    };
    let place = |i: u32| {
        let p = points[i as usize];
        turn * Vec3::new(p.x, p.y, p.z) + pos
    };
    faces.into_iter().map(|face| face.map(place)).collect()
}

/// What the library needs to know, in cells.
struct Grid {
    cell: f32,
    rise: f32,
    headroom: u16,
    climb: u16,
    erosion: u16,
}

impl Grid {
    fn new(radius: f32, height: f32, cell: f32) -> Self {
        let rise = cell / 2.0;
        Self {
            cell,
            rise,
            headroom: (height / rise).ceil() as u16,
            // shortcut: paths take every walker as one with `step` 0.3; read
            // `Walker::step` when one with a lower step gets a path it cannot walk.
            // The steps a walker goes up, and at least two rises for each cell, so
            // that the steepest slope passes.
            climb: ((STEP / rise) as u16).max(2),
            // One more cell pays for the simplified outline.
            erosion: (radius / cell).ceil() as u16 + 1,
        }
    }

    /// Cells around a tile that are made and thrown away, so that both sides of a
    /// border see the same walls.
    fn border(&self) -> u16 {
        self.erosion + 3
    }

    /// The tiles that something between these points changes.
    fn around(&self, low: Vec3, high: Vec3) -> impl Iterator<Item = Place> + use<> {
        let (border, side) = (f32::from(self.border()), TILE as f32);
        let first = ((low.xz() / self.cell - border) / side).floor().as_ivec2();
        let last = ((high.xz() / self.cell + border) / side).floor().as_ivec2();
        (first.x..=last.x).flat_map(move |x| (first.y..=last.y).map(move |z| [x, z]))
    }

    /// Heights closer than this at the same place are the same floor: two floors have
    /// the headroom between them, and one cell differs from the next by a climb.
    fn same(&self) -> f32 {
        let climb = self.climb.saturating_add(2).min(self.headroom);
        f32::from(climb.max(self.headroom / 2)) * self.rise
    }
}

fn build_tile(at: Place, faces: &[[Vec3; 3]], grid: &Grid) -> Result<Tile, Box<dyn Error>> {
    let mut tile = Tile::default();
    let Grid { cell, rise, .. } = *grid;
    let mut solid = TriMesh {
        vertices: faces
            .as_flattened()
            .iter()
            .map(|p| p.to_array().into())
            .collect(),
        area_types: vec![AreaType::NOT_WALKABLE; faces.len()],
        indices: (0..faces.len() as u32)
            .map(|i| [i * 3, i * 3 + 1, i * 3 + 2].into())
            .collect(),
    };
    solid.mark_walkable_triangles(SLOPE.to_radians());
    let Some(mut aabb) = solid.compute_aabb() else {
        return Ok(tile);
    };
    let border = i32::from(grid.border());
    let first = at.map(|i| i * TILE - border);
    let across = (TILE + border * 2) as f32 * cell;
    aabb.min.x = first[0] as f32 * cell;
    aabb.min.z = first[1] as f32 * cell;
    aabb.max.x = aabb.min.x + across;
    aabb.max.z = aabb.min.z + across;
    // Counted from the origin, so that the next tile has the same heights.
    aabb.min.y = (aabb.min.y.max(-EDGE) / rise).floor() * rise;
    aabb.max.y = aabb.max.y.min(EDGE);
    let mut field = HeightfieldBuilder {
        aabb,
        cell_size: cell,
        cell_height: rise,
    }
    .build()?;
    field.rasterize_triangles(&solid, grid.climb)?;
    field.filter_walkable_low_height_spans(grid.headroom);
    let mut open = field.into_compact(grid.headroom, grid.climb)?;
    let past = |first: i32, i: u16| ((first + i32::from(i)) as f32 + 0.5).abs() * cell > EDGE;
    for (x, z) in (0..open.width).flat_map(|x| (0..open.height).map(move |z| (x, z))) {
        if past(first[0], x) || past(first[1], z) {
            let column = open.cell_at(x, z).index_range();
            open.areas[column].fill(AreaType::NOT_WALKABLE);
        }
    }
    open.erode_walkable_area(grid.erosion);
    open.build_distance_field();
    open.build_regions(grid.border(), 16, 400)?;
    let outline = open.build_contours(1.0, 0, BuildContoursFlags::default());
    let flat = outline.into_polygon_mesh(6)?;
    let detail = DetailNavmesh::new(&flat, &open, cell * 6.0, rise)?;

    let bottom = flat.aabb.min.y;
    let corners = flat.vertices.iter().map(|v| {
        let [x, y, z] = v.to_array();
        let place = [at[0] * TILE + i32::from(x), at[1] * TILE + i32::from(z)];
        (place, bottom + f32::from(y) * rise)
    });
    tile.corners = corners.collect();
    let size = flat.max_vertices_per_polygon as usize;
    let polygons = flat.polygons().zip(flat.polygon_neighbors.chunks(size));
    let polygons = polygons.map(|(around, others)| {
        let across = others.iter().map(|to| usize::from(*to));
        let across = across.map(|to| (to < flat.polygon_count()).then_some(to));
        around.map(usize::from).zip(across).collect()
    });
    tile.polygons = polygons.collect();
    let mut ground = crc32fast::Hasher::new();
    for (index, part) in detail.meshes.iter().enumerate() {
        let first = part.base_triangle_index as usize;
        for face in &detail.triangles[first..first + part.triangle_count as usize] {
            let corner = |v| detail.vertices[part.base_vertex_index as usize + usize::from(v)];
            let face = face.map(|v| Vec3::from(corner(v).to_array()));
            // The nearest point on a triangle divides by its area.
            if (face[1] - face[0]).xz().perp_dot((face[2] - face[0]).xz()) != 0.0 {
                for value in face.iter().flat_map(Vec3::to_array) {
                    ground.update(&value.to_le_bytes());
                }
                tile.surface.push((index, face));
            }
        }
    }
    tile.ground = ground.finalize();
    Ok(tile)
}

impl Tiles {
    /// The floor for these solids and what went wrong; None when nobody of this size
    /// fits anywhere.
    fn refresh(
        &mut self,
        solids: &[Wall],
        radius: f32,
        height: f32,
    ) -> (Option<Floor>, Vec<String>) {
        self.behind = 0;
        let boxes: Vec<_> = solids.iter().map(bounds).collect();
        let low = boxes.iter().fold(Vec3::MAX, |all, b| all.min(b[0]));
        let high = boxes.iter().fold(Vec3::MIN, |all, b| all.max(b[1]));
        let size = (high - low).xz();
        let cell = (radius / CELLS).max(size.max_element() / GRID);
        // Not even one cell.
        if solids.is_empty() || size.min_element() < cell {
            self.made.clear();
            return (None, vec![]);
        }
        if self.cell != cell {
            self.made.clear();
            self.cell = cell;
        }
        let grid = Grid::new(radius, height, cell);

        let mut near: BTreeMap<Place, Vec<usize>> = BTreeMap::new();
        for (i, [low, high]) in boxes.iter().enumerate() {
            if low.cmple(*high).all() {
                for at in grid.around(*low, *high) {
                    near.entry(at).or_default().push(i);
                }
            }
        }
        self.made.retain(|at, _| near.contains_key(at));
        near.retain(|at, now| {
            let now = now.iter().map(|i| &solids[*i]);
            let made = self.made.get(at);
            !made.is_some_and(|tile| tile.solids.iter().eq(now))
        });
        let mut faces: BTreeMap<Place, Vec<[Vec3; 3]>> = BTreeMap::new();
        // shortcut: a tile with terrain makes all the triangles of that terrain again;
        // keep them when solids move over large terrains.
        for i in near.values().flatten().copied().collect::<BTreeSet<_>>() {
            for face in triangles(&solids[i]) {
                let edge = Vec3::splat(EDGE);
                let low = face[0].min(face[1]).min(face[2]).max(-edge);
                let high = face[0].max(face[1]).max(face[2]).min(edge);
                for at in grid.around(low, high).filter(|at| near.contains_key(at)) {
                    faces.entry(at).or_default().push(face);
                }
            }
        }
        let mut errors = vec![];
        let near: Vec<_> = near.into_iter().collect();
        let tiles = threads::map(self.multithread, &near, |(at, _)| {
            let faces = faces.get(at).map_or(&[][..], Vec::as_slice);
            // A young library: its panic must not end the game.
            let tile =
                crate::crash::caught(|| build_tile(*at, faces, &grid).map_err(|e| e.to_string()));
            tile.unwrap_or_else(|_| Err("panic".into()))
        });
        for ((at, now), tile) in near.into_iter().zip(tiles) {
            let mut tile = tile.unwrap_or_else(|e| {
                errors.push(e);
                Tile::default()
            });
            tile.solids = now.into_iter().map(|i| solids[i].clone()).collect();
            self.made.insert(at, tile);
            #[cfg(test)]
            {
                self.built += 1;
            }
        }
        (Some(self.join(&grid)), errors)
    }

    /// One floor from all the tiles. The library only cuts at the borders; the edges
    /// that meet there are linked here, where they overlap at the same height.
    fn join(&self, grid: &Grid) -> Floor {
        let cell = grid.cell;
        let mut floor = Floor {
            corners: vec![],
            turns: vec![],
            polygons: vec![],
            islands: vec![],
            surface: vec![],
            side: TILE as f32 * cell,
            grounds: self.made.iter().map(|(at, t)| (*at, t.ground)).collect(),
        };
        // The corners on the borders, shared by the tiles.
        let mut shared: BTreeMap<[i32; 2], Vec<usize>> = BTreeMap::new();
        // By axis and tile: the edges at the lower border of that tile, seen from the
        // tile before it and from itself.
        let mut borders: BTreeMap<(usize, Place), [Vec<Side>; 2]> = BTreeMap::new();
        // The corners on the borders that the triangles of a polygon must have.
        let mut pins: Vec<Vec<usize>> = vec![];
        for (at, tile) in &self.made {
            let first = floor.polygons.len();
            let mut ids = vec![];
            for (place, y) in &tile.corners {
                let new = floor.corners.len();
                let mut id = new;
                if place.iter().any(|v| v % TILE == 0) {
                    let known = shared.entry(*place).or_default();
                    let gap = |id: &usize| (floor.corners[*id].y - y).abs();
                    let same = known.iter().copied().find(|id| gap(id) < grid.same());
                    id = same.unwrap_or_else(|| {
                        known.push(new);
                        new
                    });
                }
                if id == new {
                    let [x, z] = place.map(|v| v as f32 * cell);
                    floor.corners.push(Vec3::new(x, *y, z));
                    floor.turns.push(false);
                }
                ids.push(id);
            }
            let mut surface = tile.surface.iter().peekable();
            for (index, around) in tile.polygons.iter().enumerate() {
                let mut own = vec![];
                while let Some((_, face)) = surface.next_if(|(i, _)| *i == index) {
                    own.push(*face);
                }
                let mut doors = vec![];
                let mut pinned = vec![];
                for (i, (from, across)) in around.iter().enumerate() {
                    let to = around[(i + 1) % around.len()].0;
                    let places = [*from, to].map(|corner| tile.corners[corner].0);
                    if places[0].iter().any(|v| v % TILE == 0) {
                        pinned.push(ids[*from]);
                    }
                    if let Some(across) = across {
                        let sides = [ids[to], ids[*from]];
                        doors.push(Door {
                            to: first + across,
                            sides,
                        });
                        continue;
                    }
                    let on = |axis: usize| {
                        let line = places[0][axis];
                        (line == places[1][axis] && line % TILE == 0).then_some((axis, line / TILE))
                    };
                    let Some((axis, line)) = on(0).or_else(|| on(1)) else {
                        floor.turns[ids[*from]] = true;
                        floor.turns[ids[to]] = true;
                        continue;
                    };
                    let along = 1 - axis;
                    let mut ends = [(places[0][along], ids[*from]), (places[1][along], ids[to])];
                    let low_left = ends[0].0 > ends[1].0;
                    ends.sort_unstable();
                    let line_at = (line * TILE) as f32 * cell;
                    let points = own
                        .iter()
                        .flatten()
                        .map(|p| (p.xz()[axis], p.xz()[along], p.y));
                    let points = points.filter(|(d, ..)| (d - line_at).abs() < cell / 4.0);
                    let mut heights: Vec<_> = points.map(|(_, t, y)| (t / cell, y)).collect();
                    heights.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                    let mut tile = *at;
                    tile[axis] = line;
                    let own_side = usize::from(line == at[axis]);
                    borders.entry((axis, tile)).or_default()[own_side].push(Side {
                        polygon: first + index,
                        ends,
                        low_left,
                        heights,
                        linked: vec![],
                    });
                }
                floor.polygons.push(doors);
                pins.push(pinned);
                floor
                    .surface
                    .extend(own.into_iter().map(|face| (first + index, face)));
            }
        }

        for [before, after] in borders.values_mut() {
            for a in before.iter_mut() {
                for b in after.iter_mut() {
                    // Each end of the overlap is a corner of one of them.
                    let low = a.ends[0].max(b.ends[0]);
                    let high = if a.ends[1].0 <= b.ends[1].0 {
                        a.ends[1]
                    } else {
                        b.ends[1]
                    };
                    let near = |at: i32| (a.height(at) - b.height(at)).abs() < grid.same();
                    if low.0 >= high.0 || !near(low.0) || !near(high.0) {
                        continue;
                    }
                    let across = [b.polygon, a.polygon];
                    for (side, to) in [&mut *a, &mut *b].into_iter().zip(across) {
                        side.linked.push([low, high]);
                        let sides = if side.low_left {
                            [low.1, high.1]
                        } else {
                            [high.1, low.1]
                        };
                        floor.polygons[side.polygon].push(Door { to, sides });
                        pins[side.polygon].extend(sides);
                    }
                }
            }
            // What has nothing on the other side is a wall.
            for side in before.iter_mut().chain(after) {
                side.linked.sort_unstable();
                let mut open = side.ends[0];
                for [low, high] in side.linked.iter().copied().chain([[side.ends[1]; 2]]) {
                    if low.0 > open.0 {
                        floor.turns[open.1] = true;
                        floor.turns[low.1] = true;
                    }
                    open = open.max(high);
                }
            }
        }
        let surface = std::mem::take(&mut floor.surface);
        for (polygon, face) in surface {
            let pins = pins[polygon].iter().map(|id| floor.corners[*id]);
            let faces = pins.fold(vec![face], |faces, pin| {
                let faces = faces.into_iter();
                faces
                    .flat_map(|face| with_corner(face, pin, cell / 4.0))
                    .collect()
            });
            floor
                .surface
                .extend(faces.into_iter().map(|face| (polygon, face)));
        }

        floor.islands = vec![usize::MAX; floor.polygons.len()];
        for first in 0..floor.polygons.len() {
            let mut open = vec![first];
            while let Some(i) = open.pop() {
                if floor.islands[i] == usize::MAX {
                    floor.islands[i] = first;
                    open.extend(floor.polygons[i].iter().map(|door| door.to));
                }
            }
        }
        floor
    }
}

impl Side {
    fn height(&self, at: i32) -> f32 {
        let at = at as f32;
        let after = self.heights.partition_point(|(t, _)| *t < at);
        let last = self.heights.len().saturating_sub(1);
        let get = |i: usize| self.heights.get(i).copied().unwrap_or((at, f32::NAN));
        let ((t, y), (u, z)) = (get(after.saturating_sub(1)), get(after.min(last)));
        if u - t < 0.01 {
            z
        } else {
            y + (z - y) * (at - t) / (u - t)
        }
    }
}

/// The triangle with `corner`, which is on the border of a tile, moved to exactly that
/// place or cut there: then the triangles on both sides have the same corners.
fn with_corner(face: [Vec3; 3], corner: Vec3, near: f32) -> Vec<[Vec3; 3]> {
    if let Some(i) = face.iter().position(|p| flat_distance(*p, corner) < near) {
        let mut face = face;
        face[i] = corner;
        return vec![face];
    }
    for i in 0..3 {
        let [a, b, c] = [face[i], face[(i + 1) % 3], face[(i + 2) % 3]];
        let on = |axis: usize| {
            let from = |p: Vec3| p.xz()[axis] - corner.xz()[axis];
            let along = |p: Vec3| p.xz()[1 - axis] - corner.xz()[1 - axis];
            from(a).abs().max(from(b).abs()) < near && along(a) * along(b) < 0.0
        };
        if on(0) || on(1) {
            return vec![[a, corner, c], [corner, b, c]];
        }
    }
    vec![face]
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

    /// Hash of the tiles under a way, or of all of them.
    fn ground(&self, way: Option<&[Vec3]>) -> u32 {
        let mut hash = crc32fast::Hasher::new();
        let Some(way) = way else {
            for ground in self.grounds.values() {
                hash.update(&ground.to_le_bytes());
            }
            return hash.finalize();
        };
        let tile = |v: f32| (v / self.side).floor() as i32;
        for (i, from) in way.iter().enumerate() {
            let to = way.get(i + 1).unwrap_or(from);
            let (low, high) = if from.x <= to.x {
                (from, to)
            } else {
                (to, from)
            };
            let z = |x: f32| match high.x - low.x {
                0.0 => low.z,
                across => low.z + (high.z - low.z) * ((x - low.x) / across).clamp(0.0, 1.0),
            };
            for column in tile(low.x)..=tile(high.x) {
                let [mut a, mut b] = [column, column + 1].map(|i| tile(z(i as f32 * self.side)));
                if low.x == high.x {
                    (a, b) = (tile(low.z), tile(high.z));
                }
                for row in a.min(b)..=a.max(b) {
                    let ground = self.grounds.get(&[column, row]).copied();
                    hash.update(&ground.unwrap_or_default().to_le_bytes());
                }
            }
        }
        hash.finalize()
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
        self.parts.navigation.multithread = self.multithread;
        self.parts.navigation.update(solids(self));
        self.parts
            .navigation
            .path(from.into(), to.into(), radius, height)
    }
}

impl Navigation {
    fn update(&mut self, now: Vec<Wall>) {
        if self.solids != now {
            for (.., tiles) in &mut self.floors {
                tiles.behind += 1;
            }
            self.floors.retain(|(.., tiles)| tiles.behind < FORGET);
            self.solids = now;
        }
    }

    fn floor(&mut self, radius: f32, height: f32) -> Option<&Floor> {
        if !(radius > 0.0 && height > 0.0) {
            return None;
        }
        let size = [radius, height];
        let known = self.floors.iter().position(|(s, ..)| *s == size);
        let index = known.unwrap_or_else(|| {
            let tiles = Tiles {
                behind: 1,
                ..Tiles::default()
            };
            self.floors.push((size, None, tiles));
            self.floors.len() - 1
        });
        let (_, floor, tiles) = &mut self.floors[index];
        if tiles.behind > 0 {
            tiles.multithread = self.multithread;
            let (made, errors) = tiles.refresh(&self.solids, radius, height);
            for error in errors {
                eprintln!("no floor in a tile for radius {radius} and height {height}: {error}");
            }
            *floor = made;
        }
        floor.as_ref()
    }

    fn path(&mut self, from: Vec3, to: Vec3, radius: f32, height: f32) -> Option<Vec<[f32; 3]>> {
        #[cfg(test)]
        {
            self.searches += 1;
        }
        self.floor(radius, height)?.path(from, to, radius, height)
    }

    /// Hash of the floor under a way, or under everything without one, since then any
    /// change may open it; 0 without a floor.
    fn ground(&mut self, radius: f32, height: f32, follow: &Follow, start: [f32; 3]) -> u32 {
        let way = [start].into_iter().chain(follow.path.iter().copied());
        let way: Vec<_> = way.map(Vec3::from).collect();
        let known = follow.arrived || !follow.path.is_empty();
        let floor = self.floor(radius, height);
        floor.map_or(0, |floor| floor.ground(known.then_some(&way)))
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
pub(crate) fn check(w: &World, out: &mut Vec<Value>) {
    for (id, follow) in w.each::<Follow>() {
        if !w.has::<Walker>(id) {
            out.push(json!({"code": "no_walker", "id": id}));
        } else if follow.route.is_some() && follow.path.is_empty() && !follow.arrived {
            out.push(json!({"code": "no_path", "id": id}));
        }
    }
}

pub(crate) fn step(w: &mut World) {
    // Before anything else: what physics takes later in this step is not seen again.
    let touches = |walls: &BTreeSet<Id>| {
        let wall = |&id| walls.contains(&id) || w.has::<Solid>(id) || w.has::<Terrain>(id);
        w.changes.touched.iter().any(wall)
    };
    if w.parts.navigation.walls.as_ref().is_some_and(touches) {
        w.parts.navigation.walls = None;
    }
    let followers = w.each::<Follow>();
    if followers.is_empty() {
        return;
    }
    w.parts.navigation.multithread = w.multithread;
    if w.parts.navigation.walls.is_none() {
        let walls = w.with::<Solid>().into_iter().chain(w.with::<Terrain>());
        w.parts.navigation.walls = Some(walls.collect());
        let solids = solids(w);
        w.count("solids_read", solids.len());
        w.parts.navigation.update(solids);
    }
    // The old way, every step: nothing that was not marked may differ.
    #[cfg(test)]
    assert!(
        w.parts.navigation.solids == solids(w),
        "a wall was not marked"
    );
    // First who needs a new way, then the searches, which only read the floors, then
    // the steps. One follower never reads what another writes.
    let mut all = vec![];
    for (id, mut follow) in followers {
        let (Some(walker), Some(Pos(at)), Some(shape)) =
            (w.get::<Walker>(id), w.get::<Pos>(id), w.get::<Collider>(id))
        else {
            continue;
        };
        let Some(shape) = form(w, shape) else {
            continue;
        };
        let [low, high] = local(&shape);
        let size = high - low;
        let (radius, height) = match shape {
            Form::Collider(Collider::Box(_)) => (size.x.hypot(size.z) / 2.0, size.y),
            _ => (size.x.max(size.z) / 2.0, size.y),
        };
        let here = Vec3::from(at);
        let steps = follow.route.as_ref().map_or(w.tick, |r| r.steps + 1);
        let due = (steps + id.0).is_multiple_of(REFRESH);
        let kept = follow.route.take().filter(|route| {
            !due && follow.keeps(route, here)
                && route.ground
                    == w.parts
                        .navigation
                        .ground(radius, height, &follow, route.start)
        });
        let search = kept.is_none();
        let route = match kept {
            Some(mut route) => {
                if follow.arrived {
                    follow.path = vec![route.start];
                }
                route.steps = steps;
                route
            }
            None => {
                // Made here, one at a time, so that the searches find it.
                w.parts.navigation.floor(radius, height);
                Route {
                    to: follow.to,
                    start: at,
                    ground: 0,
                    steps,
                }
            }
        };
        all.push((id, walker, follow, route, [radius, height], at, search));
    }
    w.count("path_searches", all.iter().filter(|one| one.6).count());
    let searches: Vec<_> = all
        .iter()
        .filter(|one| one.6)
        .map(|(_, _, follow, _, size, at, _)| (Vec3::from(*at), Vec3::from(follow.to), *size))
        .collect();
    #[cfg(test)]
    {
        w.parts.navigation.searches += searches.len() as u32;
    }
    let navigation = &w.parts.navigation;
    let mut found = threads::map(w.multithread, &searches, |&(from, to, size)| {
        let floor = navigation.floors.iter().find(|(s, ..)| *s == size);
        let floor = floor.and_then(|(_, floor, _)| floor.as_ref())?;
        floor.path(from, to, size[0], size[1])
    })
    .into_iter();
    // Where the others are before this step moves anyone.
    let crowd: Vec<(Id, Vec3)> = if all.iter().any(|one| one.2.avoid > 0.0) {
        let walkers = w.each::<Walker>().into_iter();
        walkers
            .filter_map(|(id, _)| Some((id, w.get::<Pos>(id)?.0.into())))
            .collect()
    } else {
        vec![]
    };
    for (id, mut walker, mut follow, mut route, [radius, height], at, search) in all {
        let here = Vec3::from(at);
        if search {
            follow.path = found.next().flatten().unwrap_or_default();
        }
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
        route.ground = w
            .parts
            .navigation
            .ground(radius, height, &follow, route.start);
        follow.route = Some(route);
        let toward = follow.path.first().map_or(Vec3::ZERO, |next| {
            let way = (Vec3::from(*next) - here).with_y(0.0);
            // Does not go past the turn.
            way.normalize_or_zero()
                * follow
                    .speed
                    .min(way.length() * STEPS_PER_SECOND / w.time_scale())
        });
        // shortcut: looks at every walker, and one pushed off its way searches again;
        // keep them in a grid when a game has hundreds that avoid.
        let others = crowd.iter().filter(|one| one.0 != id);
        let toward = others.fold(toward, |toward, (_, other)| {
            let from = (here - *other).with_y(0.0);
            let near = 1.0 - from.length() / follow.avoid;
            if !(near > 0.0 && (here.y - other.y).abs() < height) || toward == Vec3::ZERO {
                return toward;
            }
            let ahead = toward.normalize_or_zero();
            let right = Vec3::new(-ahead.z, 0.0, ahead.x);
            let aside = from.normalize_or_zero() + right;
            (toward + aside * near * follow.speed).clamp_length_max(follow.speed)
        });
        walker.velocity = [toward.x, walker.velocity[1], toward.z];
        w.update(id, walker);
        w.set(id, follow);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Collider, Game, Id, Name, Shape, Solid};
    use serde_json::{Value, json};

    const SIZE: Shape = Shape::Capsule {
        radius: 0.4,
        height: 1.8,
    };

    fn block(w: &mut World, at: [f32; 3], size: [f32; 3]) -> Id {
        w.spawn((
            Pos(at),
            Shape::Box(size),
            Collider::from(Shape::Box(size)),
            Solid,
        ))
    }

    /// A floor of 20 by 20 cut by a wall at z = 0 with one gap, from x = 6 to x = 10.
    fn yard(w: &mut World) {
        block(w, [0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
        block(w, [-2.0, 1.0, 0.0], [16.0, 2.0, 0.4]);
    }

    fn walker(w: &mut World, at: [f32; 3], to: [f32; 3]) -> Id {
        let name = Name("walker".into());
        w.spawn((
            name,
            Pos(at),
            SIZE,
            Collider::from(SIZE),
            Walker {
                step: 0.3,
                slope: 45.0,
                ..Walker::new(80.0)
            },
            Follow::new(to, 4.0),
        ))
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
    fn walkers_that_avoid_pass_each_other_with_room() {
        let mut g = Game::default();
        block(&mut g.world, [0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
        let ends = [[0.0, 0.9, -5.0], [0.0, 0.9, 5.0]];
        let pair = [[0, 1], [1, 0]].map(|[from, to]| {
            let id = walker(&mut g.world, ends[from], ends[to]);
            let follow = g.world.get::<Follow>(id).unwrap();
            g.world.set(
                id,
                Follow {
                    avoid: 2.0,
                    ..follow
                },
            );
            id
        });
        let mut closest = f32::MAX;
        for _ in 0..300 {
            step(&mut g, 1);
            let [a, b] = pair.map(|id| Vec3::from(at(&g, id)));
            closest = closest.min(flat_distance(a, b));
        }
        assert!(closest > 0.9, "{closest}");
        assert!(
            pair.iter()
                .all(|id| g.world.get::<Follow>(*id).unwrap().arrived)
        );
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
            w.spawn((
                Pos([0.0, 1.0, 0.0]),
                shape,
                Collider::from(shape),
                Rotation(turn),
                Solid,
            ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                block(w, [0.0, -0.5, 0.0], [30.0, 1.0, 30.0]);
                // A bridge 3 above the ground, and a ramp of 30 degrees up to it.
                block(w, [0.0, 2.9, 0.0], [4.0, 0.2, 10.0]);
                let slope = Shape::Box([4.0, 0.2, 6.4]);
                let ramp = Rotation([-30.0, 0.0, 0.0]);
                w.spawn((
                    Pos([0.0, 1.36, -7.65]),
                    slope,
                    ramp,
                    Collider::from(slope),
                    Solid,
                ));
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
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .setup(|w| {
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
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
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
        w.parts.navigation.floors[0]
            .1
            .as_mut()
            .unwrap()
            .corners
            .push(Vec3::MAX);
        let marked = |w: &World| {
            w.parts.navigation.floors[0]
                .1
                .as_ref()
                .unwrap()
                .corners
                .ends_with(&[Vec3::MAX])
        };
        let ball = w.spawn((
            Pos([3.0; 3]),
            Shape::Sphere(0.5),
            Collider::from(Shape::Sphere(0.5)),
            Body {
                friction: 0.5,
                ..Body::new(10.0)
            },
        ));
        w.set(ball, Pos([4.0; 3]));
        assert_eq!(look(&mut w), way);
        assert!(marked(&w), "a body is not part of the map");
        for (pos, shape) in [(f32::NAN, 1.0), (0.0, f32::NAN)] {
            w.spawn((
                Pos([pos; 3]),
                Shape::Sphere(shape),
                Collider::from(Shape::Sphere(shape)),
                Solid,
            ));
        }
        assert_eq!(look(&mut w), way);
        assert!(marked(&w), "a solid with NaN does not change the map");
        w.set(Id(2), Pos([-3.0, 1.0, 0.0]));
        assert_ne!(look(&mut w), way);
        assert!(!marked(&w));
    }

    /// The whole floor at once.
    fn build(solids: &[Wall], radius: f32, height: f32) -> Result<Option<Floor>, String> {
        let (floor, errors) = Tiles::default().refresh(solids, radius, height);
        errors.into_iter().next().map_or(Ok(floor), Err)
    }

    /// Searches made while `n` steps run.
    fn searches(g: &mut Game, n: u32) -> u32 {
        let before = g.world.parts.navigation.searches;
        step(g, n);
        g.world.parts.navigation.searches - before
    }

    /// The walker is `Id(3)`: its refresh is due in the steps 27, 57, 87...
    fn walk() -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .setup(|w| {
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

        let far = block(&mut g.world, [-9.0, 0.5, -9.0], [1.0; 3]);
        assert_eq!(searches(&mut g, 1), 0, "a new floor far from the way");
        g.world.despawn(far);
        let [x, _, z] = at(&g, id);
        let near = block(&mut g.world, [x, 0.0, z], [0.5, 0.1, 0.5]);
        assert_eq!(searches(&mut g, 1), 1, "a new floor under the way");
        g.world.despawn(near);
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
    fn followers_walk_the_same_with_every_core() {
        let play = |on: bool| {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    w.multithread = on;
                    yard(w);
                    for i in 0..30 {
                        let x = (i % 10) as f32 * 1.5 - 7.0;
                        let z = -3.0 - (i / 10) as f32 * 1.5;
                        walker(w, [x, 0.9, z], [-x, 0.9, 6.0]);
                    }
                });
            let mut log = vec![];
            for _ in 0..30 {
                step(&mut g, 10);
                log.push(g.handle(&json!({"op": "query", "name": "walker"})));
            }
            log
        };
        let one = play(false);
        assert_ne!(one[0], one[29], "they walk");
        assert!(play(true) == one);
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
                w.spawn((pos, shape, Collider::from(shape), turn, Solid));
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

    /// Some solids over a floor of this side, as the dice fall.
    fn scatter(d: &mut Dice, side: f32, count: usize) -> Vec<Wall> {
        let mut all = vec![(
            Form::Collider(Collider::Box([side, 1.0, side])),
            [0.0, -0.5, 0.0],
            Rotation::default(),
        )];
        for _ in 0..count {
            let mut size = || d.within(0.3, 6.0);
            let shape = Shape::Box([size(), size() / 2.0, size()]);
            let mut place = || d.within(-side, side) / 2.0;
            let pos = [place(), 0.5, place()];
            let turn = Rotation([0.0, d.within(-180.0, 180.0), 0.0]);
            all.push((Form::Collider(shape.into()), pos, turn));
        }
        all
    }

    #[test]
    fn the_borders_of_the_tiles_do_not_change_the_ways() {
        let mut d = Dice(5);
        let (mut found, mut closed) = (0, 0);
        for world in 0..12 {
            let mut here = scatter(&mut d, 30.0, 40);
            if world % 2 == 1 {
                // Hills with slopes that are too steep here and there.
                let land = Terrain {
                    seed: world,
                    size: 30.0,
                    cells: 60,
                    height: 3.5,
                    hills: 6.0,
                    ..Terrain::default()
                };
                here = vec![(Form::Terrain(land), [0.0; 3], Rotation::default())];
            }
            // Half a tile away the cells are the same and the borders are not.
            let shift = Vec3::new(1.0, 0.0, 1.0) * (TILE / 2) as f32 * 0.4 / CELLS;
            let there = here.iter().map(|(form, pos, turn)| {
                let pos = Vec3::from(*pos) + shift;
                (form.clone(), pos.to_array(), *turn)
            });
            let there: Vec<_> = there.collect();
            let a = build(&here, 0.4, 1.8).unwrap().unwrap();
            let b = build(&there, 0.4, 1.8).unwrap().unwrap();
            for _ in 0..100 {
                let mut any = || Vec3::new(d.within(-14.0, 14.0), 1.8, d.within(-14.0, 14.0));
                let (from, to) = (any(), any());
                let on = |f: &Floor, p: Vec3| {
                    f.place(p, 0.4, 1.8).is_some_and(|(_, at)| {
                        flat_distance(p, at) < 0.001 && (at.y < 0.3 || world % 2 == 1)
                    })
                };
                if !on(&a, from) || !on(&a, to) {
                    continue;
                }
                let long = |floor: &Floor, from: Vec3, to: Vec3| {
                    let mut at = from;
                    let way = floor.path(from, to, 0.4, 1.8)?;
                    Some(way.iter().fold(0.0, |sum, p| {
                        let p = Vec3::from(*p);
                        sum + flat_distance(std::mem::replace(&mut at, p), p)
                    }))
                };
                let one: Option<f32> = long(&a, from, to);
                let two = long(&b, from + shift, to + shift);
                match (one, two) {
                    (Some(one), Some(two)) => {
                        found += 1;
                        assert!((one - two).abs() < 0.3, "{world} {from} {to}: {one} {two}");
                    }
                    (one, two) => {
                        closed += 1;
                        assert_eq!(one, two, "{world} {from} {to}");
                    }
                }
            }
        }
        assert!(found > 60 && closed > 5, "{found} {closed}");
    }

    #[test]
    fn a_floor_changed_bit_by_bit_is_the_one_made_at_once() {
        let mut d = Dice(3);
        let mut all = scatter(&mut d, 30.0, 20);
        let land = Terrain {
            size: 12.0,
            cells: 12,
            height: 2.0,
            ..Terrain::default()
        };
        all.push((Form::Terrain(land), [9.0, 0.0, 9.0], Rotation::default()));
        let mut tiles = Tiles::default();
        // The same with the tiles made on every core.
        let mut many = Tiles {
            multithread: true,
            ..Tiles::default()
        };
        for change in 0..40 {
            let i = 1 + (d.roll() * (all.len() - 1) as f32) as usize;
            match change % 4 {
                0 => drop(all.remove(i)),
                1 => all.push(scatter(&mut d, 30.0, 1)[1].clone()),
                // Now and then the world grows or shrinks.
                2 => all[0].1[0] = d.within(-3.0, 3.0),
                _ => all[i].1[0] += d.within(-2.0, 2.0),
            }
            let (floor, errors) = tiles.refresh(&all, 0.4, 1.8);
            assert!(errors.is_empty(), "{errors:?}");
            assert!(floor == build(&all, 0.4, 1.8).unwrap(), "change {change}");
            assert!(floor == many.refresh(&all, 0.4, 1.8).0, "change {change}");
        }
        // So far away that the cells grow.
        let post = Form::Collider(Collider::Box([1.0; 3]));
        all.push((post, [150.0, 0.0, 0.0], Rotation::default()));
        let (floor, _) = tiles.refresh(&all, 0.4, 1.8);
        assert!(floor == build(&all, 0.4, 1.8).unwrap(), "larger cells");
    }

    #[test]
    fn a_moving_solid_costs_only_what_is_around_it() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                block(w, [0.0, -0.5, 0.0], [60.0, 1.0, 60.0]);
                block(w, [-24.0, 0.5, -20.0], [1.0; 3]);
                walker(w, [20.0, 0.9, 10.0], [20.0, 0.9, 25.0]);
            })
            .tick(|w| {
                let Pos([x, y, z]) = w.get(Id(2)).unwrap();
                w.set(Id(2), Pos([x + 0.15, y, z]));
            });
        let built = |g: &Game| g.world.parts.navigation.floors[0].2.built;
        step(&mut g, 1);
        let all = built(&g);
        assert!(all >= 49, "{all}");
        assert_eq!(searches(&mut g, 20), 0, "the way is far from it");
        let moved = built(&g) - all;
        assert!((20..=80).contains(&moved), "{moved} tiles in 20 steps");
        let to = [-25.0, 0.9, -20.0];
        let follow = g.world.get::<Follow>(Id(3)).unwrap();
        g.world.set(Id(3), Follow { to, ..follow });
        assert_eq!(searches(&mut g, 5), 5, "it moves on the way");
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
                        w.spawn((m.0, m.1, Collider::from(m.1), m.2, Solid));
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
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                w.spawn((Pos([3.0, 1.0, 0.0]), land.clone()));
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
            ..land.clone()
        };
        g.world.set(Id(1), flat);
        let ends = [[-9.0, 1.9, 0.0], [15.0, 1.9, 0.0]];
        let way = |w: &mut World| w.path(ends[0], ends[1], 0.4, 1.8);
        assert_eq!(way(&mut g.world).unwrap().len(), 1);
        g.world.set(Id(1), Pos([3.0, 9.0, 0.0]));
        assert_eq!(way(&mut g.world), None);
    }

    #[test]
    #[ignore = "a measure, not a check: run with --release --nocapture"]
    fn tile_time() {
        let wall = |at: [f32; 3], size: [f32; 3]| {
            (Form::Collider(Collider::Box(size)), at, Rotation::default())
        };
        let mut solids = vec![wall([0.0, -0.5, 0.0], [120.0, 1.0, 120.0])];
        for i in 0..400 {
            let at = |n: i32| (n - 10) as f32 * 5.0;
            solids.push(wall([at(i % 20), 1.0, at(i / 20)], [1.0, 2.0, 1.0]));
        }
        let mut floor = None;
        for on in [false, true] {
            let mut tiles = Tiles {
                multithread: on,
                ..Tiles::default()
            };
            let start = std::time::Instant::now();
            let (made, errors) = tiles.refresh(&solids, 0.4, 1.8);
            let took = start.elapsed().as_secs_f64() * 1000.0;
            println!("{} tiles, every core {on}: {took:.1} ms", tiles.built);
            assert!(errors.is_empty(), "{errors:?}");
            floor = made;
        }
        let floor = floor.unwrap();
        let ways: Vec<_> = (0..100)
            .map(|i| {
                let z = i as f32 - 50.0;
                (Vec3::new(-52.0, 0.9, z), Vec3::new(52.0, 0.9, -z))
            })
            .collect();
        for on in [false, true] {
            let start = std::time::Instant::now();
            let found = threads::map(on, &ways, |&(from, to)| floor.path(from, to, 0.4, 1.8));
            let took = start.elapsed().as_secs_f64() * 1000.0;
            assert!(found.iter().any(Option::is_some));
            println!("100 paths, every core {on}: {took:.1} ms");
        }
    }
}
