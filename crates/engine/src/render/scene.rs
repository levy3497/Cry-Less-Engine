//! What of the world is drawn, where and with which finish, before the GPU.

use super::INSTANCE_FLOATS;
use super::shadow::{CASCADES, Cascade, cascades};
use super::terrain::{self, Land};
use crate::describe::View;
use crate::lod;
use crate::{Color, Material, Model, Pattern, Pos, Rotation, Shape, Terrain, World};
use glam::{Mat4, Vec3};

/// A vertex of a plain shape: white, so the instance color shows.
fn plain(out: &mut Vec<f32>, position: [f32; 3], normal: [f32; 3]) {
    out.extend(position);
    out.extend(normal);
    out.extend([0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
}

fn cube() -> Vec<f32> {
    let mut out = vec![];
    for axis in 0..3 {
        for side in [-0.5f32, 0.5] {
            let mut normal = [0.0; 3];
            normal[axis] = side.signum();
            let corner = |u: f32, v: f32| {
                let mut p = [0.0; 3];
                p[axis] = side;
                p[(axis + 1) % 3] = u;
                p[(axis + 2) % 3] = v;
                p
            };
            // Counterclockwise from outside, on both ends of the axis.
            let (a, b) = (-side, side);
            let quad = [
                corner(a, -0.5),
                corner(b, -0.5),
                corner(b, 0.5),
                corner(a, -0.5),
                corner(b, 0.5),
                corner(a, 0.5),
            ];
            for p in quad {
                plain(&mut out, p, normal);
            }
        }
    }
    out
}

/// A sphere of diameter 1.
fn sphere() -> Vec<f32> {
    const AROUND: usize = 24;
    const DOWN: usize = 16;
    let at = |i: usize, j: usize| {
        let a = i as f32 / AROUND as f32 * std::f32::consts::TAU;
        let b = j as f32 / DOWN as f32 * std::f32::consts::PI;
        Vec3::new(b.sin() * a.cos(), b.cos(), b.sin() * a.sin())
    };
    let mut out = vec![];
    for i in 0..AROUND {
        for j in 0..DOWN {
            for n in [
                at(i, j),
                at(i + 1, j),
                at(i + 1, j + 1),
                at(i, j),
                at(i + 1, j + 1),
                at(i, j + 1),
            ] {
                plain(&mut out, (n * 0.5).to_array(), n.to_array());
            }
        }
    }
    out
}

/// The side of an upright cylinder of diameter and height 1.
fn cylinder() -> Vec<f32> {
    const AROUND: usize = 24;
    let mut out = vec![];
    for i in 0..AROUND {
        let at = |i: usize, y: f32| {
            let a = i as f32 / AROUND as f32 * std::f32::consts::TAU;
            Vec3::new(a.cos() * 0.5, y, a.sin() * 0.5)
        };
        let (a, b, c, d) = (at(i, -0.5), at(i + 1, -0.5), at(i + 1, 0.5), at(i, 0.5));
        for p in [a, c, b, a, d, c] {
            plain(&mut out, p.to_array(), [p.x * 2.0, 0.0, p.z * 2.0]);
        }
    }
    out
}

/// The box, sphere and cylinder meshes that every shape is made of.
pub(crate) fn meshes() -> [Vec<f32>; 3] {
    [cube(), sphere(), cylinder()]
}

/// Which mesh, where in the object and how large.
pub(crate) fn pieces(shape: Shape) -> Vec<(usize, Mat4)> {
    let piece = |mesh, y, size: [f32; 3]| {
        let at = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
        (mesh, at * Mat4::from_scale(size.into()))
    };
    match shape {
        Shape::Box(size) => vec![piece(0, 0.0, size)],
        Shape::Sphere(radius) => vec![piece(1, 0.0, [radius * 2.0; 3])],
        Shape::Capsule { radius, height } => {
            let straight = (height - radius * 2.0).max(0.0);
            let wide = radius * 2.0;
            vec![
                piece(1, straight / 2.0, [wide; 3]),
                piece(1, -straight / 2.0, [wide; 3]),
                piece(2, 0.0, [wide, straight.max(f32::EPSILON), wide]),
            ]
        }
    }
}

/// The radius of the ball around a shape.
fn reach(shape: Shape) -> f32 {
    match shape {
        Shape::Box(size) => Vec3::from(size).length() / 2.0,
        Shape::Sphere(radius) => radius.abs(),
        Shape::Capsule { radius, height } => radius.abs().max(height / 2.0),
    }
}

pub(super) fn instance(
    out: &mut Vec<f32>,
    place: Mat4,
    color: [f32; 4],
    finish: Material,
    both_sides: bool,
    cutoff: f32,
) {
    let (kind, tint, measure) = match finish.pattern {
        None => (0.0, [0.0; 3], [1.0, 1.0, 0.0, 0.0]),
        Some(Pattern::Checker { size, color }) => (1.0, color, [size, size, 0.0, 0.0]),
        Some(Pattern::Grid { size, width, color }) => {
            (2.0, color, [size[0], size[1], width[0], width[1]])
        }
    };
    out.extend(place.to_cols_array());
    out.extend(color);
    out.extend(finish.glow);
    out.push(finish.roughness.clamp(0.0, 1.0));
    out.extend(tint);
    out.push(kind);
    let [a, b, c, d] = measure;
    out.extend([a.max(0.001), b.max(0.001), c, d]);
    out.extend([f32::from(u8::from(both_sides)), cutoff]);
}

/// One part of a model as it is posed now.
pub(crate) struct Posed {
    pub vertices: Vec<f32>,
    pub instance: u32,
    pub asset: usize,
    pub texture: Option<usize>,
    pub visible: bool,
}

/// What is sent to the GPU. The camera pass leaves out the objects that it cannot
/// see, and each shadow pass those that shade nothing in its part of the view.
pub(crate) struct Scene {
    pub(super) instances: Vec<f32>,
    /// Instances of each mesh: how many are visible, which come first, and in all.
    pub(super) shapes: [[u32; 2]; 3],
    pub(crate) posed: Vec<Posed>,
    pub(super) lands: Vec<Land>,
    pub(super) cascades: [Cascade; CASCADES],
    /// Which cascades take each instance of the shapes and models.
    pub(super) casts: Vec<[bool; CASCADES]>,
    /// Objects in the camera pass, and left out of it.
    pub drawn: usize,
    pub culled: usize,
    /// Triangles of models in the camera pass, by level of detail.
    pub model_triangles: [usize; lod::LEVELS],
    /// Objects in the shadow pass of each cascade.
    pub shadows: [usize; CASCADES],
}

impl Scene {
    pub fn new(world: &World, frame: (u32, u32)) -> Self {
        let camera = View::new(world, frame);
        let mut count = [0; 2];
        let mut lists: [[Vec<f32>; 2]; 3] = Default::default();
        let mut masks: [[Vec<[bool; CASCADES]>; 2]; 3] = Default::default();
        let cascades = cascades(world, frame);
        let mut shadows = [0; CASCADES];
        let mut catch = |center: Vec3, radius: f32| {
            std::array::from_fn(|i| {
                let caught = cascades[i].catches(center, radius);
                shadows[i] += usize::from(caught);
                caught
            })
        };
        for (id, shape) in world.each::<Shape>() {
            if world.get::<Model>(id).is_some() || world.get::<Terrain>(id).is_some() {
                continue;
            }
            let Some(Pos(at)) = world.get(id) else {
                continue;
            };
            let Color([r, g, b]) = world.get(id).unwrap_or(Color([0.8; 3]));
            let finish = world.get(id).unwrap_or_default();
            let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
            let place = Mat4::from_rotation_translation(turn, at.into());
            let hidden = usize::from(!camera.sees(at.into(), reach(shape)));
            count[hidden] += 1;
            let caught = catch(at.into(), reach(shape));
            for (mesh, piece) in pieces(shape) {
                let color = [r, g, b, piece.w_axis.y];
                let out = &mut lists[mesh][hidden];
                instance(out, place * piece, color, finish, true, 0.0);
                masks[mesh][hidden].push(caught);
            }
        }
        let shapes = [0, 1, 2].map(|i| {
            let [seen, hidden] = [0, 1].map(|j| (lists[i][j].len() / INSTANCE_FLOATS) as u32);
            [seen, seen + hidden]
        });
        let mut instances = lists.concat().concat();
        let mut casts = masks.concat().concat();
        let mut posed = vec![];
        let mut model_triangles = [0; lod::LEVELS];
        for (id, model) in world.each::<Model>() {
            let Some(asset) = world.asset(&model) else {
                continue;
            };
            let place = world.place(id, &model);
            let finish = world.get(id).unwrap_or_default();
            let pose = asset.posed(&model);
            let mut parts = pose.triangles(0);
            // Measured on the current pose, so a clip never leaves its own ball.
            let points = || parts.iter().flatten().map(|v| v.position);
            let min = points().fold(Vec3::MAX, Vec3::min);
            let max = points().fold(Vec3::MIN, Vec3::max);
            let ball = (max - min).length() / 2.0 * model.scale.abs();
            let center = place.transform_point3((min + max) / 2.0);
            let visible = camera.sees(center, ball);
            let caught = catch(center, ball);
            count[usize::from(!visible)] += 1;
            // One level for every pass, or a model would shade itself.
            let level = lod::level(camera.pixels(center, ball));
            if level > 0 {
                parts = pose.triangles(level);
            }
            if visible {
                model_triangles[level] += parts.iter().map(|p| p.len() / 3).sum::<usize>();
            }
            for (part, vertices) in asset.parts.iter().zip(&parts) {
                if vertices.is_empty() {
                    continue;
                }
                let floats = vertices.iter().flat_map(|v| {
                    let [x, y, z] = v.position.to_array();
                    let [a, b, c] = v.normal.to_array();
                    let [u, w] = v.uv;
                    let [r, g, bl, al] = v.color;
                    [x, y, z, a, b, c, u, w, r, g, bl, al]
                });
                posed.push(Posed {
                    vertices: floats.collect(),
                    instance: (instances.len() / INSTANCE_FLOATS) as u32,
                    asset: model.asset,
                    texture: part.texture,
                    visible,
                });
                let white = [1.0, 1.0, 1.0, 0.0];
                let (both, cutoff) = (part.both_sides, part.cutoff);
                instance(&mut instances, place, white, finish, both, cutoff);
                casts.push(caught);
            }
        }
        let lands = terrain::gather(world, &camera, &cascades, &mut count, &mut instances);
        Self {
            instances,
            shapes,
            posed,
            shadows: std::array::from_fn(|i| {
                shadows[i]
                    + lands
                        .iter()
                        .filter(|l| l.blocks_in(Some(i)).count() > 0)
                        .count()
            }),
            lands,
            cascades,
            casts,
            drawn: count[0],
            culled: count[1],
            model_triangles,
        }
    }

    /// Blocks of terrain in the camera pass and left out of it, if there is any.
    pub fn terrain_blocks(&self) -> Option<serde_json::Value> {
        terrain::count(&self.lands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::VERTEX_FLOATS;
    use crate::render::tests::{EDGE, FRONT, look, world};

    #[test]
    fn every_shape_faces_outward() {
        for (i, mesh) in meshes().iter().enumerate() {
            for t in mesh.chunks(VERTEX_FLOATS * 3) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from_slice(&t[k * VERTEX_FLOATS..]));
                let normal = Vec3::from_slice(&t[3..]);
                // The triangles at the poles of the sphere have no area.
                assert!((b - a).cross(c - a).dot(normal) > -1e-6, "mesh {i}");
            }
            let area = |t: &[f32]| {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from_slice(&t[k * VERTEX_FLOATS..]));
                (b - a).cross(c - a).length()
            };
            assert!(mesh.chunks(VERTEX_FLOATS * 3).any(|t| area(t) > 0.001));
        }
    }

    #[test]
    fn culling_keeps_every_caster_and_puts_the_visible_first() {
        let mut w = world(|w| {
            w.camera.eye = FRONT;
            for x in [300.0, 0.0, -300.0] {
                w.spawn((Pos([x, 0.0, 0.0]), Shape::Box([1.0; 3])));
            }
            let (radius, height) = (0.5, 2.0);
            w.spawn((Pos::default(), Shape::Capsule { radius, height }));
        });
        let scene = Scene::new(&w, (EDGE, EDGE));
        assert_eq!((scene.drawn, scene.culled), (2, 2));
        assert_eq!(scene.shapes, [[1, 3], [2, 2], [1, 1]]);
        assert_eq!(scene.instances.len(), 6 * INSTANCE_FLOATS);
        assert_eq!(scene.instances[12], 0.0, "the box in view comes first");
        w.camera.target = [0.0, 0.0, 10.0];
        let scene = Scene::new(&w, (EDGE, EDGE));
        assert_eq!((scene.drawn, scene.culled), (0, 4));
        assert_eq!(scene.shapes, [[0, 3], [0, 2], [0, 1]]);
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_far_model_covers_the_rectangle_that_describe_tells() {
        let mut w = world(|w| {
            w.camera.eye = [0.0, 0.0, 6.0];
            w.sky.background = [0.0, 0.0, 1.0];
            w.sky.ambient = [1.0; 3];
        });
        let model = w.load_model(include_bytes!("../../../demo/assets/bear.glb"));
        w.spawn((Pos([0.0, -0.9, 0.0]), model.play("0")));
        let frame = (EDGE, EDGE);
        let told = crate::describe::describe(&w, &serde_json::json!({}), frame, &mut None).unwrap();
        assert_eq!(told["model_triangles"][0], 0, "not the whole model");
        let rect = told["objects"][0]["rect"].clone();
        let [x, y, width, height]: [usize; 4] = serde_json::from_value(rect).unwrap();
        assert!(height > 25, "{height}");
        let edge = EDGE as usize;
        let pixels = look(
            &w,
            std::array::from_fn::<_, { (EDGE * EDGE) as usize }, _>(|i| [i % edge, i / edge]),
        );
        let covered = (0..edge * edge).filter(|&i| pixels[i] != [0, 0, 255]);
        let start = [edge, edge, 0, 0];
        let seen = covered.fold(start, |[l, t, r, b], i| {
            let (x, y) = (i % edge, i / edge);
            [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)]
        });
        let expected = [x, y, x + width, y + height];
        let close = seen.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2);
        assert!(close, "{seen:?} {expected:?}");
    }

    /// Slides objects across every edge of the frame, and a model through its
    /// clip: one with a pixel to show is never culled.
    #[test]
    fn nothing_in_view_is_ever_culled() {
        let mut w = World::default();
        let model = w.load_model(include_bytes!("../../fixtures/clips.glb"));
        let (mut shown, mut culled) = (0, 0);
        let mut check = |w: &World| {
            let frame = (160, 90);
            let data =
                crate::describe::describe(w, &serde_json::json!({}), frame, &mut None).unwrap();
            let view = data["objects"][0]["view"].as_str().unwrap();
            let seen = matches!(view, "inside" | "partial");
            assert_eq!(
                data["drawn"].as_u64().unwrap() + data["culled"].as_u64().unwrap(),
                1
            );
            assert!(!seen || data["drawn"] == 1, "{:?} {view}", w.each::<Pos>());
            shown += u32::from(seen);
            culled += u32::from(data["culled"] == 1);
        };
        w.camera.eye = FRONT;
        for i in -20..=20 {
            let v = i as f32 * 0.4;
            for at in [[v, 0.0, 0.0], [0.0, v, 0.0], [v, v, 0.0], [0.0, 0.0, v]] {
                let (radius, height) = (0.3, 1.5);
                for shape in [
                    Shape::Box([0.2, 3.0, 0.2]),
                    Shape::Sphere(0.5),
                    Shape::Capsule { radius, height },
                ] {
                    let id = w.spawn((Pos(at), shape, Rotation([0.0, 0.0, 45.0])));
                    check(&w);
                    w.despawn(id);
                }
                let land = Terrain {
                    size: 1.0,
                    cells: 4,
                    height: 1.0,
                    ..Terrain::default()
                };
                let id = w.spawn((Pos(at), land));
                check(&w);
                w.despawn(id);
                for time in [0.0, 0.25, 0.5, 0.75] {
                    let model = Model {
                        time,
                        ..model.clone().play("reach")
                    };
                    let id = w.spawn((Pos(at), model));
                    check(&w);
                    w.despawn(id);
                }
            }
        }
        assert!(shown > 100 && culled > 100, "{shown} {culled}");
    }
}
