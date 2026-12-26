//! `Sky::shafts` in a pass of its own: the light of the air is worked out once
//! for each block of four pixels, then added over the solid things. Drawn inside
//! each object it was paid again by every pixel that was covered later.

use super::post::pipeline;

/// Light past white is kept; in the alpha, how far what was seen is.
const HALF: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(super) struct Mist {
    module: wgpu::ShaderModule,
    gather: wgpu::RenderPipeline,
    /// For the format of the scene last drawn, and whether it had MSAA.
    add: Option<((wgpu::TextureFormat, bool), wgpu::RenderPipeline)>,
    /// From the screen to the world.
    back: wgpu::Buffer,
    half: Option<((u32, u32), wgpu::TextureView)>,
}

/// What a frame hands over: what the objects were lit with, and where they are.
pub(super) struct Lit<'a> {
    pub frame: &'a wgpu::Buffer,
    pub shadows: &'a wgpu::TextureView,
    pub compare: &'a wgpu::Sampler,
    pub lamps: &'a wgpu::Buffer,
    pub reaching: &'a wgpu::Buffer,
    pub layers: &'a wgpu::TextureView,
    pub sampler: &'a wgpu::Sampler,
    pub depth: &'a wgpu::TextureView,
    /// The depth with all its samples, with `Sky::msaa`.
    pub samples: Option<&'a wgpu::TextureView>,
    pub back: glam::Mat4,
}

impl Mist {
    pub fn new(device: &wgpu::Device, module: wgpu::ShaderModule) -> Self {
        Self {
            gather: pipeline(device, &module, "mist", None, HALF),
            module,
            add: None,
            back: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            half: None,
        }
    }

    /// Adds the light of the air over `scene`, `size` large, and mixes it into
    /// `resolve` when it has samples.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::TextureView,
        resolve: Option<&wgpu::TextureView>,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        lit: Lit,
    ) {
        let size = (size.0.div_ceil(2), size.1.div_ceil(2));
        if self.half.as_ref().is_none_or(|(old, _)| *old != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HALF,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            self.half = Some((size, texture.create_view(&Default::default())));
        }
        let made = (format, lit.samples.is_some());
        if self.add.as_ref().is_none_or(|(old, _)| *old != made) {
            let over = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            // The alpha stays: it says how much each pixel mirrors.
            let keep = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            let blend = Some(wgpu::BlendState {
                color: over,
                alpha: keep,
            });
            let many = lit.samples.is_some();
            let entry = if many { "mist_add_many" } else { "mist_add" };
            let count = if many { super::msaa::SAMPLES } else { 1 };
            let add = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some("whole"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        blend,
                        ..format.into()
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            });
            self.add = Some((made, add));
        }
        queue.write_buffer(&self.back, 0, &super::bytes(&lit.back.to_cols_array()));
        let half = &self.half.as_ref().expect("just made").1;
        let add = &self.add.as_ref().expect("just made").1;
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let bind = |layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindGroupEntry]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout,
                entries,
            })
        };
        let view = wgpu::BindingResource::TextureView;
        let back = entry(1, self.back.as_entire_binding());
        let depth = [entry(0, view(lit.depth)), back.clone()];
        let flat = bind(&self.gather.get_bind_group_layout(2), &depth);
        let under = match lit.samples {
            Some(samples) => [entry(2, view(samples)), back],
            None => depth,
        };
        let under = bind(&add.get_bind_group_layout(2), &under);
        let frame = bind(
            &self.gather.get_bind_group_layout(0),
            &[
                entry(0, lit.frame.as_entire_binding()),
                entry(1, view(lit.shadows)),
                entry(2, wgpu::BindingResource::Sampler(lit.compare)),
                entry(3, lit.lamps.as_entire_binding()),
                entry(8, lit.reaching.as_entire_binding()),
                entry(11, view(lit.layers)),
            ],
        );
        let sampled = bind(
            &self.gather.get_bind_group_layout(1),
            &[entry(1, wgpu::BindingResource::Sampler(lit.sampler))],
        );
        // `mist_add` reads only where the eye is.
        let eye = bind(
            &add.get_bind_group_layout(0),
            &[entry(0, lit.frame.as_entire_binding())],
        );
        let gathered = bind(&add.get_bind_group_layout(3), &[entry(0, view(half))]);
        let mut pass =
            |pipeline: &wgpu::RenderPipeline, to, resolve_target, load, groups: &[(u32, &_)]| {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: to,
                        depth_slice: None,
                        resolve_target,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                for &(i, group) in groups {
                    pass.set_bind_group(i, group, &[]);
                }
                pass.draw(0..3, 0..1);
            };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        let groups = [(0, &frame), (1, &sampled), (2, &flat)];
        pass(&self.gather, half, None, clear, &groups);
        let groups = [(0, &eye), (2, &under), (3, &gathered)];
        pass(add, scene, resolve, wgpu::LoadOp::Load, &groups);
    }
}
