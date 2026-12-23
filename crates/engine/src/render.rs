//! Draws the world's shapes and models, with one sun and its shadows and any
//! number of lamps, into a window or into an image for the agent.

use crate::describe::{FAR, NEAR, View, lamps};
use crate::model::Image;
use crate::overlay::Overlay;
use crate::{Color, Id, Material, Model, Pattern, Pos, Rotation, Shape, Terrain, Text, World};
use glam::camera::rh::proj::directx::{orthographic, perspective};
use glam::camera::rh::view::{look_at_mat4, look_to_mat4};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;

pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// Position, normal, texture coordinate and color per vertex; model matrix, color,
/// finish and sides per instance. `render.wgsl` says what each holds.
const VERTEX: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];
const INSTANCE: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
    9 => Float32x4, 10 => Float32x4, 11 => Float32x4, 12 => Float32x2];
pub(crate) const VERTEX_FLOATS: usize = 12;
const INSTANCE_FLOATS: usize = 34;
/// Two matrices and four vectors.
const FRAME_BYTES: u64 = 192;
const LAMP_FLOATS: usize = 8;
const SHADOW_SIZE: u32 = 2048;
/// Half the width of the square around the camera target that casts shadows.
// shortcut: one fixed area; cascades when a game needs a large open scene.
const SHADOW_HALF: f32 = 20.0;

const SHADER: &str = include_str!("render.wgsl");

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
            // Counterclockwise from outside, on both ends of the axis.
            let (a, b) = (-side, side);
            let quad = [
                corner(a, -0.5),
                corner(b, -0.5),
                corner(b, 0.5),
                corner(a, -0.5),
                corner(b, 0.5),
                corner(a, 0.5),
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
        for p in [a, c, b, a, d, c] {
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
    let [_, up, forward] = camera.basis();
    perspective(camera.fov_degrees.to_radians(), aspect, NEAR, FAR)
        * look_to_mat4(camera.eye.into(), forward, up)
}

fn shade(world: &World) -> Mat4 {
    let center = Vec3::from(world.camera.target);
    let sun = world.sky.toward_sun();
    let up = if sun.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
    let h = SHADOW_HALF;
    orthographic(-h, h, -h, h, 0.1, 4.0 * h) * look_at_mat4(center + sun * 2.0 * h, center, up)
}

/// The radius of the ball around a shape.
fn reach(shape: Shape) -> f32 {
    match shape {
        Shape::Box(size) => Vec3::from(size).length() / 2.0,
        Shape::Sphere(radius) => radius.abs(),
        Shape::Capsule { radius, height } => radius.abs().max(height / 2.0),
    }
}

fn instance(
    out: &mut Vec<f32>,
    place: Mat4,
    color: [f32; 4],
    finish: Material,
    both_sides: bool,
    cutoff: f32,
) {
    let (kind, tint, measure) = match finish.pattern {
        None => (0.0, [0.0; 3], [1.0, 1.0, 0.0, 0.0]),
        Some(Pattern::Checker { size, color }) => (1.0, color, [size, size, 0.0, 0.0]),
        Some(Pattern::Grid { size, width, color }) => {
            (2.0, color, [size[0], size[1], width[0], width[1]])
        }
    };
    out.extend(place.to_cols_array());
    out.extend(color);
    out.extend(finish.glow);
    out.push(finish.roughness.clamp(0.0, 1.0));
    out.extend(tint);
    out.push(kind);
    let [a, b, c, d] = measure;
    out.extend([a.max(0.001), b.max(0.001), c, d]);
    out.extend([f32::from(u8::from(both_sides)), cutoff]);
}

/// One part of a model as it is posed now.
struct Posed {
    vertices: Vec<f32>,
    instance: u32,
    asset: usize,
    texture: Option<usize>,
    visible: bool,
}

/// A terrain; the renderer keeps its mesh.
struct Land {
    id: Id,
    terrain: Terrain,
    instance: u32,
    visible: bool,
}

/// What is sent to the GPU. The shadow pass takes everything; the camera pass
/// leaves out the objects that it cannot see.
pub(crate) struct Scene {
    instances: Vec<f32>,
    /// Instances of each mesh: how many are visible, which come first, and in all.
    shapes: [[u32; 2]; 3],
    posed: Vec<Posed>,
    lands: Vec<Land>,
    /// Objects in the camera pass, and left out of it.
    pub drawn: usize,
    pub culled: usize,
}

impl Scene {
    pub fn new(world: &World, frame: (u32, u32)) -> Self {
        let camera = View::new(world, frame);
        let mut count = [0; 2];
        let mut lists: [[Vec<f32>; 2]; 3] = Default::default();
        for (id, shape) in world.each::<Shape>() {
            if world.get::<Model>(id).is_some() || world.get::<Terrain>(id).is_some() {
                continue;
            }
            let Some(Pos(at)) = world.get(id) else {
                continue;
            };
            let Color([r, g, b]) = world.get(id).unwrap_or(Color([0.8; 3]));
            let finish = world.get(id).unwrap_or_default();
            let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
            let place = Mat4::from_rotation_translation(turn, at.into());
            let hidden = usize::from(!camera.sees(at.into(), reach(shape)));
            count[hidden] += 1;
            for (mesh, piece) in pieces(shape) {
                let color = [r, g, b, piece.w_axis.y];
                let out = &mut lists[mesh][hidden];
                instance(out, place * piece, color, finish, true, 0.0);
            }
        }
        let shapes = [0, 1, 2].map(|i| {
            let [seen, hidden] = [0, 1].map(|j| (lists[i][j].len() / INSTANCE_FLOATS) as u32);
            [seen, seen + hidden]
        });
        let mut instances = lists.concat().concat();
        let mut posed = vec![];
        for (id, model) in world.each::<Model>() {
            let asset = &world.models[model.asset];
            let place = world.place(id, &model);
            let finish = world.get(id).unwrap_or_default();
            let parts = asset.pose(&model);
            // Measured on the current pose, so a clip never leaves its own ball.
            let points = || parts.iter().flatten().map(|v| v.position);
            let min = points().fold(Vec3::MAX, Vec3::min);
            let max = points().fold(Vec3::MIN, Vec3::max);
            let ball = (max - min).length() / 2.0 * model.scale.abs();
            let visible = camera.sees(place.transform_point3((min + max) / 2.0), ball);
            count[usize::from(!visible)] += 1;
            for (part, vertices) in asset.parts.iter().zip(&parts) {
                if vertices.is_empty() {
                    continue;
                }
                let floats = vertices.iter().flat_map(|v| {
                    let [x, y, z] = v.position.to_array();
                    let [a, b, c] = v.normal.to_array();
                    let [u, w] = v.uv;
                    let [r, g, bl, al] = v.color;
                    [x, y, z, a, b, c, u, w, r, g, bl, al]
                });
                posed.push(Posed {
                    vertices: floats.collect(),
                    instance: (instances.len() / INSTANCE_FLOATS) as u32,
                    asset: model.asset,
                    texture: part.texture,
                    visible,
                });
                let white = [1.0, 1.0, 1.0, 0.0];
                let (both, cutoff) = (part.both_sides, part.cutoff);
                instance(&mut instances, place, white, finish, both, cutoff);
            }
        }
        let mut lands = vec![];
        for (id, terrain) in world.each::<Terrain>() {
            let Some(Pos(at)) = world.get(id) else {
                continue;
            };
            let size = Vec3::new(terrain.size, terrain.height, terrain.size);
            let middle = Vec3::from(at) + Vec3::Y * terrain.height / 2.0;
            let visible = camera.sees(middle, size.length() / 2.0);
            count[usize::from(!visible)] += 1;
            lands.push(Land {
                id,
                terrain,
                instance: (instances.len() / INSTANCE_FLOATS) as u32,
                visible,
            });
            let Color([r, g, b]) = world.get(id).unwrap_or(Color([1.0; 3]));
            let finish = world.get(id).unwrap_or_default();
            let place = Mat4::from_translation(at.into());
            instance(&mut instances, place, [r, g, b, 0.0], finish, true, 0.0);
        }
        Self {
            instances,
            shapes,
            posed,
            lands,
            drawn: count[0],
            culled: count[1],
        }
    }
}

/// A texture as the camera pass and as the shadow pass bind it.
type Skin = [wgpu::BindGroup; 2];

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
    compare: wgpu::Sampler,
    caster_frame: wgpu::BindGroup,
    shadows: wgpu::TextureView,
    white: Skin,
    /// Textures of each loaded model, uploaded on first use.
    images: Vec<Vec<Skin>>,
    /// The mesh of each terrain and what it was made from.
    lands: BTreeMap<Id, (Terrain, wgpu::Buffer)>,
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
        let pipeline =
            |entry, fragment, format: wgpu::TextureFormat, target: Option<wgpu::TextureFormat>| {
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
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(fragment),
                        targets: if target.is_some() { &targets } else { &[] },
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
        let caster = pipeline("shadow", "cut", wgpu::TextureFormat::Depth32Float, None);
        let pipeline = pipeline("vs", "fs", DEPTH, Some(format));
        let meshes = meshes();
        let sizes = [0, 1, 2].map(|i| (meshes[i].len() / VERTEX_FLOATS) as u32);
        let mesh = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &bytes(&meshes.concat()),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: FRAME_BYTES,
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
        let caster_frame = group(
            &device,
            &caster.get_bind_group_layout(0),
            &[uniform.as_entire_binding()],
        );
        let blank = Image {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        };
        let repeat = [wgpu::AddressMode::Repeat; 2];
        let blank = upload(&device, &queue, &blank);
        let white = [&pipeline, &caster].map(|p| texture_group(&device, p, &blank, repeat));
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
            compare,
            caster_frame,
            shadows,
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
        let lamps = lamps(world);
        let mut frame = view(world, width as f32 / height as f32)
            .to_cols_array()
            .to_vec();
        frame.extend(shade(world).to_cols_array());
        let sky = world.sky;
        for (rgb, w) in [
            (world.camera.eye, lamps.len() as f32),
            (sky.toward_sun().to_array(), 0.0),
            (sky.sun_color, 0.0),
            (sky.ambient, 0.0),
        ] {
            frame.extend(rgb);
            frame.push(w);
        }
        self.queue.write_buffer(&self.uniform, 0, &bytes(&frame));
        let texts: Vec<Text> = world.each().into_iter().map(|(_, text)| text).collect();
        self.overlay
            .update(&self.device, &self.queue, &texts, (width, height));
        for asset in world.models.iter().skip(self.images.len()) {
            let images: Vec<_> = asset
                .images
                .iter()
                .map(|i| upload(&self.device, &self.queue, i))
                .collect();
            let groups = asset
                .textures
                .iter()
                .map(|t| {
                    [&self.pipeline, &self.caster]
                        .map(|p| texture_group(&self.device, p, &images[t.image], t.wrap))
                })
                .collect();
            self.images.push(groups);
        }
        let buffer = |data: &[f32], usage| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes(data),
                    usage,
                })
        };
        let mut lights: Vec<f32> = lamps
            .iter()
            .flat_map(|(_, [x, y, z], l)| {
                let [r, g, b] = l.color;
                [*x, *y, *z, l.range, r, g, b, 0.0]
            })
            .collect();
        // A binding cannot be empty.
        lights.resize(lights.len().max(LAMP_FLOATS), 0.0);
        let lights = buffer(&lights, wgpu::BufferUsages::STORAGE);
        let frame = group(
            &self.device,
            &self.pipeline.get_bind_group_layout(0),
            &[
                self.uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(&self.shadows),
                wgpu::BindingResource::Sampler(&self.compare),
                lights.as_entire_binding(),
            ],
        );
        let scene = Scene::new(world, (width, height));
        let placed = (!scene.instances.is_empty())
            .then(|| buffer(&scene.instances, wgpu::BufferUsages::VERTEX));
        let posed: Vec<_> = scene
            .posed
            .iter()
            .map(|part| (part, buffer(&part.vertices, wgpu::BufferUsages::VERTEX)))
            .collect();
        self.lands
            .retain(|id, (made, _)| world.get::<Terrain>(*id) == Some(*made));
        for land in &scene.lands {
            self.lands.entry(land.id).or_insert_with(|| {
                let mesh = buffer(&land.terrain.mesh(), wgpu::BufferUsages::VERTEX);
                (land.terrain, mesh)
            });
        }
        let objects = |pass: &mut wgpu::RenderPass, camera: bool| {
            let Some(placed) = &placed else { return };
            pass.set_vertex_buffer(1, placed.slice(..));
            pass.set_vertex_buffer(0, self.mesh.slice(..));
            let skin = usize::from(!camera);
            pass.set_bind_group(1, &self.white[skin], &[]);
            let (mut vertex, mut instance) = (0, 0);
            for (size, [visible, all]) in self.sizes.into_iter().zip(scene.shapes) {
                let count = if camera { visible } else { all };
                pass.draw(vertex..vertex + size, instance..instance + count);
                (vertex, instance) = (vertex + size, instance + all);
            }
            for (part, vertices) in &posed {
                if camera && !part.visible {
                    continue;
                }
                let texture = part.texture.map(|t| &self.images[part.asset][t]);
                pass.set_bind_group(1, &texture.unwrap_or(&self.white)[skin], &[]);
                pass.set_vertex_buffer(0, vertices.slice(..));
                let count = (part.vertices.len() / VERTEX_FLOATS) as u32;
                pass.draw(0..count, part.instance..part.instance + 1);
            }
            for land in scene.lands.iter().filter(|l| l.visible || !camera) {
                pass.set_bind_group(1, &self.white[skin], &[]);
                pass.set_vertex_buffer(0, self.lands[&land.id].1.slice(..));
                let count = land.terrain.cells * land.terrain.cells * 6;
                pass.draw(0..count, land.instance..land.instance + 1);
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
                        r: f64::from(sky.background[0]),
                        g: f64::from(sky.background[1]),
                        b: f64::from(sky.background[2]),
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(depth_to(depth)),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &frame, &[]);
        objects(&mut pass, true);
        self.overlay.draw(&mut pass);
    }
}

/// Binds resources in the order of their numbers in the shader.
fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    resources: &[wgpu::BindingResource],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

fn texture_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    image: &wgpu::TextureView,
    [across, down]: [wgpu::AddressMode; 2],
) -> wgpu::BindGroup {
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: across,
        address_mode_v: down,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let resources = [
        wgpu::BindingResource::TextureView(image),
        wgpu::BindingResource::Sampler(&sampler),
    ];
    group(device, &pipeline.get_bind_group_layout(1), &resources)
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, image: &Image) -> wgpu::TextureView {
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
    texture.create_view(&Default::default())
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
    use crate::Light;
    use gltf::texture::WrappingMode;

    const EDGE: u32 = 101;
    /// A camera on +Z that looks at the origin; one metre there is 21.7 pixels.
    const FRONT: [f32; 3] = [0.0, 0.0, 5.0];

    fn world(setup: impl FnOnce(&mut World)) -> World {
        let mut world = World::default();
        setup(&mut world);
        world
    }

    /// Red, green and blue of some pixels of a square frame.
    fn look<const N: usize>(world: &World, at: [[usize; 2]; N]) -> [[u8; 3]; N] {
        let png = Camera2Image::new().unwrap().png(world, EDGE, EDGE).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        at.map(|[x, y]| {
            let i = (y * EDGE as usize + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        })
    }

    fn near(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance)
    }

    /// No sun and no ambient light.
    fn dark(w: &mut World) {
        w.sky.sun_color = [0.0; 3];
        w.sky.ambient = [0.0; 3];
    }

    /// Brightness of the floor under the middle of the view, seen from above.
    fn floor_under(box_above: bool, sun: [f32; 3]) -> u8 {
        let world = world(|w| {
            w.camera.eye = [0.0, 12.0, -0.1];
            w.sky.sun = sun;
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            if box_above {
                // Beside the view ray, so only its shadow is in the middle.
                w.spawn((Pos([1.2, 3.0, -0.9]), Shape::Box([1.0, 0.2, 1.0])));
            }
        });
        look(&world, [[50, 50]])[0][0]
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_above_shades_the_floor() {
        let sun = crate::Sky::default().sun;
        let (open, shaded) = (floor_under(false, sun), floor_under(true, sun));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
        // The other way around, the shadow falls on the other side.
        let turned = floor_under(true, [-0.4, 1.0, 0.3]);
        assert!(turned.abs_diff(open) <= 2, "open {open}, turned {turned}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_sun_straight_above_still_casts_shadows() {
        let world = world(|w| {
            w.camera.eye = [0.0, 4.0, 8.0];
            w.sky.sun = [0.0, 1.0, 0.0];
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            w.spawn((Pos([0.0, 3.0, 0.0]), Shape::Box([2.0, 0.2, 2.0])));
        });
        let [shaded, open] = look(&world, [[50, 50], [90, 50]]);
        assert!(shaded[0] + 30 < open[0], "open {open:?}, shaded {shaded:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_camera_straight_above_draws_where_describe_says() {
        let world = world(|w| {
            w.camera.eye = [0.0, 5.0, 0.0];
            w.sky.background = [0.0; 3];
            w.spawn((Pos([1.0, 0.0, 1.0]), Shape::Box([1.0; 3]), Color([1.0; 3])));
        });
        let [cube, others @ ..] = look(&world, [[26, 26], [74, 26], [26, 74], [74, 74]]);
        assert!(cube[0] > 80 && others == [[0; 3]; 3], "{cube:?} {others:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_world_sets_sun_ambient_and_background() {
        let mut world = world(|w| {
            w.camera.eye = FRONT;
            w.sky.sun = [0.0, 0.0, 9.0];
            w.sky.sun_color = [0.5, 0.0, 0.0];
            w.sky.ambient = [0.0, 0.4, 0.0];
            w.sky.background = [0.2, 0.6, 1.0];
            w.spawn((Pos::default(), Shape::Box([1.0; 3]), Color([1.0; 3])));
        });
        let [face, behind] = look(&world, [[50, 50], [5, 5]]);
        assert!(near(face, [128, 102, 0], 2), "{face:?}");
        assert!(near(behind, [51, 153, 255], 2), "{behind:?}");
        world.sky.sun = [0.0, 0.0, -1.0];
        let [face] = look(&world, [[50, 50]]);
        assert!(near(face, [0, 102, 0], 2), "{face:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn lamps_light_what_is_near_and_in_front_of_them() {
        let face = |lamps: &[([f32; 3], f32)]| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.spawn((Pos::default(), Shape::Box([1.0; 3]), Color([1.0; 3])));
                for &(at, range) in lamps {
                    let color = [1.0, 0.5, 0.0];
                    w.spawn((Pos(at), Light { color, range }));
                }
            });
            look(&world, [[50, 50]])[0]
        };
        // One metre from the face, half way through its range: a quarter.
        let lamp = ([0.0, 0.0, 1.5], 2.0);
        assert!(near(face(&[lamp]), [64, 32, 0], 2), "{:?}", face(&[lamp]));
        assert!(near(face(&[lamp; 3]), [191, 96, 0], 2), "every lamp counts");
        for unlit in [
            ([0.0, 0.0, 1.5], 0.9),
            ([0.0, 0.0, -1.5], 9.0),
            ([0.0, 0.0, 1.5], -2.0),
        ] {
            assert_eq!(face(&[unlit]), [0; 3], "{unlit:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn materials_glow_shine_and_have_patterns() {
        let cube = |lit: bool, material: Material, at: [[usize; 2]; 3]| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.sky.sun = [0.0, 0.0, 1.0];
                w.sky.ambient = [f32::from(u8::from(lit)); 3];
                // Its front face is 4 metres away, where a metre is 27 pixels.
                w.spawn((
                    Pos::default(),
                    Shape::Box([2.0; 3]),
                    Color([0.0, 0.0, 1.0]),
                    material,
                ));
            });
            look(&world, at)
        };
        let plain = Material::default();
        let glow = [0.0, 1.0, 0.0];
        assert_eq!(cube(false, plain, [[50, 50]; 3])[0], [0; 3]);
        assert_eq!(
            cube(false, Material { glow, ..plain }, [[50, 50]; 3])[0],
            [0, 255, 0]
        );

        let (red, blue) = ([255, 0, 0], [0, 0, 255]);
        let color = [1.0, 0.0, 0.0];
        let checker = Some(Pattern::Checker { size: 0.5, color });
        let checker = Material {
            pattern: checker,
            ..plain
        };
        // Middles of three squares: two side by side, two at a corner.
        assert_eq!(
            cube(true, checker, [[57, 43], [70, 43], [70, 30]]),
            [blue, red, blue]
        );
        let grid = |width| Material {
            pattern: Some(Pattern::Grid {
                size: [0.5; 2],
                width,
                color,
            }),
            ..plain
        };
        // On an upright line, on a level one, between both.
        let at = [[64, 43], [57, 37], [57, 43]];
        assert_eq!(cube(true, grid([0.1; 2]), at), [red, red, blue]);
        assert_eq!(cube(true, grid([0.1, 0.0]), at), [red, blue, blue]);

        // The highlight is where the sun, the ball and the eye line up.
        let ball = |roughness| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.sky.sun = [0.0, 0.0, 1.0];
                w.sky.sun_color = [1.0; 3];
                let blue = Color([0.0, 0.0, 0.5]);
                w.spawn((
                    Pos::default(),
                    Shape::Sphere(1.0),
                    blue,
                    Material { roughness, ..plain },
                ));
            });
            look(&world, [[50, 50], [62, 50]]).map(|c| c[0])
        };
        assert_eq!(ball(1.0), [0, 0]);
        let ([sharp, beside], [soft, around]) = (ball(0.2), ball(0.6));
        assert!(sharp > 150 && beside < 10, "{sharp} {beside}");
        assert!(soft > 60 && around > beside + 5, "{soft} {around}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_model_texture_repeats_as_its_file_says() {
        let (red, blue) = ([255, 0, 0], [0, 0, 255]);
        for (mode, expected) in [
            (WrappingMode::Repeat, [red, red, blue]),
            (WrappingMode::ClampToEdge, [red, blue, blue]),
            (WrappingMode::MirroredRepeat, [red, blue, red]),
        ] {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.sky.ambient = [1.0; 3];
                let model = w.load_model(&crate::model::sheet(mode, false, [1.0; 3], None));
                w.spawn((Pos::default(), model));
            });
            // A quarter into the first copy, then a quarter and three into the second.
            let seen = look(&world, [[34, 50], [55, 50], [66, 50]]);
            assert!(
                seen.iter().zip(expected).all(|(a, b)| near(*a, b, 15)),
                "{mode:?} {seen:?}"
            );
        }
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn only_a_two_sided_part_is_seen_and_lit_from_behind() {
        let red = |both_sides, turn, mirror| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.sky.sun = [0.0, 0.0, 1.0];
                w.sky.sun_color = [1.0; 3];
                w.sky.background = [0.0; 3];
                let (edge, scale) = (WrappingMode::ClampToEdge, [mirror, 1.0, 1.0]);
                let glb = crate::model::sheet(edge, both_sides, scale, None);
                let model = w.load_model(&glb);
                w.spawn((Pos::default(), Rotation([0.0, turn, 0.0]), model));
            });
            let [left, right] = look(&world, [[34, 50], [66, 50]]);
            u32::from(left[0]) + u32::from(right[0])
        };
        for both_sides in [false, true] {
            assert!(red(both_sides, 0.0, 1.0) > 240);
            assert!(red(both_sides, 0.0, -1.0) > 240, "a mirrored part");
        }
        assert_eq!(red(false, 180.0, 1.0), 0);
        assert!(red(true, 180.0, 1.0) > 240);
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn alpha_cuts_the_surface_only_as_the_file_says() {
        // Seen from above, in the middle of a stripe that is cut and of one that is not.
        let floor = |cutout| {
            let world = world(|w| {
                w.camera.eye = [0.0, 8.0, -0.1];
                w.sky.sun = [0.0, 1.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                let glb = crate::model::sheet(WrappingMode::Repeat, true, [1.0; 3], cutout);
                let model = w.load_model(&glb);
                w.spawn((Pos([0.0, 2.0, 0.0]), Rotation([90.0, 0.0, 0.0]), model));
            });
            look(&world, [[46, 50], [54, 50]]).map(|c| c[1])
        };
        let open = {
            let world = world(|w| {
                w.camera.eye = [0.0, 8.0, -0.1];
                w.sky.sun = [0.0, 1.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            });
            look(&world, [[50, 50]])[0][1]
        };
        let (solid, cut) = (floor(None), floor(Some(0.5)));
        // The stripes have no green, the floor does.
        assert!(solid.iter().all(|&g| g + 30 < open), "{solid:?} {open}");
        let holes = cut.iter().filter(|&&g| g.abs_diff(open) <= 2).count();
        assert_eq!(holes, 1, "{cut:?} {open}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_cut_surface_casts_a_shadow_with_the_same_holes() {
        // The sun is tilted, so the shadow falls beside the sheet, where the
        // camera looks. The sheet has four stripes: red, blue, red, blue.
        let stripes = |cutout| {
            let world = world(|w| {
                w.camera.eye = [-2.0, 8.0, -0.1];
                w.camera.target = [-2.0, 0.0, 0.0];
                w.sky.sun = [1.0, 1.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                let glb = crate::model::sheet(WrappingMode::Repeat, true, [1.0; 3], cutout);
                let model = w.load_model(&glb);
                w.spawn((Pos([0.0, 2.0, 0.0]), Rotation([90.0, 0.0, 0.0]), model));
            });
            let [open, stripes @ ..] =
                look(&world, [[50, 90], [40, 50], [47, 50], [53, 50], [60, 50]]);
            stripes.map(|c| c[0] + 30 < open[0])
        };
        assert_eq!(stripes(None), [true; 4]);
        let cut = stripes(Some(0.5));
        assert!(
            cut == [true, false, true, false] || cut == [false, true, false, true],
            "{cut:?}"
        );
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_out_of_view_is_culled_but_still_casts_its_shadow() {
        let floor = |wall: bool| {
            let world = world(|w| {
                w.camera.eye = [0.0, 6.0, -0.1];
                w.sky.sun = [1.0, 0.5, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                if wall {
                    w.spawn((Pos([6.0, 2.0, 0.0]), Shape::Box([0.5, 4.0, 4.0])));
                }
            });
            let scene = Scene::new(&world, (EDGE, EDGE));
            assert_eq!((scene.drawn, scene.culled), (1, usize::from(wall)));
            look(&world, [[50, 50]])[0][0]
        };
        let (open, shaded) = (floor(false), floor(true));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
    }

    #[test]
    fn every_shape_faces_outward() {
        for (i, mesh) in meshes().iter().enumerate() {
            for t in mesh.chunks(VERTEX_FLOATS * 3) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from_slice(&t[k * VERTEX_FLOATS..]));
                let normal = Vec3::from_slice(&t[3..]);
                // The triangles at the poles of the sphere have no area.
                assert!((b - a).cross(c - a).dot(normal) > -1e-6, "mesh {i}");
            }
            let area = |t: &[f32]| {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from_slice(&t[k * VERTEX_FLOATS..]));
                (b - a).cross(c - a).length()
            };
            assert!(mesh.chunks(VERTEX_FLOATS * 3).any(|t| area(t) > 0.001));
        }
    }

    #[test]
    fn culling_keeps_every_caster_and_puts_the_visible_first() {
        let mut w = world(|w| {
            w.camera.eye = FRONT;
            for x in [300.0, 0.0, -300.0] {
                w.spawn((Pos([x, 0.0, 0.0]), Shape::Box([1.0; 3])));
            }
            let (radius, height) = (0.5, 2.0);
            w.spawn((Pos::default(), Shape::Capsule { radius, height }));
        });
        let scene = Scene::new(&w, (EDGE, EDGE));
        assert_eq!((scene.drawn, scene.culled), (2, 2));
        assert_eq!(scene.shapes, [[1, 3], [2, 2], [1, 1]]);
        assert_eq!(scene.instances.len(), 6 * INSTANCE_FLOATS);
        assert_eq!(scene.instances[12], 0.0, "the box in view comes first");
        w.camera.target = [0.0, 0.0, 10.0];
        let scene = Scene::new(&w, (EDGE, EDGE));
        assert_eq!((scene.drawn, scene.culled), (0, 4));
        assert_eq!(scene.shapes, [[0, 3], [0, 2], [0, 1]]);
    }

    /// Slides objects across every edge of the frame, and a model through its
    /// clip: one with a pixel to show is never culled.
    #[test]
    fn nothing_in_view_is_ever_culled() {
        let mut w = World::default();
        let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
        let (mut shown, mut culled) = (0, 0);
        let mut check = |w: &World| {
            let frame = (160, 90);
            let data =
                crate::describe::describe(w, &serde_json::json!({}), frame, &mut None).unwrap();
            let view = data["objects"][0]["view"].as_str().unwrap();
            let seen = matches!(view, "inside" | "partial");
            assert_eq!(
                data["drawn"].as_u64().unwrap() + data["culled"].as_u64().unwrap(),
                1
            );
            assert!(!seen || data["drawn"] == 1, "{:?} {view}", w.each::<Pos>());
            shown += u32::from(seen);
            culled += u32::from(data["culled"] == 1);
        };
        w.camera.eye = FRONT;
        for i in -20..=20 {
            let v = i as f32 * 0.4;
            for at in [[v, 0.0, 0.0], [0.0, v, 0.0], [v, v, 0.0], [0.0, 0.0, v]] {
                let (radius, height) = (0.3, 1.5);
                for shape in [
                    Shape::Box([0.2, 3.0, 0.2]),
                    Shape::Sphere(0.5),
                    Shape::Capsule { radius, height },
                ] {
                    let id = w.spawn((Pos(at), shape, Rotation([0.0, 0.0, 45.0])));
                    check(&w);
                    w.despawn(id);
                }
                let land = Terrain {
                    size: 1.0,
                    cells: 4,
                    height: 1.0,
                    ..Terrain::default()
                };
                let id = w.spawn((Pos(at), land));
                check(&w);
                w.despawn(id);
                for time in [0.0, 0.25, 0.5, 0.75] {
                    let model = Model {
                        time,
                        ..model.clone().play("reach")
                    };
                    let id = w.spawn((Pos(at), model));
                    check(&w);
                    w.despawn(id);
                }
            }
        }
        assert!(shown > 100 && culled > 100, "{shown} {culled}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_terrain_is_drawn_and_remade_only_when_it_changes() {
        let mut w = world(|w| {
            w.spawn((Pos::default(), Terrain::default()));
        });
        let mut camera = Camera2Image::new().unwrap();
        let mut draw = |w: &World| {
            let png = camera.png(w, 64, 64).unwrap();
            let buffers = camera.0.lands.values().map(|l| l.1.clone());
            (png, buffers.collect::<Vec<_>>())
        };
        let first = draw(&w);
        assert_eq!(first, draw(&w));
        let seed = Terrain {
            seed: 2,
            ..Terrain::default()
        };
        w.set(Id(1), seed);
        let other = draw(&w);
        assert!(first.0 != other.0 && first.1 != other.1);
        w.despawn(Id(1));
        let empty = draw(&w);
        assert!(empty.0 != other.0 && empty.1.is_empty());
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_terrain_takes_a_material_and_shades_from_out_of_view() {
        let flat = |size| Terrain {
            size,
            cells: 4,
            height: 0.0,
            ..Terrain::default()
        };
        let ground = |finish: Material, roof: bool| {
            let world = world(|w| {
                w.camera.eye = [0.0, 6.0, -0.1];
                w.sky.sun = [1.0, 0.5, 0.0];
                w.spawn((Pos::default(), flat(20.0), finish));
                if roof {
                    w.spawn((Pos([6.0, 3.0, 0.0]), flat(4.0)));
                }
            });
            let scene = Scene::new(&world, (EDGE, EDGE));
            assert_eq!((scene.drawn, scene.culled), (1, usize::from(roof)));
            look(&world, [[50, 50]])[0]
        };
        let plain = Material::default();
        let (open, shaded) = (ground(plain, false), ground(plain, true));
        assert!(shaded[1] + 20 < open[1], "open {open:?}, shaded {shaded:?}");
        let glow = [0.0, 0.0, 1.0];
        assert_eq!(ground(Material { glow, ..plain }, false)[2], 255);
    }
}
