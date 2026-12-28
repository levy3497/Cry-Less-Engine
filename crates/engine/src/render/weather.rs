//! `Sky::mist` and `Sky::clouds`, drawn over the solid things and the background.

/// What one pipeline is made for.
type Into = (wgpu::TextureFormat, u32);

pub(super) struct Weather {
    pipeline: Option<(Into, wgpu::RenderPipeline)>,
    uniform: wgpu::Buffer,
}

impl Weather {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            pipeline: None,
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 144,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// Mixes it into `scene`, whose depth with one sample is `depth`. `data` is
    /// the `Weather` of `weather.wgsl`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (scene, resolve): (&wgpu::TextureView, Option<&wgpu::TextureView>),
        made: Into,
        depth: &wgpu::TextureView,
        data: [f32; 36],
    ) {
        queue.write_buffer(&self.uniform, 0, &super::bytes(&data));
        if self.pipeline.as_ref().is_none_or(|(old, _)| *old != made) {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(super::shaders::source("weather.wgsl").into()),
            });
            let part = |src_factor, dst_factor| wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation: wgpu::BlendOperation::Add,
            };
            use wgpu::BlendFactor::{One, SrcAlpha, Zero};
            // The alpha stays: it says how much each pixel mirrors.
            let blend = Some(wgpu::BlendState {
                color: part(One, SrcAlpha),
                alpha: part(Zero, One),
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                    entry_point: Some("air"),
                    targets: &[Some(wgpu::ColorTargetState {
                        blend,
                        ..made.0.into()
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: made.1,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            });
            self.pipeline = Some((made, pipeline));
        }
        let pipeline = &self.pipeline.as_ref().expect("just made").1;
        let group = super::group(
            device,
            &pipeline.get_bind_group_layout(0),
            &[
                self.uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(depth),
            ],
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: scene,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
