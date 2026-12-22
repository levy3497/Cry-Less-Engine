//! Text over the finished scene. One instanced quad per run of lit font pixels.
use super::*;
use crate::text::Text;

const SHADER: &str = "
struct Out { @builtin(position) position: vec4f, @location(0) color: vec4f }
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) rect: vec4f,
              @location(1) color: vec4f) -> Out {
    let corner = vec2f(f32((0x32u >> i) & 1u), f32((0x2cu >> i) & 1u));
    return Out(vec4f(mix(rect.xy, rect.zw, corner), 0.0, 1.0), color);
}
@fragment fn fs(in: Out) -> @location(0) vec4f { return in.color; }
";

const STRIDE: u64 = 20;

/// Instance bytes: clip space corners and a color.
fn instances(texts: &[Text], width: u32, height: u32) -> Vec<u8> {
    let (width, height) = (width as i32, height as i32);
    let mut bytes = Vec::new();
    for line in texts {
        let length = line.text.chars().count() as i32;
        // Font pixels scale with the frame, and shrink so the line still fits.
        let unit = ((height + 120) / 240).max(1) * i32::from(line.size);
        let unit = unit.min((width / (length * 8 + 1)).max(1));
        let extent = [length * 8 * unit, 8 * unit];
        let origin: [i32; 2] = std::array::from_fn(|i| {
            let frame = [width, height][i];
            let start = (line.position[i] * frame as f32) as i32 - extent[i] / 2;
            // Room for the shadow keeps a line at the edge whole.
            start.min(frame - extent[i] - unit).max(0)
        });
        // A dark copy one font pixel away keeps any color readable.
        for (shift, color) in [(unit, [0, 0, 0]), (0, line.color)] {
            for (column, c) in line.text.chars().enumerate() {
                let rows = crate::text::glyph(c).unwrap_or_default();
                for (row, mut bits) in rows.into_iter().enumerate() {
                    while bits != 0 {
                        let first = bits.trailing_zeros();
                        let run = (bits >> first).trailing_ones();
                        bits &= !(((1u16 << run) - 1) << first) as u8;
                        let left = origin[0] + shift + (column as i32 * 8 + first as i32) * unit;
                        let top = origin[1] + shift + row as i32 * unit;
                        let x = |px: i32| px as f32 / width as f32 * 2. - 1.;
                        let y = |px: i32| 1. - px as f32 / height as f32 * 2.;
                        for v in [x(left), y(top), x(left + run as i32 * unit), y(top + unit)] {
                            bytes.extend(v.to_le_bytes());
                        }
                        bytes.extend([color[0], color[1], color[2], 255]);
                    }
                }
            }
        }
    }
    bytes
}

pub(super) struct Overlay {
    pipeline: RenderPipeline,
    shown: (Vec<Text>, u32, u32),
    buffer: Option<(Buffer, u32)>,
}

impl Overlay {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("text"),
            source: ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("text"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0 => Float32x4, 1 => Unorm8x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            // Shares the scene pass, always in front of it.
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            shown: Default::default(),
            buffer: None,
        }
    }

    /// Rebuilds only when the lines or the frame size change.
    pub fn update(&mut self, device: &Device, queue: &Queue, texts: &[Text], size: Extent3d) {
        if self.shown.0 == texts && (self.shown.1, self.shown.2) == (size.width, size.height) {
            return;
        }
        self.shown = (texts.to_vec(), size.width, size.height);
        let bytes = instances(texts, size.width, size.height);
        self.buffer = (!bytes.is_empty()).then(|| {
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some("text"),
                size: bytes.len() as u64,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, &bytes);
            (buffer, (bytes.len() as u64 / STRIDE) as u32)
        });
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        if let Some((buffer, count)) = &self.buffer {
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, 0..*count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corners(text: &str, position: [f32; 2], width: u32) -> Vec<[f32; 4]> {
        let line: Text =
            serde_json::from_value(serde_json::json!({"text":text,"position":position,"size":8}))
                .unwrap();
        instances(&[line], width, 480)
            .chunks(STRIDE as usize)
            .map(|chunk| {
                std::array::from_fn(|i| {
                    f32::from_le_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap())
                })
            })
            .collect()
    }

    #[test]
    fn a_long_line_at_a_corner_stays_inside_the_frame() {
        assert!(corners(" ", [0.5, 0.5], 640).is_empty());
        for position in [[0., 0.], [1., 1.]] {
            let rects = corners(&"W".repeat(crate::text::MAX_CHARS), position, 640);
            assert!(!rects.is_empty());
            assert!(rects.iter().flatten().all(|v| (-1.0..=1.0).contains(v)));
        }
    }
}
