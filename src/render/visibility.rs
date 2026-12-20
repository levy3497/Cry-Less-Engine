use super::*;
use glam::Vec3;
use std::ops::Range;

pub(super) type Draw = (Range<u32>, Range<u32>);

struct Frustum {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    half: [f32; 2],
    margin: [f32; 2],
}
impl Frustum {
    fn new(camera: Camera, aspect: f32) -> Self {
        let eye = Vec3::from(camera.position);
        let forward = (Vec3::from(camera.target) - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let tangent = (camera.fov_y_degrees.to_radians() * 0.5).tan();
        let half = [aspect * tangent, tangent];
        Self {
            eye,
            forward,
            right,
            up: right.cross(forward),
            half,
            margin: half.map(|h| h.hypot(1.)),
        }
    }
    fn intersects(&self, t: &Transform, radius: f32) -> bool {
        let delta = Vec3::from(t.position) - self.eye;
        let z = delta.dot(self.forward);
        let r = radius * Vec3::from(t.scale).max_element() + 0.001;
        z + r >= 0.1
            && delta.dot(self.right).abs() <= z * self.half[0] + r * self.margin[0]
            && delta.dot(self.up).abs() <= z * self.half[1] + r * self.margin[1]
    }
}

pub(super) struct Visibility {
    radii: Vec<f32>,
    pub draws: Vec<Draw>,
    pub count: usize,
}
impl Visibility {
    pub fn new(state: &State, geometry: &Geometry) -> Self {
        let radii = state
            .meshes
            .iter()
            .map(|m| {
                // A bind-pose sphere cannot bound arbitrary joint motion. Never drop these instances.
                let radius = if m.primitive.as_ref().is_some_and(|p| p.rig.is_some()) {
                    f32::INFINITY
                } else {
                    m.triangles
                        .iter()
                        .flatten()
                        .map(|v| Vec3::from(*v).length_squared())
                        .fold(0., f32::max)
                        .sqrt()
                };
                (m.id.as_str(), radius)
            })
            .collect::<std::collections::HashMap<_, _>>();
        Self {
            radii: state
                .objects
                .iter()
                .map(|o| o.mesh.as_deref().map_or(3f32.sqrt(), |id| radii[id]))
                .collect(),
            draws: geometry.draws.clone(),
            count: state.objects.len(),
        }
    }
    pub fn update(&mut self, state: &State, aspect: f32, geometry: &Geometry) {
        let frustum = Frustum::new(state.camera, aspect);
        self.draws.clear();
        self.count = 0;
        // Preserve the procedural floor and the original instance indices. The shadow
        // pass keeps all casters, including those outside the camera frustum.
        self.draws.push((0..3, 0..1));
        for (vertices, instances) in &geometry.draws {
            let cubes = instances.start == 0;
            let slots = if cubes {
                (vertices.start.max(3) - 3) / 36..(vertices.end - 3) / 36
            } else {
                instances.start - 1..instances.end - 1
            };
            let mut start = None;
            for i in slots.clone() {
                let k = i as usize;
                if frustum.intersects(&state.objects[k].transform, self.radii[k]) {
                    self.count += 1;
                    start.get_or_insert(i);
                } else if let Some(a) = start.take() {
                    self.emit(cubes, vertices, a, i);
                }
            }
            if let Some(a) = start {
                self.emit(cubes, vertices, a, slots.end);
            }
        }
    }
    fn emit(&mut self, cubes: bool, vertices: &Range<u32>, a: u32, b: u32) {
        if cubes {
            if a == 0 {
                self.draws[0].0.end = 3 + 36 * b;
            } else {
                self.draws.push((3 + 36 * a..3 + 36 * b, 0..1));
            }
        } else {
            self.draws.push((vertices.clone(), a + 1..b + 1));
        }
    }
}

#[test]
fn culling_preserves_slots_and_camera_changes() {
    let mut s =
        crate::runtime::Runtime::read(include_bytes!("../../examples/scenes/pair.json").as_slice())
            .unwrap()
            .state;
    s.camera.position = [0., 0., 5.];
    s.camera.target = [0.; 3];
    let mut o = s.objects[0].clone();
    s.objects.clear();
    for x in [0., 300., 0.] {
        o.transform.position = [x, 0., 0.];
        s.objects.push(o.clone());
    }
    let g = Geometry::prepare(&s).0;
    let mut v = Visibility::new(&s, &g);
    v.update(&s, 1., &g);
    assert_eq!(v.count, 2);
    assert_eq!(v.draws, vec![(0..39, 0..1), (75..111, 0..1)]);
    s.camera.target = [0., 0., 10.];
    v.update(&s, 1., &g);
    assert_eq!(v.count, 0);
    assert_eq!(v.draws, vec![(0..3, 0..1)]);
}
