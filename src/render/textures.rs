//! Base color textures in one storage buffer: a header per slot, then texels.
//! Sampling happens in the shader, so one bind group serves every draw.
use super::*;
use crate::model::Texture;
use std::sync::Arc;

/// Texel bytes a scene may bind, eight 1024x1024 textures.
const BUDGET: usize = 32 << 20;

#[derive(Default)]
pub(super) struct Textures(Vec<Arc<Texture>>);

impl Textures {
    pub fn collect(state: &State) -> Result<Self> {
        let mut list: Vec<Arc<Texture>> = Vec::new();
        let mut bytes = 0;
        for texture in state
            .meshes
            .iter()
            .filter_map(|m| m.primitive.as_ref()?.texture.as_ref())
        {
            if !list.iter().any(|t| Arc::ptr_eq(t, texture)) {
                bytes += texture.rgba.len();
                list.push(texture.clone());
            }
        }
        if bytes > BUDGET {
            return Err(error(
                "asset_limit",
                "Scene textures exceed 32 MiB",
                "Use fewer or smaller textures",
            ));
        }
        Ok(Self(list))
    }

    /// Value for the W of a vertex tint: 1 is plain, 2 and up select a slot.
    pub fn tag(&self, primitive: &crate::model::Primitive) -> f32 {
        primitive
            .texture
            .as_ref()
            .and_then(|texture| self.0.iter().position(|t| Arc::ptr_eq(t, texture)))
            .map_or(1., |slot| 2. + slot as f32)
    }

    fn bytes(&self) -> Vec<u8> {
        let mut offset = self.0.len() as u32 * 4;
        let mut words = Vec::new();
        for t in &self.0 {
            words.extend([offset, t.width, t.height, 0]);
            offset += t.width * t.height;
        }
        let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        for t in &self.0 {
            bytes.extend_from_slice(&t.rgba);
        }
        // A runtime-sized array needs a minimum binding even when unused.
        bytes.resize(bytes.len().max(16), 0);
        bytes
    }

    pub fn buffer(&self, device: &Device, queue: &Queue) -> Result<Buffer> {
        let bytes = self.bytes();
        let limits = device.limits();
        if bytes.len() as u64
            > limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        {
            return Err(error(
                "asset_limit",
                "Scene textures exceed the device budget",
                "Use fewer or smaller textures",
            ));
        }
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("textures"),
            size: bytes.len() as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, &bytes);
        Ok(buffer)
    }
}
