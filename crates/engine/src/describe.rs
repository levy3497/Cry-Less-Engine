//! What the camera sees and hears, as text, so an agent needs no image. It projects the
//! world with the renderer's camera. Occlusion is ignored.

#[cfg(feature = "ui")]
use crate::Text;
#[cfg(feature = "physics")]
use crate::physics::Physics;
use crate::{
    Color, Id, Light, Material, Model, Name, Particles, Pattern, Pos, Probes, Rotation, Shape,
    Spot, Terrain, World,
};
use glam::Vec3;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const DEFAULT_PAGE: u64 = 64;
const MAX_PAGE: u64 = 128;
const MAX_WARNINGS: usize = 32;
pub(crate) const NEAR: f32 = 0.1;
pub(crate) const FAR: f32 = 1000.0;
const MAX_LIGHTS: usize = 32;
/// Characters across the map. Rows follow the frame, a character being twice as tall as wide.
const MAP_COLUMNS: usize = 64;
const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// Object entries of the previous description.
pub(crate) type Seen = BTreeMap<Id, Value>;

pub(crate) struct View {
    eye: Vec3,
    basis: [Vec3; 3],
    half: [f32; 2],
    size: [f32; 2],
    straight: bool,
    near: f32,
}

impl View {
    pub fn new(world: &World, (width, height): (u32, u32)) -> Self {
        let eye = Vec3::from(world.camera.eye);
        let straight = world.camera.span != 0.0;
        // Half of what is seen up and down: at any distance when straight, at
        // one meter otherwise.
        let tangent = if straight {
            world.camera.span * 0.5
        } else {
            (world.camera.fov_degrees.to_radians() * 0.5).tan()
        };
        let size = [width.max(1) as f32, height.max(1) as f32];
        Self {
            eye,
            basis: world.camera.basis(),
            half: [tangent * size[0] / size[1], tangent],
            size,
            straight,
            near: world.camera.near_plane(),
        }
    }

    /// Camera space: right, up, depth.
    fn local(&self, world: Vec3) -> Vec3 {
        let delta = world - self.eye;
        Vec3::from(self.basis.map(|axis| delta.dot(axis)))
    }

    /// Whether a ball may be in view. In doubt, such as with NaN, it is.
    pub fn sees(&self, center: Vec3, radius: f32) -> bool {
        let p = self.local(center);
        let r = radius + 0.001;
        let beside = |v: f32, half: f32| {
            if self.straight {
                v.abs() > half + r
            } else {
                v.abs() > p.z * half + r * half.hypot(1.)
            }
        };
        let outside = p.z + r < self.near
            || p.z - r > FAR
            || beside(p.x, self.half[0])
            || beside(p.y, self.half[1]);
        !outside
    }

    /// How many pixels a ball measures. It is the same wherever the camera turns.
    pub fn pixels(&self, center: Vec3, radius: f32) -> f32 {
        let far = if self.straight {
            1.0
        } else {
            center.distance(self.eye)
        };
        radius * self.size[1] / (far * self.half[1])
    }

    pub(crate) fn point(&self, world: Vec3) -> Option<[f32; 2]> {
        let p = self.local(world);
        if p.z < self.near || p.z.is_nan() {
            return None;
        }
        let [x, y] = self.screen(p);
        let at = [x / self.size[0], y / self.size[1]];
        at.iter().all(|v| (0.0..=1.0).contains(v)).then_some(at)
    }

    fn screen(&self, p: Vec3) -> [f32; 2] {
        let far = if self.straight { 1.0 } else { p.z };
        let ndc = [p.x / (far * self.half[0]), p.y / (far * self.half[1])];
        [
            (ndc[0] + 1.) * 0.5 * self.size[0],
            (1. - ndc[1]) * 0.5 * self.size[1],
        ]
    }

    /// Where a segment falls on the frame, cut at the near plane.
    pub(crate) fn segment(&self, [a, b]: [Vec3; 2]) -> Option<[[f32; 2]; 2]> {
        let (a, b) = (self.local(a), self.local(b));
        if a.z < self.near && b.z < self.near {
            return None;
        }
        let cut = |p: Vec3, to: Vec3| {
            if p.z < self.near {
                p.lerp(to, (self.near - p.z) / (to.z - p.z))
            } else {
                p
            }
        };
        Some([self.screen(cut(a, b)), self.screen(cut(b, a))])
    }

    /// From the eye, or beside it when straight, to the far plane, through a fraction of the frame.
    pub(crate) fn ray(&self, [x, y]: [f32; 2]) -> ([f32; 3], [f32; 3]) {
        let [right, up, forward] = self.basis;
        let across = right * ((x * 2. - 1.) * self.half[0]) + up * ((1. - y * 2.) * self.half[1]);
        let (from, to) = if self.straight {
            (self.eye + across, self.eye + across + forward * FAR)
        } else {
            (self.eye, self.eye + (forward + across) * FAR)
        };
        (from.to_array(), to.to_array())
    }

    /// Where the sight that reaches a point starts.
    fn seen_from(&self, point: Vec3) -> [f32; 3] {
        let [.., forward] = self.basis;
        let from = if self.straight {
            point - forward * (point - self.eye).dot(forward)
        } else {
            self.eye
        };
        from.to_array()
    }

    /// Points of a shape where sight is tried: its middle, and near its leftmost,
    /// rightmost, lowest and highest corners.
    // shortcut: five points; something thinner than the gaps between them may pass.
    #[cfg(feature = "physics")]
    fn samples(&self, shape: &[[Vec3; 3]]) -> Vec<Vec3> {
        let corners = || shape.iter().flatten().copied();
        let low = corners().fold(Vec3::INFINITY, Vec3::min);
        let high = corners().fold(Vec3::NEG_INFINITY, Vec3::max);
        let middle = (low + high) / 2.0;
        let [right, up, _] = self.basis;
        let edges = [right, -right, up, -up]
            .into_iter()
            .filter_map(|side| corners().max_by(|a, b| a.dot(side).total_cmp(&b.dot(side))));
        // A little inwards, so that what only touches it does not count.
        std::iter::once(middle)
            .chain(edges.map(|at| at.lerp(middle, 0.05)))
            .collect()
    }

    /// Screen bounds `[left, top, right, bottom]` of the part in front of the camera.
    fn bounds(&self, triangles: impl Iterator<Item = [Vec3; 3]>) -> Option<[f32; 4]> {
        let mut bounds: Option<[f32; 4]> = None;
        let mut add = |p: Vec3| {
            let [x, y] = self.screen(p);
            let b = bounds.get_or_insert([x, y, x, y]);
            *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        };
        for triangle in triangles {
            let t = triangle.map(|v| self.local(v));
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                if a.z >= self.near {
                    add(a);
                }
                if (a.z >= self.near) != (b.z >= self.near) {
                    add(a.lerp(b, (self.near - a.z) / (b.z - a.z)));
                }
            }
        }
        bounds
    }

    /// Where bounds fall, and their rectangle cut to the frame.
    fn place(&self, bounds: Option<[f32; 4]>) -> (&'static str, Option<[i32; 4]>) {
        let Some([l, t, r, b]) = bounds else {
            return ("behind", None);
        };
        let [w, h] = self.size;
        if r <= 0. || b <= 0. || l >= w || t >= h {
            return ("outside", None);
        }
        let cut = [l.max(0.), t.max(0.), r.min(w), b.min(h)].map(|v| v.round() as i32);
        let rect = [cut[0], cut[1], cut[2] - cut[0], cut[3] - cut[1]];
        // Smaller than a pixel: nothing to see, such as a hidden helper mesh.
        if r - l < 1. && b - t < 1. {
            return ("empty", Some(rect));
        }
        let inside = l >= -0.5 && t >= -0.5 && r <= w + 0.5 && b <= h + 0.5;
        (if inside { "inside" } else { "partial" }, Some(rect))
    }
}

/// The frame as cells, each with the object nearest at its centre.
///
/// shortcut: what is thinner than a cell may fall between centres, and cutouts count as
/// solid; a finer grid if a game needs it.
struct Grid {
    columns: usize,
    rows: usize,
    /// How near, the larger the nearer, and whose.
    cells: Vec<(f32, Option<Id>)>,
}

impl Grid {
    fn new((width, height): (u32, u32)) -> Self {
        let rows = (MAP_COLUMNS as u32 * height.max(1) / width.max(1) / 2).clamp(1, 64) as usize;
        Self {
            columns: MAP_COLUMNS,
            rows,
            cells: vec![(f32::NEG_INFINITY, None); MAP_COLUMNS * rows],
        }
    }

    /// Draws one object, and counts the cells it would take with nothing ahead.
    fn draw(&mut self, view: &View, id: Id, triangles: impl Iterator<Item = [Vec3; 3]>) -> usize {
        let mut own = vec![false; self.cells.len()];
        let to_cells = [
            self.columns as f32 / view.size[0],
            self.rows as f32 / view.size[1],
        ];
        for triangle in triangles {
            let t = triangle.map(|v| view.local(v));
            // What is in front of the near plane: up to four corners.
            let mut corners: Vec<[f32; 3]> = Vec::with_capacity(4);
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let mut add = |p: Vec3| {
                    let [x, y] = view.screen(p);
                    let near = if view.straight { -p.z } else { 1.0 / p.z };
                    corners.push([x * to_cells[0], y * to_cells[1], near]);
                };
                if a.z >= view.near {
                    add(a);
                }
                if (a.z >= view.near) != (b.z >= view.near) {
                    add(a.lerp(b, (view.near - a.z) / (b.z - a.z)));
                }
            }
            for i in 2..corners.len() {
                self.fill([corners[0], corners[i - 1], corners[i]], id, &mut own);
            }
        }
        own.into_iter().filter(|&taken| taken).count()
    }

    fn fill(&mut self, [a, b, c]: [[f32; 3]; 3], id: Id, own: &mut [bool]) {
        let edge = |p: [f32; 3], q: [f32; 3], [x, y]: [f32; 2]| {
            (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
        };
        let area = edge(a, b, [c[0], c[1]]);
        if !area.is_normal() {
            return;
        }
        let range = |axis: usize, len: usize| {
            let low = a[axis].min(b[axis]).min(c[axis]).floor().max(0.0);
            let high = a[axis].max(b[axis]).max(c[axis]).ceil();
            low as usize..(high.max(0.0) as usize).min(len)
        };
        for row in range(1, self.rows) {
            for column in range(0, self.columns) {
                let at = [column as f32 + 0.5, row as f32 + 0.5];
                let weights = [edge(b, c, at), edge(c, a, at), edge(a, b, at)].map(|w| w / area);
                if weights.iter().any(|&w| w < 0.0) {
                    continue;
                }
                let near = weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2];
                let cell = row * self.columns + column;
                own[cell] = true;
                if near > self.cells[cell].0 {
                    self.cells[cell] = (near, Some(id));
                }
            }
        }
    }

    /// Adds `map` and `key` to the reply, and to each object how much of it shows.
    fn tell(&self, world: &World, own: &[(Id, usize)], now: &mut Seen, data: &mut Value) {
        let mut shown: BTreeMap<Id, usize> = BTreeMap::new();
        for id in self.cells.iter().filter_map(|cell| cell.1) {
            *shown.entry(id).or_default() += 1;
        }
        // The largest get the first letters.
        let mut order: Vec<(Id, usize)> = shown.iter().map(|(&id, &n)| (id, n)).collect();
        order.sort_by_key(|&(id, n)| (std::cmp::Reverse(n), id));
        let mut letters: BTreeMap<Id, char> = BTreeMap::new();
        let mut key = Map::new();
        for (i, &(id, _)) in order.iter().enumerate() {
            let letter = LETTERS.get(i).map_or('#', |&l| l as char);
            letters.insert(id, letter);
            if letter != '#' {
                let name = world.get::<Name>(id).map(|n| n.0);
                key.insert(letter.into(), json!({"id": id, "name": name}));
            }
        }
        let map: Vec<String> = self
            .cells
            .chunks(self.columns)
            .map(|row| {
                row.iter()
                    .map(|c| c.1.map_or('.', |id| letters[&id]))
                    .collect()
            })
            .collect();
        let percent = |part: usize, whole: usize| (part * 1000 / whole.max(1)) as f64 / 10.0;
        for &(id, cells) in own {
            let Some(entry) = now.get_mut(&id) else {
                continue;
            };
            let seen = shown.get(&id).copied().unwrap_or(0);
            // Of the frame, and of itself: 0 of itself is wholly hidden.
            entry["covers"] = json!(percent(seen, self.cells.len()));
            entry["shows"] = json!(percent(seen, cells));
        }
        data["map"] = json!(map);
        data["key"] = Value::Object(key);
    }
}

/// World triangles of one object, as posed now.
pub(crate) fn triangles(world: &World, id: Id) -> Option<Vec<[Vec3; 3]>> {
    if let Some(terrain) = world.get::<Terrain>(id) {
        let at = Vec3::from(world.get::<Pos>(id)?.0);
        // The edges of the boxes around its blocks, which are all that `bounds` reads.
        let blocks = terrain.blocks();
        let edges = blocks.iter().flat_map(|sides| {
            let corner = |i: usize| at + Vec3::from([0, 1, 2].map(|k| sides[i >> k & 1][k]));
            (0..24)
                .map(|i| (i / 3, 1 << (i % 3)))
                .filter(|(from, axis)| from & axis == 0)
                .map(|(from, axis)| [corner(from), corner(from | axis), corner(from)])
                .collect::<Vec<_>>()
        });
        return Some(edges.collect());
    }
    let corners: Vec<Vec3> = if let Some(model) = world.get::<Model>(id) {
        let place = world.place(id, &model);
        world
            .asset(&model)?
            .pose_held(&model, &crate::ragdoll::of(world, id, &model))
            .iter()
            .flatten()
            .map(|v| place.transform_point3(v.position))
            .collect()
    } else {
        let at = Vec3::from(world.get::<Pos>(id)?.0);
        let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
        let meshes = crate::render::meshes();
        crate::render::pieces(world.get::<Shape>(id)?)
            .flat_map(|(mesh, piece)| {
                meshes[mesh]
                    .chunks(crate::render::VERTEX_FLOATS)
                    .map(move |v| at + turn * piece.transform_point3(Vec3::from_slice(v)))
            })
            .collect()
    };
    Some(corners.as_chunks::<3>().0.to_vec())
}

#[cfg(not(feature = "ui"))]
fn texts(_: &World, _: (u32, u32)) -> (Vec<Value>, Vec<Value>) {
    Default::default()
}

#[cfg(feature = "ui")]
/// The lines on screen with their rectangles, and what is wrong with them.
fn texts(world: &World, frame: (u32, u32)) -> (Vec<Value>, Vec<Value>) {
    let lines: Vec<Text> = world.each().into_iter().map(|(_, text)| text).collect();
    let placed = crate::text::place(&lines, &world.fonts, frame);
    let mut warnings = vec![];
    for (i, (line, at)) in lines.iter().zip(&placed).enumerate() {
        if at.shrunk {
            warnings.push(json!({"code": "text_shrunk", "text": line.text}));
        }
        if let Some(c) = at.missing {
            warnings.push(json!({"code": "text_not_drawable", "text": line.text, "character": c}));
        }
        let [ax, ay, aw, ah] = at.rect;
        for (other, b) in lines.iter().zip(&placed).skip(i + 1) {
            let [bx, by, bw, bh] = b.rect;
            if aw > 0 && bw > 0 && ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah {
                warnings.push(json!({"code": "text_overlap", "texts": [line.text, other.text]}));
            }
        }
    }
    let shown = lines
        .iter()
        .zip(&placed)
        .filter(|(line, _)| !line.text.is_empty())
        .map(|(line, at)| json!({"text": line.text, "rect": at.rect}))
        .collect();
    (shown, warnings)
}

/// What loaded files may take before `describe` says so: a game of 8 GB computers
/// has little more than this for them.
// shortcut: one limit for every game; a field of the world when one needs another.
const MOST_BYTES: usize = 1 << 30;

fn crowded(bytes: &std::collections::BTreeMap<&str, usize>) -> Option<Value> {
    let total: usize = bytes.values().sum();
    (total > MOST_BYTES).then(|| {
        json!({"code": "memory_high", "bytes": bytes, "limit": MOST_BYTES,
            "fix": "load files with `model_file` and `sound_file` and `unload` what is not in use; smaller textures"})
    })
}

/// What is on and changes nothing in the image, because of something else.
pub(crate) fn idle(world: &World) -> Vec<Value> {
    let sky = world.sky;
    let mut told = vec![];
    if effects_off(world) {
        told.push(json!({"code": "effects_off"}));
    }
    let mut tell = |what: &str, needs: &str, ids: Vec<Id>| {
        let mut one = json!({"code": "no_effect", "what": what, "needs": needs});
        if !ids.is_empty() {
            one["total"] = json!(ids.len());
            one["ids"] = json!(&ids[..ids.len().min(5)]);
        }
        told.push(one);
    };
    let real = "`sky.exposure` above 0";
    let finished = |has: fn(&Material) -> bool| -> Vec<Id> {
        let all = world.each::<Material>().into_iter();
        all.filter(|(_, m)| has(m)).map(|(id, _)| id).collect()
    };
    if sky.exposure <= 0.0 {
        if sky.auto_exposure > 0.0 {
            tell("sky.auto_exposure", real, vec![]);
        }
        // The two values that a sky begins with were not asked for.
        if ![[0.0; 3], crate::Sky::day().ground].contains(&sky.ground) {
            tell("sky.ground", real, vec![]);
        }
        let metals = finished(|m| m.metal.is_some_and(|v| v > 0.0));
        if !metals.is_empty() {
            tell("Material.metal", real, metals);
        }
        let probes: Vec<Id> = world.each::<Probes>().iter().map(|p| p.0).collect();
        if !probes.is_empty() {
            tell("Probes", real, probes);
        }
    }
    if sky.soft > 0.0 && world.shadows <= 0.0 && !world.each::<Light>().iter().any(|l| l.1.shadow) {
        tell(
            "sky.soft",
            "`shadows` above 0 or a `Light` with `shadow`",
            vec![],
        );
    }
    let mut spots: Vec<Id> = world.each::<Spot>().iter().map(|s| s.0).collect();
    spots.retain(|&id| !world.has::<Light>(id));
    if !spots.is_empty() {
        tell("Spot", "a `Light` in the same object", spots);
    }
    let mut cubes = world.each::<Particles>();
    cubes.retain(|(_, p)| p.image.is_none() && (p.add || p.spin != 0.0));
    if !cubes.is_empty() {
        let ids = cubes.into_iter().map(|(id, _)| id).collect();
        tell("Particles: `spin`, `add`", "`Particles.image`", ids);
    }
    if !cfg!(feature = "effects") {
        let glass = finished(|m| m.refraction > 0.0);
        if !glass.is_empty() {
            tell("Material.refraction", "the `effects` feature", glass);
        }
    }
    let mut painted = finished(|m| matches!(m.pattern, Some(Pattern::Image { .. })));
    painted.retain(|&id| world.has::<Model>(id));
    if !painted.is_empty() {
        let needs = "a `Shape` or `Terrain`; the picture of a `Model` is in its file";
        tell("Pattern::Image", needs, painted);
    }
    told
}

/// Whether something is on that only the `effects` feature draws, without it.
fn effects_off(world: &World) -> bool {
    let sky = world.sky;
    let numbers = [
        sky.exposure,
        sky.auto_exposure,
        sky.bloom,
        sky.contact,
        sky.focus,
        sky.soft,
        sky.reflections,
        sky.bounce,
        sky.antialias,
        sky.saturation,
        sky.contrast,
        sky.warmth,
        sky.shafts,
        sky.motion_blur,
        sky.atmosphere,
    ];
    let asked = sky.smooth
        || sky.taa
        || sky.smaa
        || numbers.iter().any(|&v| v != 0.0)
        || !world.passes.is_empty()
        || world.panorama.is_some();
    asked && !cfg!(feature = "effects")
}

/// A lamp with its place and, for `narrowed` of `render.wgsl`, its cone.
pub(crate) type Lamp = (Id, [f32; 3], Light, [f32; 4]);

/// Lamps that shine, in creation order.
pub(crate) fn lamps(world: &World) -> Vec<Lamp> {
    let aim = |id| {
        let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
        let spot = world.get::<Spot>(id);
        // Without a cone, all of it everywhere.
        spot.map_or([0.0, 0.0, 0.0, -1.0], |spot| spot.aim(turn))
    };
    world
        .each::<Light>()
        .into_iter()
        .filter(|(_, light)| light.range > 0.0)
        .filter_map(|(id, light)| Some((id, world.get::<Pos>(id)?.0, light, aim(id))))
        .collect()
}

/// Pairs of solid things inside one another.
fn overlaps(_world: &World) -> Vec<Value> {
    #[cfg(feature = "physics")]
    return Physics::overlaps(_world)
        .into_iter()
        .map(|(a, b, depth)| {
            let depth = (f64::from(depth) * 100.0).round() / 100.0;
            json!({"code": "overlap", "ids": [a, b], "depth": depth})
        })
        .collect();
    #[cfg(not(feature = "physics"))]
    vec![]
}

fn walks(_world: &World, _id: Id) -> bool {
    #[cfg(feature = "physics")]
    return _world.get::<crate::Walker>(_id).is_some();
    #[cfg(not(feature = "physics"))]
    false
}

fn short(values: [f32; 3]) -> [f64; 3] {
    values.map(|v| (f64::from(v) * 100.0).round() / 100.0)
}

/// Answers `describe`. `seen` keeps what the next `changes` request compares.
pub(crate) fn describe(
    world: &World,
    request: &Value,
    frame: (u32, u32),
    seen: &mut Option<Seen>,
) -> Result<Value, String> {
    let offset = request["offset"].as_u64().unwrap_or(0) as usize;
    let limit = request["limit"].as_u64().unwrap_or(DEFAULT_PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(format!("`limit` must be 1..={MAX_PAGE}"));
    }
    let changes = request["changes"] == true;
    let camera = View::new(world, frame);
    let mut warnings = vec![];
    let mut now = Seen::new();
    let mut grid = (request["map"] == true).then(|| Grid::new(frame));
    let mut own = vec![];
    for &id in world.ids.keys() {
        let Some(shape) = triangles(world, id) else {
            continue;
        };
        let (placed, rect) = camera.place(camera.bounds(shape.iter().copied()));
        if let Some(grid) = &mut grid {
            let cells = match (world.get::<Terrain>(id), world.get::<Pos>(id)) {
                // `shape` has only the boxes around the ground.
                (Some(terrain), Some(Pos(at))) => {
                    let faces = terrain.faces().map(|t| t.map(|v| v + Vec3::from(at)));
                    grid.draw(&camera, id, faces)
                }
                _ => grid.draw(&camera, id, shape.iter().copied()),
            };
            own.push((id, cells));
        }
        let mut entry = Map::new();
        entry.insert("id".into(), json!(id));
        if let Some(Name(name)) = world.get(id) {
            entry.insert("name".into(), json!(name));
        }
        entry.insert("view".into(), json!(placed));
        // Only what has a collider hides.
        #[cfg(feature = "physics")]
        if matches!(placed, "inside" | "partial") && world.get::<Terrain>(id).is_none() {
            let points = camera.samples(&shape);
            let blocked: Vec<Id> = points
                .iter()
                .filter_map(|&at| world.ray(camera.seen_from(at), at.into(), Some(id)))
                .map(|hit| hit.id)
                .collect();
            if let Some(&by) = blocked.first() {
                let all = blocked.len() == points.len();
                let key = if all { "hidden_by" } else { "partly_hidden_by" };
                entry.insert(key.into(), json!(by));
            }
        }
        if let Some(rect) = rect {
            entry.insert("rect".into(), json!(rect));
        }
        if let Some([low, high]) = world.terrain_bounds(id) {
            // Lowest and highest ground, in the world.
            entry.insert("terrain".into(), json!([low[1], high[1]]));
        } else if let Some(model) = world.get::<Model>(id) {
            entry.insert("clip".into(), json!(model.clip));
            if !model.layers.is_empty() {
                let layers = model.layers.iter();
                let layers = layers.map(|l| json!({"bone": l.bone, "clip": l.clip}));
                entry.insert("layers".into(), layers.collect());
            }
            if let Some(Color(rgb)) = world.get(id) {
                let rgb = rgb.map(|v| (v * 255.0).round() as u8);
                entry.insert("color".into(), json!(rgb));
            }
        } else if let Some(Color(rgb)) = world.get(id) {
            entry.insert(
                "color".into(),
                json!(rgb.map(|v| (v * 255.0).round() as u8)),
            );
        } else if placed != "empty" {
            warnings.push(json!({"code": "no_color", "id": id}));
        }
        if walks(world, id) && matches!(placed, "outside" | "behind") {
            // First, so a long list never hides it.
            warnings.insert(0, json!({"code": "walker_off_camera", "id": id}));
        }
        now.insert(id, Value::Object(entry));
    }
    let mut pictured = json!({});
    if let Some(grid) = &grid {
        grid.tell(world, &own, &mut now, &mut pictured);
    }
    let previous = seen.take();
    let mut entries: Vec<(&Id, &Value)> = now.iter().collect();
    let mut removed: Vec<&Id> = vec![];
    if changes && let Some(previous) = &previous {
        entries.retain(|(id, entry)| previous.get(id) != Some(entry));
        removed.extend(previous.keys().filter(|id| !now.contains_key(id)));
    }
    if request["visible"] == true {
        entries.retain(|(_, entry)| entry["view"] == "inside" || entry["view"] == "partial");
    }
    #[cfg(feature = "physics")]
    for id in world.parts.physics.lost() {
        warnings.insert(0, json!({"code": "left_world", "id": id}));
    }
    let (texts, text_warnings) = texts(world, frame);
    // Once per file, by its place in the models of `query`.
    let ignored = world.parts.models.iter().enumerate();
    let ignored = ignored
        .filter_map(|(i, asset)| Some((i, asset.as_ref()?)))
        .filter(|(_, asset)| !asset.ignored.is_empty())
        .map(|(i, a)| json!({"code": "model_ignored", "model": i, "ignored": a.ignored}));
    let mut told = idle(world);
    for (i, pass) in world.passes.iter().enumerate() {
        if let Err(error) = crate::effect::check(&pass.code) {
            told.push(json!({"code": "bad_effect", "pass": i, "error": error}));
        }
    }
    for (i, one) in world.surfaces.iter().enumerate() {
        if let Some(error) = &one.error {
            told.push(json!({"code": "bad_surface", "surface": i, "error": error}));
        }
    }
    for check in &world.parts.checks {
        check(world, &mut told);
    }
    told.extend(crowded(&world.bytes()));
    let overlaps = overlaps(world);
    // These go ahead of the objects that only lack a color.
    let at = warnings
        .iter()
        .take_while(|w| w["code"] == "walker_off_camera" || w["code"] == "left_world")
        .count();
    warnings.splice(
        at..at,
        told.into_iter()
            .chain(overlaps)
            .chain(text_warnings)
            .chain(ignored),
    );
    let total_warnings = warnings.len();
    warnings.truncate(MAX_WARNINGS);
    let total = entries.len();
    let page: Vec<_> = entries
        .iter()
        .skip(offset)
        .take(limit as usize)
        .map(|(_, entry)| entry)
        .collect();
    let next = offset + page.len();
    #[cfg(feature = "sound")]
    let (sounds, total_sounds) = world.sounds();
    let mut data = json!({
        "tick": world.tick,
        "frame": [frame.0, frame.1],
        "total": total,
        "objects": page,
        "texts": texts,
        "warnings": warnings,
    });
    // The camera, the sky, the reach of the shadows and the passes, as `set` takes them.
    if let (Some(data), Value::Object(mut now)) =
        (data.as_object_mut(), crate::live::settings(world))
    {
        data.append(&mut now);
    }
    for key in ["map", "key"] {
        if let Some(value) = pictured.get_mut(key) {
            data[key] = value.take();
        }
    }
    let scene = crate::render::Scene::new(world, frame, &mut Default::default());
    data["drawn"] = json!(scene.drawn);
    data["culled"] = json!(scene.culled);
    data["model_triangles"] = json!(scene.model_triangles);
    if let Some(blocks) = scene.terrain_blocks() {
        data["terrain_blocks"] = blocks;
    }
    // How many in each cascade of the sun's shadows, the nearest first.
    // The fourth map only exists with `Sky::fine_shadows`.
    let maps = if world.sky.fine_shadows { 4 } else { 3 };
    data["shadow_casters"] = json!(scene.shadows[..maps]);
    let lamps = lamps(world);
    let lights: Vec<Value> = lamps
        .iter()
        .take(MAX_LIGHTS)
        .map(|(id, at, light, [x, y, z, _])| {
            let mut one = json!({"id": id, "at": short(*at), "color": short(light.color), "range": light.range});
            // Asked for: false says that this one is past the limit.
            if light.shadow {
                one["shadow"] = json!(scene.lanterns.iter().any(|l| l.id == *id));
            }
            if let Some(spot) = world.get::<Spot>(*id) {
                one["cone"] = json!(spot.cone);
                one["way"] = json!(short(Vec3::new(*x, *y, *z).normalize_or_zero().to_array()));
            }
            one
        })
        .collect();
    data["lights"] = json!(lights);
    if lamps.len() > MAX_LIGHTS {
        data["lights_total"] = json!(lamps.len());
    }
    #[cfg(feature = "sound")]
    {
        if total_sounds > sounds.len() {
            data["sounds_total"] = json!(total_sounds);
        }
        data["sounds"] = json!(sounds);
    }
    #[cfg(feature = "ui")]
    {
        data["ui"] = json!(world.parts.ui.describe(frame.1));
    }
    if next < total {
        data["next_offset"] = json!(next);
    }
    if total_warnings > MAX_WARNINGS {
        data["warnings_total"] = json!(total_warnings);
    }
    if changes {
        data["changes"] = json!(previous.is_some());
        data["removed"] = json!(removed);
    }
    *seen = Some(now);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Camera, Collider, Game, Sensor, Solid, Walker};

    const FRAME: (u32, u32) = (768, 512);

    /// A camera on +Z looking at a colored cube that walks.
    fn scene(at: [f32; 3]) -> World {
        let mut w = World::default();
        crate::lit(&mut w);
        w.camera.eye = [0.0, 0.0, 10.0];
        let cube = (Pos(at), Shape::Box([2.0; 3]), Color([1.0; 3]));
        w.spawn((
            cube.0,
            cube.1,
            Collider::from(cube.1),
            cube.2,
            Walker {
                step: 0.3,
                slope: 45.0,
                ..Walker::new(80.0)
            },
        ));
        w
    }

    fn run(w: &World, seen: &mut Option<Seen>, request: Value) -> Value {
        describe(w, &request, FRAME, seen).unwrap()
    }

    fn codes(data: &Value) -> Vec<&str> {
        let warnings = data["warnings"].as_array().unwrap();
        warnings
            .iter()
            .map(|w| w["code"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn loaded_files_over_the_limit_are_said() {
        let bytes = |n| std::collections::BTreeMap::from([("models", n)]);
        assert_eq!(super::crowded(&bytes(1000)), None);
        let told = super::crowded(&bytes(super::MOST_BYTES + 1)).unwrap();
        assert_eq!(told["code"], "memory_high");
    }

    #[test]
    fn a_straight_camera_keeps_sizes_and_picks_beside_the_eye() {
        let mut g = Game::new().setup(|w| {
            w.camera = Camera::orthographic(10.0);
            (w.camera.eye, w.camera.target) = ([0.0, 0.0, 10.0], [0.0; 3]);
        });
        let view = View::new(&g.world, (100, 100));
        // One meter up is a tenth of the frame, near or far.
        for z in [5.0, -500.0] {
            assert_eq!(
                view.screen(view.local(Vec3::new(0.0, 1.0, z))),
                [50.0, 40.0]
            );
            assert_eq!(view.pixels(Vec3::new(0.0, 0.0, z), 1.0), 20.0);
            assert!(view.sees(Vec3::new(4.9, 0.0, z), 0.0));
            assert!(!view.sees(Vec3::new(5.1, 0.0, z), 0.0));
        }
        let (from, to) = view.ray([1.0, 0.5]);
        assert_eq!((from, to[0]), ([5.0, 0.0, 10.0], 5.0));
        assert_eq!(view.seen_from(Vec3::new(2.0, 3.0, -4.0)), [2.0, 3.0, 10.0]);
        g.world.camera.span = -1.0;
        let warnings = g.handle(&json!({"op": "describe"}))["warnings"].to_string();
        assert!(warnings.contains("bad_camera"), "{warnings}");
    }

    #[cfg(not(feature = "effects"))]
    #[test]
    fn an_effect_without_its_feature_is_told() {
        let mut g = crate::Game::new().setup(|w| w.sky.bloom = 1.0);
        let told = g.handle(&json!({"op": "describe"}))["warnings"].to_string();
        assert!(told.contains("effects_off"), "{told}");
    }

    #[test]
    fn what_is_on_and_changes_nothing_is_told_with_what_it_needs() {
        let mut g = Game::new().setup(|w| {
            crate::lit(w);
            w.sky.auto_exposure = 1.0;
            (w.sky.soft, w.shadows) = (1.0, 0.0);
            for metal in [Some(1.0), Some(0.0), None] {
                w.spawn((
                    Pos::default(),
                    Shape::Sphere(1.0),
                    Material {
                        metal,
                        ..Default::default()
                    },
                ));
            }
        });
        let told = |g: &mut Game| -> Vec<Value> {
            let reply = g.handle(&json!({"op": "describe"}));
            let all = reply["warnings"].as_array().unwrap().iter();
            all.filter(|w| w["code"] == "no_effect").cloned().collect()
        };
        let all = told(&mut g);
        let what: Vec<&Value> = all.iter().map(|w| &w["what"]).collect();
        assert_eq!(what, ["sky.auto_exposure", "Material.metal", "sky.soft"]);
        assert_eq!(all[1]["total"], 1);
        assert_eq!(all[1]["needs"], "`sky.exposure` above 0");
        // `set` answers with them too, and none is left once they are given.
        let set = |g: &mut Game, field: &str| {
            g.handle(&json!({"op": "set", "field": field, "value": 1.0}))["warnings"].to_string()
        };
        assert!(!set(&mut g, "sky.exposure").contains("Material.metal"));
        assert!(!set(&mut g, "shadows").contains("no_effect"));
        assert!(told(&mut g).is_empty());
    }

    #[test]
    fn a_broken_effect_of_the_code_is_told() {
        let mut g =
            Game::new().setup(|w| w.passes = vec![crate::ScreenPass::new("fn effect() {}")]);
        let told = g.handle(&json!({"op": "describe"}))["warnings"].to_string();
        assert!(told.contains("bad_effect"), "{told}");
    }

    #[test]
    fn a_clean_scene_has_a_centred_rectangle_and_no_warnings() {
        let data = run(&scene([0.0; 3]), &mut None, json!({}));
        assert_eq!(codes(&data), [""; 0]);
        let cube = &data["objects"][0];
        assert_eq!(cube["view"], "inside");
        assert_eq!(cube["color"], json!([255, 255, 255]));
        let [x, y, w, h]: [i64; 4] = serde_json::from_value(cube["rect"].clone()).unwrap();
        assert!((x + w / 2 - 384).abs() <= 1 && (y + h / 2 - 256).abs() <= 1);
        assert_eq!(w, h);
    }

    #[test]
    fn every_warning_names_its_cause() {
        let mut plain = World::default();
        crate::lit(&mut plain);
        plain.spawn((Pos::default(), Shape::Sphere(1.0)));
        assert_eq!(codes(&run(&plain, &mut None, json!({}))), ["no_color"]);
        for (at, view, code) in [
            ([50.0, 0.0, 0.0], "outside", "walker_off_camera"),
            ([0.0, 0.0, 20.0], "behind", "walker_off_camera"),
        ] {
            let data = run(&scene(at), &mut None, json!({}));
            assert_eq!(data["objects"][0]["view"], view);
            assert_eq!(codes(&data), [code]);
        }
        for (lines, code) in [
            (["first", "second"], "text_overlap"),
            (["", &"W".repeat(99)], "text_shrunk"),
            (["", "\u{4e2d}"], "text_not_drawable"),
        ] {
            let mut w = scene([0.0; 3]);
            for line in lines {
                w.spawn((Text::new(line, [0.5, 0.5]),));
            }
            let data = run(&w, &mut None, json!({}));
            assert_eq!(codes(&data), [code]);
            // An empty line is not listed.
            let texts = data["texts"].as_array().unwrap();
            assert_eq!(texts.len(), lines.iter().filter(|l| !l.is_empty()).count());
            assert_eq!(texts.last().unwrap()["text"], lines[1]);
        }
        // Half in frame is still on camera.
        let data = run(&scene([6.0, 0.0, 0.0]), &mut None, json!({}));
        assert_eq!(data["objects"][0]["view"], "partial");
        assert_eq!(codes(&data), [""; 0]);
    }

    #[test]
    fn a_model_tells_once_what_the_engine_ignores() {
        type Edit = fn(&mut Value);
        let load = |w: &mut World, edit: Edit| {
            let wrap = gltf::texture::WrappingMode::Repeat;
            w.load_model(&crate::model::sheet_with(wrap, false, [1.0; 3], edit))
        };
        let told = |edit: Edit| {
            let mut w = World::default();
            crate::lit(&mut w);
            let model = load(&mut w, |_| {});
            w.spawn((Pos::default(), model));
            let model = load(&mut w, edit);
            w.spawn((Pos::default(), model.clone()));
            w.spawn((Pos::default(), model));
            run(&w, &mut None, json!({}))["warnings"].clone()
        };
        // These say that there is nothing to miss.
        let plain = told(|t| {
            t["materials"][0]["alphaMode"] = json!("BLEND");
            t["materials"][0]["emissiveFactor"] = json!([0, 1, 0]);
            t["materials"][0]["emissiveTexture"] = json!({"index": 0});
            t["materials"][0]["pbrMetallicRoughness"]["metallicFactor"] = json!(0);
            t["materials"][0]["pbrMetallicRoughness"]["roughnessFactor"] = json!(1);
            t["samplers"][0]["magFilter"] = json!(9729);
        });
        assert_eq!(plain, json!([]));
        let cases: [(Edit, &[&str]); 5] = [
            (
                |t| {
                    t["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_1"] = json!(1);
                    t["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"] =
                        json!(1);
                },
                &["second_uv"],
            ),
            (
                |t| t["meshes"][0]["primitives"][0]["targets"] = json!([{"POSITION": 0}]),
                &["morph_targets"],
            ),
            (
                |t| t["meshes"][0]["primitives"][0]["attributes"]["JOINTS_1"] = json!(0),
                &["more_than_4_joints"],
            ),
            (
                |t| {
                    let camera =
                        json!({"type": "perspective", "perspective": {"yfov": 1, "znear": 1}});
                    t["cameras"] = json!([camera]);
                },
                &["cameras"],
            ),
            (
                |t| t["extensionsUsed"] = json!(["KHR_materials_unlit"]),
                &["KHR_materials_unlit"],
            ),
        ];
        for (edit, names) in cases {
            let warning = json!({"code": "model_ignored", "model": 1, "ignored": names});
            assert_eq!(told(edit), json!([warning]));
        }
    }

    #[test]
    fn objects_inside_each_other_are_told_and_touching_ones_are_not() {
        const CUBE: Shape = Shape::Box([1.0; 3]);
        const PERSON: Shape = Shape::Capsule {
            radius: 0.4,
            height: 1.8,
        };
        let white = Color([1.0; 3]);
        // The floor's top is at 0. No step runs: this is how the game starts.
        let start = |other: &dyn Fn(&mut World)| {
            let mut w = World::default();
            crate::lit(&mut w);
            w.camera.eye = [0.0, 4.0, 12.0];
            w.spawn((
                Pos([0.0, -0.5, 0.0]),
                Shape::Box([9.0, 1.0, 9.0]),
                Collider::from(Shape::Box([9.0, 1.0, 9.0])),
                white,
                Solid,
            ));
            other(&mut w);
            run(&w, &mut None, json!({}))["warnings"].clone()
        };
        let body = Body {
            friction: 0.5,
            ..Body::new(10.0)
        };
        let quiet: [&dyn Fn(&mut World); 6] = [
            // At rest, side by side and stacked.
            &|w| {
                for at in [[0.0, 0.5, 0.0], [1.0, 0.5, 0.0], [0.0, 1.5, 0.0]] {
                    w.spawn((Pos(at), CUBE, Collider::from(CUBE), white, body));
                }
            },
            &|w| {
                w.spawn((
                    Pos([0.0, 0.9, 0.0]),
                    PERSON,
                    Collider::from(PERSON),
                    white,
                    Walker {
                        step: 0.3,
                        slope: 45.0,
                        ..Walker::new(80.0)
                    },
                ));
                w.spawn((
                    Pos([0.8, 0.9, 0.0]),
                    PERSON,
                    Collider::from(PERSON),
                    white,
                    Walker {
                        step: 0.3,
                        slope: 45.0,
                        ..Walker::new(80.0)
                    },
                ));
            },
            &|w| {
                w.spawn((
                    Pos([0.0, 0.5, 0.0]),
                    Shape::Sphere(0.5),
                    Collider::from(Shape::Sphere(0.5)),
                    white,
                    body,
                ));
            },
            // Walls may cross the floor, and anything may be in a sensor.
            &|w| {
                w.spawn((Pos::default(), CUBE, Collider::from(CUBE), white, Solid));
            },
            &|w| {
                w.spawn((
                    Pos([0.0, 0.5, 0.0]),
                    CUBE,
                    Collider::from(CUBE),
                    white,
                    body,
                ));
                w.spawn((
                    Pos([0.0, 0.5, 0.0]),
                    CUBE,
                    Collider::from(CUBE),
                    white,
                    Sensor,
                ));
            },
            // So may what does not collide.
            &|w| {
                let mate = crate::Groups { group: 2, mask: !2 };
                w.spawn((
                    Pos([0.0, 0.5, 0.0]),
                    CUBE,
                    Collider::from(CUBE),
                    white,
                    body,
                    mate,
                ));
                w.spawn((
                    Pos([0.0, 0.5, 0.0]),
                    CUBE,
                    Collider::from(CUBE),
                    white,
                    body,
                    mate,
                ));
            },
        ];
        for (i, other) in quiet.into_iter().enumerate() {
            assert_eq!(start(other), json!([]), "{i}");
        }
        let told =
            |ids: [u64; 2], depth: f64| json!([{"code": "overlap", "ids": ids, "depth": depth}]);
        for (shape, y, depth) in [
            (CUBE, 0.3, 0.2),
            (Shape::Sphere(0.5), 0.0, 0.5),
            (PERSON, 0.0, 0.9),
        ] {
            let sunk = start(&|w| {
                w.spawn((
                    Pos([0.0, y, 0.0]),
                    shape,
                    Collider::from(shape),
                    white,
                    body,
                ));
            });
            assert_eq!(sunk, told([1, 2], depth));
        }
        // Two at the very same place.
        let twice = start(&|w| {
            w.spawn((
                Pos([0.0, 0.5, 0.0]),
                CUBE,
                Collider::from(CUBE),
                white,
                body,
            ));
            w.spawn((
                Pos([0.0, 0.5, 0.0]),
                CUBE,
                Collider::from(CUBE),
                white,
                body,
            ));
        });
        assert_eq!(twice, told([2, 3], 1.0));
    }

    #[test]
    fn an_object_that_stays_inside_another_is_still_told() {
        let mut g = Game::new()
            .setup(crate::lit)
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                w.spawn((
                    Pos::default(),
                    Shape::Box([9.0; 3]),
                    Collider::from(Shape::Box([9.0; 3])),
                    Color([1.0; 3]),
                    Solid,
                ));
                let body = Body {
                    friction: 0.5,
                    ..Body::new(10.0)
                };
                w.spawn((
                    Pos::default(),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Color([1.0; 3]),
                    body,
                ));
            });
        g.handle(&json!({"op": "step", "n": 5}));
        let seen = g.handle(&json!({"op": "describe"}));
        assert_eq!(codes(&seen), ["overlap"]);
    }

    #[test]
    fn play_on_uneven_ground_gives_no_overlap() {
        let white = Color([1.0; 3]);
        let mut g = Game::new()
            .setup(crate::lit)
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let land = Terrain {
                    size: 40.0,
                    cells: 40,
                    ..Terrain::default()
                };
                w.spawn((Pos::default(), land));
                for i in 0..4 {
                    let x = i as f32 * 1.5;
                    let y = w.ground(x, 0.0).unwrap_or_default() + 1.5 + 4.0 * i as f32;
                    let body = Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    };
                    w.spawn((
                        Pos([x, y, 0.0]),
                        Shape::Box([1.0; 3]),
                        Collider::from(Shape::Box([1.0; 3])),
                        white,
                        body,
                    ));
                    let person = Shape::Capsule {
                        radius: 0.4,
                        height: 1.8,
                    };
                    // Two rows that meet, pushing the boxes between them.
                    for side in [-1.0f32, 1.0] {
                        let z = side * 4.0;
                        let y = w.ground(x, z).unwrap_or_default() + 1.5;
                        let walker = Walker {
                            velocity: [0.0, 0.0, -side * 3.0],
                            grounded: false,
                            step: 0.3,
                            slope: 45.0,
                            mass: 80.0,
                        };
                        w.spawn((
                            Pos([x, y, z]),
                            person,
                            Collider::from(person),
                            white,
                            walker,
                        ));
                    }
                }
            });
        for tick in 0..240 {
            let seen = g.handle(&json!({"op": "describe"}));
            assert!(
                !codes(&seen).contains(&"overlap"),
                "{tick}: {}",
                seen["warnings"]
            );
            g.handle(&json!({"op": "step", "n": 1}));
        }
    }

    #[test]
    fn lights_and_culling_are_told() {
        let mut w = scene([0.0; 3]);
        w.spawn((Pos([90.0, 0.0, 0.0]), Shape::Sphere(1.0), Color([1.0; 3])));
        let light = Light {
            color: [1.0, 0.5, 0.0],
            range: 4.0,
            shadow: false,
        };
        let lamp = w.spawn((Pos([0.0, 2.5, 0.0]), light));
        w.sky.ambient = [0.1; 3];
        let data = run(&w, &mut None, json!({}));
        assert_eq!((&data["drawn"], &data["culled"]), (&json!(1), &json!(1)));
        assert_eq!(data["sky"]["ambient"], json!([0.1, 0.1, 0.1]));
        let told =
            json!([{"id": lamp, "at": [0.0, 2.5, 0.0], "color": [1.0, 0.5, 0.0], "range": 4.0}]);
        assert_eq!(data["lights"], told);
        // Turned a quarter around X, down is toward -Z.
        w.set(lamp, Spot::default());
        w.set(lamp, Rotation([90.0, 0.0, 0.0]));
        let one = run(&w, &mut None, json!({}))["lights"][0].clone();
        assert_eq!((&one["cone"], &one["way"][2]), (&json!(40.0), &json!(-1.0)));
        w.remove::<Spot>(lamp);
        for _ in 0..MAX_LIGHTS {
            w.spawn((Pos::default(), light));
        }
        let data = run(&w, &mut None, json!({}));
        assert_eq!(data["lights"].as_array().unwrap().len(), MAX_LIGHTS);
        assert_eq!(data["lights_total"], MAX_LIGHTS + 1);
    }

    #[test]
    fn a_vertical_camera_sees_and_points_at_objects() {
        for (eye, side) in [(10.0, -1), (-10.0, 1)] {
            let mut g = crate::Game::new()
                .setup(crate::lit)
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(|w| {
                    w.camera.eye = [0.0, eye, 0.0];
                    w.spawn((
                        Pos([1.0, 0.0, 2.0]),
                        Shape::Box([1.0; 3]),
                        Collider::from(Shape::Box([1.0; 3])),
                        Color([1.0; 3]),
                        Solid,
                    ));
                });
            g.handle(&json!({"op": "step", "n": 1}));
            let data = g.handle(&json!({"op": "describe"}));
            let cube = &data["objects"][0];
            assert_eq!(
                (&cube["view"], &data["drawn"]),
                (&json!("inside"), &json!(1))
            );
            let [x, y, w, h]: [i32; 4] = serde_json::from_value(cube["rect"].clone()).unwrap();
            assert!(w > 20 && h > 20, "{cube}");
            let middle = [x + w / 2, y + h / 2];
            // +Z is at the top; +X is on the left from above, on the right from below.
            assert!(middle[1] < 270 && (middle[0] - 480) * side > 0, "{cube}");
            let at = [middle[0] as f32 / 960.0, middle[1] as f32 / 540.0];
            let (from, to) = g.world.camera_ray(at);
            assert_eq!(g.world.ray(from, to, None).map(|hit| hit.id), Some(Id(1)));
        }
    }

    #[test]
    fn a_camera_with_nowhere_to_look_looks_along_minus_z() {
        let mut w = scene([0.0; 3]);
        w.camera.target = w.camera.eye;
        let data = run(&w, &mut None, json!({}));
        assert_eq!(data["objects"][0]["view"], "inside");
        let (from, to) = w.camera_ray([0.5; 2]);
        assert!(from.iter().chain(&to).all(|v| v.is_finite()) && to[2] < from[2]);
    }

    #[test]
    fn the_map_shows_what_is_ahead_of_what() {
        let mut w = scene([0.0; 3]);
        // Behind the cube and wider than it, then one behind the camera.
        let wall = w.spawn((
            Pos([0.0, 0.0, -3.0]),
            Shape::Box([8.0, 2.0, 1.0]),
            Color([1.0; 3]),
        ));
        let back = w.spawn((Pos([0.0, 0.0, 30.0]), Shape::Sphere(1.0), Color([1.0; 3])));
        let data = run(&w, &mut None, json!({"map": true}));
        let rows: Vec<String> = serde_json::from_value(data["map"].clone()).unwrap();
        assert_eq!((rows.len(), rows[0].len()), (21, MAP_COLUMNS));
        assert_eq!(rows[0], ".".repeat(MAP_COLUMNS));
        // The wall is larger on screen, so it is A, and the cube stands in the middle of it.
        assert_eq!(data["key"]["A"]["id"], json!(wall));
        assert_eq!(data["key"]["B"]["id"], json!(1));
        assert_eq!(&rows[10][28..36], "BBBBBBBB");
        assert_eq!(&rows[10][20..24], "AAAA");
        let entry = |id: Id| {
            data["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["id"] == json!(id))
                .unwrap()
                .clone()
        };
        assert_eq!(entry(Id(1))["shows"], 100.0);
        let shows = entry(wall)["shows"].as_f64().unwrap();
        assert!(shows > 30.0 && shows < 90.0, "{shows}");
        assert_eq!(entry(back)["covers"], 0.0);
        let near = run(&w, &mut None, json!({"visible": true}));
        assert_eq!(near["total"], 2);
        assert!(near.get("map").is_none());
    }

    #[test]
    fn changes_and_pages_keep_replies_short() {
        let mut w = scene([0.0; 3]);
        let other = w.spawn((Pos::default(), Shape::Sphere(1.0), Color([1.0; 3])));
        let mut seen = None;
        let changes = json!({"changes": true});
        let first = run(&w, &mut seen, changes.clone());
        assert_eq!(first["changes"], false, "nothing to compare with yet");
        assert_eq!(first["total"], 2);
        assert_eq!(run(&w, &mut seen, changes.clone())["total"], 0);
        w.set(other, Pos([1.0, 0.0, 0.0]));
        let moved = run(&w, &mut seen, changes.clone());
        assert_eq!(moved["total"], 1);
        assert_eq!(moved["objects"][0]["id"], json!(other));
        let page = run(&w, &mut None, json!({"limit": 1}));
        assert_eq!(
            (&page["total"], &page["next_offset"]),
            (&json!(2), &json!(1))
        );
        assert!(describe(&w, &json!({"limit": 0}), FRAME, &mut None).is_err());
        w.despawn(other);
        assert_eq!(run(&w, &mut seen, changes)["removed"], json!([other]));
    }
}
