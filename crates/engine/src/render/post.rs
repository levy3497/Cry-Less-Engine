//! Glow around what is bright and smooth edges: the scene is drawn into an image
//! of its own, and from it into the target.

/// What the scene of the realistic look is drawn in: light past white is kept.
pub(super) const WIDE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Half, a quarter, and so on: the glow spreads as far as the smallest.
const LEVELS: usize = 4;

/// The steps of the glow, which draw in the format of the scene.
struct Glow {
    bright: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
}

struct Images {
    size: (u32, u32),
    wide: bool,
    scene: wgpu::TextureView,
    glow: [wgpu::TextureView; LEVELS],
}

pub(super) struct Post {
    format: wgpu::TextureFormat,
    /// For a narrow scene and for a wide one.
    glows: [Glow; 2],
    finish: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    images: Option<Images>,
}

impl Post {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("../post.wgsl"));
        let pipeline = |entry, blend, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("whole"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        blend,
                        ..format.into()
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let add = wgpu::BlendState {
            color: add,
            alpha: add,
        };
        let glows = [format, WIDE].map(|format| Glow {
            bright: pipeline("bright", None, format),
            down: pipeline("down", None, format),
            up: pipeline("up", Some(add), format),
        });
        Self {
            format,
            glows,
            finish: pipeline("finish", None, format),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            images: None,
        }
    }

    /// Where the scene is drawn before `run`.
    pub fn scene(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
        wide: bool,
    ) -> wgpu::TextureView {
        if self
            .images
            .as_ref()
            .is_none_or(|i| (i.size, i.wide) != (size, wide))
        {
            let image = |halved: usize| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width: (size.0 >> halved).max(1),
                        height: (size.1 >> halved).max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: if wide { WIDE } else { self.format },
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                texture.create_view(&Default::default())
            };
            self.images = Some(Images {
                size,
                wide,
                scene: image(0),
                glow: std::array::from_fn(|i| image(i + 1)),
            });
        }
        let images = self.images.as_ref().expect("just made");
        images.scene.clone()
    }

    /// From the image of `scene` to `target`.
    pub fn run(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        sky: &crate::Sky,
    ) {
        let Some(images) = &self.images else { return };
        let [bloom, exposure] =
            [sky.bloom, sky.exposure].map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
        let smooth = f32::from(u8::from(sky.smooth));
        let with = [bloom, smooth, exposure, 0.0];
        let glows = &self.glows[usize::from(images.wide)];
        queue.write_buffer(&self.uniform, 0, &super::bytes(&with));
        let mut pass = |pipeline: &wgpu::RenderPipeline,
                        entries: &[(u32, wgpu::BindingResource)],
                        to: &wgpu::TextureView,
                        load| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        };
        let from = |view| {
            [
                (0, wgpu::BindingResource::TextureView(view)),
                (1, wgpu::BindingResource::Sampler(&self.sampler)),
            ]
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        // Without bloom its strength is 0, and what the small images hold is not seen.
        if bloom > 0.0 {
            let [scene, sampler] = from(&images.scene);
            let with = (3, self.uniform.as_entire_binding());
            let entries = [scene, sampler, with];
            pass(&glows.bright, &entries, &images.glow[0], clear);
            for i in 1..LEVELS {
                pass(
                    &glows.down,
                    &from(&images.glow[i - 1]),
                    &images.glow[i],
                    clear,
                );
            }
            for i in (1..LEVELS).rev() {
                let load = wgpu::LoadOp::Load;
                pass(&glows.up, &from(&images.glow[i]), &images.glow[i - 1], load);
            }
        }
        let [scene, sampler] = from(&images.scene);
        let glow = (2, wgpu::BindingResource::TextureView(&images.glow[0]));
        let with = (3, self.uniform.as_entire_binding());
        pass(&self.finish, &[scene, sampler, glow, with], target, clear);
    }
}
