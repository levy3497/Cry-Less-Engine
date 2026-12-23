use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;

const MAX_BYTES: usize = 65536;
pub mod budget;
pub mod materials;
pub mod models;
pub mod shapes;
type Result<T> = std::result::Result<T, Value>;

// Derived struct visitors also accept positional sequences. Delegate only
// maps, keeping field order out of the protocol and detecting duplicates.
pub(crate) fn named<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<T, D::Error> {
    struct Record<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Record<T> {
        type Value = T;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a named JSON object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            map: A,
        ) -> std::result::Result<T, A::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Record(std::marker::PhantomData))
}

pub(crate) fn records<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
    struct Named<T>(#[serde(deserialize_with = "named")] T);
    Ok(Vec::<Named<T>>::deserialize(d)?
        .into_iter()
        .map(|v| v.0)
        .collect())
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finish {
    pub rgb: [u8; 3],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checker: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub cast: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub receive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unlit: bool,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "records"
    )]
    pub layers: Vec<materials::Layer>,
}

pub(crate) fn yes() -> bool {
    true
}
pub(crate) fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub floor: bool,
    #[serde(default)]
    pub palette: std::collections::BTreeMap<String, Finish>,
    #[serde(default)]
    pub assignments: std::collections::BTreeMap<String, String>,
    /// Assignments that came from a model and are not written back.
    #[serde(skip)]
    pub derived: std::collections::BTreeSet<String>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "physics_config"
    )]
    pub physics: Option<Box<crate::physics::Config>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<Box<Environment>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<crate::project::Binding>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub playback: std::collections::BTreeMap<String, Playback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Box<crate::actions::Program>>,
    #[serde(skip)]
    pub source_asset: Option<String>,
    /// Lines the running program shows now. Never part of a saved scene.
    #[serde(skip)]
    pub shown: Vec<crate::text::Text>,
    /// Clips the running program mixes now. Never part of a saved scene.
    #[serde(skip)]
    pub layers: std::collections::BTreeMap<String, Vec<crate::animation::Layer>>,
    /// Objects the running program took out. Never part of a saved scene.
    #[serde(skip)]
    pub hidden: std::collections::BTreeSet<String>,
    pub id: String,
    #[serde(deserialize_with = "named")]
    pub camera: Camera,
    /// Space the lighting is computed in; absent means sRGB, as always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_space: Option<ColorSpace>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "sun"
    )]
    pub sun: Option<Sun>,
    /// Light that reaches every face, in place of the default 0.18.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient: Option<[f32; 3]>,
    /// Point lights without shadows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "records")]
    pub lights: Vec<Light>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[serde(deserialize_with = "models::models")]
    pub models: std::collections::BTreeMap<String, models::Model>,
    #[serde(deserialize_with = "records")]
    pub objects: Vec<Object>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "shapes::meshes")]
    pub meshes: Vec<Mesh>,
}

fn physics_config<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Box<crate::physics::Config>>, D::Error> {
    named(d).map(Some)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sun {
    pub direction: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadows: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSpace {
    Srgb,
    Linear,
}

pub const MAX_LIGHTS: usize = 4;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    /// Distance at which the light ends.
    pub range: f32,
}

fn sun<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Sun>, D::Error> {
    named(d).map(Some)
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(try_from = "shapes::Wire")]
pub struct Mesh {
    pub primitive: Option<std::sync::Arc<crate::model::Primitive>>,
    /// The short form the triangles came from, kept so that saving writes it.
    pub shape: Option<shapes::Shape>,
    pub id: String,
    pub triangles: Vec<[[f32; 3]; 3]>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub fov_y_degrees: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Debug)]
pub enum Material {
    FurShell,
    FurCards,
    Panel,
}

fn material<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Material>, D::Error> {
    Material::deserialize(d).map(Some)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "mesh_id"
    )]
    pub mesh: Option<String>,
    /// A reusable definition that supplies the mesh, finish and collider.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "mesh_id"
    )]
    pub model: Option<String>,
    #[serde(skip)]
    pub from_model: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "material"
    )]
    pub material: Option<Material>,
    #[serde(
        default,
        skip_serializing_if = "Transform::is_default",
        deserialize_with = "named"
    )]
    pub transform: Transform,
}

/// Omitted parts mean no translation, no rotation and unit scale.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transform {
    #[serde(skip_serializing_if = "zero")]
    pub position: [f32; 3],
    #[serde(skip_serializing_if = "zero")]
    pub rotation_degrees: [f32; 3],
    #[serde(skip_serializing_if = "unit")]
    pub scale: [f32; 3],
}
// Bits, not values: -0.0 is written back as it was.
fn zero(v: &[f32; 3]) -> bool {
    v.iter().all(|x| x.to_bits() == 0)
}
fn unit(v: &[f32; 3]) -> bool {
    *v == [1.; 3]
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            position: [0.; 3],
            rotation_degrees: [0.; 3],
            scale: [1.; 3],
        }
    }
}
impl Transform {
    fn is_default(&self) -> bool {
        zero(&self.position) && zero(&self.rotation_degrees) && unit(&self.scale)
    }
}

/// An edit names only what changes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    position: Option<[f32; 3]>,
    rotation_degrees: Option<[f32; 3]>,
    scale: Option<[f32; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u32,
    #[serde(deserialize_with = "named")]
    state: State,
    #[serde(default)]
    #[serde(deserialize_with = "records")]
    ops: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Operation {
    Add {
        #[serde(deserialize_with = "named")]
        object: Object,
    },
    Remove {
        id: String,
    },
    Transform {
        id: String,
        #[serde(deserialize_with = "named")]
        transform: Change,
    },
    Camera {
        #[serde(deserialize_with = "named")]
        camera: Camera,
    },
}

fn invalid(code: &str, cause: &str) -> Value {
    json!({"code":code,"cause":cause,"action":"Check schema 1, IDs and bounds in docs/referencia/cenas.md"})
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn bounded(v: [f32; 3], min: f32, max: f32) -> bool {
    v.iter().all(|x| (min..=max).contains(x))
}

// The compact input is only a transport encoding. Both forms go through
// validate_meshes, including the aggregate face limit and finite bounds.
fn triangles<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<[[f32; 3]; 3]>, D::Error> {
    use serde::de::{SeqAccess, Visitor, value::SeqAccessDeserializer};
    struct Faces;
    impl<'de> Visitor<'de> for Faces {
        type Value = Vec<[[f32; 3]; 3]>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("triangle array or f32le: base64")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            Deserialize::deserialize(SeqAccessDeserializer::new(seq))
        }
        fn visit_str<E: serde::de::Error>(self, text: &str) -> std::result::Result<Self::Value, E> {
            decode_faces(text).map_err(|(reason, _)| E::custom(reason))
        }
    }
    d.deserialize_any(Faces)
}

fn decode_faces(text: &str) -> std::result::Result<Vec<[[f32; 3]; 3]>, (&'static str, usize)> {
    use base64::{Engine, prelude::BASE64_STANDARD};
    let encoded = text.strip_prefix("f32le:").ok_or(("missing_prefix", 0))?;
    let (chunks, tail) = encoded.as_bytes().as_chunks::<48>();
    if !tail.is_empty() {
        return Err(("incomplete_triangle", chunks.len()));
    }
    let mut faces = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let mut bytes = [0; 36];
        if BASE64_STANDARD.decode_slice(chunk, &mut bytes) != Ok(36) {
            return Err(("invalid_base64", index));
        }
        let (words, _) = bytes.as_chunks::<4>();
        faces.push(std::array::from_fn(|i| {
            std::array::from_fn(|j| f32::from_le_bytes(words[3 * i + j]))
        }));
    }
    Ok(faces)
}

// On a rejected document only. Never dispatch the diagnostic Value map:
// a map can collapse duplicate keys, unlike typed deserialization.
pub(crate) fn explain_encoding(input: &[u8], error: &mut Value) {
    let Ok(doc) = serde_json::from_slice::<Value>(input) else {
        return;
    };
    let Some(meshes) = doc.pointer("/state/meshes").and_then(Value::as_array) else {
        return;
    };
    for (i, m) in meshes.iter().enumerate() {
        if let Some(text) = m["triangles"].as_str()
            && let Err((reason, index)) = decode_faces(text)
        {
            error["cause"] = json!("Malformed packed triangle data");
            error["action"] = json!("Use f32le: and 48 standard Base64 characters per triangle");
            error["stage"] = json!("input");
            error["reason"] = json!(reason);
            error["mesh_index"] = json!(i);
            error["triangle_index"] = json!(index);
            if let Some(id) = m["id"].as_str().filter(|id| valid_id(id)) {
                error["asset_id"] = json!(id);
            }
            break;
        }
    }
}

fn mesh_id<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

fn asset_error(code: &str, id: &str, cause: &str) -> Value {
    let mut e = invalid(code, cause);
    if valid_id(id) {
        e["asset_id"] = json!(id);
    }
    e
}

// Choose a stable origin for all cyclic permutations. Promote before
// subtraction and multiplication, then round only the unit normal.
pub(crate) fn face_normal(mut face: [[f32; 3]; 3]) -> Option<[f32; 3]> {
    if !face.iter().all(|&point| bounded(point, -1000., 1000.)) {
        return None;
    }
    let mut first = 0;
    for i in 1..3 {
        if face[i] < face[first] {
            first = i;
        }
    }
    face.rotate_left(first);
    let [a, b, c] = face.map(|point| point.map(f64::from));
    let [x, y, z] = std::array::from_fn(|i| b[i] - a[i]);
    let [u, v, w] = std::array::from_fn(|i| c[i] - a[i]);
    let n = [y * w - z * v, z * u - x * w, x * v - y * u];
    let length2 = n.iter().map(|v| v * v).sum::<f64>();
    if length2 < 1e-12 {
        return None;
    }
    let length = length2.sqrt();
    Some(n.map(|v| (v / length) as f32))
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Playback {
    pub clip: crate::animation::ClipId,
    #[serde(
        default,
        skip_serializing_if = "crate::animation::PlaybackMode::is_default"
    )]
    pub mode: crate::animation::PlaybackMode,
    pub phase_ticks: u32,
    pub rate: f32,
}
impl State {
    pub fn linear(&self) -> bool {
        self.color_space == Some(ColorSpace::Linear)
    }

    pub fn large(&self) -> bool {
        self.objects.len() > 512 || self.meshes.len() > 512 || self.faces() > 4096
    }
    pub fn faces(&self) -> usize {
        self.meshes.iter().map(|m| m.triangles.len()).sum()
    }
    pub fn assets(&self, prepared: bool) -> Vec<Value> {
        self.asset_page(prepared, 0, 512)
    }
    pub fn asset_page(&self, prepared: bool, offset: usize, limit: usize) -> Vec<Value> {
        let mut counts = std::collections::HashMap::new();
        for id in self.objects.iter().filter_map(|o| o.mesh.as_deref()) {
            *counts.entry(id).or_insert(0usize) += 1;
        }
        self.meshes
            .iter()
            .skip(offset)
            .take(limit)
            .map(|mesh| {
                let references = counts.get(mesh.id.as_str()).copied().unwrap_or_default();
                let status = if prepared && references > 0 {
                    "prepared"
                } else {
                    "loaded"
                };
                json!({
                    "id":mesh.id, "kind":"mesh", "triangles":mesh.triangles.len(),
                    "references":references, "status":status
                })
            })
            .collect()
    }

    fn validate_meshes(&self) -> Result<()> {
        budget::check(
            budget::charge(self.objects.len(), self.meshes.len(), self.faces()),
            0,
        )?;
        let mut names = std::collections::HashSet::new();
        for m in &self.meshes {
            if !valid_id(&m.id) || !names.insert(&m.id) {
                return Err(asset_error(
                    "invalid_asset_id",
                    &m.id,
                    "Expected a valid unique mesh ID",
                ));
            }
            if m.shape.as_ref().is_some_and(|s| !s.valid()) {
                return Err(asset_error(
                    "invalid_mesh",
                    &m.id,
                    "Shape needs sizes above 0 up to 2000 and segments 3 to 64",
                ));
            }
            if m.triangles.is_empty() {
                return Err(asset_error("invalid_mesh", &m.id, "Mesh is empty"));
            }
            for (index, &face) in m.triangles.iter().enumerate() {
                if face_normal(face).is_none() {
                    let mut e = asset_error(
                        "invalid_mesh",
                        &m.id,
                        "Triangle outside bounds or degenerate",
                    );
                    e["triangle_index"] = json!(index);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(config) = &self.physics {
            crate::physics::validate(self, config)?;
        }
        if let Some(sun) = &self.sun {
            let length_squared: f32 = sun.direction.iter().map(|x| x * x).sum();
            if !(1e-12..=1e12).contains(&length_squared)
                || !bounded(sun.color, 0., 1.)
                || !(0.0..=10000.).contains(&sun.intensity)
            {
                return Err(invalid(
                    "invalid_sun",
                    "Use direction length 1e-6 to 1e6, RGB 0 to 1 and intensity 0 to 10000",
                ));
            }
        }
        if self.ambient.is_some_and(|c| !bounded(c, 0., 1.))
            || self.lights.len() > MAX_LIGHTS
            || !self.lights.iter().all(|light| {
                bounded(light.position, -1000., 1000.)
                    && bounded(light.color, 0., 1.)
                    && (0.0..=100.).contains(&light.intensity)
                    && light.range > 0.
                    && light.range <= 1000.
            })
        {
            return Err(invalid(
                "invalid_light",
                "Use ambient RGB 0 to 1 and up to 4 lights: position within 1000, RGB 0 to 1, intensity 0 to 100, range above 0 up to 1000",
            ));
        }
        if self.program.as_ref().is_some_and(|p| !p.valid(self)) {
            return Err(crate::diagnostic::EngineError::InvalidProgram.into());
        }
        if let Some(program) = &self.program {
            crate::text::check(&program.texts, &program.sensors, &program.saves())?;
        }
        if let Some(env) = &self.environment {
            let ids = self
                .objects
                .iter()
                .map(|o| &o.id)
                .collect::<std::collections::HashSet<_>>();
            if env.palette.len() > materials::MAX_MATERIALS
                || env.palette.iter().any(|(key, finish)| {
                    !valid_id(key)
                        || finish.layers.len() + usize::from(finish.checker) > materials::MAX_LAYERS
                        || finish.layers.iter().any(|l| !l.valid())
                })
                || env
                    .assignments
                    .iter()
                    .any(|(id, key)| !ids.contains(id) || !env.palette.contains_key(key))
            {
                return Err(invalid(
                    "invalid_material",
                    "Check palette names and entity assignments",
                ));
            }
        }
        self.validate_meshes()?;
        let animated: std::collections::HashMap<_, _> = self
            .meshes
            .iter()
            .filter_map(|mesh| {
                let rig = mesh.primitive.as_ref()?.rig.as_deref()?;
                Some((mesh.id.as_str(), rig))
            })
            .collect();
        let mut matched = 0;
        for object in &self.objects {
            let player = self.playback.get(&object.id);
            let rig = object.mesh.as_deref().and_then(|mesh| animated.get(mesh));
            if let Some(player) = player {
                matched += 1;
                if !rig.is_some_and(|rig| rig.clip_index(&player.clip).is_some())
                    || !(0.0..=16.0).contains(&player.rate)
                {
                    return Err(invalid(
                        "invalid_animation",
                        "Check entity, clip and playback rate",
                    ));
                }
            } else if matches!(
                object.material,
                Some(Material::FurShell | Material::FurCards)
            ) && rig.is_none()
            {
                return Err(invalid("invalid_animation", "Fur requires a skinned mesh"));
            }
        }
        if matched != self.playback.len() {
            return Err(invalid(
                "invalid_animation",
                "Playback must reference an existing entity",
            ));
        }

        self.validate_objects()
    }

    fn validate_objects(&self) -> Result<()> {
        if !valid_id(&self.id) {
            return Err(invalid("invalid_scene", "Invalid scene ID"));
        }
        self.validate_camera()?;
        budget::Index::build(self).map(|_| ())
    }
    fn validate_camera(&self) -> Result<()> {
        let c = self.camera;
        if !valid_camera(c) {
            return Err(invalid(
                "invalid_camera",
                "Check camera bounds, horizontal direction and vertical field of view",
            ));
        }
        Ok(())
    }
    fn index(&self, id: &str) -> Result<usize> {
        self.objects
            .iter()
            .position(|o| o.id == id)
            .ok_or_else(|| invalid("not_found", "Object ID does not exist"))
    }

    fn apply(&mut self, op: Operation, index: &mut budget::Index) -> Result<()> {
        match op {
            Operation::Add { mut object } => {
                self.apply_model(&mut object, "object")?;
                index.admit(std::slice::from_ref(&object))?;
                self.objects.push(object)
            }
            Operation::Remove { id } => {
                let i = self.index(&id)?;
                index.remove(&self.objects.remove(i));
            }
            Operation::Transform { id, transform } => {
                let i = self.index(&id)?;
                let mut next = self.objects[i].transform.clone();
                next.position = transform.position.unwrap_or(next.position);
                next.rotation_degrees = transform.rotation_degrees.unwrap_or(next.rotation_degrees);
                next.scale = transform.scale.unwrap_or(next.scale);
                budget::validate_transform(&next)?;
                self.objects[i].transform = next;
            }
            Operation::Camera { camera } => {
                self.camera = camera;
                self.validate_camera()?;
            }
        }
        Ok(())
    }
    pub(crate) fn edited(&self, ops: Vec<Operation>) -> Result<Self> {
        let mut candidate = self.clone();
        candidate.apply_batch(ops)?;
        candidate.expand()?;
        candidate.validate()?;
        Ok(candidate)
    }

    fn apply_batch(&mut self, ops: Vec<Operation>) -> Result<()> {
        if ops.len() > 128 {
            return Err(invalid("input_limit", "At most 128 operations per request"));
        }
        if ops.is_empty() {
            return Ok(());
        }
        let mut index = budget::Index::build(self)?;
        for (i, op) in ops.into_iter().enumerate() {
            self.apply(op, &mut index).map_err(|mut e| {
                e["operation_index"] = json!(i);
                e
            })?;
        }
        Ok(())
    }
}

pub struct Runtime {
    pub state: State,
    orbit: bool,
}

impl Runtime {
    // The only mutable state is private to this request until all edits pass.
    pub fn read(source: impl Read) -> Result<Self> {
        let mut bytes = Vec::new();
        source
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| invalid("input", "Could not read standard input"))?;
        if bytes.len() > MAX_BYTES {
            let mut e = invalid("input_limit", "Request exceeds 65536 bytes");
            e["action"] = json!(
                "Compact JSON, encode triangles with f32le: or reduce ops. See docs/referencia/cenas.md"
            );
            return Err(e);
        }
        let mut parser = serde_json::Deserializer::from_slice(&bytes);
        let request: Request = named(&mut parser)
            .and_then(|request| parser.end().map(|_| request))
            .map_err(|e| {
                let mut err = invalid(
                    "invalid_json",
                    "Expected a complete scene request with known fields and types",
                );
                explain_encoding(&bytes, &mut err);
                err["line"] = json!(e.line());
                err["column"] = json!(e.column());
                err
            })?;
        if request.schema != 1 {
            return Err(invalid("schema", "Expected schema 1"));
        }
        let mut state = request.state;
        state.expand()?;
        state.validate()?;
        state.apply_batch(request.ops)?;
        state.expand()?;
        state.validate()?;
        Ok(Self {
            state,
            orbit: false,
        })
    }

    pub fn orbit() -> Self {
        let mut runtime = Self {
            orbit: true,
            state: State {
                color_space: None,
                physics: None,
                resources: vec![],
                playback: Default::default(),
                environment: None,
                program: None,
                id: "orbit".into(),
                sun: None,
                ambient: None,
                models: Default::default(),
                lights: vec![],
                source_asset: None,
                shown: vec![],
                layers: Default::default(),
                hidden: Default::default(),
                camera: Camera {
                    position: [0., 3.1, 5.4],
                    target: [0.; 3],
                    fov_y_degrees: 40.,
                },
                meshes: vec![],
                objects: vec![Object {
                    mesh: None,
                    model: None,
                    from_model: false,
                    material: Some(Material::Panel),
                    id: "cube".into(),
                    transform: Transform {
                        position: [0.; 3],
                        rotation_degrees: [0.; 3],
                        scale: [1.; 3],
                    },
                }],
            },
        };
        runtime.prepare(0);
        runtime
    }

    pub fn prepare(&mut self, index: u32) {
        if self.orbit {
            let yaw = 0.58 + index as f32 * 0.005;
            self.state.camera.position = [5.4 * yaw.sin(), 3.1, 5.4 * yaw.cos()];
        }
    }
}

pub fn valid_camera(c: Camera) -> bool {
    let horizontal = (c.position[0] - c.target[0]).hypot(c.position[2] - c.target[2]);
    !(!bounded(c.position, -1000., 1000.)
        || !bounded(c.target, -1000., 1000.)
        || horizontal < 0.001
        || !(10.0..=120.0).contains(&c.fov_y_degrees))
}

#[cfg(test)]
mod light_tests {
    use super::*;

    #[test]
    fn lights_are_bounded_and_absent_from_older_scenes() {
        let mut state = Runtime::orbit().state;
        let saved = serde_json::to_value(&state).unwrap();
        assert!(saved.get("ambient").is_none() && saved.get("lights").is_none());
        let light = Light {
            position: [0.; 3],
            color: [1.; 3],
            intensity: 1.,
            range: 5.,
        };
        state.lights = vec![light.clone(); MAX_LIGHTS];
        state.ambient = Some([0.; 3]);
        assert!(state.validate().is_ok());
        for bad in [
            Light {
                range: 0.,
                ..light.clone()
            },
            Light {
                intensity: -1.,
                ..light.clone()
            },
            Light {
                color: [2., 0., 0.],
                ..light.clone()
            },
        ] {
            state.lights = vec![bad];
            assert_eq!(state.validate().unwrap_err()["code"], "invalid_light");
        }
        state.lights = vec![light; MAX_LIGHTS + 1];
        assert_eq!(state.validate().unwrap_err()["code"], "invalid_light");
    }
}
