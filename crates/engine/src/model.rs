//! Binary glTF models: loaded from bytes compiled into the game, posed on the CPU.

use crate::lod;
use crate::ragdoll::Held;
use crate::textures::encode;
use glam::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// What happens at the end of a clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Playback {
    Once,
    #[default]
    Loop,
    PingPong,
}

impl Playback {
    pub(crate) fn time(self, elapsed: f64, duration: f32) -> f32 {
        let duration = f64::from(duration);
        if duration == 0. {
            return 0.;
        }
        match self {
            Self::Once => elapsed.clamp(0., duration) as f32,
            Self::Loop => elapsed.rem_euclid(duration) as f32,
            Self::PingPong => {
                (duration - (elapsed.rem_euclid(2. * duration) - duration).abs()) as f32
            }
        }
    }
}

/// Draws a loaded model instead of the object's `Shape`. Get one from
/// `World::load_model`; `play` picks a clip, and the engine advances `time`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub asset: usize,
    pub clip: Option<String>,
    /// Seconds since the clip started, at `speed`.
    pub time: f64,
    pub speed: f32,
    pub playback: Playback,
    pub scale: f32,
    /// Times `scale` on each of its own axes, such as `[1.0, 2.0, 1.0]` to be
    /// twice as tall. `Collider::mesh` and `hull` take it too.
    #[serde(default = "whole")]
    pub stretch: [f32; 3],
    /// From `Pos` to the model's origin, usually its feet.
    pub offset: [f32; 3],
    /// The clip that is giving way to the current one.
    pub fade: Option<Fade>,
    /// Clips that play over it on a part of the body, the last one on top.
    /// The engine advances them; `over` and `lift` add and take them away.
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// Bones that the game turns or moves on top of the clips; see `bend`.
    #[serde(default)]
    pub bends: Vec<Bend>,
}

/// A bone moved by code, on top of what the clips say: a head that looks at
/// something, a foot on a slope, a hatch that opens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    /// By its name in the file; one without a name is its number: "0".
    pub bone: String,
    /// Added turn in degrees, as a `Rotation`, on the bone's own axes.
    pub turn: [f32; 3],
    /// Added way from its parent bone, in the units of the file.
    pub shift: [f32; 3],
    /// Times its size.
    pub scale: f32,
}

impl Bend {
    /// Changes nothing. Set what differs: `Bend { turn: [0.0, 30.0, 0.0], ..Bend::new("head") }`.
    pub fn new(bone: &str) -> Self {
        Self {
            bone: bone.to_owned(),
            turn: [0.0; 3],
            shift: [0.0; 3],
            scale: 1.0,
        }
    }
}

/// A clip that moves one bone and those under it, while the clip of the `Model` has
/// the others: shooting from the spine up while the legs walk. What the clip has no
/// keys for stays as it was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// By its name in the file; one without a name is its number: "0".
    pub bone: String,
    pub clip: String,
    /// `Once` goes away by itself at the end.
    pub playback: Playback,
    pub speed: f32,
    /// How long it takes to come in, and to go away.
    pub seconds: f32,
    /// Seconds since it started, at `speed`.
    pub time: f64,
    /// How much of it shows now, from 0 to 1.
    pub shown: f32,
    /// It is going away.
    pub leaving: bool,
    /// The most it shows, from 0 to 1: with a layer on the first bone, it mixes two
    /// clips by any measure, such as speed between a walk and a run.
    #[serde(default = "full")]
    pub weight: f32,
}

fn full() -> f32 {
    1.0
}

impl Layer {
    /// Plays a clip once. Change what differs:
    /// `Layer { playback: Playback::Loop, ..Layer::new("spine", "aim") }`.
    pub fn new(bone: &str, clip: &str) -> Self {
        Self {
            bone: bone.to_owned(),
            clip: clip.to_owned(),
            playback: Playback::Once,
            speed: 1.0,
            seconds: 0.15,
            time: 0.0,
            shown: 0.0,
            leaving: false,
            weight: 1.0,
        }
    }

    /// Goes on by `seconds` of game time, with a clip that is this long.
    fn advance(&mut self, seconds: f64, duration: f32) {
        self.time += f64::from(self.speed) * seconds;
        // It is gone when the clip ends; one shorter than that has half to come in.
        let duration = f64::from(duration);
        let left = f64::from(self.seconds * self.speed).min(duration / 2.0);
        self.leaving |= self.playback == Playback::Once && self.time >= duration - left;
        let step = match self.seconds > 0.0 {
            true => seconds as f32 / self.seconds,
            false => 1.0,
        };
        let way = if self.leaving { -step } else { step };
        self.shown = (self.shown + way).clamp(0.0, 1.0);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fade {
    pub clip: Option<String>,
    pub time: f64,
    pub playback: Playback,
    pub elapsed: f32,
    pub seconds: f32,
}

/// The `stretch` that changes nothing.
pub(crate) fn whole() -> [f32; 3] {
    [1.0; 3]
}

impl Model {
    /// How large it is on each axis.
    pub(crate) fn size(&self) -> Vec3 {
        Vec3::from(self.stretch) * self.scale
    }

    /// Whether it is turned inside out.
    pub(crate) fn mirrored(&self) -> bool {
        self.size().element_product() < 0.0
    }

    pub(crate) fn new(asset: usize) -> Self {
        Self {
            asset,
            clip: None,
            time: 0.0,
            speed: 1.0,
            playback: Playback::default(),
            scale: 1.0,
            stretch: whole(),
            offset: [0.0; 3],
            fade: None,
            layers: vec![],
            bends: vec![],
        }
    }

    /// Starts a clip from its beginning. A clip without a name is its number: "0".
    pub fn play(mut self, clip: &str) -> Self {
        self.clip = Some(clip.to_owned());
        self.time = 0.0;
        self.fade = None;
        self
    }

    /// Goes to a clip gradually. Does nothing when it is already the current one,
    /// so a game may call it on every step.
    // shortcut: a fade cut by another one jumps; keep more layers if it shows.
    pub fn fade_to(self, clip: &str, seconds: f32) -> Self {
        if self.clip.as_deref() == Some(clip) || seconds <= 0.0 {
            return if self.clip.as_deref() == Some(clip) {
                self
            } else {
                self.play(clip)
            };
        }
        let fade = Fade {
            clip: self.clip.clone(),
            time: self.time,
            playback: self.playback,
            elapsed: 0.0,
            seconds,
        };
        Self {
            fade: Some(fade),
            ..self.play(clip)
        }
    }

    /// Plays a clip on a part of the body, over the one of the whole. Does nothing
    /// when that bone already has it, so a game may call it on every step; another
    /// clip on the same bone takes its place gradually.
    pub fn over(mut self, layer: Layer) -> Self {
        let mut same = self.layers.iter().filter(|l| !l.leaving);
        if !same.any(|l| (&l.bone, &l.clip) == (&layer.bone, &layer.clip)) {
            self = self.lift(&layer.bone);
            self.layers.push(layer);
        }
        self
    }

    /// Turns, moves or sizes a bone on top of the clips, until asked otherwise; one
    /// for each bone, and `Bend::new(bone)` puts it back.
    pub fn bend(mut self, bend: Bend) -> Self {
        self.bends.retain(|old| old.bone != bend.bone);
        self.bends.push(bend);
        self
    }

    /// Takes away gradually what plays on this bone.
    pub fn lift(mut self, bone: &str) -> Self {
        for layer in self.layers.iter_mut().filter(|l| l.bone == bone) {
            layer.leaving = true;
        }
        self
    }

    /// Goes on by `seconds` of game time.
    pub(crate) fn advance(&mut self, seconds: f64) {
        let step = f64::from(self.speed) * seconds;
        self.time += step;
        if let Some(fade) = &mut self.fade {
            fade.time += step;
            fade.elapsed += seconds as f32;
            if fade.elapsed >= fade.seconds {
                self.fade = None;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    pub color: [f32; 4],
    joints: [u16; 4],
    weights: [f32; 4],
}

pub(crate) struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The images of a file as it brought them, a fraction of the size of their texels.
pub(crate) struct Source {
    /// A GLB with those images and nothing else.
    pictures: Box<[u8]>,
    /// The ones made from them, in the order they follow.
    made: Vec<Made>,
    /// What a cooked file added: its compressed textures.
    pub cooked: Option<Box<[u8]>>,
}

/// An image the engine makes from those of the file.
enum Made {
    /// See `finish`: the metal map, and the shade map and its strength.
    Finish(Option<usize>, Option<(usize, f32)>),
    /// See `shine_of`.
    Shine(usize, [f32; 3]),
}

#[cfg(feature = "models")]
impl Made {
    fn of(&self, images: &[Image]) -> Image {
        match *self {
            Self::Finish(mapped, shade) => finish(
                mapped.map(|i| &images[i]),
                shade.map(|(i, strength)| (&images[i], strength)),
            ),
            Self::Shine(image, factor) => shine_of(&images[image], factor),
        }
    }
}

/// An image and how it continues past its edges, across and down.
pub(crate) struct Texture {
    pub image: usize,
    pub wrap: [wgpu::AddressMode; 2],
    /// Read close up as squares, as pixel art asks, not blended.
    pub nearest: bool,
}

pub(crate) struct Part {
    node: usize,
    skin: Option<usize>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// The levels after the whole one; see `lod`.
    pub coarser: [Vec<u32>; lod::LEVELS - 1],
    /// Index into `Asset::textures`.
    pub texture: Option<usize>,
    /// Its normal map, also into `Asset::textures`.
    pub relief: Option<usize>,
    /// How rough and how much of a metal it is, as the file says. They times
    /// `finish` show with `Sky::exposure`, where the object's `Material` says nothing.
    pub roughness: f32,
    pub metal: f32,
    /// Also into `Asset::textures`: in red what the light from around reaches,
    /// in green the roughness and in blue the metal.
    pub finish: Option<usize>,
    pub both_sides: bool,
    /// Alpha under this is not drawn; 0 draws all of it. Under 0, its alpha mixes it
    /// with what is behind.
    pub cutoff: f32,
    /// What it shines in the dark, as the file says, when no picture of it does.
    pub glow: [f32; 3],
    /// That picture, already times the number of the file, into `Asset::textures`.
    pub shine: Option<usize>,
}

/// The floats of each of `Skeleton::bones`.
pub(crate) const BONE_FLOATS: usize = 28;

/// Turns every triangle around.
fn turn<T>(corners: &mut [T]) {
    for triangle in corners.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
}

impl Part {
    /// The bones of the part that move a vertex, and how much each.
    fn pulls(&self, v: &Vertex) -> [(usize, f32); 4] {
        match self.skin {
            Some(_) => std::array::from_fn(|i| (v.joints[i] as usize, v.weights[i])),
            None => [(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)],
        }
    }
}

enum Values {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

struct Track {
    node: usize,
    step: bool,
    /// Each key is three values: the tangent in, the value and the tangent out.
    cubic: bool,
    times: Vec<f32>,
    values: Values,
}

pub(crate) struct Clip {
    pub name: String,
    pub duration: f32,
    tracks: Vec<Track>,
}

type Local = Vec<(Vec3, Quat, Vec3)>;

impl Clip {
    /// Moves what it has keys for to where it is at `time`.
    fn pose(&self, time: f32, local: &mut Local) {
        for track in &self.tracks {
            let after = track.times.partition_point(|t| *t <= time);
            let a = after.saturating_sub(1);
            let b = after.min(track.times.len() - 1);
            let span = track.times[b] - track.times[a];
            let mix = if track.step || span <= 0.0 {
                0.0
            } else {
                ((time - track.times[a]) / span).clamp(0.0, 1.0)
            };
            let (t, r, s) = &mut local[track.node];
            match &track.values {
                Values::Translation(v) if track.cubic => *t = spline(v, a, b, mix, span),
                Values::Rotation(v) if track.cubic => *r = spline(v, a, b, mix, span).normalize(),
                Values::Scale(v) if track.cubic => *s = spline(v, a, b, mix, span),
                Values::Translation(v) => *t = v[a].lerp(v[b], mix),
                Values::Rotation(v) => *r = v[a].slerp(v[b], mix),
                Values::Scale(v) => *s = v[a].lerp(v[b], mix),
            }
        }
    }
}

/// The cubic spline of glTF between keys `a` and `b`, `span` seconds apart, at `s` of the way.
fn spline<T>(v: &[T], a: usize, b: usize, s: f32, span: f32) -> T
where
    T: Copy + std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>,
{
    let (s2, s3) = (s * s, s * s * s);
    v[3 * a + 1] * (2.0 * s3 - 3.0 * s2 + 1.0)
        + v[3 * a + 2] * (span * (s3 - 2.0 * s2 + s))
        + v[3 * b + 1] * (3.0 * s2 - 2.0 * s3)
        + v[3 * b] * (span * (s3 - s2))
}

/// Moves a clip to start at its first key and says how long it is. Blender writes
/// frame 1 as 1/fps seconds, which would hold the first pose again on every loop.
fn from_zero(tracks: &mut [Track]) -> f32 {
    let start = tracks.iter().map(|t| t.times[0]).reduce(f32::min);
    let mut duration = 0.0f32;
    for time in tracks.iter_mut().flat_map(|t| &mut t.times) {
        *time -= start.unwrap_or(0.0);
        duration = duration.max(*time);
    }
    duration
}

pub(crate) struct Asset {
    /// Parents come before children.
    pub order: Vec<(usize, Option<usize>)>,
    /// Of each node; its number when the file gives none.
    pub names: Vec<String>,
    rest: Local,
    /// Joint nodes and their inverse bind matrices.
    skins: Vec<Vec<(usize, Mat4)>>,
    pub parts: Vec<Part>,
    /// The texels of its images, until the first GPU takes them; empty of a cooked file.
    images: std::sync::Mutex<Vec<Image>>,
    /// What its images are made from again, if it has any.
    pub source: Option<Source>,
    pub textures: Vec<Texture>,
    pub clips: Vec<Clip>,
    /// What the file has and the engine does not show, for `describe`.
    pub ignored: Vec<String>,
    /// The triangles at rest, for colliders; made when first asked for.
    solid: std::sync::OnceLock<Geometry>,
    /// Made when first drawn.
    rig: std::sync::OnceLock<Rig>,
}

/// How the GPU poses and draws a model: every part in one list of vertices and one
/// of indices, and the bones of all of them in one list.
pub(crate) struct Rig {
    bones: Vec<Bone>,
    pub parts: Vec<Drawn>,
    pub vertices: usize,
    /// The indices again start here, with every triangle turned around.
    pub turned: u32,
}

/// A joint of a skin, or the node of a part without one.
struct Bone {
    node: usize,
    bind: Mat4,
    /// The box, before the bone moves it, around the vertices that it pulls.
    reach: Option<[Vec3; 2]>,
}

pub(crate) struct Drawn {
    /// The first of its bones.
    bone: usize,
    /// The first of its vertices.
    pub vertex: i32,
    /// Of each level of `lod`.
    pub indices: [std::ops::Range<u32>; lod::LEVELS],
}

/// What the GPU needs to pose a model, and the ball around it.
pub(crate) struct Skeleton {
    /// Of each bone, its matrix and, in three columns of four, that of the normals.
    pub bones: Vec<f32>,
    /// Whether the triangles of each part are turned around.
    pub turned: Vec<bool>,
    pub center: Vec3,
    /// Never smaller than the pose needs, but it can be larger.
    pub radius: f32,
}

/// Uneven scale tilts normals the other way than it moves points.
fn tilt(m: Mat4) -> Mat3 {
    Mat3::from_mat4(m).inverse().transpose()
}

/// Equal only when it is the same model: comparing triangles each step would cost.
#[derive(Clone)]
pub(crate) struct Geometry(pub Arc<Vec<[Vec3; 3]>>);

impl PartialEq for Geometry {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Names what `load` leaves out. It reads the text of the file, because the `gltf`
/// crate gives a material that says nothing about metal the default of full metal.
fn ignored(file: &Value) -> Vec<String> {
    fn list(v: &Value) -> &[Value] {
        v.as_array().map_or(&[], Vec::as_slice)
    }
    let positive = |v: &Value| v.as_f64().is_some_and(|v| v > 0.0);
    let materials = list(&file["materials"]);
    let second_uv = |m: &Value| {
        let pbr = &m["pbrMetallicRoughness"];
        [
            &pbr["baseColorTexture"],
            &pbr["metallicRoughnessTexture"],
            &m["occlusionTexture"],
            &m["emissiveTexture"],
        ]
        .iter()
        .any(|t| positive(&t["texCoord"]))
    };
    let meshes = list(&file["meshes"]).iter();
    let primitives: Vec<_> = meshes.flat_map(|m| list(&m["primitives"])).collect();
    let found = [
        ("second_uv", materials.iter().any(second_uv)),
        (
            "morph_targets",
            primitives.iter().any(|p| !list(&p["targets"]).is_empty()),
        ),
        (
            "more_than_4_joints",
            primitives
                .iter()
                .any(|p| p["attributes"]["JOINTS_1"].is_u64()),
        ),
        ("cameras", !list(&file["cameras"]).is_empty()),
    ];
    let extensions = list(&file["extensionsUsed"]).iter();
    found
        .into_iter()
        .filter_map(|(name, found)| found.then_some(name))
        .chain(extensions.filter_map(Value::as_str))
        .map(str::to_owned)
        .collect()
}

/// The picture of a glow times the number that the file gives with it.
#[cfg(feature = "models")]
fn shine_of(image: &Image, factor: [f32; 3]) -> Image {
    let light = |v: u8| crate::textures::decode(f32::from(v) / 255.0);
    let tables = factor.map(|by| {
        let shown = |v: u8| (encode((light(v) * by).min(1.0)) * 255.0).round() as u8;
        std::array::from_fn::<u8, 256, _>(|v| shown(v as u8))
    });
    let texels = image.rgba.as_chunks::<4>().0.iter();
    let of = |channel: usize, v: u8| tables[channel][usize::from(v)];
    Image {
        rgba: texels
            .flat_map(|&[r, g, b, _]| [of(0, r), of(1, g), of(2, b), 255])
            .collect(),
        ..*image
    }
}

/// One image out of the map of roughness and metal and that of occlusion, as large
/// as the first there is: red is how open to the light around, then the other two.
#[cfg(feature = "models")]
fn finish(mapped: Option<&Image>, shade: Option<(&Image, f32)>) -> Image {
    let sizes = mapped.or(shade.map(|s| s.0));
    let (width, height) = sizes.map_or((1, 1), |i| (i.width, i.height));
    let at = |image: &Image, x: u32, y: u32| {
        let [x, y] = [(x, image.width, width), (y, image.height, height)]
            .map(|(v, its, all)| (u64::from(v) * u64::from(its) / u64::from(all)) as u32);
        let i = (y * image.width + x) as usize * 4;
        [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2]]
    };
    let rgba = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let open = shade.map_or(255, |(image, strength)| {
                let lost = f32::from(255 - at(image, x, y)[0]) * strength;
                255 - lost.round() as u8
            });
            let [_, rough, metal] = mapped.map_or([255; 3], |i| at(i, x, y));
            [open, rough, metal, 255]
        })
        .collect();
    Image {
        width,
        height,
        rgba,
    }
}

#[cfg(not(feature = "models"))]
pub(crate) fn load(_: &[u8]) -> Result<Arc<Asset>, String> {
    Err("this game has no `models` feature; add it to `cryless` in Cargo.toml".into())
}

#[cfg(feature = "models")]
pub(crate) fn load(whole: &[u8]) -> Result<Arc<Asset>, String> {
    let (bytes, cooked) = crate::cooked::split(whole)?;
    if !bytes.starts_with(b"glTF") {
        return Err("this is not a GLB file".into());
    }
    let size = bytes
        .get(8..12)
        .map_or(12, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if size < 12 {
        return Err("the GLB header is damaged".into());
    }
    if bytes.len() < size as usize {
        return Err(format!(
            "the file is cut short: {} of {size} bytes",
            bytes.len()
        ));
    }
    let glb = gltf::Glb::from_slice(bytes).map_err(|e| e.to_string())?;
    let file: Value = serde_json::from_slice(&glb.json).map_err(|e| e.to_string())?;
    let ignored = ignored(&file);
    let gltf::Gltf {
        document: doc,
        blob,
    } = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    let buffers = gltf::import_buffers(&doc, None, blob).map_err(|e| e.to_string())?;
    // The `gltf` crate trusts these, and panics or finds nothing when they are wrong.
    for view in doc.views() {
        let end = view.offset().checked_add(view.length());
        if end.is_none_or(|end| end > buffers[view.buffer().index()].len()) {
            return Err(format!(
                "buffer view {} ends outside its buffer",
                view.index()
            ));
        }
    }
    for accessor in doc.accessors() {
        let Some(view) = accessor.view() else {
            continue;
        };
        let stride = view.stride().unwrap_or(accessor.size());
        let end = (accessor.count().checked_sub(1))
            .and_then(|last| last.checked_mul(stride))
            .and_then(|last| last.checked_add(accessor.offset()))
            .and_then(|start| start.checked_add(accessor.size()));
        if end.is_none_or(|end| end > view.length()) {
            return Err(format!(
                "accessor {} is empty or ends outside its buffer view",
                accessor.index()
            ));
        }
    }
    // A cooked file is not decoded: that is most of what loading a model costs.
    let images = match &cooked {
        Some(_) => vec![],
        None => gltf::import_images(&doc, None, &buffers).map_err(|e| e.to_string())?,
    };
    // In a cooked file, an image of the size of the one in this place, with no texels.
    let ready = |at: usize| {
        let size = cooked.as_ref()?.get(at).map(|c| (c.width, c.height));
        let (width, height) = size.unwrap_or_default();
        Some(Image {
            width,
            height,
            rgba: vec![],
        })
    };
    let data = |b: gltf::Buffer| buffers.get(b.index()).map(|d| d.0.as_slice());

    let mut order = vec![];
    let mut stack: Vec<_> = doc
        .nodes()
        .filter(|n| {
            !doc.nodes()
                .any(|p| p.children().any(|c| c.index() == n.index()))
        })
        .map(|n| (n, None))
        .collect();
    while let Some((node, parent)) = stack.pop() {
        order.push((node.index(), parent));
        stack.extend(node.children().map(|c| (c, Some(node.index()))));
        if order.len() > doc.nodes().len() {
            return Err("the node tree has a cycle".into());
        }
    }
    let rest = doc
        .nodes()
        .map(|n| {
            let (t, r, s) = n.transform().decomposed();
            (Vec3::from(t), Quat::from_array(r), Vec3::from(s))
        })
        .collect();
    let skins: Vec<Vec<(usize, Mat4)>> = doc
        .skins()
        .map(|skin| {
            let mut binds = skin
                .reader(data)
                .read_inverse_bind_matrices()
                .into_iter()
                .flatten();
            skin.joints()
                .map(|j| {
                    let bind = binds.next().map(|m| Mat4::from_cols_array_2d(&m));
                    (j.index(), bind.unwrap_or(Mat4::IDENTITY))
                })
                .collect()
        })
        .collect();

    let mut parts = vec![];
    // Of each part, the textures that its `finish` and its `shine` are made of.
    let (mut maps, mut shines) = (vec![], vec![]);
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let skin = node.skin().map(|s| s.index());
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                return Err("only triangle meshes are supported".into());
            }
            let reader = primitive.reader(data);
            let positions: Vec<Vec3> = reader
                .read_positions()
                .ok_or("a mesh has no positions")?
                .map(Vec3::from)
                .collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if indices.iter().any(|&i| i as usize >= positions.len()) {
                return Err("a mesh index is out of range".into());
            }
            let material = primitive.material().pbr_metallic_roughness();
            let [r, g, b, a] = material.base_color_factor();
            let mut vertices: Vec<Vertex> = positions
                .iter()
                .map(|&position| Vertex {
                    position,
                    normal: Vec3::ZERO,
                    uv: [0.0; 2],
                    color: [r, g, b, a],
                    joints: [0; 4],
                    weights: [0.0; 4],
                })
                .collect();
            if let Some(normals) = reader.read_normals() {
                for (v, n) in vertices.iter_mut().zip(normals) {
                    v.normal = n.into();
                }
            } else {
                for t in indices.as_chunks::<3>().0 {
                    let [a, b, c] = [0, 1, 2].map(|i| positions[t[i] as usize]);
                    for &i in t {
                        vertices[i as usize].normal += (b - a).cross(c - a);
                    }
                }
            }
            if let Some(uvs) = reader.read_tex_coords(0) {
                for (v, uv) in vertices.iter_mut().zip(uvs.into_f32()) {
                    v.uv = uv;
                }
            }
            if let Some(colors) = reader.read_colors(0) {
                for (v, c) in vertices.iter_mut().zip(colors.into_rgba_f32()) {
                    v.color = std::array::from_fn(|i| v.color[i] * c[i]);
                }
            }
            for v in &mut vertices {
                let [r, g, b, a] = v.color;
                // glTF colors are linear; the engine writes them as they should look.
                v.color = [encode(r), encode(g), encode(b), a];
            }
            if let Some(skin) = skin {
                let (Some(joints), Some(weights)) = (reader.read_joints(0), reader.read_weights(0))
                else {
                    return Err("a skinned mesh has no joints and weights".into());
                };
                let both = joints.into_u16().zip(weights.into_f32());
                for (v, (joints, weights)) in vertices.iter_mut().zip(both) {
                    if joints.iter().any(|&j| j as usize >= skins[skin].len()) {
                        return Err("a joint index is out of range".into());
                    }
                    let sum: f32 = weights.iter().sum();
                    v.joints = joints;
                    // A vertex nobody weighted would fall to the origin of the model.
                    v.weights = if sum > 0.0 {
                        weights.map(|w| w / sum)
                    } else {
                        [1.0, 0.0, 0.0, 0.0]
                    };
                }
            }
            let emission = primitive.material();
            let factor = emission.emissive_factor();
            let painted = emission.emissive_texture();
            let glow = match painted {
                Some(_) => [0.0; 3],
                None => factor.map(encode),
            };
            let painted = painted.filter(|t| t.tex_coord() == 0 && factor != [0.0; 3]);
            shines.push(painted.map(|t| (t.texture().index(), factor)));
            // A material that says nothing about metal is not one here, though
            // glTF would have it be; with a map and no number, the map says.
            let said =
                primitive.material().index().map_or(
                    &Value::Null,
                    |i| &file["materials"][i]["pbrMetallicRoughness"],
                );
            let mapped = material.metallic_roughness_texture();
            let metal = match said["metallicFactor"].is_null() && mapped.is_none() {
                true => 0.0,
                false => material.metallic_factor(),
            };
            let shade = primitive.material().occlusion_texture();
            maps.push((
                mapped
                    .filter(|t| t.tex_coord() == 0)
                    .map(|t| t.texture().index()),
                shade
                    .filter(|t| t.tex_coord() == 0)
                    .map(|t| (t.texture().index(), t.strength().clamp(0.0, 1.0))),
            ));
            parts.push(Part {
                glow,
                roughness: material.roughness_factor(),
                metal,
                finish: None,
                shine: None,
                node: node.index(),
                skin,
                coarser: lod::coarser(&vertices, &indices),
                vertices,
                indices,
                texture: material.base_color_texture().map(|t| t.texture().index()),
                relief: emission.normal_texture().map(|t| t.texture().index()),
                both_sides: primitive.material().double_sided(),
                cutoff: match primitive.material().alpha_mode() {
                    gltf::material::AlphaMode::Opaque => 0.0,
                    gltf::material::AlphaMode::Mask => {
                        primitive.material().alpha_cutoff().unwrap_or(0.5)
                    }
                    gltf::material::AlphaMode::Blend => -1.0,
                },
            });
        }
    }
    if parts.is_empty() {
        return Err("the file has no mesh".into());
    }

    let mut images = texels(images)?;
    if cooked.is_some() {
        images = (0..doc.images().count()).filter_map(ready).collect();
    }

    let wrap = |mode| match mode {
        gltf::texture::WrappingMode::Repeat => wgpu::AddressMode::Repeat,
        gltf::texture::WrappingMode::ClampToEdge => wgpu::AddressMode::ClampToEdge,
        gltf::texture::WrappingMode::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
    };
    let textures = doc
        .textures()
        .map(|t| Texture {
            image: t.source().index(),
            wrap: [wrap(t.sampler().wrap_s()), wrap(t.sampler().wrap_t())],
            nearest: t.sampler().mag_filter() == Some(gltf::texture::MagFilter::Nearest),
        })
        .collect();
    let mut textures: Vec<Texture> = textures;
    let mut recipes = vec![];
    let mut made = std::collections::HashMap::new();
    for (part, (mapped, shade)) in parts.iter_mut().zip(maps) {
        if mapped.is_none() && shade.is_none() {
            continue;
        }
        let key = (mapped, shade.map(|(t, strength)| (t, strength.to_bits())));
        part.finish = Some(*made.entry(key).or_insert_with(|| {
            let source = |t: usize| textures[t].image;
            let recipe = Made::Finish(
                mapped.map(source),
                shade.map(|(t, strength)| (source(t), strength)),
            );
            let image = ready(images.len()).unwrap_or_else(|| recipe.of(&images));
            recipes.push(recipe);
            let like = &textures[mapped.or(shade.map(|s| s.0)).unwrap_or(0)];
            let (wrap, nearest) = (like.wrap, like.nearest);
            images.push(image);
            textures.push(Texture {
                image: images.len() - 1,
                wrap,
                nearest,
            });
            textures.len() - 1
        }));
    }

    let mut made = std::collections::HashMap::new();
    for (part, shine) in parts.iter_mut().zip(shines) {
        let Some((texture, factor)) = shine else {
            continue;
        };
        let key = (texture, factor.map(f32::to_bits));
        part.shine = Some(*made.entry(key).or_insert_with(|| {
            let Texture {
                image: source,
                wrap,
                nearest,
            } = textures[texture];
            let recipe = Made::Shine(source, factor);
            let image = ready(images.len()).unwrap_or_else(|| recipe.of(&images));
            recipes.push(recipe);
            images.push(image);
            textures.push(Texture {
                image: images.len() - 1,
                wrap,
                nearest,
            });
            textures.len() - 1
        }));
    }
    // Many files ask to be mixed and have nothing to see through. Drawn as solid they
    // are in the right order, and hide what is behind them.
    for part in parts.iter_mut().filter(|part| part.cutoff < 0.0) {
        let image = part.texture.map(|t| textures[t].image);
        let clear = image.is_some_and(|i| match &cooked {
            Some(cooked) => cooked.get(i).is_some_and(|c| c.clear),
            None => images[i].rgba.iter().skip(3).step_by(4).any(|&a| a < 255),
        });
        if !clear && part.vertices.iter().all(|v| v.color[3] >= 1.0) {
            part.cutoff = 0.0;
        }
    }

    let mut clips = vec![];
    for (number, animation) in doc.animations().enumerate() {
        let mut tracks = vec![];
        for channel in animation.channels() {
            use gltf::animation::Interpolation;
            use gltf::animation::util::ReadOutputs;
            let reader = channel.reader(data);
            let times: Vec<f32> = reader.read_inputs().ok_or("a clip has no times")?.collect();
            let interpolation = channel.sampler().interpolation();
            let cubic = interpolation == Interpolation::CubicSpline;
            let values = match reader.read_outputs().ok_or("a clip has no values")? {
                ReadOutputs::Translations(v) => Values::Translation(v.map(Vec3::from).collect()),
                ReadOutputs::Rotations(v) => Values::Rotation(
                    v.into_f32()
                        .map(Quat::from_array)
                        // Tangents are not rotations: they keep their length.
                        .map(|q| if cubic { q } else { q.normalize() })
                        .collect(),
                ),
                ReadOutputs::Scales(v) => Values::Scale(v.map(Vec3::from).collect()),
                ReadOutputs::MorphTargetWeights(_) => continue,
            };
            let count = match &values {
                Values::Translation(v) | Values::Scale(v) => v.len(),
                Values::Rotation(v) => v.len(),
            };
            if times.is_empty() || count != times.len() * if cubic { 3 } else { 1 } {
                return Err("a clip has a different number of times and values".into());
            }
            tracks.push(Track {
                node: channel.target().node().index(),
                step: interpolation == Interpolation::Step,
                cubic,
                times,
                values,
            });
        }
        let duration = from_zero(&mut tracks);
        clips.push(Clip {
            name: animation
                .name()
                .map_or_else(|| number.to_string(), str::to_owned),
            duration,
            tracks,
        });
    }

    let named = |n: gltf::Node| {
        n.name()
            .map_or_else(|| n.index().to_string(), str::to_owned)
    };
    let names = doc.nodes().map(named);
    if let Some(cooked) = &cooked
        && (cooked.len() != images.len() || images.iter().any(|i| i.width == 0 || i.height == 0))
    {
        return Err("the cooked textures are of another file; cook it again".into());
    }
    let source = (!images.is_empty()).then(|| Source {
        pictures: pictures(&doc, &buffers),
        made: recipes,
        cooked: cooked.is_some().then(|| whole[bytes.len()..].into()),
    });
    if cooked.is_some() {
        images.clear();
    }
    Ok(Arc::new(Asset {
        source,
        order,
        names: names.collect(),
        rest,
        skins,
        parts,
        images: images.into(),
        textures,
        clips,
        ignored,
        solid: Default::default(),
        rig: Default::default(),
    }))
}

/// The texels of the images of a file, as the GPU takes them.
#[cfg(feature = "models")]
fn texels(images: Vec<gltf::image::Data>) -> Result<Vec<Image>, String> {
    images
        .into_iter()
        .map(|image| {
            use gltf::image::Format;
            let rgba = match image.format {
                Format::R8G8B8A8 => image.pixels,
                Format::R8G8B8 => image
                    .pixels
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|p| [p[0], p[1], p[2], 255])
                    .collect(),
                other => return Err(format!("texture format {other:?}; use 8-bit PNG or JPEG")),
            };
            Ok(Image {
                width: image.width,
                height: image.height,
                rgba,
            })
        })
        .collect()
}

/// A GLB with only the images of another, to keep and decode again.
#[cfg(feature = "models")]
fn pictures(doc: &gltf::Document, buffers: &[gltf::buffer::Data]) -> Box<[u8]> {
    let mut bin = vec![];
    let mut views = vec![];
    let images: Vec<Value> = doc
        .images()
        .map(|image| match image.source() {
            gltf::image::Source::Uri { uri, .. } => serde_json::json!({"uri": uri}),
            gltf::image::Source::View { view, mime_type } => {
                let data = &buffers[view.buffer().index()][view.offset()..][..view.length()];
                views.push(serde_json::json!(
                    {"buffer": 0, "byteOffset": bin.len(), "byteLength": data.len()}
                ));
                bin.extend_from_slice(data);
                serde_json::json!({"bufferView": views.len() - 1, "mimeType": mime_type})
            }
        })
        .collect();
    let mut json = serde_json::json!({"asset": {"version": "2.0"}, "images": images});
    if !bin.is_empty() {
        json["buffers"] = serde_json::json!([{"byteLength": bin.len()}]);
        json["bufferViews"] = views.into();
    }
    let glb = gltf::binary::Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: json.to_string().into_bytes().into(),
        bin: (!bin.is_empty()).then(|| bin.into()),
    };
    glb.to_vec()
        .expect("small enough, it came in a file")
        .into()
}

#[cfg(feature = "models")]
impl Source {
    fn decode(&self) -> Result<Vec<Image>, String> {
        let gltf::Gltf { document, blob } =
            gltf::Gltf::from_slice(&self.pictures).map_err(|e| e.to_string())?;
        let buffers = gltf::import_buffers(&document, None, blob).map_err(|e| e.to_string())?;
        let mut images =
            texels(gltf::import_images(&document, None, &buffers).map_err(|e| e.to_string())?)?;
        for made in &self.made {
            images.push(made.of(&images));
        }
        Ok(images)
    }
}

/// A model file with its textures already compressed, to load in place of the
/// original: they take a quarter of the memory of the GPU and are not decoded when
/// it loads. They lose a little color; keep the original to cook again.
#[cfg(feature = "models")]
pub(crate) fn cook_model(glb: &[u8]) -> Result<Vec<u8>, String> {
    let (glb, _) = crate::cooked::split(glb)?;
    let asset = load(glb)?;
    if asset.source.is_none() {
        return Err("the model has no textures to compress".into());
    }
    Ok(crate::cooked::join(glb, &asset.take_images()))
}

/// `cook_model` from one file to another.
#[cfg(feature = "models")]
pub(crate) fn cook_file(
    from: &std::path::Path,
    to: &std::path::Path,
) -> Result<serde_json::Value, String> {
    let at = |path: &std::path::Path, e: std::io::Error| format!("{}: {e}", path.display());
    let original = std::fs::read(from).map_err(|e| at(from, e))?;
    // The original is what to cook from again.
    if to.exists() && std::fs::canonicalize(to).ok() == std::fs::canonicalize(from).ok() {
        return Err("write to another file: the original is kept".into());
    }
    let file = cook_model(&original)?;
    std::fs::write(to, &file).map_err(|e| at(to, e))?;
    Ok(serde_json::json!({"bytes": file.len(), "original": original.len()}))
}

impl Asset {
    /// Its corners, triangles and images, as the file left them.
    pub fn bytes(&self) -> usize {
        let parts = self.parts.iter().map(|p| {
            std::mem::size_of_val(&p.vertices[..]) + std::mem::size_of_val(&p.indices[..])
        });
        let texels = self.kept().iter().map(|i| i.rgba.len()).sum::<usize>();
        let source = self.source.as_ref().map_or(0, |source| {
            source.pictures.len() + source.cooked.as_ref().map_or(0, |added| added.len())
        });
        parts.sum::<usize>() + texels + source
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Vec<Image>> {
        self.images
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The texels of its images, which it no longer holds after this: decoded from
    /// its pictures again when another has taken them.
    pub fn take_images(&self) -> Vec<Image> {
        let kept = std::mem::take(&mut *self.kept());
        match &self.source {
            // Without the `models` feature no file is read, so none has images.
            #[cfg(feature = "models")]
            Some(source) if kept.is_empty() => source.decode().expect("it loaded before"),
            _ => kept,
        }
    }

    pub fn geometry(&self) -> Geometry {
        let make = || {
            let rest = self.pose(&Model::new(0));
            let corners: Vec<Vec3> = rest.iter().flatten().map(|v| v.position).collect();
            Geometry(Arc::new(corners.as_chunks::<3>().0.to_vec()))
        };
        self.solid.get_or_init(make).clone()
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name == name)
    }

    /// Local translation, rotation and scale of every node.
    fn local(&self, clip: Option<&str>, elapsed: f64, playback: Playback) -> Local {
        let mut local = self.rest.clone();
        if let Some(clip) = clip.and_then(|c| self.clip(c)) {
            clip.pose(playback.time(elapsed, clip.duration), &mut local);
        }
        local
    }

    /// Of each node, whether it is this bone or under it; none without that bone.
    fn under(&self, bone: &str) -> Vec<bool> {
        let mut under = vec![false; self.names.len()];
        for &(node, parent) in &self.order {
            under[node] = self.names[node] == bone || parent.is_some_and(|p| under[p]);
        }
        under
    }

    /// The triangles of every part as `model` is now, in model space.
    pub fn pose(&self, model: &Model) -> Vec<Vec<Vertex>> {
        self.pose_held(model, &[])
    }

    /// The same, with some of its bones held where objects are; see `Limb`.
    pub fn pose_held(&self, model: &Model, held: &[Held]) -> Vec<Vec<Vertex>> {
        let parts = self.parts.iter().zip(self.vertices(model, held));
        let triangles = parts.map(|(part, (vertices, turned))| {
            let corners = part.indices.iter().map(|&i| vertices[i as usize]);
            let mut out: Vec<Vertex> = corners.collect();
            if turned {
                turn(&mut out);
            }
            out
        });
        triangles.collect()
    }

    /// Where every node is in model space, and of each one the points that it moves
    /// the most.
    #[cfg(feature = "physics")]
    pub fn flesh(&self, model: &Model) -> (Vec<Mat4>, Vec<Vec<Vec3>>) {
        let global = self.global(model, &[]);
        let mut flesh = vec![vec![]; global.len()];
        for (part, (vertices, _)) in self.parts.iter().zip(self.vertices(model, &[])) {
            for v in vertices {
                let strongest = (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]));
                let joint = v.joints[strongest.unwrap_or(0)] as usize;
                let node = part
                    .skin
                    .map_or(part.node, |skin| self.skins[skin][joint].0);
                flesh[node].push(v.position);
            }
        }
        (global, flesh)
    }

    pub fn rig(&self) -> &Rig {
        self.rig.get_or_init(|| {
            let (mut bones, mut parts) = (vec![], vec![]);
            let (mut vertices, mut indices) = (0, 0);
            for part in &self.parts {
                let first = bones.len();
                let bone = |&(node, bind): &(usize, Mat4)| Bone {
                    node,
                    bind,
                    reach: None,
                };
                match part.skin {
                    Some(skin) => bones.extend(self.skins[skin].iter().map(bone)),
                    None => bones.push(bone(&(part.node, Mat4::IDENTITY))),
                }
                for &i in &part.indices {
                    let v = &part.vertices[i as usize];
                    for (joint, weight) in part.pulls(v) {
                        if weight > 0.0 {
                            let reach = &mut bones[first + joint].reach;
                            let [low, high] = reach.get_or_insert([v.position; 2]);
                            (*low, *high) = (low.min(v.position), high.max(v.position));
                        }
                    }
                }
                let mut list = |level: &Vec<u32>| {
                    let start = indices;
                    indices += level.len() as u32;
                    start..indices
                };
                let whole = list(&part.indices);
                let [a, b, c] = part.coarser.each_ref().map(&mut list);
                parts.push(Drawn {
                    bone: first,
                    vertex: vertices as i32,
                    indices: [whole, a, b, c],
                });
                vertices += part.vertices.len();
            }
            Rig {
                bones,
                parts,
                vertices,
                turned: indices,
            }
        })
    }

    /// Of every vertex, what `skin.wgsl` reads.
    pub fn at_rest(&self) -> Vec<f32> {
        let mut out = vec![];
        for (part, drawn) in self.parts.iter().zip(&self.rig().parts) {
            for v in &part.vertices {
                out.extend(v.position.to_array());
                out.extend(v.normal.to_array());
                out.extend(v.uv);
                out.extend(v.color);
                let pulls = part.pulls(v);
                out.extend(pulls.map(|(joint, _)| (drawn.bone + joint) as f32));
                out.extend(pulls.map(|(_, weight)| weight));
            }
        }
        out
    }

    /// The indices that `Rig` tells the places of.
    pub fn indices(&self) -> Vec<u32> {
        let lists = |part: &Part| {
            [&part.indices]
                .into_iter()
                .chain(&part.coarser)
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut lists: Vec<Vec<u32>> = self.parts.iter().flat_map(lists).collect();
        let mut out = lists.concat();
        for list in &mut lists {
            turn(list);
        }
        out.extend(lists.concat());
        out
    }

    /// The bones of `model` as it is now, those of `held` where objects are, for the GPU to move the vertices.
    pub fn skeleton(&self, model: &Model, held: &[Held]) -> Skeleton {
        let rig = self.rig();
        let global = self.global(model, held);
        let places: Vec<Mat4> = rig.bones.iter().map(|b| global[b.node] * b.bind).collect();
        let mut bones = Vec::with_capacity(places.len() * BONE_FLOATS);
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for (bone, &place) in rig.bones.iter().zip(&places) {
            bones.extend(place.to_cols_array());
            // A bone without size has no normals; numbers that are not would spread.
            let tilt = Some(tilt(place))
                .filter(Mat3::is_finite)
                .unwrap_or(Mat3::ZERO);
            for column in [tilt.x_axis, tilt.y_axis, tilt.z_axis] {
                bones.extend(column.extend(0.0).to_array());
            }
            // Each vertex is between the places where its bones would put it.
            for corner in 0..8 {
                let Some(reach) = bone.reach else { break };
                let at = |axis: usize| reach[corner >> axis & 1][axis];
                let p = place.transform_point3(Vec3::new(at(0), at(1), at(2)));
                (min, max) = (min.min(p), max.max(p));
            }
        }
        let parts = self.parts.iter().zip(&rig.parts);
        let turned = parts.map(|(part, drawn)| {
            let first = part.indices.first().map(|&i| &part.vertices[i as usize]);
            let mirrored = first.is_some_and(|v| {
                let pulls = part.pulls(v).into_iter();
                let matrix = pulls.fold(Mat4::ZERO, |sum, (joint, weight)| {
                    sum + places[drawn.bone + joint] * weight
                });
                matrix.determinant() < 0.0
            });
            mirrored != model.mirrored()
        });
        Skeleton {
            turned: turned.collect(),
            bones,
            center: (min + max) / 2.0,
            radius: (max - min).length() / 2.0,
        }
    }

    /// Where every node is in model space.
    fn global(&self, model: &Model, held: &[Held]) -> Vec<Mat4> {
        let mut local = self.local(model.clip.as_deref(), model.time, model.playback);
        if let Some(fade) = &model.fade {
            let from = self.local(fade.clip.as_deref(), fade.time, fade.playback);
            let weight = (fade.elapsed / fade.seconds).clamp(0.0, 1.0);
            for ((t, r, s), (ft, fr, fs)) in local.iter_mut().zip(from) {
                *t = ft.lerp(*t, weight);
                *r = fr.slerp(*r, weight);
                *s = fs.lerp(*s, weight);
            }
        }
        for layer in &model.layers {
            let Some(clip) = self.clip(&layer.clip) else {
                continue;
            };
            let mut over = local.clone();
            clip.pose(layer.playback.time(layer.time, clip.duration), &mut over);
            let under = self.under(&layer.bone);
            let moved = local.iter_mut().zip(over).zip(under);
            let amount = layer.shown * layer.weight.clamp(0.0, 1.0);
            for (((t, r, s), (ot, or, os)), _) in moved.filter(|(_, under)| *under) {
                *t = t.lerp(ot, amount);
                *r = r.slerp(or, amount);
                *s = s.lerp(os, amount);
            }
        }
        for bend in &model.bends {
            let nodes = self.names.iter().zip(&mut local);
            for (_, (t, r, s)) in nodes.filter(|(name, _)| **name == bend.bone) {
                *t += Vec3::from(bend.shift);
                *r *= crate::Rotation(bend.turn).quat();
                *s *= bend.scale;
            }
        }
        let mut global = vec![Mat4::IDENTITY; local.len()];
        for &(node, parent) in &self.order {
            let (t, r, s) = local[node];
            let parent = parent.map_or(Mat4::IDENTITY, |p| global[p]);
            global[node] = parent * Mat4::from_scale_rotation_translation(s, r, t);
            if let Some((_, at)) = held.iter().find(|(held, _)| *held == node) {
                global[node] = *at;
            }
        }
        global
    }

    /// The vertices of every part as `model` is now, for what reads triangles, and
    /// whether its triangles are turned around. `skin.wgsl` does the same.
    fn vertices(&self, model: &Model, held: &[Held]) -> Vec<(Vec<Vertex>, bool)> {
        let global = self.global(model, held);
        self.parts
            .iter()
            .map(|part| {
                let joints: Option<Vec<Mat4>> = part.skin.map(|skin| {
                    self.skins[skin]
                        .iter()
                        .map(|&(node, bind)| global[node] * bind)
                        .collect()
                });
                let matrix = |v: &Vertex| match &joints {
                    Some(joints) => (0..4).fold(Mat4::ZERO, |sum, i| {
                        sum + joints[v.joints[i] as usize] * v.weights[i]
                    }),
                    None => global[part.node],
                };
                let tilts: Option<Vec<Mat3>> = joints
                    .as_ref()
                    .map(|joints| joints.iter().map(|&m| tilt(m)).collect());
                let rigid = tilt(global[part.node]);
                let normal = |v: &Vertex| {
                    let Some(tilts) = &tilts else {
                        return (rigid * v.normal).normalize_or_zero();
                    };
                    // Unit length, or a shrunken joint would outweigh the others.
                    let one =
                        |i: usize| (tilts[v.joints[i] as usize] * v.normal).normalize_or_zero();
                    let used = (0..4).filter(|&i| v.weights[i] > 0.0);
                    let sum: Vec3 = used.map(|i| one(i) * v.weights[i]).sum();
                    // Joints that cancel out: take the strongest one.
                    sum.try_normalize().unwrap_or_else(|| {
                        let strongest =
                            (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]));
                        one(strongest.unwrap_or(0))
                    })
                };
                let posed = part
                    .vertices
                    .iter()
                    .map(|&(mut v)| {
                        let matrix = matrix(&v);
                        v.normal = normal(&v);
                        v.position = matrix.transform_point3(v.position);
                        v
                    })
                    .collect();
                // A mirrored part would show its back: turn its triangles around.
                let first = part.indices.first().map(|&i| &part.vertices[i as usize]);
                let mirrored = first.is_some_and(|v| matrix(v).determinant() < 0.0);
                (posed, mirrored != model.mirrored())
            })
            .collect()
    }
}

/// Triangles made by the game's own code, for `World::add_mesh`.
#[cfg(feature = "models")]
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    /// Metres, from the object's `Pos`.
    pub positions: Vec<[f32; 3]>,
    /// Three of `positions` for each triangle, counterclockwise seen from its front.
    pub indices: Vec<u32>,
    /// One for each position. Empty makes them from the triangles: smooth where
    /// triangles share a position, flat where each has its own.
    pub normals: Vec<[f32; 3]>,
    /// One for each position, or empty.
    pub uvs: Vec<[f32; 2]>,
    /// One for each position, as seen, with alpha; or empty for white. The object's
    /// `Color` tints it.
    pub colors: Vec<[f32; 4]>,
}

#[cfg(feature = "models")]
impl Mesh {
    /// `simpler` makes its levels of detail, which costs; without, all of them are it.
    fn asset(&self, simpler: bool) -> Result<Asset, String> {
        let count = self.positions.len();
        if self.indices.is_empty() || !self.indices.len().is_multiple_of(3) {
            return Err("a mesh takes three indices for each triangle, at least one".into());
        }
        if let Some(i) = self.indices.iter().find(|&&i| i as usize >= count) {
            return Err(format!("index {i} is past the {count} positions"));
        }
        for (name, len) in [
            ("normals", self.normals.len()),
            ("uvs", self.uvs.len()),
            ("colors", self.colors.len()),
        ] {
            if len != 0 && len != count {
                return Err(format!("{len} {name} for {count} positions"));
            }
        }
        let numbers = self.positions.as_flattened().iter();
        let numbers = numbers.chain(self.normals.as_flattened());
        let numbers = numbers.chain(self.uvs.as_flattened());
        if !numbers
            .chain(self.colors.as_flattened())
            .all(|v| v.is_finite())
        {
            return Err("a mesh has a number that is not finite".into());
        }
        let mut vertices: Vec<Vertex> = (0..count)
            .map(|i| Vertex {
                position: self.positions[i].into(),
                normal: self.normals.get(i).map_or(Vec3::ZERO, |&n| n.into()),
                uv: self.uvs.get(i).copied().unwrap_or_default(),
                color: self.colors.get(i).copied().unwrap_or([1.0; 4]),
                joints: [0; 4],
                weights: [0.0; 4],
            })
            .collect();
        if self.normals.is_empty() {
            for t in self.indices.as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|i| vertices[t[i] as usize].position);
                for &i in t {
                    vertices[i as usize].normal += (b - a).cross(c - a);
                }
            }
        }
        let part = Part {
            node: 0,
            skin: None,
            coarser: match simpler {
                true => lod::coarser(&vertices, &self.indices),
                false => std::array::from_fn(|_| self.indices.clone()),
            },
            vertices,
            indices: self.indices.clone(),
            texture: None,
            relief: None,
            roughness: 1.0,
            metal: 0.0,
            finish: None,
            both_sides: false,
            cutoff: 0.0,
            glow: [0.0; 3],
            shine: None,
        };
        Ok(Asset {
            order: vec![(0, None)],
            names: vec!["0".into()],
            rest: vec![(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE)],
            skins: vec![],
            parts: vec![part],
            images: Default::default(),
            source: None,
            textures: vec![],
            clips: vec![],
            ignored: vec![],
            solid: Default::default(),
            rig: Default::default(),
        })
    }
}

#[cfg(feature = "models")]
impl crate::World {
    /// A model from triangles of the game's own: it is drawn, has levels of detail,
    /// collides with `Collider::mesh` or `hull` and is removed with `unload_model`,
    /// like one of `load_model`. Saves keep the handle, not the triangles: make the
    /// same ones in the same order in `setup`.
    pub fn add_mesh(&mut self, mesh: &Mesh) -> Result<Model, String> {
        self.parts.models.push(Some(Arc::new(mesh.asset(true)?)));
        Ok(Model::new(self.parts.models.len() - 1))
    }

    /// Gives a model other triangles, as many as it likes: every object that has it
    /// shows them, and collides with them, from the next step. For what changes shape:
    /// water, cloth, a dug wall, a trail. It has no levels of detail after this. Saves
    /// do not keep them: keep what they are made from and set them again.
    // shortcut: all of it is sent to the GPU again, and physics reads every object;
    // send only what changed if a game moves a large mesh in every step.
    pub fn set_mesh(&mut self, model: &Model, mesh: &Mesh) -> Result<(), String> {
        let asset = mesh.asset(false)?;
        let slot = self.parts.models.get_mut(model.asset);
        let Some(slot @ Some(_)) = slot else {
            return Err("this model was unloaded or never loaded".into());
        };
        *slot = Some(Arc::new(asset));
        self.touch_all();
        Ok(())
    }
}

/// A GLB with a square 2 wide that faces +Z. Its texture, red then blue, spans it
/// twice; the blue has an alpha of 64.
impl crate::World {
    /// Loads a binary glTF, normally `include_bytes!("../resources/hero.glb")`.
    #[track_caller]
    pub fn load_model(&mut self, glb: &[u8]) -> Model {
        match load(glb) {
            Ok(asset) => self.parts.models.push(Some(asset)),
            Err(error) => panic!("cannot load the model: {error}"),
        }
        Model::new(self.parts.models.len() - 1)
    }

    /// Where a bone of an object's model is now, in the world, and how it is turned:
    /// to hold something in a hand, aim from an eye, put a spark on a foot.
    pub fn bone(&self, id: crate::Id, name: &str) -> Option<([f32; 3], crate::Rotation)> {
        let model = self.get::<Model>(id)?;
        let asset = self.asset(&model)?;
        let node = asset.names.iter().position(|one| one == name)?;
        let held = crate::ragdoll::of(self, id, &model);
        let at = self.place(id, &model) * asset.global(&model, &held)[node];
        let (_, turn, position) = at.to_scale_rotation_translation();
        Some((position.to_array(), crate::Rotation::from_quat(turn)))
    }

    /// The file of a model; none when the game made up `asset`.
    pub(crate) fn asset(&self, model: &Model) -> Option<&std::sync::Arc<Asset>> {
        self.parts.models.get(model.asset)?.as_ref()
    }

    /// Advances clips by one step.
    pub(crate) fn animate(&mut self) {
        // Only what plays is copied: a scene of still models costs nothing here.
        let playing: Vec<(crate::Id, Model)> = self
            .ecs
            .query::<(hecs::Entity, &Model)>()
            .iter()
            .filter(|(_, model)| model.clip.is_some() || !model.layers.is_empty())
            .filter_map(|(entity, model)| Some((self.named(entity)?, model.clone())))
            .collect();
        self.count("animated", playing.len());
        for (id, mut model) in playing {
            let elapsed = |m: &Model| (m.time, m.fade.as_ref().map(|f| f.elapsed));
            let was = elapsed(&model);
            let Some(asset) = self.asset(&model) else {
                continue;
            };
            let seconds = f64::from(self.time_scale()) / 60.0;
            // A clip that is not there stays as it is, and `describe` says why.
            if model.clip.as_ref().is_some_and(|c| asset.clip(c).is_some()) {
                model.advance(seconds);
            }
            let layered = !model.layers.is_empty() && seconds != 0.0;
            if layered {
                for layer in &mut model.layers {
                    let duration = asset.clip(&layer.clip).map(|c| c.duration);
                    layer.advance(seconds, duration.unwrap_or(f32::INFINITY));
                }
                model.layers.retain(|l| !l.leaving || l.shown > 0.0);
            }
            if layered || was != elapsed(&model) {
                self.set(id, model);
            }
        }
    }

    /// Where an object's model is drawn.
    pub(crate) fn place(&self, id: crate::Id, model: &Model) -> glam::Mat4 {
        let crate::Pos(at) = self.get(id).unwrap_or_default();
        let turn = self.get::<crate::Rotation>(id).unwrap_or_default().quat();
        glam::Mat4::from_scale_rotation_translation(
            model.size(),
            turn,
            glam::Vec3::from(at) + turn * glam::Vec3::from(model.offset),
        )
    }

    /// The box around an object's model as it is posed now.
    pub(crate) fn bounds(&self, id: crate::Id) -> Option<[[f32; 3]; 2]> {
        let model = self.get::<Model>(id)?;
        let place = self.place(id, &model);
        let mut min = glam::Vec3::MAX;
        let mut max = glam::Vec3::MIN;
        let held = crate::ragdoll::of(self, id, &model);
        let posed = self.asset(&model)?.pose_held(&model, &held);
        for v in posed.iter().flatten() {
            let p = place.transform_point3(v.position);
            (min, max) = (min.min(p), max.max(p));
        }
        Some([min.to_array(), max.to_array()])
    }
}

#[cfg(test)]
pub(crate) fn sheet(
    wrap: gltf::texture::WrappingMode,
    both_sides: bool,
    scale: [f32; 3],
    cutout: Option<f32>,
) -> Vec<u8> {
    sheet_with(wrap, both_sides, scale, |text| {
        if let Some(cutoff) = cutout {
            text["materials"][0]["alphaMode"] = "MASK".into();
            text["materials"][0]["alphaCutoff"] = cutoff.into();
        }
    })
}

/// The same GLB after `edit` changed its text.
#[cfg(test)]
pub(crate) fn sheet_with(
    wrap: gltf::texture::WrappingMode,
    both_sides: bool,
    scale: [f32; 3],
    edit: impl FnOnce(&mut Value),
) -> Vec<u8> {
    use serde_json::json;
    let mut image = vec![];
    let mut encoder = png::Encoder::new(&mut image, 2, 1);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 64])
        .unwrap();
    writer.finish().unwrap();
    let corners = [
        [-1.0f32, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
    ];
    let positions = corners.iter().flat_map(|[x, y]| [*x, *y, 0.0]);
    let uvs = corners.iter().flat_map(|[x, y]| [x + 1.0, 1.0 - y]);
    let mut data: Vec<u8> = positions.chain(uvs).flat_map(f32::to_le_bytes).collect();
    data.extend(&image);
    data.resize(data.len().next_multiple_of(4), 0);
    let mut text = json!({
        "asset": {"version": "2.0"},
        "nodes": [{"mesh": 0, "scale": scale}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "material": 0}]}],
        "materials": [{
            "doubleSided": both_sides,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}
        }],
        "textures": [{"source": 0, "sampler": 0}],
        "samplers": [{"wrapS": wrap.as_gl_enum(), "wrapT": wrap.as_gl_enum()}],
        "images": [{"bufferView": 2, "mimeType": "image/png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 6, "type": "VEC3",
             "min": [-1, -1, 0], "max": [1, 1, 0]},
            {"bufferView": 1, "componentType": 5126, "count": 6, "type": "VEC2"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 72},
            {"buffer": 0, "byteOffset": 72, "byteLength": 48},
            {"buffer": 0, "byteOffset": 120, "byteLength": image.len()}
        ],
        "buffers": [{"byteLength": data.len()}]
    });
    edit(&mut text);
    let mut text = text.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut glb = b"glTF".to_vec();
    let word = |glb: &mut Vec<u8>, v: usize| glb.extend((v as u32).to_le_bytes());
    word(&mut glb, 2);
    word(&mut glb, 28 + text.len() + data.len());
    word(&mut glb, text.len());
    glb.extend(b"JSON");
    glb.extend(&text);
    word(&mut glb, data.len());
    glb.extend(b"BIN\0");
    glb.extend(&data);
    glb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_chooses_texture_edges_and_sides() {
        use gltf::texture::WrappingMode;
        for (mode, wrap) in [
            (WrappingMode::Repeat, wgpu::AddressMode::Repeat),
            (WrappingMode::ClampToEdge, wgpu::AddressMode::ClampToEdge),
            (
                WrappingMode::MirroredRepeat,
                wgpu::AddressMode::MirrorRepeat,
            ),
        ] {
            for both_sides in [false, true] {
                let asset = load(&sheet(mode, both_sides, [1.0; 3], None)).unwrap();
                assert_eq!(asset.textures[0].wrap, [wrap; 2]);
                assert_eq!(asset.parts[0].both_sides, both_sides);
            }
        }
    }

    #[test]
    fn a_broken_file_says_what_is_wrong() {
        type Edit = fn(&mut Value);
        let edited =
            |edit: Edit| sheet_with(gltf::texture::WrappingMode::Repeat, false, [1.0; 3], edit);
        let fails = |glb: &[u8], reason: &str| {
            let error = load(glb).err().unwrap_or_default();
            assert!(error.contains(reason), "`{error}` lacks `{reason}`");
        };
        let whole = edited(|_| {});
        for size in 0..whole.len() {
            let cut = &whole[..size];
            fails(cut, if size < 4 { "not a GLB" } else { "cut short" });
        }
        let mut header = whole.clone();
        header[8..12].fill(0);
        fails(&header, "header is damaged");
        // A short file whose header agrees with its size.
        let mut short = whole[..whole.len() - 8].to_vec();
        let size = (short.len() as u32).to_le_bytes();
        short[8..12].copy_from_slice(&size);
        fails(&short, "BIN");
        fails(b"\x89PNG\r\n", "not a GLB");
        let edits: [(Edit, &str); 6] = [
            (
                |t| t["bufferViews"][2]["byteLength"] = 9999.into(),
                "buffer view 2",
            ),
            (|t| t["accessors"][0]["count"] = 7.into(), "accessor 0"),
            (|t| t["accessors"][1]["count"] = 0.into(), "accessor 1"),
            (
                |t| t["buffers"][0]["byteLength"] = 9999.into(),
                "9999 bytes",
            ),
            (|t| t["nodes"][0]["mesh"] = 5.into(), "nodes[0].mesh"),
            (|t| t["nodes"] = Value::Array(vec![]), "no mesh"),
        ];
        for (edit, reason) in edits {
            fails(&edited(edit), reason);
        }
    }

    #[test]
    fn a_mirrored_part_keeps_its_front() {
        for (node, scale) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            let glb = sheet(
                gltf::texture::WrappingMode::Repeat,
                false,
                [node, 1.0, 1.0],
                None,
            );
            let model = Model {
                scale,
                ..Model::new(0)
            };
            let posed = load(&glb).unwrap().pose(&model);
            for [a, b, c] in posed[0].as_chunks::<3>().0 {
                let [p, q, r] = [a, b, c].map(|v| v.position * scale);
                let front = (q - p).cross(r - p);
                assert!(front.dot(a.normal * scale) > 0.0, "{node} {scale}");
            }
        }
    }

    #[test]
    fn a_file_chooses_what_alpha_cuts() {
        for (cutout, cutoff) in [(None, 0.0), (Some(0.2), 0.2)] {
            let glb = sheet(gltf::texture::WrappingMode::Repeat, false, [1.0; 3], cutout);
            assert_eq!(load(&glb).unwrap().parts[0].cutoff, cutoff);
        }
    }

    #[test]
    fn normals_follow_uneven_scale_and_survive_joints_that_cancel() {
        let glb = sheet(
            gltf::texture::WrappingMode::Repeat,
            false,
            [2.0, 1.0, 1.0],
            None,
        );
        let mut asset = load(&glb).unwrap();
        let slanted = Vec3::new(1.0, 0.0, 1.0).normalize();
        let part = &mut Arc::get_mut(&mut asset).unwrap().parts[0];
        for v in &mut part.vertices {
            v.normal = slanted;
        }
        let seen = |asset: &Asset| asset.pose(&Model::new(0))[0][0].normal;
        let tilted = Vec3::new(0.5, 0.0, 1.0).normalize();
        assert!(seen(&asset).abs_diff_eq(tilted, 1e-5), "{}", seen(&asset));

        // Two joints that turn opposite ways, half each.
        let asset = Arc::get_mut(&mut asset).unwrap();
        let back = Mat4::from_rotation_y(std::f32::consts::PI);
        asset.skins = vec![vec![(0, Mat4::IDENTITY), (0, back)]];
        asset.parts[0].skin = Some(0);
        for v in &mut asset.parts[0].vertices {
            (v.joints, v.weights) = ([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0]);
        }
        assert!(seen(asset).length() > 0.99, "{}", seen(asset));

        // A joint shrunk to hide its part barely counts at a small weight.
        let turned = Mat4::from_rotation_y(1.5) * Mat4::from_scale(Vec3::splat(0.01));
        asset.skins = vec![vec![(0, Mat4::IDENTITY), (0, turned)]];
        asset.rest[0].2 = Vec3::ONE;
        for v in &mut asset.parts[0].vertices {
            v.weights = [0.9, 0.1, 0.0, 0.0];
        }
        assert!(seen(asset).dot(slanted) > 0.98, "{}", seen(asset));
    }

    #[test]
    fn a_clip_starts_at_its_first_key_and_splines_curve() {
        let track = |times: &[f32]| Track {
            node: 0,
            step: false,
            cubic: false,
            times: times.to_vec(),
            values: Values::Translation(vec![Vec3::ZERO; times.len()]),
        };
        let mut tracks = [track(&[0.5, 1.5]), track(&[0.75, 1.0])];
        assert_eq!(from_zero(&mut tracks), 1.0);
        assert_eq!(tracks[1].times, [0.25, 0.5]);
        // Keys 0 and 1 with flat tangents ease in and out; a tangent bends the way.
        let flat = [0.0f32, 0.0, 0.0, 0.0, 1.0, 0.0];
        assert_eq!(spline(&flat, 0, 1, 0.25, 2.0), 0.15625);
        let bent = [0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0];
        assert_eq!(spline(&bent, 0, 1, 0.5, 2.0), 0.25);
    }

    #[test]
    fn playback_modes_wrap_time() {
        assert_eq!(Playback::Once.time(1.75, 1.), 1.);
        assert_eq!(Playback::Loop.time(1.75, 1.), 0.75);
        assert_eq!(Playback::PingPong.time(1.75, 1.), 0.25);
    }

    #[test]
    fn a_fade_starts_at_the_old_pose_and_ends_at_the_new_one() {
        let asset = load(include_bytes!("../fixtures/clips.glb")).unwrap();
        let points = |m: &Model| -> Vec<Vec3> {
            asset.pose(m).iter().flatten().map(|v| v.position).collect()
        };
        let same = |a: &[Vec3], b: &[Vec3]| a.iter().zip(b).all(|(a, b)| a.abs_diff_eq(*b, 1e-4));
        let mut old = Model::new(0).play("turn");
        old.time = 0.3;
        old.speed = 0.0;
        let mut fading = old.clone().fade_to("reach", 0.5);
        fading.time = 0.5;
        let mut new = Model::new(0).play("reach");
        new.time = 0.5;
        assert!(!same(&points(&old), &points(&new)), "the clips differ");
        assert!(same(&points(&fading), &points(&old)));
        for _ in 0..15 {
            fading.advance(1.0 / 60.0);
        }
        assert!(!same(&points(&fading), &points(&old)) && !same(&points(&fading), &points(&new)));
        for _ in 0..16 {
            fading.advance(1.0 / 60.0);
        }
        assert!(fading.fade.is_none() && same(&points(&fading), &points(&new)));
        assert!(fading.fade_to("reach", 0.5).fade.is_none());
    }

    #[test]
    fn a_layer_moves_only_its_part_of_the_body_and_leaves_at_the_end() {
        let asset = load(include_bytes!("../fixtures/clips.glb")).unwrap();
        let bones = |m: &Model| asset.global(m, &[]);
        let same = |a: Mat4, b: Mat4| a.abs_diff_eq(b, 1e-4);
        // `turn` moves bone 2, under 1, and `reach` moves both.
        let mut whole = Model::new(0).play("reach");
        whole.time = 0.5;
        let shown = |bone: &str, clip: &str| {
            let mut model = whole.clone().over(Layer::new(bone, clip));
            (model.layers[0].shown, model.layers[0].time) = (1.0, 0.3);
            bones(&model)
        };
        let (plain, turned) = (bones(&whole), shown("2", "turn"));
        assert!(same(plain[1], turned[1]) && !same(plain[2], turned[2]));
        // Without keys for its place, the bone keeps the one of the clip under it.
        assert!(plain[2].w_axis.abs_diff_eq(turned[2].w_axis, 1e-4));
        // On another bone, or on none, it changes nothing.
        for bone in ["3", "missing"] {
            assert!(same(plain[2], shown(bone, "turn")[2]), "{bone}");
        }

        let mut w = crate::World::default();
        let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
        let id = w.spawn((crate::Pos::default(), model));
        let layers = |w: &crate::World| w.get::<Model>(id).unwrap().layers;
        let over = |w: &mut crate::World, layer: Layer| {
            let model = w.get::<Model>(id).unwrap().over(layer);
            w.set(id, model);
        };
        let looped = Layer {
            playback: Playback::Loop,
            ..Layer::new("2", "turn")
        };
        for _ in 0..600 {
            over(&mut w, looped.clone());
            w.animate();
        }
        // Asked for again on every step, it is one, and it stays.
        assert_eq!((layers(&w).len(), layers(&w)[0].shown), (1, 1.0));
        over(&mut w, Layer::new("2", "reach"));
        assert!(layers(&w).len() == 2 && layers(&w)[0].leaving);
        for _ in 0..600 {
            w.animate();
        }
        assert!(layers(&w).is_empty(), "both are gone");
        // A bone moved by code is found where it was put.
        let at = |w: &crate::World| w.bone(id, "2").unwrap().0;
        let before = at(&w);
        let model = w.get::<Model>(id).unwrap();
        let bend = Bend {
            shift: [0.0, 1.0, 0.0],
            ..Bend::new("2")
        };
        w.set(id, model.bend(bend.clone()).bend(bend));
        assert_eq!(w.get::<Model>(id).unwrap().bends.len(), 1);
        assert_ne!(at(&w), before);
        assert!(w.bone(id, "nobody").is_none());
    }

    #[test]
    #[ignore = "a measure, not a check: run with --release --nocapture"]
    fn skin_time() {
        let mut asset = load(include_bytes!("../fixtures/clips.glb")).unwrap();
        for part in &mut Arc::get_mut(&mut asset).unwrap().parts {
            let one = part.indices.clone();
            while part.indices.len() < 15_000 {
                part.indices.extend_from_slice(&one);
            }
            let one = part.vertices.clone();
            while part.vertices.len() < 5_000 {
                part.vertices.extend_from_slice(&one);
            }
        }
        for count in [2, 10, 50] {
            let models: Vec<_> = (0..count)
                .map(|i| {
                    let mut model = Model::new(0).play("turn");
                    model.time = f64::from(i) * 0.01;
                    model
                })
                .collect();
            for on in [false, true] {
                let start = std::time::Instant::now();
                for _ in 0..50 {
                    std::hint::black_box(crate::threads::map(on, &models, |m| asset.pose(m)));
                }
                let each = start.elapsed().as_secs_f64() * 20.0;
                println!("{count} models, every core {on}: {each:.2} ms a frame");
            }
        }
    }

    #[test]
    fn a_file_paints_its_glow_and_is_mixed_only_when_seen_through() {
        use serde_json::json;
        let loaded = |edit: fn(&mut Value)| {
            let wrap = gltf::texture::WrappingMode::Repeat;
            load(&sheet_with(wrap, false, [1.0; 3], edit)).unwrap()
        };
        let asset = loaded(|t| {
            t["materials"][0]["alphaMode"] = json!("BLEND");
            t["materials"][0]["emissiveFactor"] = json!([0.5, 1, 0]);
            t["materials"][0]["emissiveTexture"] = json!({"index": 0});
        });
        let part = &asset.parts[0];
        assert_eq!((part.glow, part.cutoff), ([0.0; 3], -1.0));
        let made = &asset.take_images()[asset.textures[part.shine.unwrap()].image];
        // Made again from the pictures that are kept, it is the same.
        assert_eq!(
            asset.take_images()[asset.textures[part.shine.unwrap()].image].rgba,
            made.rgba
        );
        // Half the light of red looks like 188; the blue is not of this glow.
        assert_eq!(made.rgba, [188, 0, 0, 255, 0, 0, 0, 255]);
        // Without its picture nothing of it is seen through.
        let asset = loaded(|t| {
            t["materials"][0] = json!({"alphaMode": "BLEND"});
        });
        assert_eq!((asset.parts[0].cutoff, asset.parts[0].shine), (0.0, None));
    }

    #[test]
    fn a_file_says_how_its_surface_shines() {
        use serde_json::json;
        let loaded = |edit: fn(&mut Value)| {
            let wrap = gltf::texture::WrappingMode::Repeat;
            load(&sheet_with(wrap, false, [1.0; 3], edit)).unwrap()
        };
        // Silent about it, it is matte and no metal.
        let part = &loaded(|_| {}).parts[0];
        assert_eq!((part.metal, part.roughness, part.finish), (0.0, 1.0, None));
        let asset = loaded(|t| {
            let pbr = &mut t["materials"][0]["pbrMetallicRoughness"];
            pbr["metallicRoughnessTexture"] = json!({"index": 0});
            t["materials"][0]["occlusionTexture"] = json!({"index": 0, "strength": 0.5});
        });
        // With a map and no number, the map says.
        assert_eq!((asset.parts[0].metal, asset.parts[0].roughness), (1.0, 1.0));
        let made = &asset.take_images()[asset.textures[asset.parts[0].finish.unwrap()].image];
        // Made again from the pictures that are kept, it is the same.
        assert_eq!(
            asset.take_images()[asset.textures[asset.parts[0].finish.unwrap()].image].rgba,
            made.rgba
        );
        // Its texels are red and blue: open and neither rough nor metal, then half
        // shaded and all metal.
        assert_eq!(made.rgba, [255, 0, 0, 255, 127, 0, 255, 255]);

        let shade = Image {
            width: 1,
            height: 1,
            rgba: vec![55, 0, 0, 255],
        };
        assert_eq!(finish(None, Some((&shade, 1.0))).rgba, [55, 255, 255, 255]);
        assert_eq!(finish(None, Some((&shade, 0.5))).rgba, [155, 255, 255, 255]);
    }
}

#[cfg(all(test, feature = "models"))]
mod mesh_tests {
    use super::Mesh;
    use crate::*;
    use serde_json::json;

    /// A square 8 wide on the ground, facing up.
    fn floor() -> Mesh {
        Mesh {
            positions: vec![
                [-4.0, 0.0, -4.0],
                [-4.0, 0.0, 4.0],
                [4.0, 0.0, 4.0],
                [4.0, 0.0, -4.0],
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        }
    }

    #[test]
    fn a_wrong_mesh_is_refused_and_tells_why() {
        let mut w = World::default();
        for (change, why) in [
            (
                Mesh {
                    indices: vec![],
                    ..floor()
                },
                "three indices",
            ),
            (
                Mesh {
                    indices: vec![0, 1],
                    ..floor()
                },
                "three indices",
            ),
            (
                Mesh {
                    indices: vec![0, 1, 4],
                    ..floor()
                },
                "index 4",
            ),
            (
                Mesh {
                    uvs: vec![[0.0; 2]],
                    ..floor()
                },
                "1 uvs",
            ),
            (
                Mesh {
                    positions: vec![[f32::NAN; 3]; 4],
                    ..floor()
                },
                "finite",
            ),
        ] {
            let Err(error) = w.add_mesh(&change) else {
                panic!("{why} was taken");
            };
            assert!(error.contains(why), "{error}");
        }
    }

    #[cfg(feature = "physics")]
    #[test]
    fn a_made_mesh_stops_what_falls_and_is_there_after_a_load() {
        let mut g = Game::new().saves("test").setup(crate::lit).setup(|w| {
            w.gravity = [0.0, -9.8, 0.0];
            let floor = w.add_mesh(&floor()).unwrap();
            let solid = (Solid, Collider::mesh(&floor));
            w.spawn((
                Name("floor".into()),
                Pos::default(),
                floor,
                solid.0,
                solid.1,
            ));
            let shape = Shape::Box([1.0; 3]);
            w.spawn((
                Name("box".into()),
                Pos([0.0, 3.0, 0.0]),
                shape,
                Collider::from(shape),
                Body::new(1.0),
            ));
        });
        g.handle(&json!({"op": "step", "n": 180}));
        let height = |g: &mut Game| g.world.find::<(Body, Pos)>()[0].1.1.0[1];
        let y = height(&mut g);
        assert!((y - 0.5).abs() < 0.05, "{y}");
        let saved = g.snapshot().unwrap();
        g.restore(&saved).unwrap();
        g.handle(&json!({"op": "step", "n": 30}));
        let after = height(&mut g);
        assert!((after - y).abs() < 0.05, "{after}");
        assert_eq!(g.world.find::<(Model, Pos)>().len(), 1);
        // The same model, two metres down: what was on it falls there.
        let model = g.world.find::<(Model, Pos)>()[0].1.0.clone();
        let mut lower = floor();
        lower.positions.iter_mut().for_each(|p| p[1] = -2.0);
        g.world.set_mesh(&model, &lower).unwrap();
        g.handle(&json!({"op": "step", "n": 180}));
        let below = height(&mut g);
        assert!((below + 1.5).abs() < 0.05, "{below}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_made_mesh_is_drawn() {
        let world = crate::render::tests::world(|w| {
            (w.camera.eye, w.camera.target) = ([0.0, 6.0, -6.0], [0.0; 3]);
            let floor = w.add_mesh(&floor()).unwrap();
            w.spawn((Pos::default(), floor, Color([0.0, 1.0, 0.0])));
        });
        let [[r, g, _]] = crate::render::tests::look(&world, [[50, 50]]);
        assert!(g > 100 && r < 60, "{r} {g}");
    }
}
