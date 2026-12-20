use crate::{
    runtime::{Camera, Mesh, Object, State, Transform, face_normal},
    scene::{Result, error},
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize, Clone, PartialEq)]
pub struct Primitive {
    mesh: usize,
    pub vertices: Vec<[f32; 8]>,
    pub indices: Vec<u32>,
    pub color: [f32; 4],
    pub flat: bool,
}
#[derive(Deserialize)]
struct Model {
    nodes: Vec<Node>,
    roots: Vec<usize>,
    primitives: Vec<Primitive>,
    meshes: usize,
    materials: usize,
}
#[derive(Deserialize)]
struct Node {
    mesh: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
    matrix: Option<[f32; 16]>,
}

fn invalid() -> Value {
    error(
        "invalid_model",
        "Unsupported or invalid static model",
        "Check triangle data, hierarchy, TRS and budgets",
    )
}

impl Node {
    fn local(&self) -> Result<Mat4> {
        if let Some(matrix) = self.matrix {
            if self.translation.is_some() || self.scale.is_some() || self.rotation.is_some() {
                return Err(invalid());
            }
            return Ok(Mat4::from_cols_array(&matrix));
        }
        let q = Quat::from_array(self.rotation.unwrap_or([0., 0., 0., 1.]));
        let scale = Vec3::from_array(self.scale.unwrap_or([1.; 3]));
        if (q.length_squared() - 1.).abs() > 0.0001 || scale.min_element() <= 0. {
            return Err(invalid());
        }
        Ok(Mat4::from_scale_rotation_translation(
            scale,
            q.normalize(),
            Vec3::from_array(self.translation.unwrap_or([0.; 3])),
        ))
    }
}

fn transform(world: Mat4) -> Result<Transform> {
    if !world.is_finite() || world.determinant() <= 0. || !world.determinant().is_finite() {
        return Err(invalid());
    }
    let (scale, q, t) = world.to_scale_rotation_translation();
    if !q.is_finite()
        || !Mat4::from_scale_rotation_translation(scale, q, t).abs_diff_eq(world, 0.0001)
    {
        return Err(invalid());
    }
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    Ok(Transform {
        position: t.to_array(),
        rotation_degrees: [x, y, z].map(f32::to_degrees),
        scale: scale.to_array(),
    })
}

pub fn build(id: &str, output: Value) -> Result<(State, Value)> {
    let model: Model = serde_json::from_value(output).map_err(|_| invalid())?;
    if model.nodes.is_empty()
        || model.nodes.len() > 1024
        || model.primitives.len() > 256
        || model.meshes > 256
    {
        return Err(invalid());
    }
    if model
        .nodes
        .iter()
        .any(|n| n.mesh.is_some_and(|id| id >= model.meshes))
    {
        return Err(invalid());
    }
    let mut meshes = Vec::new();
    let mut unique = 0;
    for (i, p) in model.primitives.into_iter().enumerate() {
        if p.mesh >= model.meshes
            || p.indices.is_empty()
            || !p.indices.len().is_multiple_of(3)
            || !p.color.iter().all(|v| (0.0..=1.).contains(v))
            || p.indices.iter().any(|&i| i as usize >= p.vertices.len())
            || p.vertices.iter().any(|v| {
                !v.iter().all(|x| x.is_finite())
                    || (!p.flat
                        && !(0.999..=1.001).contains(&Vec3::new(v[4], v[5], v[6]).length_squared()))
            })
        {
            return Err(invalid());
        }
        let mut triangles = Vec::new();
        for tri in p.indices.as_chunks::<3>().0 {
            let face = std::array::from_fn(|j| {
                let v = p.vertices[tri[j] as usize];
                [v[0], v[1], v[2]]
            });
            face_normal(face).ok_or_else(invalid)?;
            triangles.push(face);
        }
        unique += triangles.len();
        if unique > 32768 {
            return Err(invalid());
        }
        meshes.push(Mesh {
            id: format!("primitive{i}"),
            triangles,
            primitive: Some(Arc::new(p)),
        });
    }
    let mut stack: Vec<_> = model.roots.iter().map(|&i| (i, Mat4::IDENTITY)).collect();
    let mut seen = vec![false; model.nodes.len()];
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    let mut objects = Vec::new();
    let mut total = 0;
    let mut mesh_nodes = 0;
    while let Some((i, parent)) = stack.pop() {
        let node = model.nodes.get(i).ok_or_else(invalid)?;
        if seen[i] {
            return Err(invalid());
        }
        seen[i] = true;
        let world = parent * node.local()?;
        let trs = transform(world)?;
        stack.extend(node.children.iter().rev().map(|&child| (child, world)));
        if stack.len() > 1024 {
            return Err(invalid());
        }
        let Some(slot) = node.mesh else {
            continue;
        };
        mesh_nodes += 1;
        let before = objects.len();
        for (j, mesh) in meshes.iter().enumerate() {
            if mesh.primitive.as_ref().unwrap().mesh != slot {
                continue;
            }
            total += mesh.triangles.len();
            if total > 1_000_000 || objects.len() >= 1024 {
                return Err(invalid());
            }
            for &v in mesh.triangles.iter().flatten() {
                let point = world.transform_point3(Vec3::from_array(v));
                min = min.min(point);
                max = max.max(point);
            }
            objects.push(Object {
                id: format!("node{i}_part{j}"),
                mesh: Some(mesh.id.clone()),
                material: None,
                transform: trs.clone(),
            });
        }
        if before == objects.len() {
            return Err(invalid());
        }
    }
    if objects.is_empty() {
        return Err(invalid());
    }
    let center = (min + max) * 0.5;
    let eye = center + Vec3::Z * ((max - min).length() * 1.5).max(1.);
    let camera = Camera {
        position: eye.to_array(),
        target: center.to_array(),
        fov_y_degrees: 45.,
    };
    let summary = json!({"format":"glb","meshes":model.meshes,"primitives":meshes.len(),
        "materials":model.materials,"mesh_nodes":mesh_nodes,"triangles_unique":unique,
        "triangles_instanced":total,"world_bounds":[min.to_array(),max.to_array()]});
    let state = State {
        id: id.into(),
        objects,
        meshes,
        camera,
        sun: None,
        source_asset: Some(id.into()),
    };
    state.validate()?;
    Ok((state, summary))
}
