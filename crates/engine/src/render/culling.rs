//! Has the GPU choose which instances the camera and the cascades see. The processor
//! then sends an instance only when it changes, wherever the camera goes, and asks for
//! one draw for each mesh and texture. What `describe` counts still comes from the
//! processor.

use super::scene::{Scene, picture};
use super::{INSTANCE_FLOATS, buffer, group, shaders};
use glam::Mat4;

/// Of the arguments of a draw, in `cull.wgsl` too.
const WORDS: usize = 5;
const BLOCK: usize = 256;
/// Below this many shapes the processor chooses.
// shortcut: a guess, for want of a measure on a weak computer; measure and move it.
pub(super) const LEAST: usize = 1000;

/// A run of instances with the same mesh and textures.
pub(super) struct Batch {
    pub what: What,
    /// Whether the camera takes it, and whether the cascades do.
    pub seen: bool,
    pub shades: bool,
    first: u32,
    count: u32,
    ball: [f32; 4],
    /// The arguments of its draw, with nobody in it.
    draw: [u32; WORDS],
}

pub(super) enum What {
    /// One of the meshes of shapes, by the instance whose picture all have.
    Shape(u32),
    /// By its place in `Scene::posed`.
    Part(usize),
}

/// What the GPU chose for each view: the camera, then the cascades.
pub(super) struct Chosen {
    pub instances: wgpu::Buffer,
    pub draws: wgpu::Buffer,
    pub batches: Vec<Batch>,
}

impl Chosen {
    /// Where in `draws` the arguments of one batch are.
    pub fn draw(&self, view: usize, batch: usize) -> u64 {
        ((view * self.batches.len() + batch) * WORDS * 4) as u64
    }
}

/// The batches of a scene, in the order of its instances. `known` tells whether a
/// picture is on the GPU.
pub(super) fn batches(
    scene: &Scene,
    sizes: [u32; 4],
    known: impl Fn(&(usize, usize)) -> bool,
) -> Vec<Batch> {
    let mut out = vec![];
    let (mut vertex, mut start) = (0, 0);
    let key = |i: u32| picture(&scene.instances, i).filter(&known);
    for (mesh, (size, [_, all])) in sizes.into_iter().zip(scene.shapes).enumerate() {
        // The beams are the last boxes, and shade nothing.
        let end = start + all;
        let beams = if mesh == 0 { end - scene.beams } else { end };
        for (run, shades) in [(start..beams, true), (beams..end, false)] {
            let run: Vec<u32> = run.collect();
            for run in run.chunk_by(|a, b| key(*a) == key(*b)) {
                out.push(Batch {
                    what: What::Shape(run[0]),
                    seen: true,
                    shades,
                    first: run[0],
                    count: run.len() as u32,
                    // Every mesh fits in a box of side 1.
                    ball: [0.0, 0.0, 0.0, 0.8661],
                    draw: [size, 0, vertex, 0, 0],
                });
            }
        }
        (vertex, start) = (vertex + size, end);
    }
    for (i, part) in scene.posed.iter().enumerate() {
        let [seen, count] = part.count;
        // Those with a surface the processor chooses and draws.
        if count == 0 || part.surface.is_some() {
            continue;
        }
        let skeleton = &part.pose.skeleton;
        let [x, y, z] = skeleton.center.to_array();
        let indices = part.indices.len() as u32;
        out.push(Batch {
            what: What::Part(i),
            seen: seen > 0,
            shades: true,
            first: part.instance,
            count,
            ball: [x, y, z, skeleton.radius],
            draw: [indices, 0, part.indices.start, part.vertex as u32, 0],
        });
    }
    out
}

/// The sides of what a matrix sees and its near end, facing in. A view that is off
/// sees nothing.
pub(super) fn planes(matrix: Mat4, off: bool) -> [f32; 20] {
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| matrix.row(i));
    let sides = [w + x, w - x, w + y, w - y, z];
    let mut out = [0.0; 20];
    for (out, side) in out.as_chunks_mut::<4>().0.iter_mut().zip(sides) {
        *out = match off {
            true => [0.0, 0.0, 0.0, -1.0e30],
            false => (side / side.truncate().length()).to_array(),
        };
    }
    out
}

pub(super) struct Culler {
    layout: wgpu::BindGroupLayout,
    /// They run in this order.
    steps: [wgpu::ComputePipeline; 4],
    /// Used again in every frame.
    chosen: Option<wgpu::Buffer>,
}

impl Culler {
    /// None when the GPU cannot take the first instance of a draw from a buffer.
    pub fn new(device: &wgpu::Device) -> Option<Self> {
        let needed = wgpu::Features::INDIRECT_FIRST_INSTANCE;
        if !device.features().contains(needed) {
            return None;
        }
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let uniform = wgpu::BufferBindingType::Uniform;
        let kinds = [uniform, read, read, read, write, write, write];
        let entries: Vec<_> = (0..)
            .zip(kinds)
            .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cull.wgsl"),
            source: wgpu::ShaderSource::Wgsl(shaders::source("cull.wgsl").into()),
        });
        let steps = ["count", "add", "place", "draw"].map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(&whole),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        Some(Self {
            layout,
            steps,
            chosen: None,
        })
    }

    /// Chooses among the instances of `batches`, which come first in `placed`. None
    /// when they are more than the GPU takes at once: then the processor chooses.
    pub fn choose(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        placed: &wgpu::Buffer,
        views: &[[f32; 20]],
        batches: Vec<Batch>,
    ) -> Option<Chosen> {
        use wgpu::BufferUsages as Use;
        let last = batches.last()?;
        let count = (last.first + last.count) as usize;
        let given = (count * INSTANCE_FLOATS * 4) as u64;
        let most = given * views.len() as u64;
        let limits = device.limits();
        if most > limits.max_storage_buffer_binding_size || most > limits.max_buffer_size {
            return None;
        }
        let empty = |size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        if self.chosen.as_ref().is_none_or(|old| old.size() < most) {
            let size = most.next_power_of_two().min(limits.max_buffer_size);
            self.chosen = Some(empty(size, Use::STORAGE | Use::VERTEX));
        }
        let chosen = self.chosen.clone().expect("just made");
        let blocks = count.div_ceil(BLOCK);
        let words = |words: Vec<u32>, usage| {
            let words: Vec<f32> = words.into_iter().map(f32::from_bits).collect();
            buffer(device, &words, usage)
        };
        let size = [count, views.len(), batches.len(), blocks].map(|n| n as u32);
        let size = words(size.to_vec(), Use::UNIFORM);
        let sides = buffer(device, views.as_flattened(), Use::STORAGE);
        let about = batches.iter().flat_map(|batch| {
            // An indexed draw has one argument more before the first instance.
            let start = match batch.what {
                What::Shape(_) => 3,
                What::Part(_) => 4,
            };
            let [x, y, z, radius] = batch.ball.map(f32::to_bits);
            [batch.first, batch.count, start, 0, x, y, z, radius]
        });
        let about = words(about.collect(), Use::STORAGE);
        let sums = empty((views.len() * blocks + 1) as u64 * 4, Use::STORAGE);
        let draws = batches.iter().flat_map(|batch| batch.draw);
        let draws: Vec<u32> = draws.collect();
        let draws = words(draws.repeat(views.len()), Use::STORAGE | Use::INDIRECT);
        let part = |buffer, size| {
            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size),
            })
        };
        let resources = [
            size.as_entire_binding(),
            sides.as_entire_binding(),
            about.as_entire_binding(),
            part(placed, given),
            sums.as_entire_binding(),
            part(&chosen, most),
            draws.as_entire_binding(),
        ];
        let bound = group(device, &self.layout, &resources);
        let runs = [
            (views.len() * blocks).div_ceil(64),
            1,
            (views.len() * blocks).div_ceil(64),
            (views.len() * batches.len()).div_ceil(64),
        ];
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_bind_group(0, &bound, &[]);
        for (step, groups) in self.steps.iter().zip(runs) {
            pass.set_pipeline(step);
            pass.dispatch_workgroups(groups as u32, 1, 1);
        }
        drop(pass);
        Some(Chosen {
            instances: chosen,
            draws,
            batches,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::render::Camera2Image;
    use crate::render::tests::{decode, world};
    use crate::*;

    #[test]
    fn the_sides_of_a_view_face_in() {
        let look = glam::camera::rh::proj::directx::perspective(1.0, 1.0, 0.1, 50.0);
        let sides = super::planes(look, false);
        let depth = |p: [f32; 3]| {
            let sides = sides.as_chunks::<4>().0.iter();
            let far = sides.map(|[x, y, z, w]| x * p[0] + y * p[1] + z * p[2] + w);
            far.fold(f32::INFINITY, f32::min)
        };
        assert!(depth([0.0, 0.0, -5.0]) > 1.0);
        // How far outside, in metres.
        assert!((depth([0.0, 0.0, 3.0]) + 3.1).abs() < 0.01);
        assert!(depth([20.0, 0.0, -5.0]) < -10.0);
        assert!(super::planes(look, true).contains(&-1.0e30));
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_gpu_and_the_processor_choose_for_the_same_image() {
        const SIZE: (u32, u32) = (320, 180);
        let mut w = world(|w| {
            for i in 0..1600 {
                let (x, z) = ((i % 40) as f32 * 2.0 - 40.0, (i / 40) as f32 * 2.0 - 40.0);
                let shape = match i % 4 {
                    0 => Shape::Box([0.5, 1.0 + (i % 7) as f32 * 0.3, 0.5]),
                    1 => Shape::Sphere(0.4),
                    2 => Shape::Capsule {
                        radius: 0.3,
                        height: 1.6,
                    },
                    _ => Shape::Cylinder {
                        radius: 0.4,
                        height: 0.8,
                    },
                };
                let color = Color([0.2 + (i % 5) as f32 * 0.15, 0.5, 0.7]);
                w.spawn((
                    Pos([x, 0.5, z]),
                    shape,
                    color,
                    Rotation([0.0, i as f32, 9.0]),
                ));
            }
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([90.0, 1.0, 90.0])));
            let surface =
                w.load_surface("fn surface(at: Point, base: Surface) -> Surface { return base; }");
            for i in 0..8 {
                let at = Pos([i as f32 * 4.0 - 16.0, 3.0, -4.0]);
                w.spawn((at, Shape::Sphere(0.7), surface));
            }
            let model = w.load_model(include_bytes!("../../fixtures/clips.glb"));
            for i in 0..30 {
                w.spawn((Pos([i as f32 * 2.5 - 36.0, 2.0, 1.0]), model.clone()));
            }
            let lamp = Light {
                color: [1.0, 0.6, 0.3],
                range: 9.0,
                shadow: true,
            };
            w.spawn((Pos([3.0, 4.0, 3.0]), lamp));
        });
        let mut on_gpu = Camera2Image::new().unwrap();
        assert!(on_gpu.0.culler.is_some(), "the GPU cannot choose");
        let mut on_cpu = Camera2Image::new().unwrap();
        on_cpu.0.culler = None;
        for (eye, target) in [
            ([0.0, 6.0, 20.0], [0.0, 0.0, 0.0]),
            ([-30.0, 2.0, -30.0], [-10.0, 1.0, 5.0]),
            ([0.0, 40.0, 0.1], [0.0, 0.0, 0.0]),
        ] {
            (w.camera.eye, w.camera.target) = (eye, target);
            let before = on_gpu.0.sent;
            let one = decode(on_gpu.png(&w, SIZE.0, SIZE.1, &[]).unwrap());
            let other = decode(on_cpu.png(&w, SIZE.0, SIZE.1, &[]).unwrap());
            let wrong = one.iter().zip(&other).filter(|(a, b)| a != b);
            assert_eq!(wrong.count(), 0, "from {eye:?}");
            assert!(one.iter().any(|v| *v != one[0]), "an empty image");
            // Only the first image sends the shapes: the camera moves nothing.
            let sent = on_gpu.0.sent - before;
            assert!(before == 0 || sent < 200, "{sent}");
        }
        let draws = [on_gpu.0.draws.get(), on_cpu.0.draws.get()];
        assert!(draws[0] < draws[1], "{draws:?}");
    }
}
