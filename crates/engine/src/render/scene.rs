//! What of the world is drawn, where and with which finish, before the GPU.

use super::culling::{self, Chosen};
use super::shadow::{CASCADES, Cascade, Lantern, PASSES, cascades, lanterns};
use super::terrain::{self, Land};
use super::{INSTANCE_FLOATS, VERTEX_FLOATS};
use crate::describe::View;
use crate::lod;
use crate::model::{self, Asset, Skeleton};
use crate::ragdoll::{self, Held};
use crate::surface::Loaded;
use crate::{
    Color, Id, Material, Model, Opacity, ParticleBody, Particles, Pattern, Playback, Pos, Rotation,
    Shape, Surfaced, Terrain, World, threads,
};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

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

/// The two round faces that close a cylinder.
fn caps() -> Vec<f32> {
    let mut out = vec![];
    for side in cylinder().as_chunks::<{ 6 * VERTEX_FLOATS }>().0 {
        // The first two corners of each side are on the bottom edge.
        let [x0, z0] = [side[0], side[2]];
        let [x1, z1] = [side[2 * VERTEX_FLOATS], side[2 * VERTEX_FLOATS + 2]];
        for (y, a, b) in [(0.5, [x1, z1], [x0, z0]), (-0.5, [x0, z0], [x1, z1])] {
            for [x, z] in [[0.0, 0.0], a, b] {
                plain(&mut out, [x, y, z], [0.0, y * 2.0, 0.0]);
            }
        }
    }
    out
}

/// The meshes that every shape is made of: box, sphere, tube and its caps.
pub(crate) fn meshes() -> [Vec<f32>; 4] {
    [cube(), sphere(), cylinder(), caps()]
}

/// Which mesh, where in the object and how large.
pub(crate) fn pieces(shape: Shape) -> impl Iterator<Item = (usize, Mat4)> {
    let piece = |mesh, y, size: [f32; 3]| {
        let at = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
        Some((mesh, at * Mat4::from_scale(size.into())))
    };
    // Not a list: thousands of them each frame would each ask for memory.
    let pieces = match shape {
        Shape::Box(size) => [piece(0, 0.0, size), None, None],
        Shape::Sphere(radius) => [piece(1, 0.0, [radius * 2.0; 3]), None, None],
        Shape::Capsule { radius, height } => {
            let straight = (height - radius * 2.0).max(0.0);
            let wide = radius * 2.0;
            [
                piece(1, straight / 2.0, [wide; 3]),
                piece(1, -straight / 2.0, [wide; 3]),
                piece(2, 0.0, [wide, straight.max(f32::EPSILON), wide]),
            ]
        }
        Shape::Cylinder { radius, height } => {
            let size = [radius * 2.0, height, radius * 2.0];
            [piece(2, 0.0, size), piece(3, 0.0, size), None]
        }
    };
    pieces.into_iter().flatten()
}

/// How far into the game the pictures that move are. What the probes see keeps still,
/// or they would be made again at each drawing.
pub(super) fn moment(world: &World, still: bool) -> f64 {
    if still { 0.0 } else { world.tick as f64 / 60.0 }
}

/// The pieces of every `Beam`, as thin boxes that only shine.
fn beams(world: &World, lists: &mut [Vec<f32>; 2], masks: &mut [Vec<[bool; PASSES]>; 2]) {
    let time = moment(world, false);
    for (id, beam) in world.each::<crate::Beam>() {
        let Some(Pos(from)) = world.get(id).filter(|_| !world.hides(id)) else {
            continue;
        };
        let Color(color) = world.get(id).unwrap_or(Color([0.7, 0.8, 1.0]));
        let finish = Material {
            glow: color.map(|c| c * beam.glow),
            pattern: beam.image.map(|image| Pattern::Image {
                image,
                size: beam.width,
                relief: None,
            }),
            ..Default::default()
        };
        let finish = world.finish_at(finish, time);
        let from = Vec3::from(from);
        let ahead = (Vec3::from(beam.to) - from).normalize_or(Vec3::NEG_Y);
        // In whole pictures, or it would lose its place as the game goes on.
        let moved = (time * f64::from(beam.speed)).rem_euclid(f64::from(beam.width.max(0.001)));
        let cutoff = if beam.image.is_some() { 0.5 } else { 0.0 };
        for (a, b, width) in beam.pieces(from, time) {
            let along = b - a;
            let turn = Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y));
            let size = Vec3::new(width, along.length() + width / 2.0, width);
            let place = Mat4::from_scale_rotation_translation(size, turn, (a + b) / 2.0);
            // The picture goes on from one piece to the next, as wide as each is.
            let far = ((a + b) / 2.0 - from).dot(ahead) - moved as f32;
            instance(
                &mut lists[0],
                place,
                [0.0, 0.0, 0.0, far],
                finish,
                true,
                cutoff,
            );
            if beam.image.is_some() {
                let across = lists[0].len() - INSTANCE_FLOATS + 28;
                lists[0][across] = width.max(0.001);
            }
            masks[0].push([false; PASSES]);
        }
    }
}

/// The radius of the ball around a shape.
fn reach(shape: Shape) -> f32 {
    match shape {
        Shape::Box(size) => Vec3::from(size).length() / 2.0,
        Shape::Sphere(radius) => radius.abs(),
        Shape::Capsule { radius, height } => radius.abs().max(height / 2.0),
        Shape::Cylinder { radius, height } => radius.hypot(height / 2.0),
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
        // In place of a color: which picture, and 1 more than its normal map.
        Some(Pattern::Image {
            image,
            size,
            relief,
        }) => {
            let relief = relief.map_or(0, |r| r.0 + 1);
            let picked = [image.0 as f32, relief as f32, 0.0];
            (3.0, picked, [size, size, 0.0, 0.0])
        }
    };
    out.extend(place.to_cols_array());
    out.extend(color);
    out.extend(finish.glow);
    out.push(finish.roughness.unwrap_or(1.0).clamp(0.0, 1.0));
    out.extend(tint);
    out.push(kind);
    let [a, b, c, d] = measure;
    out.extend([a.max(0.001), b.max(0.001), c, d]);
    let metal = finish.metal.unwrap_or(0.0).clamp(0.0, 1.0);
    // Under 0 in place of which faces show: glass, one face, and how much it bends.
    let sides = match glass(finish) {
        true => -finish.refraction.min(1.0),
        false => f32::from(u8::from(both_sides)),
    };
    out.extend([sides, cutoff, 1.0, metal]);
}

/// Readies an instance for a surface of the game: `values` go where the size of a
/// pattern is, so checker and grid give way, and a picture keeps its size apart.
/// Under half of the alpha it gives is not drawn, but in what is half seen through,
/// which its alpha fades.
fn surfaced(one: &mut [f32], values: [f32; 4], through: bool) {
    match one[27] as u32 {
        1 | 2 => one[27] = 0.0,
        3 => one[26] = one[28],
        _ => {}
    }
    one[28..32].copy_from_slice(&values);
    if through {
        one[33] = -1.0;
    } else if one[33] == 0.0 {
        one[33] = 0.5;
    }
}

/// Shapes of one mesh and one surface of the game.
pub(crate) struct Own {
    pub surface: usize,
    pub mesh: usize,
    /// The first of its instances: how many are visible, which come first, and in all.
    pub instance: u32,
    pub count: [u32; 2],
}

/// One shape with a surface, while the scene is made.
struct Owned {
    surface: usize,
    mesh: usize,
    hidden: usize,
    casts: [bool; PASSES],
    floats: Vec<f32>,
}

/// The instance of one part of a model. The file says what the object's `Material`
/// does not, when the image is real and no `Pattern` covers it.
fn of_part(
    out: &mut Vec<f32>,
    world: &World,
    part: &model::Part,
    place: Mat4,
    color: [f32; 4],
    mut finish: Material,
) {
    finish.glow = std::array::from_fn(|i| finish.glow[i] + part.glow[i]);
    let real = cfg!(feature = "effects") && world.sky.exposure > 0.0;
    let own = real && finish.pattern.is_none();
    // Each one that the file says also takes its part of the map.
    let mapped = [finish.roughness, finish.metal].map(|said| f32::from(u8::from(said.is_none())));
    if own {
        finish.roughness.get_or_insert(part.roughness);
        finish.metal.get_or_insert(part.metal);
    }
    instance(out, place, color, finish, part.both_sides, part.cutoff);
    // Where the kind of `Pattern` goes: 4 reads the map of finish of the file.
    if own {
        let at = out.len() - INSTANCE_FLOATS + 24;
        out[at..at + 4].copy_from_slice(&[mapped[0], mapped[1], 0.0, 4.0]);
    }
}

/// Something half seen through: one instance of a shape's mesh or of a model's part.
/// Whether the instance at `i` bends what is behind it.
pub(super) fn bends(instances: &[f32], i: u32) -> bool {
    instances[(i as usize + 1) * INSTANCE_FLOATS - 4] < 0.0
}

fn glass(finish: Material) -> bool {
    finish.refraction > 0.0
}

/// The picture and normal map of one instance, if it has a `Pattern::Image`.
pub(super) fn picture(instances: &[f32], i: u32) -> Option<(usize, usize)> {
    let at = i as usize * INSTANCE_FLOATS;
    let one = &instances[at..at + INSTANCE_FLOATS];
    (one[27] == 3.0).then(|| (one[24] as usize, one[25] as usize))
}

pub(crate) struct Clear {
    pub shape: usize,
    pub part: Option<Posed>,
    pub instance: u32,
    pub surface: Option<usize>,
}

/// Its distance from the eye, what it is, its instance and its surface.
type Far = (f32, usize, Option<Posed>, Vec<f32>, Option<usize>);

/// The `Opacity` of an object; glass without one is nearly all seen through.
fn seen_through(opacity: Option<Opacity>, finish: Material) -> f32 {
    match opacity {
        None if glass(finish) => 0.15,
        None => 1.0,
        Some(Opacity(a)) => a.clamp(0.0, 1.0),
    }
}

/// The same model at the last pose of `World::pose_rate`.
fn stepped(world: &World, asset: &Asset, mut model: Model) -> Model {
    let rate = f64::from(world.pose_rate);
    if rate <= 0.0 {
        return model;
    }
    let step = |name: &Option<String>, time: f64, playback: Playback| {
        let clip = name.as_deref().and_then(|name| asset.clip(name));
        let time = clip.map_or(time, |clip| playback.time(time, clip.duration) as f64);
        (time * rate).floor() / rate
    };
    model.time = step(&model.clip, model.time, model.playback);
    if let Some(fade) = &mut model.fade {
        fade.time = step(&fade.clip, fade.time, fade.playback);
        fade.elapsed = ((f64::from(fade.elapsed) * rate).floor() / rate) as _;
    }
    for layer in &mut model.layers {
        layer.time = step(&Some(layer.clip.clone()), layer.time, layer.playback);
        // As many steps as poses while it comes in.
        let steps = (rate as f32 * layer.seconds).max(1.0);
        layer.shown = (layer.shown * steps).round() / steps;
    }
    model
}

/// The floats of an emitter, as `Emitter` of `render.wgsl` reads them.
pub(super) const EMITTER_FLOATS: usize = 40;

/// How many particles an emitter has now, its floats, when they have a picture
/// which of them show each drawing of it, and the game's surface that flies them.
type Sparks = (
    u32,
    [f32; EMITTER_FLOATS],
    Vec<(Range<u32>, usize)>,
    Option<usize>,
);

/// Every emitter at this step, from the step alone, the farthest first.
fn particles(world: &World) -> Vec<Sparks> {
    let now = moment(world, false);
    let emitter = |(id, one): (Id, Particles)| {
        let Pos([x, y, z]) = world.get(id).filter(|_| !world.hides(id))?;
        let (rate, life) = (f64::from(one.rate), f64::from(one.life));
        // Seconds since it began.
        let since = now - one.start as f64 / 60.0;
        if !(life > 0.0 && since >= 0.0) {
            return None;
        }
        // The number of the first one, how many, how long ago it left and the
        // time between two.
        // shortcut: at most 2000 of each emitter.
        let (first, count, oldest, apart) = if one.burst > 0 {
            if since >= life {
                return None;
            }
            (0, one.burst.min(2000), since, 0.0)
        } else if rate > 0.0 {
            let mut end = (since * rate).floor() as i64;
            let first = (((since - life) * rate).floor() as i64 + 1)
                .max(end - 2000)
                .max(0);
            // After `first`, so that the ones out keep their numbers and places.
            if one.stop > 0 {
                let ran = one.stop.saturating_sub(one.start) as f64 / 60.0;
                end = end.min((ran * rate).ceil() as i64 - 1);
            }
            let count = (end - first + 1).max(0) as u32;
            (first, count, since - first as f64 / rate, 1.0 / rate)
        } else {
            return None;
        };
        let ([vx, vy, vz], [r, g, b]) = (one.velocity, one.color);
        // Two bursts of one object, one after the other, do not fly alike.
        let again = u64::from(one.burst.min(1)) * one.start;
        let seed =
            id.0.wrapping_mul(1_000_003)
                .wrapping_add(first as u64 + again) as u32;
        let made = world.get::<ParticleBody>(id).unwrap_or_default();
        let mut floats = [0.0; EMITTER_FLOATS];
        floats[..20].copy_from_slice(&[
            x,
            y,
            z,
            one.size,
            vx,
            vy,
            vz,
            one.spread,
            r,
            g,
            b,
            one.fall,
            oldest as f32,
            apart as f32,
            one.life,
            f32::from_bits(seed),
            one.end.max(0.0),
            one.spin.to_radians(),
            f32::from(u8::from(one.add)),
            f32::from(u8::from(made.lit)),
        ]);
        floats[23] = -1.0;
        if let Some(bounce) = made.bounce {
            floats[23] = bounce.clamp(0.0, 1.0);
            // As far to the sides as one may go.
            let reach = (vx.abs().max(vz.abs()) + one.spread.abs()) * one.life + 0.5;
            let below = under(world, [x, y, z], reach);
            for k in 0..3 {
                // One that nothing is over begins after it ends.
                let (top, rect) = below
                    .get(k)
                    .copied()
                    .unwrap_or((0.0, [1.0, 1.0, -1.0, -1.0]));
                floats[20 + k] = top;
                floats[24 + 4 * k..28 + 4 * k].copy_from_slice(&rect);
            }
        }
        let own = world.get::<Surfaced>(id).filter(|own| {
            let loaded = world.surfaces.get(own.surface.0);
            loaded.is_some_and(|loaded| loaded.error.is_none())
        });
        if let Some(own) = own {
            floats[36..].copy_from_slice(&own.values);
        }
        // By age, so those at the same drawing are together.
        let shows = |i: u32| {
            let age = oldest - f64::from(i) * apart;
            one.image.map(|image| world.drawing(image, age))
        };
        let all: Vec<u32> = (0..count).collect();
        let runs = all.chunk_by(|a, b| shows(*a) == shows(*b));
        let runs = runs.filter_map(|run| Some((run[0]..run[0] + run.len() as u32, shows(run[0])?)));
        Some((count, floats, runs.collect(), own.map(|own| own.surface.0)))
    };
    let emitters = world.each::<Particles>().into_iter();
    let mut all: Vec<Sparks> = emitters.filter_map(emitter).collect();
    let eye = Vec3::from(world.camera.eye);
    let away = |one: &Sparks| eye.distance(Vec3::from_slice(&one.1));
    all.sort_by(|a, b| away(b).total_cmp(&away(a)));
    all
}

/// The highest three of what particles that leave `at` may land on: the height, and
/// the x and z where it begins and ends.
fn under(world: &World, at: [f32; 3], reach: f32) -> Vec<(f32, [f32; 4])> {
    let [x, y, z] = at;
    let mut found = vec![];
    #[cfg(feature = "physics")]
    for (id, _) in world.each::<crate::Solid>() {
        let Some(crate::Collider::Box([w, h, d])) = world.get(id) else {
            continue;
        };
        let Some(Pos([cx, cy, cz])) = world.get(id) else {
            continue;
        };
        // shortcut: as if it were not turned.
        let rect = [cx - w / 2.0, cz - d / 2.0, cx + w / 2.0, cz + d / 2.0];
        let near = rect[0] <= x + reach && rect[2] >= x - reach;
        if near && rect[1] <= z + reach && rect[3] >= z - reach && cy + h / 2.0 <= y {
            found.push((cy + h / 2.0, rect));
        }
    }
    // shortcut: the terrain is taken as flat, at its height under the emitter.
    if let Some(ground) = world.ground(x, z).filter(|&ground| ground <= y) {
        found.push((ground, [x - reach, z - reach, x + reach, z + reach]));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(3);
    found
}

/// What makes two models the same triangles.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    /// The address of the file, which `Pose` keeps alive.
    asset: usize,
    /// The clip playing and the one giving way, with their times.
    clips: [Option<(Option<String>, u64, u8)>; 2],
    weight: [u32; 2],
    /// Of each `Layer`, its bone, its clip with the time, and how much it shows.
    layers: Vec<(String, String, u64, u8, u32)>,
    /// Of each `Bend`, its bone and numbers.
    bends: Vec<(String, [u32; 7])>,
    mirrored: bool,
    /// The bones that a `Limb` holds, and where.
    held: Vec<(usize, [u32; 16])>,
}

impl Key {
    fn new(asset: &Arc<Asset>, model: &Model, held: &[Held]) -> Self {
        let clip = |name: &Option<String>, time: f64, playback: Playback| {
            // Without a clip the time changes nothing.
            let time = if name.is_some() { time.to_bits() } else { 0 };
            Some((name.clone(), time, playback as u8))
        };
        let fade = model.fade.as_ref();
        Self {
            asset: Arc::as_ptr(asset) as usize,
            clips: [
                clip(&model.clip, model.time, model.playback),
                fade.and_then(|f| clip(&f.clip, f.time, f.playback)),
            ],
            weight: fade.map_or([0; 2], |f| [f.elapsed.to_bits(), f.seconds.to_bits()]),
            layers: model
                .layers
                .iter()
                .map(|l| {
                    let (bone, clip) = (l.bone.clone(), l.clip.clone());
                    let shown = (l.shown * l.weight).to_bits();
                    let time = l.time.to_bits();
                    (bone, clip, time, l.playback as u8, shown)
                })
                .collect(),
            bends: model
                .bends
                .iter()
                .map(|b| {
                    let numbers = [b.turn, b.shift].concat();
                    let all = std::array::from_fn(|i| {
                        numbers.get(i).copied().unwrap_or(b.scale).to_bits()
                    });
                    (b.bone.clone(), all)
                })
                .collect(),
            mirrored: model.mirrored(),
            held: held
                .iter()
                .map(|(bone, at)| (*bone, at.to_cols_array().map(f32::to_bits)))
                .collect(),
        }
    }
}

/// A model in one pose, and its vertices on the GPU once it posed them.
pub(crate) struct Pose {
    /// Never that of another pose: an address may be used again.
    pub serial: u64,
    pub asset: Arc<Asset>,
    pub skeleton: Skeleton,
    pub(super) buffer: OnceLock<wgpu::Buffer>,
}

impl Pose {
    fn new(asset: &Arc<Asset>, model: &Model, held: &[Held]) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        Self {
            serial: MADE.fetch_add(1, Ordering::Relaxed),
            asset: asset.clone(),
            skeleton: asset.skeleton(model, held),
            buffer: OnceLock::new(),
        }
    }

    /// What to draw of each part at a level, but for those with no triangle in it.
    fn parts(&self, level: usize) -> impl Iterator<Item = (&model::Part, Range<u32>, i32)> {
        let rig = self.asset.rig();
        let parts = self.asset.parts.iter().zip(&rig.parts);
        parts
            .zip(&self.skeleton.turned)
            .map(move |((part, drawn), &turned)| {
                let Range { start, end } = drawn.indices[level];
                let to = if turned { rig.turned } else { 0 };
                (part, start + to..end + to, drawn.vertex)
            })
            .filter(|(_, indices, _)| !indices.is_empty())
    }
}

/// What one frame leaves for the next.
#[derive(Default)]
pub(crate) struct Poses {
    /// The poses of the last frame: a model that keeps still is not posed again.
    kept: HashMap<Key, Arc<Pose>>,
    /// GPU buffers of the poses that are gone, for those of this frame.
    pub(super) freed: Vec<wgpu::Buffer>,
    /// Of each model, in order, as it was placed last time.
    stood: Vec<Option<Stood>>,
    /// Memory to write into. New memory for so much costs several times more than
    /// filling it.
    spare: Spare,
    /// The GPU chooses what is seen, when it is worth it.
    pub culled_by_gpu: bool,
}

impl Poses {
    /// Takes back the memory of a scene that was drawn.
    pub fn reuse(&mut self, scene: Scene) {
        self.spare.instances = scene.instances;
        self.spare.casts = scene.casts;
    }
}

#[derive(Default)]
struct Spare {
    solids: Vec<Solid>,
    shares: Vec<Share>,
    instances: Vec<f32>,
    casts: Vec<[bool; PASSES]>,
}

/// An object with a `Shape`, as it is drawn.
type Solid = (
    Id,
    Shape,
    Pos,
    Option<Color>,
    Option<Material>,
    Option<Rotation>,
    Option<Opacity>,
    Option<Surfaced>,
);

/// A shape as it was placed last time: while nothing of it changes, only whether it
/// is seen is asked again.
struct Placed {
    of: Solid,
    /// Its instances and the mesh of each.
    pieces: [(usize, [f32; INSTANCE_FLOATS]); 3],
    count: usize,
}

/// The same of a model: where it is drawn and as which pose.
struct Stood {
    id: Id,
    model: Model,
    at: Pos,
    turn: Option<Rotation>,
    /// The file and `World::pose_rate`, which the pose also comes from.
    from: (usize, u32),
    /// A `Limb` moves it without any of these changing.
    limp: bool,
    place: Mat4,
    /// Where it was drawn last, when that was elsewhere.
    before: Option<Mat4>,
    key: Key,
}

/// One thing drawn that is not where it was drawn last: its mesh, or the part of a
/// model, and the model matrix now and then.
#[cfg_attr(not(feature = "effects"), allow(dead_code))]
pub(super) struct Moved {
    pub mesh: usize,
    pub part: Option<Posed>,
    pub places: [f32; 32],
}

fn places(now: &[f32], before: &[f32]) -> [f32; 32] {
    std::array::from_fn(|i| if i < 16 { now[i] } else { before[i - 16] })
}

/// What one core makes of its run of the shapes.
#[derive(Default)]
struct Share {
    /// Of each mesh, the instances in view and the others, and the maps that take each.
    lists: [[Vec<f32>; 2]; 4],
    /// One instance while it is made.
    one: Vec<f32>,
    masks: [[Vec<[bool; PASSES]>; 2]; 4],
    far: Vec<Far>,
    own: Vec<Owned>,
    moved: Vec<Moved>,
    count: [usize; 2],
    shadows: [usize; CASCADES],
    /// Of each shape of its run, in order.
    made: Vec<Option<Placed>>,
    remade: usize,
}

impl Share {
    fn clear(&mut self) {
        self.lists
            .as_flattened_mut()
            .iter_mut()
            .for_each(Vec::clear);
        self.masks
            .as_flattened_mut()
            .iter_mut()
            .for_each(Vec::clear);
        self.far.clear();
        self.own.clear();
        self.moved.clear();
        (self.count, self.shadows, self.remade) = Default::default();
    }
}

/// The objects drawn as shapes, in creation order. Read in the blocks that the
/// components are kept in: finding each by its id costs several times more.
fn solids(world: &World, out: &mut Vec<Solid>, seconds: f64, shown: impl Fn(Id) -> bool) {
    type Parts<'a> = (
        hecs::Entity,
        &'a Shape,
        &'a Pos,
        Option<&'a Color>,
        Option<&'a Material>,
        Option<&'a Rotation>,
        Option<&'a Opacity>,
        Option<&'a Surfaced>,
    );
    let mut every = world
        .ecs
        .query::<hecs::Without<Parts, hecs::Or<&Model, &Terrain>>>();
    out.clear();
    out.extend(
        every
            .iter()
            .filter_map(|(entity, shape, at, color, finish, turn, clear, own)| {
                let id = world.named(entity).filter(|id| shown(*id))?;
                let finish = finish.map(|finish| world.finish_at(*finish, seconds));
                let color = color.copied();
                Some((
                    id,
                    *shape,
                    *at,
                    color,
                    finish,
                    turn.copied(),
                    clear.copied(),
                    own.copied(),
                ))
            }),
    );
    out.sort_unstable_by_key(|one| one.0);
}

/// One part of a pose, drawn once for every model that is in it.
pub(crate) struct Posed {
    pub pose: Arc<Pose>,
    /// Its triangles in the indices of the model, and what to add to each index.
    pub indices: Range<u32>,
    pub vertex: i32,
    /// The first of its instances: how many are visible, which come first, and in all.
    pub instance: u32,
    pub count: [u32; 2],
    pub asset: usize,
    pub surface: Option<usize>,
    pub texture: Option<usize>,
    pub relief: Option<usize>,
    pub finish: Option<usize>,
    pub shine: Option<usize>,
}

impl Posed {
    /// One of a part, to be placed.
    fn new(
        pose: &Arc<Pose>,
        asset: usize,
        (part, indices, vertex): (&model::Part, Range<u32>, i32),
    ) -> Self {
        Self {
            pose: pose.clone(),
            indices,
            vertex,
            instance: 0,
            count: [1, 1],
            asset,
            surface: None,
            texture: part.texture,
            relief: part.relief,
            finish: part.finish,
            shine: part.shine,
        }
    }
}

/// Place, finish, whether the camera sees it, which shadow maps take it, tint and
/// the values of its surface.
type Member = (Id, Mat4, Material, bool, [bool; PASSES], [f32; 4], [f32; 4]);

/// The models that share a pose and a level.
struct Group {
    pose: Arc<Pose>,
    asset: usize,
    level: usize,
    surface: Option<usize>,
    members: Vec<Member>,
}

/// What is sent to the GPU. The camera pass leaves out the objects that it cannot
/// see, and each shadow pass those that shade nothing in its part of the view.
pub(crate) struct Scene {
    pub(super) instances: Vec<f32>,
    /// The opaque things that are not where the frame before drew them.
    #[cfg_attr(not(feature = "effects"), allow(dead_code))]
    pub(super) moved: Vec<Moved>,
    /// Instances of each mesh: how many are visible, which come first, and in all.
    pub(super) shapes: [[u32; 2]; 4],
    /// How many of the last boxes are parts of a `Beam`.
    pub(super) beams: u32,
    /// The shapes with a surface of the game, after the others.
    pub(super) own: Vec<Own>,
    /// The surfaces of the game, when anything here has one.
    pub(super) surfaces: Vec<Arc<Loaded>>,
    pub(super) time: f32,
    /// What the shadows come from besides the instances: the surfaces in use, and
    /// the time when one reads it. 0 without any.
    pub(super) stamp: u64,
    /// The instances are in the same order wherever the camera is, for the GPU to
    /// choose from: all count as visible in `shapes` and `Posed::count`.
    pub(super) unsorted: bool,
    /// What the GPU chose.
    pub(super) chosen: Option<Chosen>,
    pub(crate) posed: Vec<Posed>,
    /// Drawn last, from the farthest.
    pub(crate) clear: Vec<Clear>,
    /// Poses that had to be computed, not kept from the frame before.
    #[cfg(test)]
    pub new_poses: usize,
    /// The emitters of particles, which only the camera sees.
    pub(super) sparks: Vec<Sparks>,
    pub(super) lands: Vec<Land>,
    pub(super) cascades: [Cascade; CASCADES],
    /// Which shadow maps take each instance of the shapes and models.
    pub(super) casts: Vec<[bool; PASSES]>,
    /// The lamps that cast a shadow.
    pub(crate) lanterns: Vec<Lantern>,
    /// Shapes and models placed anew, not taken from the frame before.
    pub remade: usize,
    /// Objects in the camera pass, and left out of it.
    pub drawn: usize,
    pub culled: usize,
    /// Triangles of models in the camera pass, by level of detail.
    pub model_triangles: [usize; lod::LEVELS],
    /// Objects in the shadow pass of each cascade.
    pub shadows: [usize; CASCADES],
}

impl Scene {
    pub fn new(world: &World, frame: (u32, u32), poses: &mut Poses) -> Self {
        Self::build(world, frame, poses, None)
    }

    /// What stands still, all of it and whole, wherever the camera is, with these
    /// maps of the sun: what the light probes see.
    #[cfg(feature = "effects")]
    pub(super) fn still(world: &World, maps: [Cascade; CASCADES], poses: &mut Poses) -> Self {
        Self::build(world, (1, 1), poses, Some(maps))
    }

    fn build(
        world: &World,
        frame: (u32, u32),
        poses: &mut Poses,
        still: Option<[Cascade; CASCADES]>,
    ) -> Self {
        let camera = View::new(world, frame);
        let all = still.is_some();
        // Only physics moves things by itself; without it everything stands.
        let moves = |_id: Id| {
            #[cfg(feature = "physics")]
            if all {
                return world.get::<crate::Walker>(_id).is_some()
                    || world.get::<crate::Body>(_id).is_some();
            }
            false
        };
        let cascades = still.unwrap_or_else(|| cascades(world, frame));
        let lanterns = lanterns(world);
        let catch = |shadows: &mut [usize; CASCADES], id: Id, center: Vec3, radius: f32| {
            std::array::from_fn(|i| match cascades.get(i) {
                Some(cascade) => {
                    let caught = cascade.catches(center, radius);
                    shadows[i] += usize::from(caught);
                    caught
                }
                None => lanterns
                    .get(i - CASCADES)
                    .is_some_and(|l| l.catches(Some(id), center, radius)),
            })
        };
        let eye = Vec3::from(world.camera.eye);
        let Spare {
            mut solids,
            mut shares,
            mut instances,
            mut casts,
        } = std::mem::take(&mut poses.spare);
        let seconds = moment(world, all);
        self::solids(world, &mut solids, seconds, |id| {
            !world.hides(id) && !moves(id)
        });
        let owns = !all && world.ecs.query::<&Surfaced>().iter().next().is_some();
        // The GPU chooses among the plain ones; those with a surface, the processor.
        let unsorted = !all && poses.culled_by_gpu && solids.len() >= culling::LEAST;
        // The surface of an object, if it compiles; the light probes see none.
        // Outside the closure: the world itself cannot go to other cores.
        let loaded = &world.surfaces;
        let surface_of = |own: Option<Surfaced>| {
            let own = own.filter(|_| !all)?;
            let loaded = loaded.get(own.surface.0)?;
            (loaded.error.is_none()).then_some((own.surface.0, own.values, loaded.moves))
        };
        let shape = |out: &mut Share, k: usize, one: &Solid| {
            let (id, shape, Pos(at), color, finish, turn, clear, own) = *one;
            let own = surface_of(own);
            let moves = own.is_some_and(|own| own.2);
            let finish = finish.unwrap_or_default();
            let place = || {
                let turn = turn.unwrap_or_default().quat();
                Mat4::from_rotation_translation(turn, at.into())
            };
            let Color([r, g, b]) = color.unwrap_or(Color([0.8; 3]));
            let hidden = usize::from(!all && !moves && !camera.sees(at.into(), reach(shape)));
            out.count[hidden] += 1;
            let alpha = seen_through(clear, finish);
            if alpha < 1.0 || glass(finish) {
                if !all && hidden == 0 && (alpha > 0.0 || glass(finish)) {
                    for (mesh, piece) in pieces(shape) {
                        let color = [r, g, b, piece.w_axis.y];
                        let mut one = vec![];
                        instance(&mut one, place() * piece, color, finish, false, 0.0);
                        one[INSTANCE_FLOATS - 2] = alpha;
                        if let Some((_, values, _)) = own {
                            surfaced(&mut one, values, true);
                        }
                        let own = own.map(|own| own.0);
                        out.far
                            .push((eye.distance(at.into()), mesh, None, one, own));
                    }
                }
                return;
            }
            let mut caught = catch(&mut out.shadows, id, at.into(), reach(shape));
            // What a surface moves may shade from anywhere.
            if moves {
                caught = [true; PASSES];
            }
            if let Some((surface, values, _)) = own {
                let at = place();
                for (mesh, piece) in pieces(shape) {
                    let color = [r, g, b, piece.w_axis.y];
                    let mut floats = vec![];
                    instance(&mut floats, at * piece, color, finish, true, 0.0);
                    surfaced(&mut floats, values, false);
                    out.own.push(Owned {
                        surface,
                        mesh,
                        hidden,
                        casts: caught,
                        floats,
                    });
                }
                return;
            }
            let hidden = if unsorted { 0 } else { hidden };
            if out.made[k].as_ref().is_none_or(|made| made.of != *one) {
                let mut made = Placed {
                    of: *one,
                    pieces: [(0, [0.0; INSTANCE_FLOATS]); 3],
                    count: 0,
                };
                let at = place();
                for (mesh, piece) in pieces(shape) {
                    let color = [r, g, b, piece.w_axis.y];
                    out.one.clear();
                    instance(&mut out.one, at * piece, color, finish, true, 0.0);
                    made.pieces[made.count].0 = mesh;
                    made.pieces[made.count].1.copy_from_slice(&out.one);
                    made.count += 1;
                }
                let was = out.made[k].as_ref().filter(|was| was.of.0 == id);
                if let Some(was) = was.filter(|was| hidden == 0 && was.count == made.count) {
                    for (now, was) in made.pieces[..made.count].iter().zip(&was.pieces) {
                        if now.0 == was.0 && now.1[..16] != was.1[..16] {
                            out.moved.push(Moved {
                                mesh: now.0,
                                part: None,
                                places: places(&now.1[..16], &was.1[..16]),
                            });
                        }
                    }
                }
                out.made[k] = Some(made);
                out.remade += 1;
            }
            let made = out.made[k].as_ref().expect("just made");
            for (mesh, floats) in &made.pieces[..made.count] {
                out.lists[*mesh][hidden].extend_from_slice(floats);
                out.masks[*mesh][hidden].push(caught);
            }
        };
        let cores = threads::cores(world.multithread, solids.len(), 4000);
        shares.resize_with(shares.len().max(cores), Share::default);
        shares.iter_mut().for_each(Share::clear);
        threads::split(&solids, &mut shares[..cores], |run, out| {
            out.made.resize_with(run.len(), || None);
            run.iter()
                .enumerate()
                .for_each(|(k, one)| shape(out, k, one));
        });
        // Not in what stands still: a beam that moves would remake probes.
        let mut beams = 0;
        if !all {
            let last = &mut shares[cores - 1];
            let before = last.masks[0][0].len();
            self::beams(world, &mut last.lists[0], &mut last.masks[0]);
            beams = (last.masks[0][0].len() - before) as u32;
        }
        let sparks = if all { vec![] } else { particles(world) };
        instances.clear();
        casts.clear();
        let shapes = [0, 1, 2, 3].map(|mesh| {
            let first = casts.len();
            let [seen, all] = [0, 1].map(|hidden| {
                for share in &shares {
                    instances.extend_from_slice(&share.lists[mesh][hidden]);
                    casts.extend_from_slice(&share.masks[mesh][hidden]);
                }
                (casts.len() - first) as u32
            });
            [seen, all]
        });
        let mut owned: Vec<Owned> = shares.iter_mut().flat_map(|s| s.own.drain(..)).collect();
        owned.sort_by_key(|one| (one.surface, one.mesh, one.hidden));
        let mut own = vec![];
        for run in owned.chunk_by(|a, b| (a.surface, a.mesh) == (b.surface, b.mesh)) {
            own.push(Own {
                surface: run[0].surface,
                mesh: run[0].mesh,
                instance: casts.len() as u32,
                count: [
                    run.iter().filter(|one| one.hidden == 0).count() as u32,
                    run.len() as u32,
                ],
            });
            for one in run {
                instances.extend_from_slice(&one.floats);
                casts.push(one.casts);
            }
        }
        let (mut count, mut shadows, mut far) = ([0; 2], [0; CASCADES], vec![]);
        let mut moved = vec![];
        let mut remade = 0;
        for share in &mut shares {
            remade += share.remade;
            (0..2).for_each(|i| count[i] += share.count[i]);
            (0..CASCADES).for_each(|i| shadows[i] += share.shadows[i]);
            far.append(&mut share.far);
            moved.append(&mut share.moved);
        }
        (poses.spare.solids, poses.spare.shares) = (solids, shares);
        let mut before = std::mem::take(&mut poses.kept);
        #[cfg(test)]
        let mut new_poses = 0;
        let limbs = ragdoll::held(world);
        // Read where they are kept: a copy of each would cost more than all the rest.
        type Parts<'a> = (
            hecs::Entity,
            &'a Model,
            Option<&'a Pos>,
            Option<&'a Rotation>,
            Option<&'a Material>,
            Option<&'a Color>,
            Option<&'a Opacity>,
            Option<&'a Surfaced>,
        );
        let mut every = world.ecs.query::<Parts>();
        let mut models: Vec<_> = every
            .iter()
            .filter_map(|(entity, model, at, turn, finish, color, clear, own)| {
                let id = world.named(entity)?;
                let limp = limbs.contains_key(&id);
                let clips = model.clip.is_some() || model.fade.is_some();
                let playing = all && (limp || clips || !model.layers.is_empty());
                let shown = !world.hides(id) && !moves(id) && !playing;
                let asset = world.asset(model).filter(|_| shown)?;
                let at = at.copied().unwrap_or_default();
                let how = (
                    finish.copied(),
                    color.copied(),
                    clear.copied(),
                    own.copied(),
                );
                Some((id, asset, model, at, turn.copied(), how))
            })
            .collect();
        models.sort_unstable_by_key(|one| one.0);
        let mut stood = std::mem::take(&mut poses.stood);
        stood.resize_with(models.len(), || None);
        // Of one that changed, what it is posed from.
        let posing = |id: Id, asset: &Asset, model: &Model, place: Mat4| {
            let model = stepped(world, asset, model.clone());
            let held = ragdoll::inside(limbs.get(&id), place);
            (model, held)
        };
        for (slot, &(id, asset, model, at, turn, _)) in stood.iter_mut().zip(&models) {
            let limp = limbs.contains_key(&id);
            let from = (Arc::as_ptr(asset) as usize, world.pose_rate.to_bits());
            let same = slot.as_ref().is_some_and(|was| {
                !limp
                    && !was.limp
                    && (was.id, was.from, was.at, was.turn) == (id, from, at, turn)
                    && was.model == *model
            });
            if same {
                if let Some(was) = slot {
                    was.before = None;
                }
                continue;
            }
            // Its size and offset are not changed by the steps of its pose.
            let place = world.place(id, model);
            let (stepped, held) = posing(id, asset, model, place);
            let was = slot.as_ref().filter(|was| was.id == id);
            let before = was.map(|was| was.place).filter(|was| *was != place);
            *slot = Some(Stood {
                id,
                model: model.clone(),
                at,
                turn,
                from,
                limp,
                place,
                before,
                key: Key::new(asset, &stepped, &held),
            });
            remade += 1;
        }
        // The new poses, made ahead on every core: the loop below then finds them kept.
        if world.multithread {
            let mut missing = HashMap::new();
            for (was, &(id, asset, model, ..)) in stood.iter().flatten().zip(&models) {
                if !before.contains_key(&was.key) {
                    missing.entry(was.key.clone()).or_insert_with(|| {
                        let (model, held) = posing(id, asset, model, was.place);
                        (asset, model, held)
                    });
                }
            }
            let (keys, missing): (Vec<_>, Vec<_>) = missing.into_iter().unzip();
            #[cfg(test)]
            {
                new_poses += missing.len();
            }
            let made = threads::map(true, &missing, |(asset, model, held)| {
                Arc::new(Pose::new(asset, model, held))
            });
            before.extend(keys.into_iter().zip(made));
        }
        let mut groups: Vec<Group> = vec![];
        let mut found = HashMap::new();
        let placed = stood.iter().flatten().zip(&models);
        for (was, &(id, asset, model, _, _, (finish, color, clear, own))) in placed {
            let pose = match poses.kept.get(&was.key) {
                Some(pose) => pose.clone(),
                None => {
                    let (key, pose) = before.remove_entry(&was.key).unwrap_or_else(|| {
                        #[cfg(test)]
                        {
                            new_poses += 1;
                        }
                        let (model, held) = posing(id, asset, model, was.place);
                        (was.key.clone(), Arc::new(Pose::new(asset, &model, &held)))
                    });
                    poses.kept.insert(key, pose.clone());
                    pose
                }
            };
            let pose = &pose;
            let place = was.place;
            let ball = pose.skeleton.radius * model.size().abs().max_element();
            let center = place.transform_point3(pose.skeleton.center);
            let own = surface_of(own);
            let moves = own.is_some_and(|own| own.2);
            let visible = all || moves || camera.sees(center, ball);
            let mut caught = catch(&mut shadows, id, center, ball);
            if moves {
                caught = [true; PASSES];
            }
            count[usize::from(!visible)] += 1;
            // One level for every pass, or a model would shade itself.
            let level = if all {
                0
            } else {
                lod::level(camera.pixels(center, ball), world.detail)
            };
            let finish = finish.unwrap_or_default();
            let alpha = seen_through(clear, finish);
            if alpha < 1.0 || glass(finish) {
                if !all && visible && (alpha > 0.0 || glass(finish)) {
                    let Color([r, g, b]) = color.unwrap_or(Color([1.0; 3]));
                    for (part, indices, vertex) in pose.parts(level) {
                        let mut one = vec![];
                        let color = [r, g, b, 0.0];
                        of_part(&mut one, world, part, place, color, finish);
                        one[INSTANCE_FLOATS - 2] = alpha;
                        if let Some((_, values, _)) = own {
                            surfaced(&mut one, values, true);
                        }
                        let posed = Posed::new(pose, model.asset, (part, indices, vertex));
                        let own = own.map(|own| own.0);
                        far.push((eye.distance(center), 0, Some(posed), one, own));
                    }
                }
                continue;
            }
            if let Some(before) = was.before.filter(|_| visible) {
                for (part, indices, vertex) in pose.parts(level) {
                    moved.push(Moved {
                        mesh: 0,
                        part: Some(Posed::new(pose, model.asset, (part, indices, vertex))),
                        places: places(&place.to_cols_array(), &before.to_cols_array()),
                    });
                }
            }
            let surface = own.map(|own| own.0);
            let group = *found
                .entry((Arc::as_ptr(pose), level, surface))
                .or_insert_with(|| {
                    groups.push(Group {
                        pose: pose.clone(),
                        asset: model.asset,
                        level,
                        surface,
                        members: vec![],
                    });
                    groups.len() - 1
                });
            let Color([r, g, b]) = color.unwrap_or(Color([1.0; 3]));
            let color = [r, g, b, 0.0];
            groups[group].members.push((
                id,
                place,
                finish,
                visible,
                caught,
                color,
                own.map_or([0.0; 4], |o| o.1),
            ));
        }
        drop(every);
        poses.stood = stood;
        poses.freed.clear();
        let gone = before.into_values().filter_map(Arc::into_inner);
        poses
            .freed
            .extend(gone.filter_map(|pose| pose.buffer.into_inner()));
        let mut posed = vec![];
        let mut model_triangles = [0; lod::LEVELS];
        let probed = all;
        for mut group in groups {
            let by_gpu = unsorted && group.surface.is_none();
            if !by_gpu {
                group.members.sort_by_key(|member| !member.3);
            }
            let all = group.members.len() as u32;
            let visible = group.members.iter().filter(|member| member.3).count() as u32;
            for (part, indices, vertex) in group.pose.parts(group.level) {
                // What mixes with what is behind goes with the half seen things, and
                // here only shades.
                let mixed = part.cutoff < 0.0;
                if mixed && probed {
                    continue;
                }
                model_triangles[group.level] += indices.len() / 3 * visible as usize;
                let one = || Posed::new(&group.pose, group.asset, (part, indices.clone(), vertex));
                posed.push(Posed {
                    instance: (instances.len() / INSTANCE_FLOATS) as u32,
                    surface: group.surface,
                    count: match (mixed, by_gpu) {
                        (true, _) => [0, all],
                        (false, true) => [all, all],
                        (false, false) => [visible, all],
                    },
                    ..one()
                });
                for &(_, place, finish, _, _, color, values) in
                    group.members.iter().filter(|m| mixed && m.3)
                {
                    let mut floats = vec![];
                    of_part(&mut floats, world, part, place, color, finish);
                    if group.surface.is_some() {
                        surfaced(&mut floats, values, false);
                    }
                    let center = place.transform_point3(group.pose.skeleton.center);
                    far.push((eye.distance(center), 0, Some(one()), floats, group.surface));
                }
                for &(_, place, finish, _, caught, color, values) in &group.members {
                    of_part(&mut instances, world, part, place, color, finish);
                    if group.surface.is_some() {
                        let at = instances.len() - INSTANCE_FLOATS;
                        surfaced(&mut instances[at..], values, false);
                    }
                    casts.push(caught);
                }
            }
        }
        let lands = terrain::gather(
            world,
            &camera,
            (&cascades, &lanterns),
            all,
            &mut count,
            &mut instances,
        );
        far.sort_by(|a, b| b.0.total_cmp(&a.0));
        let clear = far
            .into_iter()
            .map(|(_, shape, part, one, surface)| {
                let instance = (instances.len() / INSTANCE_FLOATS) as u32;
                instances.extend(one);
                Clear {
                    shape,
                    part,
                    instance,
                    surface,
                }
            })
            .collect();
        let time = moment(world, all) as f32;
        let used = own.iter().map(|one| one.surface);
        let used = used.chain(posed.iter().filter_map(|part| part.surface));
        let used: Vec<usize> = used.collect();
        let surfaces = match owns {
            true => world.surfaces.clone(),
            false => vec![],
        };
        let stamp = match used.is_empty() {
            true => 0,
            false => {
                let mut hasher = DefaultHasher::new();
                used.hash(&mut hasher);
                if used.iter().any(|&i| surfaces[i].timed) {
                    time.to_bits().hash(&mut hasher);
                }
                hasher.finish()
            }
        };
        Self {
            instances,
            moved,
            shapes,
            beams,
            own,
            surfaces,
            time,
            stamp,
            unsorted,
            chosen: None,
            posed,
            clear,
            #[cfg(test)]
            new_poses,
            shadows: std::array::from_fn(|i| {
                shadows[i]
                    + lands
                        .iter()
                        .filter(|l| l.blocks_in(Some(i)).count() > 0)
                        .count()
            }),
            sparks,
            lands,
            cascades,
            casts,
            lanterns,
            remade,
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
    use crate::render::tests::{EDGE, FRONT, look, world};

    #[test]
    fn only_what_changed_is_placed_again_and_the_frame_is_the_same() {
        let glb = include_bytes!("../../fixtures/clips.glb");
        let mut ids = vec![];
        let mut w = world(|w| {
            let model = w.load_model(glb);
            for i in 0..6 {
                let at = Pos([i as f32, 0.0, 0.0]);
                ids.push(w.spawn((at, Shape::Box([0.5; 3]))));
                ids.push(w.spawn((at, model.clone())));
            }
        });
        let mut poses = Poses::default();
        let mut frame = |w: &World| {
            let scene = Scene::new(w, (1280, 720), &mut poses);
            let fresh = Scene::new(w, (1280, 720), &mut Poses::default());
            assert_eq!(scene.instances, fresh.instances);
            assert_eq!(scene.casts, fresh.casts);
            assert_eq!(scene.drawn, fresh.drawn);
            let remade = scene.remade;
            poses.reuse(scene);
            remade
        };
        assert_eq!(frame(&w), 12);
        assert_eq!(frame(&w), 0, "a still world");
        w.camera.eye = [3.0, 2.0, 9.0];
        assert_eq!(frame(&w), 0, "only the camera moved");
        w.set(ids[2], Pos([0.0, 1.0, 0.0]));
        w.set(ids[3], Pos([0.0, 1.0, 0.0]));
        assert_eq!(frame(&w), 2);
        w.set(ids[4], Color([1.0, 0.0, 0.0]));
        assert_eq!(frame(&w), 1);
        // Those after it take its place.
        w.despawn(ids[0]);
        w.despawn(ids[1]);
        assert_eq!(frame(&w), 10);
        assert_eq!(frame(&w), 0);
    }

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
    fn a_color_tints_a_model_and_white_is_the_default() {
        let w = world(|w| {
            w.camera.eye = FRONT;
            let model = w.load_model(include_bytes!("../../fixtures/clips.glb"));
            w.spawn((Pos::default(), model.clone(), Color([1.0, 0.0, 0.5])));
            w.spawn((Pos::default(), model));
        });
        let scene = Scene::new(&w, (EDGE, EDGE), &mut Default::default());
        let colors: Vec<&[f32]> = scene
            .instances
            .chunks(INSTANCE_FLOATS)
            .map(|one| &one[16..19])
            .collect();
        assert!(colors.contains(&[1.0, 0.0, 0.5].as_slice()), "{colors:?}");
        assert!(colors.contains(&[1.0; 3].as_slice()), "{colors:?}");
    }

    #[test]
    fn half_seen_things_come_last_from_the_farthest_and_particles_are_drawn() {
        let mut w = world(|w| {
            w.camera.eye = FRONT;
            w.spawn((Pos::default(), Shape::Box([1.0; 3])));
            for z in [1.0, -1.0] {
                w.spawn((Pos([0.0, 0.0, z]), Shape::Box([1.0; 3]), Opacity(0.5)));
            }
            w.spawn((Pos::default(), Shape::Box([1.0; 3]), Opacity(0.0)));
        });
        let scene = Scene::new(&w, (EDGE, EDGE), &mut Default::default());
        let last = |i: usize| scene.instances[i * INSTANCE_FLOATS + INSTANCE_FLOATS - 2];
        assert_eq!(scene.shapes[0], [1, 1], "only the solid box");
        let order: Vec<u32> = scene.clear.iter().map(|one| one.instance).collect();
        assert_eq!(order, [1, 2]);
        assert_eq!((last(0), last(1), last(2)), (1.0, 0.5, 0.5));
        // The farther one is the one behind: it comes first.
        assert!(scene.instances[INSTANCE_FLOATS + 14] < scene.instances[2 * INSTANCE_FLOATS + 14]);
        w.spawn((
            Pos::default(),
            Particles {
                rate: 10.0,
                life: 1.0,
                size: 0.1,
                ..Default::default()
            },
        ));
        w.tick = 600;
        let sparks = |w: &World| Scene::new(w, (EDGE, EDGE), &mut Default::default());
        let one = sparks(&w);
        assert_eq!(one.shapes[0], [1, 1], "only the box");
        assert_eq!((one.sparks.len(), one.sparks[0].0), (1, 10));
        let bits = |scene: &Scene| scene.sparks[0].1.map(f32::to_bits);
        assert_eq!(bits(&one), bits(&sparks(&w)));
        // A stream that began at a step has only what left since then.
        let (id, mut emitter) = w.each::<Particles>()[0];
        emitter.start = 570;
        w.set(id, emitter);
        assert_eq!(sparks(&w).sparks[0].0, 6);
        // Stopped at step 600, no more leave and those out live on.
        emitter.stop = 600;
        w.set(id, emitter);
        for (tick, count) in [(600, 5), (640, 3), (660, 0)] {
            w.tick = tick;
            let drawn = sparks(&w).sparks.first().map_or(0, |one| one.0);
            assert_eq!(drawn, count, "at step {tick}");
        }
        (w.tick, emitter.stop) = (600, 0);
        // A burst leaves all at once, lasts `life` and is gone.
        (emitter.start, emitter.burst) = (600, 7);
        w.set(id, emitter);
        for (tick, count) in [(599, None), (600, Some(7)), (659, Some(7)), (660, None)] {
            w.tick = tick;
            let drawn = sparks(&w).sparks.first().map(|one| one.0);
            assert_eq!(drawn, count, "at step {tick}");
        }
    }

    #[test]
    fn a_pose_rate_makes_near_times_share_a_mesh() {
        let mut w = world(|_| ());
        let model = w.load_model(include_bytes!("../../../demo/assets/bear.glb"));
        for i in 0..20 {
            let mut one = model.clone().play("0");
            one.time = f64::from(i) * 0.001;
            w.spawn((Pos::default(), one));
        }
        let posed = |w: &World| Scene::new(w, (EDGE, EDGE), &mut Poses::default()).new_poses;
        assert_eq!(posed(&w), 20);
        w.pose_rate = 10.0;
        assert_eq!(posed(&w), 1);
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
        let scene = Scene::new(&w, (EDGE, EDGE), &mut Default::default());
        assert_eq!((scene.drawn, scene.culled), (2, 2));
        assert_eq!(scene.shapes, [[1, 3], [2, 2], [1, 1], [0, 0]]);
        assert_eq!(scene.instances.len(), 6 * INSTANCE_FLOATS);
        assert_eq!(scene.instances[12], 0.0, "the box in view comes first");
        w.camera.target = [0.0, 0.0, 10.0];
        let scene = Scene::new(&w, (EDGE, EDGE), &mut Default::default());
        assert_eq!((scene.drawn, scene.culled), (0, 4));
        assert_eq!(scene.shapes, [[0, 3], [0, 2], [0, 1], [0, 0]]);
        // A cylinder is a tube and its two ends.
        w.camera.target = [0.0; 3];
        let (radius, height) = (0.5, 0.2);
        w.spawn((Pos::default(), Shape::Cylinder { radius, height }));
        let scene = Scene::new(&w, (EDGE, EDGE), &mut Default::default());
        assert_eq!(scene.shapes, [[1, 3], [2, 2], [2, 2], [1, 1]]);
    }

    #[test]
    fn a_surface_leaves_the_gpu_choosing_the_rest() {
        let mut w = world(|_| ());
        let surface =
            w.load_surface("fn surface(at: Point, base: Surface) -> Surface { return base; }");
        for i in 0..culling::LEAST {
            w.spawn((Pos([i as f32, 0.0, 0.0]), Shape::Sphere(0.4)));
        }
        // One seen, one behind the camera.
        for eye_side in [0.0, 2.0] {
            let at = Vec3::from(w.camera.target).lerp(w.camera.eye.into(), eye_side);
            let values = [0.0; 4];
            let own = Surfaced { surface, values };
            w.spawn((Pos(at.into()), Shape::Box([0.5; 3]), own));
        }
        let mut poses = Poses {
            culled_by_gpu: true,
            ..Default::default()
        };
        let scene = Scene::new(&w, (EDGE, EDGE), &mut poses);
        assert!(scene.unsorted);
        assert_eq!(scene.own[0].count, [1, 2]);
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

    #[test]
    fn still_models_are_posed_once_and_drawn_together() {
        let mut w = world(|_| ());
        let model = w.load_model(include_bytes!("../../../demo/assets/bear.glb"));
        let ids: Vec<_> = (0..100)
            .map(|i| w.spawn((Pos([i as f32, 0.0, 0.0]), model.clone())))
            .collect();
        let mut poses = Poses::default();
        let scene = Scene::new(&w, (EDGE, EDGE), &mut poses);
        assert_eq!(scene.new_poses, 1);
        assert!(scene.posed.iter().all(|p| p.count[1] == 100));
        assert_eq!(Scene::new(&w, (EDGE, EDGE), &mut poses).new_poses, 0);
        w.set(ids[0], model.clone().play("0"));
        assert_eq!(Scene::new(&w, (EDGE, EDGE), &mut poses).new_poses, 1);
    }

    #[test]
    fn poses_made_on_every_core_are_the_same() {
        let mut w = world(|_| ());
        let model = w.load_model(include_bytes!("../../../demo/assets/bear.glb"));
        for i in 0..20 {
            let mut one = model.clone().play("0");
            // Ten poses, each of two models.
            one.time = f64::from(i % 10) * 0.05;
            w.spawn((Pos([i as f32 * 0.1, 0.0, 0.0]), one));
        }
        let drawn = |w: &crate::World| {
            let scene = Scene::new(w, (EDGE, EDGE), &mut Poses::default());
            let bones = |p: &Posed| p.pose.skeleton.bones.clone();
            let meshes: Vec<_> = scene.posed.iter().map(bones).collect();
            (scene.new_poses, scene.instances, meshes)
        };
        let one = drawn(&w);
        w.multithread = true;
        assert_eq!(one.0, 10);
        assert!(drawn(&w) == one);
    }

    #[test]
    fn the_ball_of_a_pose_holds_all_of_it_and_the_indices_are_its_triangles() {
        let bear: &[u8] = include_bytes!("../../../demo/assets/bear.glb");
        for (glb, clip) in [
            (bear, "0"),
            (include_bytes!("../../fixtures/clips.glb"), "reach"),
            (include_bytes!("../../fixtures/clips.glb"), "turn"),
        ] {
            let asset = model::load(glb).unwrap();
            let all = asset.indices();
            for (i, scale) in (0..20).flat_map(|i| [(i, 1.0), (i, -1.0)]) {
                let mut model = Model::new(0).play(clip);
                (model.time, model.scale) = (f64::from(i) * 0.1, scale);
                let pose = Pose::new(&asset, &model, &[]);
                let (center, radius) = (pose.skeleton.center, pose.skeleton.radius);
                let whole = asset.pose(&model);
                for v in whole.iter().flatten() {
                    assert!(v.position.distance(center) <= radius + 1e-4, "{clip} {i}");
                }
                for ((part, indices, _), corners) in pose.parts(0).zip(&whole) {
                    let list = &all[indices.start as usize..indices.end as usize];
                    let uvs = list.iter().map(|&i| part.vertices[i as usize].uv);
                    assert!(uvs.eq(corners.iter().map(|v| v.uv)));
                }
            }
        }
    }

    #[test]
    fn shapes_drawn_on_every_core_and_in_used_memory_are_the_same() {
        let mut w = world(|w| {
            w.camera.eye = FRONT;
            for i in 0..20_000 {
                let at = Pos([(i % 140 - 70) as f32, (i % 7) as f32, (i / 140 - 70) as f32]);
                let (radius, height) = (0.2, 1.0);
                let id = match i % 3 {
                    0 => w.spawn((at, Shape::Box([0.4; 3]))),
                    1 => w.spawn((Shape::Capsule { radius, height }, at, Color([0.5; 3]))),
                    _ => w.spawn((at, Shape::Cylinder { radius, height }, Opacity(0.5))),
                };
                // Its entity goes to the next one, so creation order is not theirs.
                if i % 11 == 0 {
                    w.despawn(id);
                }
            }
        });
        let told = |scene: &Scene| {
            let clear: Vec<_> = scene.clear.iter().map(|c| (c.shape, c.instance)).collect();
            let count = (scene.drawn, scene.culled, scene.shadows);
            (
                scene.instances.clone(),
                scene.shapes,
                scene.casts.clone(),
                clear,
                count,
            )
        };
        let mut poses = Poses::default();
        let scene = Scene::new(&w, (EDGE, EDGE), &mut poses);
        let one = told(&scene);
        poses.reuse(scene);
        assert!(told(&Scene::new(&w, (EDGE, EDGE), &mut poses)) == one);
        w.multithread = true;
        for _ in 0..2 {
            let scene = Scene::new(&w, (EDGE, EDGE), &mut poses);
            assert!(told(&scene) == one);
            poses.reuse(scene);
        }
        let ids: Vec<Id> = w.each::<Shape>().iter().map(|one| one.0).collect();
        assert!(ids.is_sorted() && ids.len() == w.ids.len());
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
