//! Ready shapes: a short form for common meshes, expanded to triangles on read.
use super::*;

const MAX_SIZE: f32 = 2000.;
const SEGMENTS: u32 = 16;
type Faces = Vec<[[f32; 3]; 3]>;

#[derive(Clone, PartialEq)]
pub enum Form {
    Box([f32; 3]),
    Plane([f32; 2]),
    Sphere { radius: f32, segments: Option<u32> },
}

#[derive(Clone, PartialEq)]
pub struct Shape {
    pub form: Form,
    pub center: Option<[f32; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    id: String,
    #[serde(default, deserialize_with = "explicit")]
    triangles: Option<Faces>,
    #[serde(rename = "box")]
    cuboid: Option<[f32; 3]>,
    plane: Option<[f32; 2]>,
    sphere: Option<f32>,
    segments: Option<u32>,
    center: Option<[f32; 3]>,
}

fn explicit<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Faces>, D::Error> {
    super::triangles(d).map(Some)
}

impl TryFrom<Wire> for Mesh {
    type Error = &'static str;
    fn try_from(w: Wire) -> std::result::Result<Self, Self::Error> {
        let sphere = w.sphere.map(|radius| Form::Sphere {
            radius,
            segments: w.segments,
        });
        let mut forms = [w.cuboid.map(Form::Box), w.plane.map(Form::Plane), sphere]
            .into_iter()
            .flatten();
        let form = forms.next();
        let extra = forms.next().is_some()
            || w.segments.is_some() && w.sphere.is_none()
            || w.center.is_some() && form.is_none()
            || w.triangles.is_some() == form.is_some();
        if extra {
            return Err(
                "a mesh needs exactly one of triangles, box, plane or sphere; segments is for sphere and center for shapes",
            );
        }
        Ok(Mesh {
            primitive: None,
            shape: form.map(|form| Shape {
                form,
                center: w.center,
            }),
            id: w.id,
            triangles: w.triangles.unwrap_or_default(),
        })
    }
}

impl Serialize for Mesh {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("id", &self.id)?;
        match &self.shape {
            None => map.serialize_entry("triangles", &self.triangles)?,
            Some(shape) => {
                match &shape.form {
                    Form::Box(size) => map.serialize_entry("box", size)?,
                    Form::Plane(size) => map.serialize_entry("plane", size)?,
                    Form::Sphere { radius, segments } => {
                        map.serialize_entry("sphere", radius)?;
                        if let Some(n) = segments {
                            map.serialize_entry("segments", n)?;
                        }
                    }
                }
                if let Some(center) = &shape.center {
                    map.serialize_entry("center", center)?;
                }
            }
        }
        map.end()
    }
}

/// Reads a mesh list and expands its shapes. Expansion stops once the scene is
/// over its byte budget, so a short document cannot allocate without bound;
/// validation then reports `asset_limit`.
pub(crate) fn meshes<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Mesh>, D::Error> {
    let mut meshes: Vec<Mesh> = records(d)?;
    let count = meshes.len();
    let mut faces = 0usize;
    for mesh in &mut meshes {
        if budget::charge(0, count, faces) > budget::limits().bytes {
            break;
        }
        if let Some(shape) = mesh.shape.as_ref().filter(|s| s.valid()) {
            mesh.triangles = shape.triangles();
        }
        faces += mesh.triangles.len();
    }
    Ok(meshes)
}

impl Shape {
    pub fn valid(&self) -> bool {
        let size = |v: &f32| *v > 0. && *v <= MAX_SIZE;
        match &self.form {
            Form::Box(s) => s.iter().all(size),
            Form::Plane(s) => s.iter().all(size),
            Form::Sphere { radius, segments } => {
                size(radius) && (3..=64).contains(&segments.unwrap_or(SEGMENTS))
            }
        }
    }

    // Counter-clockwise seen from outside.
    fn triangles(&self) -> Faces {
        let c = self.center.unwrap_or([0.; 3]);
        let mut faces = Vec::new();
        let mut quad = |[a, b, d, e]: [[f32; 3]; 4]| faces.extend([[a, b, d], [a, d, e]]);
        match &self.form {
            Form::Box(size) => {
                let [x0, y0, z0] = std::array::from_fn(|i| c[i] - size[i] / 2.);
                let [x1, y1, z1] = std::array::from_fn(|i| c[i] + size[i] / 2.);
                quad([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]]);
                quad([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]]);
                quad([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]]);
                quad([[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]]);
                quad([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]]);
                quad([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]]);
            }
            Form::Plane([width, depth]) => {
                let (x0, x1) = (c[0] - width / 2., c[0] + width / 2.);
                let (z0, z1) = (c[2] - depth / 2., c[2] + depth / 2.);
                let y = c[1];
                faces.push([[x0, y, z0], [x1, y, z1], [x1, y, z0]]);
                faces.push([[x0, y, z0], [x0, y, z1], [x1, y, z1]]);
            }
            Form::Sphere { radius, segments } => {
                let around = segments.unwrap_or(SEGMENTS);
                let rings = (around / 2).max(2);
                let point = |ring: u32, step: u32| {
                    use std::f32::consts::{PI, TAU};
                    let down = PI * ring as f32 / rings as f32;
                    let turn = TAU * (step % around) as f32 / around as f32;
                    let flat = if ring == rings { 0. } else { down.sin() };
                    [
                        c[0] + radius * flat * turn.sin(),
                        c[1] + radius * down.cos(),
                        c[2] + radius * flat * turn.cos(),
                    ]
                };
                for ring in 0..rings {
                    for step in 0..around {
                        let [a, b] = [point(ring, step), point(ring + 1, step)];
                        let [d, e] = [point(ring + 1, step + 1), point(ring, step + 1)];
                        if ring + 1 < rings {
                            faces.push([a, b, d]);
                        }
                        if ring > 0 {
                            faces.push([a, d, e]);
                        }
                    }
                }
            }
        }
        faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> std::result::Result<Vec<Mesh>, String> {
        meshes(&mut serde_json::Deserializer::from_str(json)).map_err(|e| e.to_string())
    }

    #[test]
    fn shapes_face_outwards_and_save_short() {
        let text = r#"[{"id":"a","box":[2.0,4.0,6.0],"center":[1.0,0.0,0.0]},{"id":"b","sphere":2.0,"segments":8},{"id":"c","plane":[2.0,2.0]},{"id":"d","sphere":1.0}]"#;
        let list = read(text).unwrap();
        assert_eq!(serde_json::to_string(&list).unwrap(), text);
        let counts: Vec<_> = list.iter().map(|m| m.triangles.len()).collect();
        assert_eq!(counts, [12, 48, 2, 224]);
        for (mesh, center) in list
            .iter()
            .zip([[1., 0., 0.], [0.; 3], [0., -1., 0.], [0.; 3]])
        {
            for &face in &mesh.triangles {
                let normal = face_normal(face).expect("valid face");
                let out: f32 = (0..3)
                    .map(|i| normal[i] * ((face[0][i] + face[1][i] + face[2][i]) / 3. - center[i]))
                    .sum();
                assert!(out > 0., "{}", mesh.id);
            }
        }
    }

    #[test]
    fn a_box_matches_the_triangles_it_replaces() {
        let list = read(r#"[{"id":"a","box":[0.6,0.7,0.6],"center":[0,0.35,0]}]"#).unwrap();
        assert_eq!(
            list[0].triangles[..2],
            [
                [[-0.3, 0.7, 0.3], [0.3, 0.7, 0.3], [0.3, 0.7, -0.3]],
                [[-0.3, 0.7, 0.3], [0.3, 0.7, -0.3], [-0.3, 0.7, -0.3]],
            ]
        );
        assert_eq!(list[0].triangles[4][0], [-0.3, 0.0, 0.3]);
    }

    #[test]
    fn bad_shapes_are_rejected() {
        for bad in [
            r#"[{"id":"a","cylinder":1}]"#,
            r#"[{"id":"a"}]"#,
            r#"[{"id":"a","box":[1,1,1],"sphere":1}]"#,
            r#"[{"id":"a","box":[1,1,1],"triangles":[]}]"#,
            r#"[{"id":"a","box":[1,1,1],"segments":8}]"#,
            r#"[{"id":"a","triangles":[],"center":[0,0,0]}]"#,
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
        for bad in [
            r#""box":[0,1,1]"#,
            r#""box":[1,-1,1]"#,
            r#""plane":[2001,1]"#,
            r#""sphere":0"#,
            r#""sphere":-1"#,
            r#""sphere":1,"segments":2"#,
            r#""sphere":1,"segments":65"#,
        ] {
            let mut state = Runtime::orbit().state;
            state.meshes = read(&format!(r#"[{{"id":"a",{bad}}}]"#)).unwrap();
            assert_eq!(
                state.validate().unwrap_err()["code"],
                "invalid_mesh",
                "{bad}"
            );
        }
    }

    #[test]
    fn many_shapes_hit_the_budget() {
        let one = r#"{"id":"a","sphere":1,"segments":64}"#;
        let list = read(&format!("[{}{one}]", format!("{one},").repeat(999))).unwrap();
        // Expansion stopped early instead of building four million faces.
        assert!(list.iter().any(|m| m.triangles.is_empty()));
        let mut state = Runtime::orbit().state;
        state.meshes = list
            .into_iter()
            .enumerate()
            .map(|(i, mut m)| {
                m.id = format!("m{i}");
                m
            })
            .collect();
        assert_eq!(state.validate().unwrap_err()["code"], "asset_limit");
    }
}
