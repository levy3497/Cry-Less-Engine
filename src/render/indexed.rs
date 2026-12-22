use super::*;
use std::collections::HashMap;

pub(super) struct Primitive {
    // Position + U, normal + V. Only identical attributes can share a vertex.
    pub vertices: Vec<[f32; 8]>,
    pub indices: Vec<u32>,
}

fn invalid() -> Value {
    error(
        "invalid_geometry",
        "Invalid indexed triangle data",
        "Check index ranges, normals and coordinates",
    )
}

impl Primitive {
    pub fn from_faces(faces: &[[[f32; 3]; 3]]) -> Result<Self> {
        let mut slots = HashMap::new();
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for &face in faces {
            let [nx, ny, nz] = face_normal(face).ok_or_else(invalid)?;
            for ([x, y, z], [u, v]) in face.into_iter().zip([[0., 0.], [1., 0.], [0.5, 1.]]) {
                let vertex = [x, y, z, u, nx, ny, nz, v];
                let slot = u32::try_from(vertices.len()).map_err(|_| invalid())?;
                indices.push(*slots.entry(vertex.map(f32::to_bits)).or_insert_with(|| {
                    vertices.push(vertex);
                    slot
                }));
            }
        }
        let mesh = Self { vertices, indices };
        mesh.validate()?;
        Ok(mesh)
    }

    pub fn validate(&self) -> Result<()> {
        if self.indices.is_empty()
            || !self.indices.len().is_multiple_of(3)
            || self
                .indices
                .iter()
                .any(|&i| i as usize >= self.vertices.len())
            || self
                .vertices
                .iter()
                .any(|v| !v.iter().all(|f| f.is_finite()) || v[4..7].iter().all(|&x| x == 0.))
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn bounds(&self) -> Result<[[f32; 3]; 2]> {
        self.validate()?;
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for &index in &self.indices {
            let v = self.vertices[index as usize];
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        Ok([lo, hi])
    }
}

pub(super) fn prepare(
    state: &State,
    textures: &textures::Textures,
    device: &Device,
    queue: &Queue,
) -> Result<(Vec<u8>, Buffer)> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let limits = device.limits();
    let mut base = 0u32;
    let used = state
        .objects
        .iter()
        .filter_map(|o| o.mesh.as_deref())
        .collect::<std::collections::HashSet<_>>();
    for mesh in &state.meshes {
        if !used.contains(mesh.id.as_str()) {
            continue;
        }
        let primitive = match &mesh.primitive {
            Some(p) if !p.flat => Primitive {
                vertices: p.vertices.clone(),
                indices: p.indices.clone(),
            },
            Some(p) => {
                let mut primitive = Primitive::from_faces(&mesh.triangles)?;
                // Flat faces can share positions, but UV seams must stay separate.
                primitive.vertices = primitive
                    .indices
                    .iter()
                    .zip(&p.indices)
                    .map(|(&flat, &source)| {
                        let mut v = primitive.vertices[flat as usize];
                        v[3] = p.vertices[source as usize][3];
                        v[7] = p.vertices[source as usize][7];
                        v
                    })
                    .collect();
                primitive.indices = (0..primitive.vertices.len() as u32).collect();
                primitive
            }
            None => Primitive::from_faces(&mesh.triangles)?,
        };
        primitive.bounds()?;
        for index in primitive.indices {
            indices.extend(base.checked_add(index).ok_or_else(invalid)?.to_le_bytes());
        }
        base = base
            .checked_add(u32::try_from(primitive.vertices.len()).map_err(|_| invalid())?)
            .ok_or_else(invalid)?;
        for (i, vertex) in primitive.vertices.into_iter().enumerate() {
            let color = mesh.primitive.as_ref().map_or([0.; 4], |p| {
                let [r, g, b, _] = p.tint(i);
                [r, g, b, textures.tag(p)]
            });
            vertices.extend(vertex.into_iter().chain(color).flat_map(f32::to_le_bytes));
        }
    }
    if vertices.len() as u64
        > limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size)
        || indices.len() as u64 > limits.max_buffer_size
        || indices.is_empty()
    {
        return Err(invalid());
    }
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("triangle indices"),
        size: indices.len() as u64,
        usage: BufferUsages::INDEX | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, &indices);
    Ok((vertices, buffer))
}
