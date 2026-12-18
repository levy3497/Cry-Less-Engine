use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;

const MAX_BYTES: usize = 65536;
pub const MAX_OBJECTS: usize = 32;
type Result<T> = std::result::Result<T, Value>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub id: String,
    pub camera: Camera,
    pub objects: Vec<Object>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub fov_y_degrees: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub id: String,
    pub transform: Transform,
}

#[derive(Serialize, Deserialize)]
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
    state: State,
    #[serde(default)]
    ops: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Add { object: Object },
    Remove { id: String },
    Transform { id: String, transform: Transform },
    Camera { camera: Camera },
}

fn invalid(code: &str, cause: &str) -> Value {
    json!({"code":code,"cause":cause,"action":"Check schema 1, IDs and bounds in docs/SCENES.md"})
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

impl State {
    pub(crate) fn validate(&self) -> Result<()> {
        if !valid_id(&self.id) || self.objects.len() > MAX_OBJECTS {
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
        for (index, object) in self.objects.iter().enumerate() {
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
        self.validate()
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
            return Err(invalid("input_limit", "Request exceeds 65536 bytes"));
        }
        let request: Request = serde_json::from_slice(&bytes).map_err(|e| {
            let mut err = invalid(
                "invalid_json",
                "Expected a complete scene request with known fields and types",
            );
            err["line"] = json!(e.line());
            err["column"] = json!(e.column());
            err
        })?;
        if request.schema != 1 {
            return Err(invalid("schema", "Expected schema 1"));
        }
        if request.ops.len() > 128 {
            return Err(invalid("input_limit", "At most 128 operations per request"));
        }
        let mut state = request.state;
        state.validate()?;
        for (i, op) in request.ops.into_iter().enumerate() {
            state.apply(op).map_err(|mut e| {
                e["operation_index"] = json!(i);
                e
            })?;
        }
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
                camera: Camera {
                    position: [0., 3.1, 5.4],
                    target: [0.; 3],
                    fov_y_degrees: 40.,
                },
                objects: vec![Object {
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
