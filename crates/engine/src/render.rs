//! Draws the world's shapes, into a window or into an image for the agent.

use crate::{Color, Pos, Shape, World};
use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// Position and normal per vertex; model matrix and color per instance.
const VERTEX: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
const INSTANCE: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];
const INSTANCE_FLOATS: usize = 20;

const SHADER: &str = "
@group(0) @binding(0) var<uniform> view: mat4x4f;
struct Out { @builtin(position) position: vec4f, @location(0) color: vec3f }
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec3f,
    @location(2) a: vec4f, @location(3) b: vec4f, @location(4) c: vec4f, @location(5) d: vec4f,
    @location(6) color: vec4f) -> Out {
    let model = mat4x4f(a, b, c, d);
    // Scale is per axis, so normals are divided by it before normalizing.
    let size = vec3f(dot(a.xyz, a.xyz), dot(b.xyz, b.xyz), dot(c.xyz, c.xyz));
    let normal = normalize((model * vec4f(n / size, 0.0)).xyz);
    let sun = max(dot(normal, normalize(vec3f(0.4, 1.0, -0.3))), 0.0);
    return Out(view * model * vec4f(p, 1.0), color.rgb * (0.35 + 0.65 * sun));
}
@fragment fn fs(in: Out) -> @location(0) vec4f { return vec4f(in.color, 1.0); }
";

fn cube() -> Vec<f32> {
    let mut out = vec![];
    for axis in 0..3 {
        for side in [-0.5f32, 0.5] {
            let mut normal = [0.0; 3];
            normal[axis] = side.signum();
            let corner = |u: f32, v: f32| {
                let mut p = [0.0; 3];
                p[axis] = side;
                p[(axis + 1) % 3] = u;
                p[(axis + 2) % 3] = v;
                p
            };
            let quad = [
                corner(-0.5, -0.5),
                corner(0.5, -0.5),
                corner(0.5, 0.5),
                corner(-0.5, -0.5),
                corner(0.5, 0.5),
                corner(-0.5, 0.5),
            ];
            for p in quad {
                out.extend(p);
                out.extend(normal);
            }
        }
    }
    out
}

/// A sphere of diameter 1.
fn sphere() -> Vec<f32> {
    const AROUND: usize = 24;
    const DOWN: usize = 16;
    let at = |i: usize, j: usize| {
        let a = i as f32 / AROUND as f32 * std::f32::consts::TAU;
        let b = j as f32 / DOWN as f32 * std::f32::consts::PI;
        Vec3::new(b.sin() * a.cos(), b.cos(), b.sin() * a.sin())
    };
    let mut out = vec![];
    for i in 0..AROUND {
        for j in 0..DOWN {
            for n in [
                at(i, j),
                at(i + 1, j),
                at(i + 1, j + 1),
                at(i, j),
                at(i + 1, j + 1),
                at(i, j + 1),
            ] {
                out.extend((n * 0.5).to_array());
                out.extend(n.to_array());
            }
        }
    }
    out
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn view(world: &World, aspect: f32) -> Mat4 {
    let camera = world.camera;
    perspective(camera.fov_degrees.to_radians(), aspect, 0.1, 1000.0)
        * look_at_mat4(camera.eye.into(), camera.target.into(), Vec3::Y)
}

/// Instance data of the boxes, then of the spheres, and how many of each.
fn instances(world: &World) -> (Vec<f32>, u32, u32) {
    let mut lists: [Vec<f32>; 2] = Default::default();
    for (id, shape) in world.each::<Shape>() {
        let Some(Pos(at)) = world.get(id) else {
            continue;
        };
        let Color(rgb) = world.get(id).unwrap_or(Color([0.8; 3]));
        let (list, size) = match shape {
            Shape::Box(size) => (0, Vec3::from(size)),
            Shape::Sphere(radius) => (1, Vec3::splat(radius * 2.0)),
        };
        let model = Mat4::from_translation(at.into()) * Mat4::from_scale(size);
        lists[list].extend(model.to_cols_array());
        lists[list].extend([rgb[0], rgb[1], rgb[2], 1.0]);
    }
    let [mut boxes, spheres] = lists;
    let counts = (
        (boxes.len() / INSTANCE_FLOATS) as u32,
        (spheres.len() / INSTANCE_FLOATS) as u32,
    );
    boxes.extend(spheres);
    (boxes, counts.0, counts.1)
}

pub(crate) struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    mesh: wgpu::Buffer,
    cube: u32,
    sphere: u32,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Renderer {
    pub fn new(
        adapter: &wgpu::Adapter,
        format: wgpu::TextureFormat,
    ) -> Result<Self, wgpu::RequestDeviceError> {
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 24,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &VERTEX,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_FLOATS as u64 * 4,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &INSTANCE,
                    }),
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let mut vertices = cube();
        let cube = (vertices.len() / 6) as u32;
        vertices.extend(sphere());
        let sphere = (vertices.len() / 6) as u32 - cube;
        let mesh = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &bytes(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            mesh,
            cube,
            sphere,
            uniform,
            group,
        })
    }

    pub fn depth(&self, width: u32, height: u32) -> wgpu::TextureView {
        self.texture(width, height, DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)
            .create_view(&Default::default())
    }

    fn texture(
        &self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    pub fn draw(
        &self,
        world: &World,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        aspect: f32,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        self.queue.write_buffer(
            &self.uniform,
            0,
            &bytes(&view(world, aspect).to_cols_array()),
        );
        let (data, boxes, spheres) = instances(world);
        let buffer = (!data.is_empty()).then(|| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes(&data),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.08,
                        g: 0.1,
                        b: 0.14,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let Some(buffer) = &buffer else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        pass.set_vertex_buffer(1, buffer.slice(..));
        pass.draw(0..self.cube, 0..boxes);
        pass.draw(self.cube..self.cube + self.sphere, boxes..boxes + spheres);
    }
}

/// Renders one frame without a window and returns it as PNG.
pub(crate) struct Camera2Image(Renderer);

impl Camera2Image {
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(|e| format!("no GPU adapter: {e}; install a graphics driver"))?;
        Renderer::new(&adapter, wgpu::TextureFormat::Rgba8Unorm)
            .map(Self)
            .map_err(|e| format!("no GPU device: {e}"))
    }

    pub fn png(&self, world: &World, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let r = &self.0;
        let color = r.texture(
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        // Copies need rows aligned to 256 bytes.
        let row = (width * 4).next_multiple_of(256);
        let buffer = r.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = r.device.create_command_encoder(&Default::default());
        r.draw(
            world,
            &color.create_view(&Default::default()),
            &r.depth(width, height),
            width as f32 / height as f32,
            &mut encoder,
        );
        encoder.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    bytes_per_row: Some(row),
                    ..Default::default()
                },
            },
            color.size(),
        );
        r.queue.submit([encoder.finish()]);
        let failed = |e: String| format!("cannot read the frame back: {e}");
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        r.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| failed(e.to_string()))?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| failed(e.to_string()))?;
        let pixels: Vec<u8> = mapped
            .chunks(row as usize)
            .flat_map(|line| &line[..width as usize * 4])
            .copied()
            .collect();
        let mut out = vec![];
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&pixels))
            .map_err(|e| failed(e.to_string()))?;
        Ok(out)
    }
}
