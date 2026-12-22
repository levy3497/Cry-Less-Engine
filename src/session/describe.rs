//! What a run shows, as text. It reads the presented state and projects it with
//! the renderer's camera, so it works without a window. Occlusion is ignored.
use crate::{
    runtime::{Object, State},
    text::Text,
};
use glam::{Mat3, Vec3};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub(super) const DEFAULT_PAGE: u32 = 64;
pub(super) const MAX_PAGE: u32 = 128;
const MAX_WARNINGS: usize = 32;
/// Same near plane as the vertex shader.
const NEAR: f32 = 0.1;

/// Object entries of the previous description of a run.
pub(super) type Seen = (String, BTreeMap<String, Value>);

struct View {
    eye: Vec3,
    basis: [Vec3; 3],
    half: [f32; 2],
    size: [f32; 2],
}

impl View {
    fn new(state: &State, (width, height): (u32, u32)) -> Self {
        let eye = Vec3::from(state.camera.position);
        let forward = (Vec3::from(state.camera.target) - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let tangent = (state.camera.fov_y_degrees.to_radians() * 0.5).tan();
        let size = [width.max(1) as f32, height.max(1) as f32];
        Self {
            eye,
            basis: [right, right.cross(forward), forward],
            half: [tangent * size[0] / size[1], tangent],
            size,
        }
    }

    /// Camera space: right, up, depth.
    fn local(&self, world: Vec3) -> Vec3 {
        let delta = world - self.eye;
        Vec3::from(self.basis.map(|axis| delta.dot(axis)))
    }

    fn screen(&self, p: Vec3) -> [f32; 2] {
        let ndc = [p.x / (p.z * self.half[0]), p.y / (p.z * self.half[1])];
        [
            (ndc[0] + 1.) * 0.5 * self.size[0],
            (1. - ndc[1]) * 0.5 * self.size[1],
        ]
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
                if a.z >= NEAR {
                    add(a);
                }
                if (a.z >= NEAR) != (b.z >= NEAR) {
                    add(a.lerp(b, (NEAR - a.z) / (b.z - a.z)));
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

/// World triangles of one object. Skinned meshes use their bind pose.
fn triangles<'a>(
    state: &'a State,
    object: &'a Object,
) -> (Box<dyn Iterator<Item = [Vec3; 3]> + 'a>, bool) {
    let t = &object.transform;
    let [x, y, z] = t.rotation_degrees.map(f32::to_radians);
    let rotation = Mat3::from_rotation_z(z) * Mat3::from_rotation_y(y) * Mat3::from_rotation_x(x);
    let (scale, position) = (Vec3::from(t.scale), Vec3::from(t.position));
    let world = move |v: [f32; 3]| rotation * (Vec3::from(v) * scale) + position;
    let mesh = object
        .mesh
        .as_ref()
        .and_then(|id| state.meshes.iter().find(|m| &m.id == id));
    match mesh {
        Some(mesh) => (
            Box::new(mesh.triangles.iter().map(move |t| t.map(world))),
            mesh.primitive.as_ref().is_some_and(|p| p.rig.is_some()),
        ),
        // The built-in cube spans -1..1. Its eight corners are enough.
        None => (
            Box::new((0..8).map(move |i: u32| {
                [world(std::array::from_fn(|axis| {
                    if i >> axis & 1 == 0 { -1. } else { 1. }
                })); 3]
            })),
            false,
        ),
    }
}

/// How an object is colored, or `None` when nothing declares it.
fn appearance(
    state: &State,
    object: &Object,
    view: Option<&crate::runtime::Presentation>,
) -> Option<(&'static str, Value)> {
    if let Some(environment) = &state.environment
        && let Some(finish) = environment
            .assignments
            .get(&object.id)
            .and_then(|name| environment.palette.get(name))
    {
        return Some(("color", json!(finish.rgb)));
    }
    let material = object.material.or_else(|| {
        view?
            .materials
            .iter()
            .find_map(|(id, material)| (&object.id == id).then_some(*material))
    });
    if let Some(material) = material {
        return Some(("material", json!(material)));
    }
    let id = object.mesh.as_ref()?;
    let primitive = state
        .meshes
        .iter()
        .find(|m| &m.id == id)?
        .primitive
        .as_ref()?;
    let rgb: [u8; 3] = std::array::from_fn(|i| (primitive.color[i] * 255.).round() as u8);
    Some(("color", json!(rgb)))
}

struct Line<'a> {
    text: &'a Text,
    rect: [i32; 4],
    shrunk: bool,
}

fn lines(state: &State, (width, height): (u32, u32)) -> Vec<Line<'_>> {
    state
        .shown
        .iter()
        .map(|text| {
            let placed = crate::text::place(text, width, height);
            Line {
                text,
                rect: [
                    placed.origin[0],
                    placed.origin[1],
                    placed.extent[0],
                    placed.extent[1],
                ],
                shrunk: placed.shrunk,
            }
        })
        .collect()
}

/// The visible lines and their rectangles in pixels.
pub(super) fn texts(state: &State, frame: (u32, u32)) -> Value {
    lines(state, frame)
        .iter()
        .map(|line| json!({"text":line.text.text,"rect":line.rect}))
        .collect()
}

pub(super) struct Request<'a> {
    pub state: &'a State,
    pub view: Option<&'a crate::runtime::Presentation>,
    pub actor: Option<&'a str>,
    pub frame: (u32, u32),
    pub offset: u32,
    pub limit: u32,
    /// Only what differs from the previous description of this run.
    pub changes: bool,
}

/// Fields of one reply. `seen` keeps what the next `changes` request compares.
pub(super) fn describe(request: Request<'_>, run_id: &str, seen: &mut Option<Seen>) -> Value {
    let Request {
        state,
        view,
        actor,
        frame,
        offset,
        limit,
        changes,
    } = request;
    let camera = View::new(state, frame);
    let mut warnings = vec![];
    let mut now = BTreeMap::new();
    let mut entries = vec![];
    for object in &state.objects {
        let (shape, approximate) = triangles(state, object);
        let (placed, rect) = camera.place(camera.bounds(shape));
        let mut entry = Map::new();
        entry.insert("id".into(), json!(object.id));
        entry.insert("view".into(), json!(placed));
        if let Some(rect) = rect {
            entry.insert("rect".into(), json!(rect));
        }
        match appearance(state, object, view) {
            Some((key, value)) => {
                entry.insert(key.into(), value);
            }
            None if placed != "empty" => {
                warnings.push(json!({"code":"no_material","id":object.id}));
            }
            None => {}
        }
        if approximate {
            entry.insert("approximate".into(), json!(true));
        }
        if actor == Some(object.id.as_str()) && matches!(placed, "outside" | "behind") {
            // First, so a long list never hides it.
            warnings.insert(0, json!({"code":"actor_off_camera","id":object.id}));
        }
        let entry = Value::Object(entry);
        now.insert(object.id.clone(), entry.clone());
        entries.push(entry);
    }
    let previous = seen.take().filter(|(run, _)| run == run_id).map(|s| s.1);
    let mut removed = vec![];
    if changes && let Some(previous) = &previous {
        entries.retain(|e| previous.get(e["id"].as_str().unwrap_or_default()) != Some(e));
        removed.extend(previous.keys().filter(|id| !now.contains_key(*id)));
    }
    let lines = lines(state, frame);
    let mut text_warnings = vec![];
    for (i, a) in lines.iter().enumerate() {
        if a.shrunk {
            text_warnings.push(json!({"code":"text_shrunk","text":a.text.text}));
        }
        for b in &lines[i + 1..] {
            let [ax, ay, aw, ah] = a.rect;
            let [bx, by, bw, bh] = b.rect;
            if ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah {
                text_warnings
                    .push(json!({"code":"text_overlap","texts":[a.text.text,b.text.text]}));
            }
        }
    }
    // Text warnings are bounded by the text limit; keep them ahead of objects.
    let at = warnings
        .iter()
        .take_while(|w| w["code"] == "actor_off_camera")
        .count();
    warnings.splice(at..at, text_warnings);
    let total_warnings = warnings.len();
    warnings.truncate(MAX_WARNINGS);
    let total = entries.len();
    let page: Vec<_> = entries
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect();
    let next = offset as usize + page.len();
    let mut data = json!({
        "run_id":run_id,
        "frame_size":[frame.0,frame.1],
        "total":total,
        "objects":page,
        "texts":texts(state, frame),
        "warnings":warnings,
    });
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
    *seen = Some((run_id.to_owned(), now));
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: (u32, u32) = (768, 512);

    /// A camera on +Z looking at a unit cube with a declared color.
    fn scene() -> State {
        let mut state = crate::runtime::Runtime::orbit().state;
        state.camera.position = [0., 0., 10.];
        state.camera.target = [0.; 3];
        state.objects[0].material = Some(crate::runtime::Material::Goal);
        state
    }

    fn line(text: &str, position: [f32; 2]) -> Text {
        serde_json::from_value(json!({"text":text,"position":position})).unwrap()
    }

    fn run(state: &State, seen: &mut Option<Seen>, changes: bool) -> Value {
        let request = Request {
            state,
            view: None,
            actor: Some("cube"),
            frame: FRAME,
            offset: 0,
            limit: DEFAULT_PAGE,
            changes,
        };
        describe(request, "run-1", seen)
    }

    fn codes(data: &Value) -> Vec<&str> {
        data["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["code"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn a_clean_scene_has_a_centred_rectangle_and_no_warnings() {
        let mut state = scene();
        state.shown = vec![line("top", [0.5, 0.1]), line("bottom", [0.5, 0.9])];
        let data = run(&state, &mut None, false);
        assert_eq!(codes(&data), [""; 0]);
        let cube = &data["objects"][0];
        assert_eq!(cube["view"], "inside");
        assert_eq!(cube["material"], "goal");
        let [x, y, w, h]: [i64; 4] = serde_json::from_value(cube["rect"].clone()).unwrap();
        assert!((x + w / 2 - 384).abs() <= 1 && (y + h / 2 - 256).abs() <= 1);
        assert_eq!(w, h);
        assert_eq!(data["texts"][0]["text"], "top");
    }

    #[test]
    fn every_warning_names_its_cause() {
        let mut state = scene();
        state.objects[0].material = None;
        assert_eq!(codes(&run(&state, &mut None, false)), ["no_material"]);

        let mut state = scene();
        state.shown = vec![line("first", [0.5, 0.5]), line("second", [0.5, 0.5])];
        assert_eq!(codes(&run(&state, &mut None, false)), ["text_overlap"]);
        state.shown = vec![line(&"W".repeat(64), [0.5, 0.5])];
        assert_eq!(codes(&run(&state, &mut None, false)), ["text_shrunk"]);

        for (position, view) in [([50., 0., 0.], "outside"), ([0., 0., 20.], "behind")] {
            let mut state = scene();
            state.objects[0].transform.position = position;
            let data = run(&state, &mut None, false);
            assert_eq!(data["objects"][0]["view"], view);
            assert_eq!(codes(&data), ["actor_off_camera"]);
        }
        // Half in frame is still on camera.
        let mut state = scene();
        state.objects[0].transform.position = [6., 0., 0.];
        let data = run(&state, &mut None, false);
        assert_eq!(data["objects"][0]["view"], "partial");
        assert_eq!(codes(&data), [""; 0]);
    }

    #[test]
    fn changes_and_pages_keep_replies_short() {
        let mut state = scene();
        let mut second = state.objects[0].clone();
        second.id = "other".into();
        state.objects.push(second);
        let mut seen = None;
        let first = run(&state, &mut seen, true);
        assert_eq!(first["changes"], false, "nothing to compare with yet");
        assert_eq!(first["total"], 2);
        assert_eq!(run(&state, &mut seen, true)["total"], 0);
        state.objects[1].transform.position = [1., 0., 0.];
        let moved = run(&state, &mut seen, true);
        assert_eq!(moved["objects"][0]["id"], "other");
        assert_eq!(moved["total"], 1);
        state.objects.pop();
        assert_eq!(run(&state, &mut seen, true)["removed"], json!(["other"]));

        state.objects.push(state.objects[0].clone());
        state.objects[1].id = "other".into();
        let request = Request {
            state: &state,
            view: None,
            actor: None,
            frame: FRAME,
            offset: 0,
            limit: 1,
            changes: false,
        };
        let page = describe(request, "run-1", &mut None);
        assert_eq!(
            (page["total"].clone(), page["next_offset"].clone()),
            (json!(2), json!(1))
        );
    }
}
