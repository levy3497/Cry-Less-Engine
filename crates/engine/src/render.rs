//! Draws the world's shapes and models, with one sun and its shadows, into a
//! window or into an image for the agent.

use crate::model::Image;
use crate::overlay::Overlay;
use crate::{Color, Id, Model, Pos, Rotation, Shape, Terrain, Text, World};
use glam::camera::rh::proj::directx::{orthographic, perspective};
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;

pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// Position, normal, texture coordinate and color per vertex; model matrix and
/// color per instance.
const VERTEX: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];
const INSTANCE: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
pub(crate) const VERTEX_FLOATS: usize = 12;
const INSTANCE_FLOATS: usize = 20;
const SHADOW_SIZE: u32 = 2048;
/// Half the width of the square around the camera target that casts shadows.
// shortcut: one fixed area; cascades when a game needs a large open scene.
const SHADOW_HALF: f32 = 20.0;

const SHADER: &str = "
struct Frame { view: mat4x4f, light: mat4x4f }
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadows: texture_depth_2d;
@group(0) @binding(2) var compare: sampler_comparison;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;
struct In {
    @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) tint: vec4f,
    @location(4) a: vec4f, @location(5) b: vec4f, @location(6) c: vec4f, @location(7) d: vec4f,
    @location(8) color: vec4f,
}
struct Out {
    @builtin(position) position: vec4f, @location(0) color: vec4f, @location(1) uv: vec2f,
    @location(2) normal: vec3f, @location(3) light: vec3f,
}
@vertex fn vs(v: In) -> Out {
    let model = mat4x4f(v.a, v.b, v.c, v.d);
    // Scale is per axis, so normals are divided by it before normalizing.
    let size = vec3f(dot(v.a.xyz, v.a.xyz), dot(v.b.xyz, v.b.xyz), dot(v.c.xyz, v.c.xyz));
    let world = model * vec4f(v.p, 1.0);
    let normal = (model * vec4f(v.n / size, 0.0)).xyz;
    let light = frame.light * vec4f(world.xyz + normalize(normal) * 0.03, 1.0);
    return Out(frame.view * world, v.color * v.tint, v.uv, normal, light.xyz);
}
@vertex fn shadow(v: In) -> @builtin(position) vec4f {
    return frame.light * mat4x4f(v.a, v.b, v.c, v.d) * vec4f(v.p, 1.0);
}
@fragment fn fs(v: Out) -> @location(0) vec4f {
    let base = textureSample(image, smooth_sampler, v.uv) * v.color;
    let uv = v.light.xy * vec2f(0.5, -0.5) + 0.5;
    var lit = textureSampleCompareLevel(shadows, compare, uv, v.light.z - 0.001);
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { lit = 1.0; }
    if base.a < 0.5 { discard; }
    let sun = max(dot(normalize(v.normal), normalize(vec3f(0.4, 1.0, -0.3))), 0.0);
    return vec4f(base.rgb * (0.35 + 0.65 * sun * lit), 1.0);
}
";

/// A vertex of a plain shape: white, so the instance color shows.
fn plain(out: &mut Vec<f32>, position: [f32; 3], normal: [f32; 3]) {
    out.extend(position);
    out.extend(normal);
    out.extend([0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
}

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
                plain(&mut out, p, normal);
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
                plain(&mut out, (n * 0.5).to_array(), n.to_array());
            }
        }
    }
    out
}

/// The side of an upright cylinder of diameter and height 1.
fn cylinder() -> Vec<f32> {
    const AROUND: usize = 24;
    let mut out = vec![];
    for i in 0..AROUND {
        let at = |i: usize, y: f32| {
            let a = i as f32 / AROUND as f32 * std::f32::consts::TAU;
            Vec3::new(a.cos() * 0.5, y, a.sin() * 0.5)
        };
        let (a, b, c, d) = (at(i, -0.5), at(i + 1, -0.5), at(i + 1, 0.5), at(i, 0.5));
        for p in [a, b, c, a, c, d] {
            plain(&mut out, p.to_array(), [p.x * 2.0, 0.0, p.z * 2.0]);
        }
    }
    out
}

/// The box, sphere and cylinder meshes that every shape is made of.
pub(crate) fn meshes() -> [Vec<f32>; 3] {
    [cube(), sphere(), cylinder()]
}

/// Which mesh, where in the object and how large.
pub(crate) fn pieces(shape: Shape) -> Vec<(usize, Mat4)> {
    let piece = |mesh, y, size: [f32; 3]| {
        let at = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
        (mesh, at * Mat4::from_scale(size.into()))
    };
    match shape {
        Shape::Box(size) => vec![piece(0, 0.0, size)],
        Shape::Sphere(radius) => vec![piece(1, 0.0, [radius * 2.0; 3])],
        Shape::Capsule { radius, height } => {
            let straight = (height - radius * 2.0).max(0.0);
            let wide = radius * 2.0;
            vec![
                piece(1, straight / 2.0, [wide; 3]),
                piece(1, -straight / 2.0, [wide; 3]),
                piece(2, 0.0, [wide, straight.max(f32::EPSILON), wide]),
            ]
        }
    }
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn view(world: &World, aspect: f32) -> Mat4 {
    let camera = world.camera;
    perspective(camera.fov_degrees.to_radians(), aspect, 0.1, 1000.0)
        * look_at_mat4(camera.eye.into(), camera.target.into(), Vec3::Y)
}

fn light(world: &World) -> Mat4 {
    let center = Vec3::from(world.camera.target);
    let sun = Vec3::new(0.4, 1.0, -0.3).normalize();
    let h = SHADOW_HALF;
    orthographic(-h, h, -h, h, 0.1, 4.0 * h) * look_at_mat4(center + sun * 2.0 * h, center, Vec3::Y)
}

/// Instance data grouped by mesh, and how many of each.
fn instances(world: &World) -> (Vec<f32>, [u32; 3]) {
    let mut lists: [Vec<f32>; 3] = Default::default();
    for (id, shape) in world.each::<Shape>() {
        if world.get::<Model>(id).is_some() || world.get::<Terrain>(id).is_some() {
            continue;
        }
        let Some(Pos(at)) = world.get(id) else {
            continue;
        };
        let Color(rgb) = world.get(id).unwrap_or(Color([0.8; 3]));
        let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
        let place = Mat4::from_rotation_translation(turn, at.into());
        for (mesh, piece) in pieces(shape) {
            lists[mesh].extend((place * piece).to_cols_array());
            lists[mesh].extend([rgb[0], rgb[1], rgb[2], 1.0]);
        }
    }
    let counts = [0, 1, 2].map(|i| (lists[i].len() / INSTANCE_FLOATS) as u32);
    (lists.concat(), counts)
}

pub(crate) struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    caster: wgpu::RenderPipeline,
    mesh: wgpu::Buffer,
    /// Vertices of each mesh in `mesh`.
    sizes: [u32; 3],
    overlay: Overlay,
    uniform: wgpu::Buffer,
    frame: wgpu::BindGroup,
    caster_frame: wgpu::BindGroup,
    shadows: wgpu::TextureView,
    sampler: wgpu::Sampler,
    white: wgpu::BindGroup,
    /// Textures of each loaded model, uploaded on first use.
    images: Vec<Vec<wgpu::BindGroup>>,
    /// The mesh of each terrain and what it was made from.
    lands: BTreeMap<Id, (Terrain, wgpu::Buffer, u32)>,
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
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX_FLOATS as u64 * 4,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &VERTEX,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: INSTANCE_FLOATS as u64 * 4,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &INSTANCE,
            }),
        ];
        let pipeline = |entry, format: wgpu::TextureFormat, target: Option<wgpu::TextureFormat>| {
            let targets = [target.map(Into::into)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(entry),
                    buffers: &buffers,
                    compilation_options: Default::default(),
                },
                fragment: target.map(|_| wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let caster = pipeline("shadow", wgpu::TextureFormat::Depth32Float, None);
        let pipeline = pipeline("vs", DEPTH, Some(format));
        let meshes = meshes();
        let sizes = [0, 1, 2].map(|i| (meshes[i].len() / VERTEX_FLOATS) as u32);
        let mesh = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &bytes(&meshes.concat()),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 128,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadows = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SHADOW_SIZE,
                    height: SHADOW_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = |layout: &wgpu::BindGroupLayout, resources: &[wgpu::BindingResource]| {
            let entries: Vec<_> = resources
                .iter()
                .enumerate()
                .map(|(i, resource)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: resource.clone(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout,
                entries: &entries,
            })
        };
        let frame = group(
            &pipeline.get_bind_group_layout(0),
            &[
                uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(&shadows),
                wgpu::BindingResource::Sampler(&compare),
            ],
        );
        let caster_frame = group(
            &caster.get_bind_group_layout(0),
            &[uniform.as_entire_binding()],
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let blank = Image {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        };
        let white = upload(&device, &queue, &pipeline, &sampler, &blank);
        let overlay = Overlay::new(&device, format);
        Ok(Self {
            device,
            queue,
            pipeline,
            caster,
            mesh,
            sizes,
            overlay,
            uniform,
            frame,
            caster_frame,
            shadows,
            sampler,
            white,
            images: vec![],
            lands: BTreeMap::new(),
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
        &mut self,
        world: &World,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        (width, height): (u32, u32),
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let mut frame = view(world, width as f32 / height as f32)
            .to_cols_array()
            .to_vec();
        frame.extend(light(world).to_cols_array());
        self.queue.write_buffer(&self.uniform, 0, &bytes(&frame));
        let texts: Vec<Text> = world.each().into_iter().map(|(_, text)| text).collect();
        self.overlay
            .update(&self.device, &self.queue, &texts, (width, height));
        for asset in world.models.iter().skip(self.images.len()) {
            let uploaded = asset
                .images
                .iter()
                .map(|i| upload(&self.device, &self.queue, &self.pipeline, &self.sampler, i))
                .collect();
            self.images.push(uploaded);
        }
        let vertex_buffer = |data: &[f32]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes(data),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        };
        let (mut data, counts) = instances(world);
        // Posed vertices, their count, their instance and their texture.
        let mut posed = vec![];
        for (id, model) in world.each::<Model>() {
            let asset = &world.models[model.asset];
            let instance = (data.len() / INSTANCE_FLOATS) as u32;
            data.extend(world.place(id, &model).to_cols_array());
            data.extend([1.0; 4]);
            let parts = asset.pose(&model);
            for (part, vertices) in asset.parts.iter().zip(parts) {
                let floats: Vec<f32> = vertices
                    .iter()
                    .flat_map(|v| {
                        let [x, y, z] = v.position.to_array();
                        let [a, b, c] = v.normal.to_array();
                        let [u, w] = v.uv;
                        let [r, g, bl, al] = v.color;
                        [x, y, z, a, b, c, u, w, r, g, bl, al]
                    })
                    .collect();
                if floats.is_empty() {
                    continue;
                }
                let image = part
                    .image
                    .and_then(|i| self.images[model.asset].get(i))
                    .unwrap_or(&self.white);
                posed.push((
                    vertex_buffer(&floats),
                    vertices.len() as u32,
                    instance,
                    image,
                ));
            }
        }
        self.lands
            .retain(|id, (made, ..)| world.get::<Terrain>(*id) == Some(*made));
        for (id, terrain) in world.each::<Terrain>() {
            let Some(Pos(at)) = world.get(id) else {
                continue;
            };
            let (_, vertices, count) = self.lands.entry(id).or_insert_with(|| {
                let mesh = terrain.mesh();
                let count = (mesh.len() / VERTEX_FLOATS) as u32;
                (terrain, vertex_buffer(&mesh), count)
            });
            let instance = (data.len() / INSTANCE_FLOATS) as u32;
            let Color([r, g, b]) = world.get(id).unwrap_or(Color([1.0; 3]));
            data.extend(Mat4::from_translation(at.into()).to_cols_array());
            data.extend([r, g, b, 1.0]);
            posed.push((vertices.clone(), *count, instance, &self.white));
        }
        let placed = (!data.is_empty()).then(|| vertex_buffer(&data));
        let objects = |pass: &mut wgpu::RenderPass, textured: bool| {
            let Some(placed) = &placed else { return };
            pass.set_vertex_buffer(1, placed.slice(..));
            pass.set_vertex_buffer(0, self.mesh.slice(..));
            if textured {
                pass.set_bind_group(1, &self.white, &[]);
            }
            let (mut vertex, mut instance) = (0, 0);
            for (size, count) in self.sizes.into_iter().zip(counts) {
                pass.draw(vertex..vertex + size, instance..instance + count);
                (vertex, instance) = (vertex + size, instance + count);
            }
            for (vertices, count, instance, image) in &posed {
                if textured {
                    pass.set_bind_group(1, *image, &[]);
                }
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.draw(0..*count, *instance..*instance + 1);
            }
        };
        let depth_to = |view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(depth_to(&self.shadows)),
                ..Default::default()
            });
            pass.set_pipeline(&self.caster);
            pass.set_bind_group(0, &self.caster_frame, &[]);
            objects(&mut pass, false);
        }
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
            depth_stencil_attachment: Some(depth_to(depth)),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.frame, &[]);
        objects(&mut pass, true);
        self.overlay.draw(&mut pass);
    }
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::RenderPipeline,
    sampler: &wgpu::Sampler,
    image: &Image,
) -> wgpu::BindGroup {
    let (levels, texels) = crate::textures::mips(image);
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        Default::default(),
        &texels,
    );
    let view = texture.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(1),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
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

    pub fn png(&mut self, world: &World, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let r = &mut self.0;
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
        let depth = r.depth(width, height);
        r.draw(
            world,
            &color.create_view(&Default::default()),
            &depth,
            (width, height),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Game;

    /// Brightness of the floor under the middle of the view, seen from above.
    fn floor_under(box_above: bool) -> u8 {
        let game = Game::new().setup(move |w| {
            w.camera.eye = [0.0, 12.0, -0.1];
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            if box_above {
                // Beside the view ray, so only its shadow is in the middle.
                w.spawn((Pos([1.2, 3.0, -0.9]), Shape::Box([1.0, 0.2, 1.0])));
            }
        });
        let png = Camera2Image::new()
            .unwrap()
            .png(&game.world, 101, 101)
            .unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels[(50 * 101 + 50) * 4]
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_above_shades_the_floor() {
        let (open, shaded) = (floor_under(false), floor_under(true));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_terrain_is_drawn_and_remade_only_when_it_changes() {
        let mut game = Game::new().setup(|w| {
            w.spawn((Pos::default(), Terrain::default()));
        });
        let mut camera = Camera2Image::new().unwrap();
        let mut draw = |game: &Game| {
            let png = camera.png(&game.world, 64, 64).unwrap();
            let buffers = camera.0.lands.values().map(|l| l.1.clone());
            (png, buffers.collect::<Vec<_>>())
        };
        let first = draw(&game);
        assert_eq!(first, draw(&game));
        let seed = Terrain {
            seed: 2,
            ..Terrain::default()
        };
        game.world.set(Id(1), seed);
        let other = draw(&game);
        assert!(first.0 != other.0 && first.1 != other.1);
        game.world.despawn(Id(1));
        let empty = draw(&game);
        assert!(empty.0 != other.0 && empty.1.is_empty());
    }
}
