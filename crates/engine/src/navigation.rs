//! Ways around the solids. The walkable floor is derived from the `Solid` objects
//! and made again only when one of them changes. No threads and no hash order here:
//! the same solids and points give the same path.

use crate::physics::{Kind, kind};
use crate::{Id, Pos, Rotation, Shape, Walker, World};
use glam::{Vec3, Vec3Swizzles};
use polyanya::{Mesh, Polygon, Vertex};
use rapier3d::parry::shape::{Ball, Capsule, Cuboid};
use rerecast::{AreaType, BuildContoursFlags, DetailNavmesh, HeightfieldBuilder, TriMesh};
use serde::{Deserialize, Serialize};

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

/// Takes a `Walker` to a point, around the solids. The engine sets the horizontal
/// velocity from `speed` and finds the way again each step, so the game may change
/// `to` and `speed` at any time; speed 0 waits.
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

type Solids = Vec<(Id, Shape, [f32; 3], Rotation)>;

/// The floors made for the current solids, one for each size of who walks.
#[derive(Default)]
pub(crate) struct Navigation {
    solids: Solids,
    floors: Vec<([f32; 2], Option<Floor>)>,
}

struct Floor {
    mesh: Mesh,
    /// The mesh is flat; this is the height of each vertex.
    heights: Vec<f32>,
    /// Triangles that follow the real height, each with its polygon of the mesh.
    surface: Vec<(u32, [Vec3; 3])>,
}

fn solids(w: &World) -> Solids {
    w.each::<Shape>()
        .into_iter()
        .filter(|(id, _)| kind(w, *id) == Some(Kind::Solid))
        .filter_map(|(id, shape)| {
            let turn = w.get::<Rotation>(id).unwrap_or_default();
            Some((id, shape, w.get::<Pos>(id)?.0, turn))
        })
        .collect()
}

fn triangles(solids: &Solids) -> TriMesh {
    let mut all = TriMesh::default();
    for (_, shape, pos, turn) in solids {
        let (points, faces) = match *shape {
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
fn build(solids: &Solids, radius: f32, height: f32) -> Option<Floor> {
    let mut solid = triangles(solids);
    solid.mark_walkable_triangles(SLOPE.to_radians());
    let aabb = solid.compute_aabb()?;
    let side = (aabb.max.x - aabb.min.x).max(aabb.max.z - aabb.min.z);
    let cell = (radius / CELLS).max(side / GRID);
    let rise = cell / 2.0;
    let headroom = (height / rise).ceil() as u16;
    // Two rises for each cell: the steepest slope passes and a step does not.
    let climb = 2;
    let made = || -> Result<_, Box<dyn std::error::Error>> {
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
        Ok((flat, detail))
    };
    let (flat, detail) =
        made().unwrap_or_else(|error| panic!("cannot find the walkable floor: {error}"));

    let mut around = vec![vec![]; flat.vertices.len()];
    let mut polygons = vec![];
    for polygon in flat.polygons() {
        // The two libraries go around a polygon in opposite directions.
        let mut corners: Vec<u32> = polygon.map(u32::from).collect();
        corners.reverse();
        for corner in &corners {
            around[*corner as usize].push(polygons.len() as u32);
        }
        polygons.push(Polygon::new(corners, false));
    }
    let origin = flat.aabb.min;
    let vertices = flat.vertices.iter().zip(around).map(|(v, around)| {
        let at = [
            origin.x + f32::from(v.x) * cell,
            origin.z + f32::from(v.z) * cell,
        ];
        Vertex::new(at.into(), around)
    });
    // Fails only when it is empty.
    let mut mesh = Mesh::new(vertices.collect(), polygons).ok()?;
    mesh.reorder_neighbors_ccw_and_fix_corners();
    mesh.update_is_one_way();
    let heights = flat
        .vertices
        .iter()
        .map(|v| origin.y + f32::from(v.y) * rise);
    let mut surface = vec![];
    for (index, part) in detail.meshes.iter().enumerate() {
        let first = part.base_triangle_index as usize;
        for face in &detail.triangles[first..first + part.triangle_count as usize] {
            let corner = |v| detail.vertices[part.base_vertex_index as usize + usize::from(v)];
            let corners = face.map(|v| Vec3::from(corner(v).to_array()));
            surface.push((index as u32, corners));
        }
    }
    Some(Floor {
        mesh,
        heights: heights.collect(),
        surface,
    })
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
        .map(|(p, q)| {
            let edge = (q - p).xz();
            let along = (at - p).xz().dot(edge) / edge.length_squared();
            p + (q - p) * along.clamp(0.0, 1.0)
        })
        .into_iter()
        .min_by(|p, q| flat_distance(at, *p).total_cmp(&flat_distance(at, *q)))
        .unwrap_or(a)
}

fn flat_distance(a: Vec3, b: Vec3) -> f32 {
    a.xz().distance(b.xz())
}

impl Floor {
    fn corner(&self, vertex: u32) -> Vec3 {
        let at = self.mesh.layers[0].vertices[vertex as usize].coords;
        Vec3::new(at.x, self.heights[vertex as usize], at.y)
    }

    /// The place on the floor for an object at `at`, which may be its center or in
    /// the middle of a jump: the height tells a bridge from the ground below it.
    fn place(&self, at: Vec3, radius: f32, height: f32) -> Option<(polyanya::Coords, Vec3)> {
        let (_, index, point) = self
            .surface
            .iter()
            .map(|(index, triangle)| (*index, nearest(at, *triangle)))
            .filter(|(_, p)| {
                flat_distance(at, *p) <= radius * REACH
                    && (-height / 2.0..=height * 2.0).contains(&(at.y - p.y))
            })
            .map(|(index, p)| (at.distance_squared(p), index, p))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        // A little to the inside, so that rounding cannot leave the polygon.
        let corners = &self.mesh.layers[0].polygons[index as usize].vertices;
        let middle = corners.iter().map(|v| self.corner(*v)).sum::<Vec3>() / corners.len() as f32;
        let inside = point.lerp(middle, 0.001);
        let found = self
            .mesh
            .get_closest_points(polyanya::Coords::on_mesh([inside.x, inside.z].into()));
        let on = found.into_iter().find(|c| c.polygon() == index)?;
        Some((on, point))
    }

    fn path(&self, from: Vec3, to: Vec3, radius: f32, height: f32) -> Option<Vec<[f32; 3]>> {
        let (start, _) = self.place(from, radius, height)?;
        let (end, last) = self.place(to, radius, height)?;
        let found = self.mesh.path(start, end)?;
        let crossed = found.polygons();
        let turns = &found.path[..found.path.len().saturating_sub(1)];
        // The way turns only at corners of the mesh, whose heights are known.
        let mut points: Vec<[f32; 3]> = turns
            .iter()
            .filter_map(|turn| {
                crossed
                    .iter()
                    .flat_map(|(_, i)| &self.mesh.layers[0].polygons[*i as usize].vertices)
                    .map(|v| self.corner(*v))
                    .find(|c| c.x == turn.x && c.z == turn.y)
            })
            .map(|c| c.to_array())
            .collect();
        points.push(last.to_array());
        Some(points)
    }
}

impl World {
    /// The shortest way around the solids for an upright walker of this radius and
    /// height, as points on the floor: each turn and then the place nearest to `to`.
    /// None when there is no way, or when an end is more than three radii away from
    /// where the walker fits. Bodies, walkers and sensors are not in the way.
    pub fn path(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
        radius: f32,
        height: f32,
    ) -> Option<Vec<[f32; 3]>> {
        assert!(
            radius > 0.0 && height > 0.0 && radius.is_finite() && height.is_finite(),
            "a path needs a positive radius and height, got {radius} and {height}"
        );
        let now = solids(self);
        let navigation = &mut self.navigation;
        if navigation.solids != now {
            navigation.floors.clear();
            navigation.solids = now;
        }
        let size = [radius, height];
        let known = navigation.floors.iter().position(|(s, _)| *s == size);
        let index = known.unwrap_or_else(|| {
            let floor = build(&navigation.solids, radius, height);
            navigation.floors.push((size, floor));
            navigation.floors.len() - 1
        });
        let floor = navigation.floors[index].1.as_ref()?;
        floor.path(from.into(), to.into(), radius, height)
    }
}

/// Runs after the game's systems and before physics.
// shortcut: every follower searches in every step; keep the way between steps when
// a game has hundreds of them.
pub(crate) fn step(w: &mut World) {
    for (id, mut follow) in w.each::<Follow>() {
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
        follow.path = w.path(at, follow.to, radius, height).unwrap_or_default();
        let here = Vec3::from(at);
        let away = |p: &[f32; 3]| flat_distance(here, Vec3::from(*p));
        // A turn already reached; the last point is dropped only on arrival.
        let done = follow.path.iter().take_while(|p| away(p) < 0.01).count();
        follow
            .path
            .drain(..done.min(follow.path.len().saturating_sub(1)));
        follow.arrived = follow.path.len() == 1 && away(&follow.path[0]) < ARRIVED;
        if follow.arrived {
            follow.path.clear();
        }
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
        w.navigation.floors[0].1.as_mut().unwrap().heights.push(7.0);
        let marked = |w: &World| {
            w.navigation.floors[0]
                .1
                .as_ref()
                .unwrap()
                .heights
                .ends_with(&[7.0])
        };
        let ball = w.spawn((Pos([3.0; 3]), Shape::Sphere(0.5), Body::default()));
        w.set(ball, Pos([4.0; 3]));
        assert_eq!(look(&mut w), way);
        assert!(marked(&w), "a body is not part of the map");
        w.set(Id(2), Pos([-3.0, 1.0, 0.0]));
        assert_ne!(look(&mut w), way);
        assert!(!marked(&w));
    }
}
