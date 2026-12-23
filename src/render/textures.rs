//! Base color textures in one storage buffer: a header per slot, then texels.
//! Sampling happens in the shader, so one bind group serves every draw.
use super::*;
use crate::model::Texture;
use std::sync::Arc;

/// Texel bytes a scene may bind, eight 1024x1024 textures.
const BUDGET: usize = 32 << 20;

#[derive(Default)]
pub(super) struct Textures(Vec<(Arc<Texture>, u8)>, bool);

impl Textures {
    pub fn collect(state: &State) -> Result<Self> {
        let mut list: Vec<(Arc<Texture>, u8)> = Vec::new();
        let mut bytes = 0;
        // shortcut: one image under two thresholds is uploaded and counted twice;
        // share the texels if a model ever does that near the budget.
        for (texture, cutoff) in state
            .meshes
            .iter()
            .filter_map(|m| m.primitive.as_ref())
            .filter_map(|p| Some((p.texture.as_ref()?, p.cutoff)))
        {
            if !list
                .iter()
                .any(|(t, c)| Arc::ptr_eq(t, texture) && *c == cutoff)
            {
                bytes += texture.rgba.len();
                list.push((texture.clone(), cutoff));
            }
        }
        if bytes > BUDGET {
            return Err(error(
                "asset_limit",
                "Scene textures exceed 32 MiB",
                "Use fewer or smaller textures",
            ));
        }
        Ok(Self(list, state.linear()))
    }

    /// Value for the W of a vertex tint: 1 is plain, 2 and up select a slot.
    pub fn tag(&self, primitive: &crate::model::Primitive) -> f32 {
        primitive
            .texture
            .as_ref()
            .and_then(|texture| {
                self.0
                    .iter()
                    .position(|(t, c)| Arc::ptr_eq(t, texture) && *c == primitive.cutoff)
            })
            .map_or(1., |slot| 2. + slot as f32)
    }

    fn bytes(&self) -> Vec<u8> {
        let mut offset = self.0.len() as u32 * 4;
        let mut words = Vec::new();
        let mut texels = Vec::new();
        for (t, cutoff) in &self.0 {
            let (levels, chain) = mips(t, self.1);
            let [s, t_axis] = t.wrap.map(u32::from);
            words.extend([
                offset,
                t.width,
                t.height,
                levels | s << 8 | t_axis << 16 | u32::from(*cutoff) << 24,
            ]);
            offset += chain.len() as u32 / 4;
            texels.extend(chain);
        }
        let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        bytes.extend(texels);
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

/// The image followed by each half-size level down to 1x1, a third more bytes.
// shortcut: a 2x2 box filter drops the last row or column of an odd level; use a
// weighted filter if art with odd sizes shows it.
/// sRGB transfer functions on 0..1.
fn decode(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn encode(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }
}

/// With `linear`, color channels are averaged as light; alpha never is.
fn mips(texture: &Texture, linear: bool) -> (u32, Vec<u8>) {
    let (mut width, mut height) = (texture.width as usize, texture.height as usize);
    let mut chain = texture.rgba.clone();
    let (mut start, mut levels) = (0, 1);
    while width > 1 || height > 1 {
        let (w, h) = ((width / 2).max(1), (height / 2).max(1));
        let next = chain.len();
        for y in 0..h {
            for x in 0..w {
                for channel in 0..4 {
                    let four: [u8; 4] = std::array::from_fn(|i| {
                        let sx = (2 * x + (i & 1)).min(width - 1);
                        let sy = (2 * y + (i >> 1)).min(height - 1);
                        chain[start + (sy * width + sx) * 4 + channel]
                    });
                    chain.push(if linear && channel < 3 {
                        let light: f32 = four.iter().map(|&v| decode(f32::from(v) / 255.)).sum();
                        (encode(light / 4.) * 255. + 0.5) as u8
                    } else {
                        ((four.iter().map(|&v| u32::from(v)).sum::<u32>() + 2) / 4) as u8
                    });
                }
            }
        }
        (width, height, start) = (w, h, next);
        levels += 1;
    }
    (levels, chain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mips_average_down_to_one_texel() {
        let texture = Texture {
            width: 4,
            height: 2,
            wrap: [0; 2],
            rgba: [[0u8; 4], [200; 4]].repeat(4).concat(),
        };
        let (_, linear) = mips(&texture, true);
        // Half the light of 0 and 200 is 146, not 100; alpha stays an average.
        assert_eq!(linear[32..], [146, 146, 146, 100].repeat(3));
        let (levels, chain) = mips(&texture, false);
        assert_eq!(levels, 3);
        assert_eq!(chain.len(), (8 + 2 + 1) * 4);
        assert_eq!(chain[32..], [100; 12]);
    }
}
