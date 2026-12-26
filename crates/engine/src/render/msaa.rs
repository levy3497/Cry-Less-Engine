//! Four samples each pixel of the scene, mixed into one at the end of its pass.

/// What the devices all take.
pub(super) const SAMPLES: u32 = 4;

pub(super) struct Msaa {
    /// The format it draws, then the pipelines of `object_pipelines`.
    pub format: wgpu::TextureFormat,
    pub pipelines: [wgpu::RenderPipeline; 4],
    resolve: wgpu::RenderPipeline,
    images: Option<((u32, u32), [wgpu::TextureView; 2])>,
}

impl Msaa {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        pipelines: [wgpu::RenderPipeline; 4],
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("resolve.wgsl"),
            source: wgpu::ShaderSource::Wgsl(super::shaders::source("resolve.wgsl").into()),
        });
        let resolve = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                entry_point: Some("depth"),
                targets: &[],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: super::DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            format,
            pipelines,
            resolve,
            images: None,
        }
    }

    /// The color and the depth the scene is drawn into, `size` large.
    pub fn images(&mut self, device: &wgpu::Device, size: (u32, u32)) -> [wgpu::TextureView; 2] {
        if self.images.as_ref().is_none_or(|(old, _)| *old != size) {
            let image = |format, usage| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: None,
                        size: wgpu::Extent3d {
                            width: size.0,
                            height: size.1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: SAMPLES,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
            let read = drawn | wgpu::TextureUsages::TEXTURE_BINDING;
            let views = [image(self.format, drawn), image(super::DEPTH, read)];
            self.images = Some((size, views));
        }
        self.images.as_ref().expect("just made").1.clone()
    }

    /// The depth of the scene with all its samples.
    #[cfg(feature = "effects")]
    pub fn samples(&self) -> Option<&wgpu::TextureView> {
        self.images.as_ref().map(|(_, [_, depth])| depth)
    }

    /// Writes into `to` the depth of the scene.
    pub fn resolve_depth(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        to: &wgpu::TextureView,
    ) {
        let Some((_, [_, depth])) = &self.images else {
            return;
        };
        let group = super::group(
            device,
            &self.resolve.get_bind_group_layout(0),
            &[wgpu::BindingResource::TextureView(depth)],
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(super::depth_to(to)),
            ..Default::default()
        });
        pass.set_pipeline(&self.resolve);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
