//! The panorama behind the scene.

pub(super) struct Backdrop {
    /// For a narrow scene and for a wide one, then the same multisampled, each
    /// prepared when first drawn.
    pipelines: [Option<wgpu::RenderPipeline>; 4],
    uniform: wgpu::Buffer,
}

impl Backdrop {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            pipelines: Default::default(),
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 80,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// The pipeline and bindings that draw it, into a pass of this format with
    /// the depth of the scene. `back` goes from the screen to the world.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (format, real, samples): (wgpu::TextureFormat, bool, u32),
        back: glam::Mat4,
        image: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> (&wgpu::RenderPipeline, wgpu::BindGroup) {
        let mut data = back.to_cols_array().to_vec();
        data.extend([f32::from(u8::from(real)), 0.0, 0.0, 0.0]);
        queue.write_buffer(&self.uniform, 0, &super::bytes(&data));
        let pipeline = self.pipelines[usize::from(real) + 2 * usize::from(samples > 1)]
            .get_or_insert_with(|| {
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: None,
                    source: wgpu::ShaderSource::Wgsl(
                        super::shaders::source("panorama.wgsl").into(),
                    ),
                });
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
                        entry_point: Some("show"),
                        targets: &[Some(format.into())],
                        compilation_options: Default::default(),
                    }),
                    primitive: Default::default(),
                    // Drawn first, and hides nothing.
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: super::DEPTH,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::Always),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: samples,
                        ..Default::default()
                    },
                    multiview_mask: None,
                    cache: None,
                })
            });
        let resources = [
            wgpu::BindingResource::TextureView(image),
            wgpu::BindingResource::Sampler(sampler),
            self.uniform.as_entire_binding(),
        ];
        let group = super::group(device, &pipeline.get_bind_group_layout(0), &resources);
        (pipeline, group)
    }
}
