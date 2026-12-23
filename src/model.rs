use crate::{
    import::Decoded,
    runtime::{Camera, Mesh, Object, State, Transform, face_normal},
    scene::{Result, error},
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize, Clone, PartialEq)]
pub struct Primitive {
    #[serde(default)]
    pub influences: Vec<([u8; 4], [f32; 4])>,
    #[serde(skip)]
    pub rig: Option<Arc<crate::animation::Rig>>,
    mesh: usize,
    pub vertices: Vec<[f32; 8]>,
    pub indices: Vec<u32>,
    #[serde(default)]
    pub colors: Vec<[f32; 4]>,
    pub color: [f32; 4],
    pub flat: bool,
    /// Index into the textures of the model that decoded it.
    #[serde(default, rename = "texture")]
    image: Option<usize>,
    #[serde(default)]
    double_sided: bool,
    /// Texel alpha below this is not drawn; 0 draws everything.
    #[serde(default)]
    pub cutoff: u8,
    /// Base color image, shared by every primitive that samples it.
    #[serde(skip)]
    pub texture: Option<Arc<Texture>>,
}

#[derive(PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    /// Per axis: 0 repeats, 1 clamps to the edge, 2 mirrors.
    pub wrap: [u8; 2],
    pub rgba: Vec<u8>,
}
#[derive(Deserialize)]
struct Model {
    rig: Option<crate::animation::Rig>,
    nodes: Vec<Node>,
    roots: Vec<usize>,
    primitives: Vec<Primitive>,
    meshes: usize,
    materials: usize,
    #[serde(default)]
    textures: Vec<Size>,
}
#[derive(Deserialize)]
struct Size {
    width: u32,
    height: u32,
    #[serde(default)]
    wrap: [u8; 2],
}
#[derive(Deserialize)]
struct Node {
    skin: Option<usize>,
    mesh: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
    matrix: Option<[f32; 16]>,
}

impl Primitive {
    /// Adds the reverse side, so back-face culling keeps it visible.
    fn mirror(&mut self) {
        let count = self.vertices.len() as u32;
        let back: Vec<_> = self
            .vertices
            .iter()
            .map(|&[x, y, z, u, nx, ny, nz, v]| [x, y, z, u, -nx, -ny, -nz, v])
            .collect();
        self.vertices.extend(back);
        self.colors.extend_from_within(..);
        self.influences.extend_from_within(..);
        let back: Vec<_> = self
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[a, b, c]| [a, c, b].map(|i| i.saturating_add(count)))
            .collect();
        self.indices.extend(back);
    }

    pub fn tint(&self, i: usize) -> [f32; 4] {
        let [r, g, b, _] = self.colors.get(i).copied().unwrap_or([1.; 4]);
        [r * self.color[0], g * self.color[1], b * self.color[2], 1.]
    }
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

pub fn build(id: &str, decoded: impl Into<Decoded>) -> Result<(State, Value)> {
    let Decoded { output, pixels } = decoded.into();
    let model: Model = serde_json::from_value(output).map_err(|_| invalid())?;
    let sizes: Vec<_> = model.textures.iter().map(|s| [s.width, s.height]).collect();
    let mut rest = pixels.as_slice();
    let mut textures = Vec::with_capacity(sizes.len());
    for &Size {
        width,
        height,
        wrap,
    } in &model.textures
    {
        if !(1..=1024).contains(&width)
            || !(1..=1024).contains(&height)
            || wrap.iter().any(|&w| w > 2)
        {
            return Err(invalid());
        }
        let (rgba, after) = rest
            .split_at_checked(width as usize * height as usize * 4)
            .ok_or_else(invalid)?;
        textures.push(Arc::new(Texture {
            width,
            height,
            wrap,
            rgba: rgba.to_vec(),
        }));
        rest = after;
    }
    if !rest.is_empty() {
        return Err(invalid());
    }
    if model.nodes.is_empty()
        || model.meshes > model.primitives.len()
        || model.roots.len() > model.nodes.len()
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
    let rig = if let Some(mut rig) = model.rig {
        let mut stack: Vec<_> = model.roots.iter().map(|&i| (i, None)).collect();
        let mut seen = vec![false; model.nodes.len()];
        while let Some((i, parent)) = stack.pop() {
            let n = model.nodes.get(i).ok_or_else(invalid)?;
            let local = n.local()?;
            transform(local)?;
            if seen[i]
                || n.mesh.is_some()
                    && (n.skin != Some(0)
                        || parent.is_some()
                        || local != Mat4::IDENTITY
                        || !n.children.is_empty())
                || n.mesh.is_none() && n.skin.is_some()
            {
                return Err(invalid());
            }
            seen[i] = true;
            rig.hierarchy.push((i, parent, local));
            stack.extend(n.children.iter().map(|&c| (c, Some(i))));
        }
        if seen.contains(&false)
            || !rig.valid()
            || rig.joints.iter().any(|&j| model.nodes[j].mesh.is_some())
        {
            return Err(invalid());
        }
        Some(Arc::new(rig))
    } else {
        if model.nodes.iter().any(|n| n.skin.is_some()) {
            return Err(invalid());
        }
        None
    };
    let mut samples = Vec::new();
    let mut meshes = Vec::new();
    let mut unique = 0;
    for (i, mut p) in model.primitives.into_iter().enumerate() {
        if let Some(index) = p.image {
            p.texture = Some(textures.get(index).ok_or_else(invalid)?.clone());
        }
        if p.double_sided {
            p.mirror();
        }
        if let Some(rig) = &rig {
            if p.influences.len() != p.vertices.len() {
                return Err(invalid());
            }
            for (j, w) in &mut p.influences {
                let sum: f32 = w.iter().sum();
                if j.iter().any(|&v| v as usize >= rig.joints.len())
                    || w.iter().any(|&x| x < 0.)
                    || !sum.is_finite()
                    || sum <= 0.
                {
                    return Err(invalid());
                }
                for weight in w {
                    *weight /= sum
                }
            }
            p.rig = Some(rig.clone());
            p.pose(None, 0.).ok_or_else(invalid)?;
            for (clip, definition) in rig.clips.iter().enumerate() {
                for time in if clip == 0 {
                    [0., 0.5, 1.]
                } else {
                    [0., definition.duration() * 0.5, definition.duration()]
                } {
                    let posed = p.pose(Some(clip), time).ok_or_else(invalid)?;
                    if clip == 0 && i == 0 {
                        samples.push(json!({"seconds":time,"positions":posed.iter().take(8).map(|v|&v[..3]).collect::<Vec<_>>()}));
                    }
                }
            }
        }
        if (!p.colors.is_empty()
            && (p.colors.len() != p.vertices.len()
                || p.flat
                || p.colors.iter().flatten().any(|c| !(0.0..=1.).contains(c))))
            || p.mesh >= model.meshes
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
            shape: None,
            id: format!("primitive{i}"),
            triangles,
            primitive: Some(Arc::new(p)),
        });
    }
    let mut parts = vec![Vec::new(); model.meshes];
    for (i, m) in meshes.iter().enumerate() {
        parts[m.primitive.as_ref().unwrap().mesh].push(i);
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
        if stack.len() > model.nodes.len() {
            return Err(invalid());
        }
        let Some(slot) = node.mesh else {
            continue;
        };
        mesh_nodes += 1;
        let before = objects.len();
        for &j in &parts[slot] {
            let mesh = &meshes[j];
            total += mesh.triangles.len();
            crate::runtime::budget::check(
                crate::runtime::budget::charge(objects.len() + 1, meshes.len(), unique),
                total,
            )?;
            for &v in mesh.triangles.iter().flatten() {
                let point = world.transform_point3(Vec3::from_array(v));
                min = min.min(point);
                max = max.max(point);
            }
            objects.push(Object {
                model: None,
                from_model: false,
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
    let mut summary = json!({"format":"glb","meshes":model.meshes,"primitives":meshes.len(),
        "materials":model.materials,"mesh_nodes":mesh_nodes,"texture":sizes.first(),"triangles_unique":unique,
        "triangles_instanced":total,"world_bounds":[min.to_array(),max.to_array()]});
    if let Some(rig) = rig {
        let clips: Vec<_> = rig.clips.iter().enumerate().map(|(index, clip)| {
            json!({"index":index,"name":clip.name,"duration_s":clip.duration()})
        }).collect();
        summary["animation"] = json!({"joints":rig.joints.len(),"samples":samples,"clips":clips});
    }
    let state = State {
        color_space: None,
        physics: None,
        resources: vec![],
        playback: Default::default(),
        environment: None,
        program: None,
        id: id.into(),
        objects,
        meshes,
        camera,
        sun: None,
        ambient: None,
        models: Default::default(),
        lights: vec![],
        source_asset: Some(id.into()),
        shown: vec![],
        layers: Default::default(),
        hidden: Default::default(),
    };
    state.validate()?;
    Ok((state, summary))
}

#[cfg(test)]
mod texture_tests {
    use super::*;

    #[test]
    fn each_primitive_gets_its_own_texture_and_pixels_must_match() {
        let primitive = |image: usize| {
            json!({"mesh":0,"vertices":[[0,0,0,0,0,0,0,0],[1,0,0,0,0,0,0,0],[0,1,0,0,0,0,0,0]],
                "indices":[0,1,2],"color":[1,1,1,1],"flat":true,"texture":image})
        };
        let decoded = |second: usize, pixels: usize| crate::import::Decoded {
            output: json!({"rig":null,"nodes":[{"mesh":0}],"roots":[0],"meshes":1,"materials":2,
                "textures":[{"width":1,"height":1},{"width":2,"height":1}],
                "primitives":[primitive(1),primitive(second)]}),
            pixels: (0..pixels as u8).collect(),
        };
        let (state, _) = build("two", decoded(0, 12)).unwrap();
        let seen: Vec<_> = state
            .meshes
            .iter()
            .map(|m| m.primitive.as_ref().unwrap().texture.as_ref().unwrap())
            .map(|t| (t.width, t.rgba[0]))
            .collect();
        assert_eq!(seen, [(2, 4), (1, 0)]);
        for (second, pixels) in [(2, 12), (0, 11), (0, 13)] {
            assert!(build("two", decoded(second, pixels)).is_err());
        }
    }
}
