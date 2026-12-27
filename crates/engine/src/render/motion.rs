//! How far each point of the image moved on screen since the frame before: first by
//! the camera alone, from the depth, then over it the things that moved themselves.

use super::{VERTEX_FLOATS, scene::Moved};
use glam::Mat4;

pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

/// Bytes of the two model matrices of one moved thing.
pub(super) const PLACES_BYTES: u64 = 128;

pub(super) struct Motion {
    camera: wgpu::RenderPipeline,
    objects: wgpu::RenderPipeline,
    views: wgpu::Buffer,
}

/// The views a frame is drawn with: `seen` is the one of the depth, which TAA moves
/// aside; `now` and `before` are not moved.
pub(super) struct Views {
    pub seen: Mat4,
    pub now: Mat4,
    pub before: Mat4,
}

impl Motion {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("motion.wgsl"),
            source: wgpu::ShaderSource::Wgsl(super::shaders::source("motion.wgsl").into()),
        });
        let position = wgpu::vertex_attr_array![0 => Float32x3];
        let places = wgpu::vertex_attr_array![
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
            8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x4];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX_FLOATS as u64 * 4,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &position,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: PLACES_BYTES,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &places,
            }),
        ];
        let objects = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("motion of objects"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("object"),
                buffers: &buffers,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("thing"),
                targets: &[Some(FORMAT.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            camera: super::post::pipeline(device, &module, "camera", None, FORMAT),
            objects,
            views: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 256,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// Fills `to` with the camera's part, and leaves the pass ready for `moved`:
    /// vertex buffer 1 takes its `places`.
    pub fn begin<'a>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &'a mut wgpu::CommandEncoder,
        to: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        views: Views,
    ) -> wgpu::RenderPass<'a> {
        let mut data = views.seen.to_cols_array().to_vec();
        for view in [views.seen.inverse(), views.now, views.before] {
            data.extend(view.to_cols_array());
        }
        queue.write_buffer(&self.views, 0, &super::bytes(&data));
        let group = |pipeline: &wgpu::RenderPipeline| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.views.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(depth),
                    },
                ],
            })
        };
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        pass.set_pipeline(&self.camera);
        pass.set_bind_group(0, &group(&self.camera), &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.objects);
        pass.set_bind_group(0, &group(&self.objects), &[]);
        pass
    }

    /// The `places` of all that moved, in their order.
    pub fn places(moved: &[Moved]) -> Vec<f32> {
        moved.iter().flat_map(|one| one.places).collect()
    }
}
