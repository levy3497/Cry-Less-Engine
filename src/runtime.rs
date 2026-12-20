use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;

const MAX_BYTES: usize = 65536;
pub const MAX_OBJECTS: usize = 32;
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
pub struct State {
    #[serde(skip)]
    pub source_asset: Option<String>,
    pub id: String,
    #[serde(deserialize_with = "named")]
    pub camera: Camera,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "sun"
    )]
    pub sun: Option<Sun>,
    #[serde(deserialize_with = "records")]
    pub objects: Vec<Object>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "records")]
    pub meshes: Vec<Mesh>,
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

fn sun<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Sun>, D::Error> {
    named(d).map(Some)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesh {
    #[serde(skip)]
    pub primitive: Option<std::sync::Arc<crate::model::Primitive>>,
    pub id: String,
    #[serde(deserialize_with = "triangles")]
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
pub enum Material {
    Asphalt,
    Sidewalk,
    Facade,
    FurShell,
    FurCards,
    Panel,
    Barrier,
    Goal,
}

#[derive(Clone, Copy)]
pub struct Presentation {
    pub highlight: &'static str,
    pub materials: &'static [(&'static str, Material)],
    pub titles: [&'static str; 2],
    pub floor_fill: bool,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "material"
    )]
    pub material: Option<Material>,
    #[serde(deserialize_with = "named")]
    pub transform: Transform,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    pub position: [f32; 3],
    pub rotation_degrees: [f32; 3],
    pub scale: [f32; 3],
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
        transform: Transform,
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

impl State {
    pub fn assets(&self, prepared: bool) -> Vec<Value> {
        self.meshes
            .iter()
            .map(|mesh| {
                let references = self
                    .objects
                    .iter()
                    .filter(|o| o.mesh.as_ref() == Some(&mesh.id))
                    .count();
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
        let imported = self.source_asset.is_some();
        if self.meshes.len() > if imported { 256 } else { 32 }
            || self.meshes.iter().map(|m| m.triangles.len()).sum::<usize>()
                > if imported { 32768 } else { 1024 }
        {
            return Err(invalid(
                "asset_limit",
                "At most 32 meshes and 1024 triangles per scene",
            ));
        }
        for (i, m) in self.meshes.iter().enumerate() {
            if !valid_id(&m.id) || self.meshes[..i].iter().any(|other| other.id == m.id) {
                return Err(asset_error(
                    "invalid_asset_id",
                    &m.id,
                    "Expected a valid unique mesh ID",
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
        self.validate_meshes()?;
        self.validate_objects()
    }

    fn validate_objects(&self) -> Result<()> {
        if !valid_id(&self.id)
            || self.objects.len()
                > if self.source_asset.is_some() {
                    1024
                } else {
                    MAX_OBJECTS
                }
        {
            return Err(invalid(
                "invalid_scene",
                "Invalid scene ID or more than 32 objects",
            ));
        }
        let c = self.camera;
        let horizontal = (c.position[0] - c.target[0]).hypot(c.position[2] - c.target[2]);
        if !bounded(c.position, -1000., 1000.)
            || !bounded(c.target, -1000., 1000.)
            || horizontal < 0.001
            || !(10.0..=120.0).contains(&c.fov_y_degrees)
        {
            return Err(invalid(
                "invalid_camera",
                "Check camera bounds, horizontal direction and vertical field of view",
            ));
        }
        let mut instanced = 0;
        for (index, object) in self.objects.iter().enumerate() {
            if let Some(mesh) = object
                .mesh
                .as_ref()
                .and_then(|id| self.meshes.iter().find(|m| m.id == *id))
            {
                instanced += mesh.triangles.len();
                if instanced > 1_000_000 {
                    return Err(invalid(
                        "invalid_scene",
                        "Instanced triangle budget exceeded",
                    ));
                }
            }
            if let Some(id) = &object.mesh
                && !self.meshes.iter().any(|m| m.id == *id)
            {
                return Err(asset_error(
                    "asset_not_found",
                    id,
                    "Object references an undefined mesh",
                ));
            }
            let t = &object.transform;
            if !valid_id(&object.id)
                || self.objects[..index]
                    .iter()
                    .any(|other| other.id == object.id)
            {
                return Err(invalid("invalid_id", "Object IDs must be valid and unique"));
            }
            if !bounded(t.position, -1000., 1000.)
                || !bounded(t.rotation_degrees, -360., 360.)
                || !bounded(t.scale, 0.001, 100.)
            {
                return Err(invalid(
                    "invalid_transform",
                    "Check position, rotation and positive scale bounds",
                ));
            }
        }
        Ok(())
    }

    fn index(&self, id: &str) -> Result<usize> {
        self.objects
            .iter()
            .position(|o| o.id == id)
            .ok_or_else(|| invalid("not_found", "Object ID does not exist"))
    }

    fn apply(&mut self, op: Operation) -> Result<()> {
        match op {
            Operation::Add { object } => self.objects.push(object),
            Operation::Remove { id } => {
                let i = self.index(&id)?;
                self.objects.remove(i);
            }
            Operation::Transform { id, transform } => {
                let i = self.index(&id)?;
                self.objects[i].transform = transform;
            }
            Operation::Camera { camera } => self.camera = camera,
        }
        self.validate_objects()
    }
    pub(crate) fn edited(&self, ops: Vec<Operation>) -> Result<Self> {
        let mut candidate = self.clone();
        candidate.apply_batch(ops)?;
        Ok(candidate)
    }

    fn apply_batch(&mut self, ops: Vec<Operation>) -> Result<()> {
        if ops.len() > 128 {
            return Err(invalid("input_limit", "At most 128 operations per request"));
        }
        for (i, op) in ops.into_iter().enumerate() {
            self.apply(op).map_err(|mut e| {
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
        state.validate()?;
        state.apply_batch(request.ops)?;
        Ok(Self {
            state,
            orbit: false,
        })
    }

    pub fn orbit() -> Self {
        let mut runtime = Self {
            orbit: true,
            state: State {
                id: "orbit".into(),
                sun: None,
                source_asset: None,
                camera: Camera {
                    position: [0., 3.1, 5.4],
                    target: [0.; 3],
                    fov_y_degrees: 40.,
                },
                meshes: vec![],
                objects: vec![Object {
                    mesh: None,
                    material: None,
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
