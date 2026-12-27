//! Light probes: a grid of points that see what stands still around them, and give
//! surfaces the light that arrives there in place of `Sky::ambient` and `ground`.

use super::{
    DEPTH, Renderer, Scene, buffer, group, lamps, object_pipelines, post, shader, shaders, shadow,
};
use crate::{Light, Probes, Sky, Terrain, World};
use glam::camera::rh::proj::directx::perspective;
use glam::camera::rh::view::look_to_mat4;
use glam::{Mat4, Vec3};
use std::sync::Arc;

/// Pixels on a side of each of the six pictures of a probe.
const FACE: u32 = 16;
/// The most probes of a box; a tighter `spacing` is widened to fit.
const MOST: u32 = 256;
/// In a window, how many frames a change waits before the probes are made again:
/// what keeps changing then stops the game twice a second, not at every frame.
const WAIT: u32 = 30;
/// How many frames between two looks of a window for a change: a look builds the
/// whole still scene.
const LOOK: u32 = 15;
/// Pixels on a side of each of the six pictures of `Sky::local_reflections`.
const CAPTURE: u32 = 128;
/// Each pass carries the light one surface farther.
const PASSES: usize = 3;

/// The box of probes: where the first is, the way between two and how many.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Grid {
    pub origin: Vec3,
    pub step: Vec3,
    pub count: [u32; 3],
}

impl Grid {
    fn new(center: Vec3, probes: Probes) -> Self {
        let size = Vec3::from(probes.size).abs();
        let mut spacing = if probes.spacing > 0.1 {
            probes.spacing
        } else {
            0.1
        };
        let count = loop {
            let count = size
                .to_array()
                .map(|v| ((v / spacing).ceil() as u32).min(MOST) + 1);
            if count.iter().map(|&v| u64::from(v)).product::<u64>() <= u64::from(MOST) {
                break count;
            }
            spacing *= 1.1;
        };
        let gaps = Vec3::from(count.map(|c| (c - 1).max(1) as f32));
        Self {
            origin: center - size / 2.0,
            step: (size / gaps).max(Vec3::splat(0.01)),
            count,
        }
    }

    fn places(&self) -> impl Iterator<Item = Vec3> {
        let [x, y, z] = self.count;
        (0..x * y * z).map(move |i| {
            let at = [i % x, i / x % y, i / (x * y)].map(|v| v as f32);
            self.origin + self.step * Vec3::from(at)
        })
    }
}

/// Everything that what the probes see depends on: the same gives the same light.
#[derive(PartialEq)]
struct Seen {
    grid: Grid,
    sky: Sky,
    shadows: u32,
    lamps: Vec<([f32; 3], Light, [f32; 4])>,
    instances: Vec<u32>,
    meshes: Vec<usize>,
    lands: Vec<Terrain>,
    pictures: Vec<usize>,
}

pub(super) struct Baked {
    seen: Seen,
    pub grid: Grid,
    /// Six texels across for the six ways, one row for each probe; below them,
    /// the pictures of `Sky::local_reflections`.
    pub light: wgpu::TextureView,
    /// The row where those pictures start, 0 without them.
    capture: u32,
}

impl Baked {
    /// The last three vectors of the frame of `render.wgsl`.
    pub fn measures(&self) -> [f32; 12] {
        let mut measures = self.grid.measures(true);
        measures[7] = self.capture as f32;
        measures
    }
}

/// The probes being made again, a part at each frame.
pub(super) struct Job {
    seen: Seen,
    /// What has to stay as it was for the rest to be drawn.
    assets: Assets,
    still: Scene,
    uniforms: Vec<wgpu::Buffer>,
    atlas: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// What the first pass reads, then what each pass writes and the next reads.
    dark: wgpu::TextureView,
    lit: [wgpu::TextureView; 2],
    lights: wgpu::Buffer,
    faces: wgpu::Buffer,
    reaching: wgpu::Buffer,
    layers: wgpu::TextureView,
    marks: wgpu::Buffer,
    marked: wgpu::Buffer,
    blank: wgpu::TextureView,
    placed: Option<wgpu::Buffer>,
    pipeline: wgpu::RenderPipeline,
    gather: wgpu::RenderPipeline,
    gathered: wgpu::BindGroup,
    /// Probes made so far, counted again in each pass.
    done: u32,
}

/// The files of the world and its terrains.
#[derive(PartialEq)]
struct Assets(Vec<usize>, Vec<Terrain>);

fn assets(world: &World) -> Assets {
    let models = world.parts.models.iter();
    let models = models.map(|m| m.as_ref().map_or(0, |m| Arc::as_ptr(m) as usize));
    let pictures = world.pictures.iter().chain(world.panorama.iter());
    let pictures = pictures.map(|p| Arc::as_ptr(p) as usize);
    let lands = world.each::<Terrain>().into_iter().map(|(_, land)| land);
    Assets(models.chain(pictures).collect(), lands.collect())
}

/// The box of the first object that has one, when the image can use it, and how
/// many probes a window may make again at each frame.
fn wanted(world: &World) -> Option<(Grid, u32)> {
    if world.sky.exposure <= 0.0 || world.sky.exposure.is_nan() || world.only.is_some() {
        return None;
    }
    let mut boxes = world.each::<Probes>().into_iter();
    let (id, probes) = boxes.find(|(id, _)| !world.hides(*id))?;
    let crate::Pos(at) = world.get(id)?;
    Some((
        Grid::new(at.into(), probes),
        world.sky.probes_per_frame.max(0.0) as u32,
    ))
}

impl Renderer {
    /// Makes the light of the probes again if what they see changed.
    pub(super) fn bake(&mut self, world: &World) {
        let Some((grid, per_frame)) = wanted(world) else {
            (self.probes, self.baking) = (None, None);
            return;
        };
        // What changes while they are being made is seen after.
        if let Some(job) = self.baking.take()
            && self.live
            && per_frame > 0
            && job.seen.grid == grid
            && job.assets == assets(world)
        {
            self.go_on(world, job, per_frame);
            return;
        }
        if self.live && self.probes.as_ref().is_some_and(|b| b.seen.grid == grid) {
            self.unseen += 1;
            if self.unseen < LOOK {
                return;
            }
        }
        self.unseen = 0;
        let size = grid.step * Vec3::from(grid.count.map(|c| (c - 1) as f32));
        let middle = grid.origin + size / 2.0;
        // What shades the box from somewhat outside of it, too.
        // Only the first is read; nor does `Sky::sky_shade` count inside the box.
        let cascades = std::array::from_fn(|i| {
            let mut one = shadow::Cascade::around(world, middle, size.length() / 2.0 + 4.0);
            one.off |= i > 0;
            one
        });
        let still = Scene::still(world, cascades, &mut self.still);
        let lamps = lamps(world);
        let seen = Seen {
            grid,
            sky: world.sky,
            shadows: world.shadows.to_bits(),
            lamps: lamps.iter().map(|&(_, at, l, aim)| (at, l, aim)).collect(),
            instances: still.instances.iter().map(|v| v.to_bits()).collect(),
            meshes: still
                .posed
                .iter()
                .map(|p| Arc::as_ptr(&p.pose) as usize)
                .collect(),
            lands: still.lands.iter().map(|l| l.terrain().clone()).collect(),
            pictures: (world.pictures.iter().map(|p| Arc::as_ptr(p) as usize))
                .chain(world.panorama.iter().map(|p| Arc::as_ptr(p) as usize))
                .collect(),
        };
        if self.probes.as_ref().is_some_and(|baked| baked.seen == seen) {
            self.stale = 0;
            return;
        }
        // Probes made a few at a time do not stop the game: no need to wait.
        if self.live
            && per_frame == 0
            && self
                .probes
                .as_ref()
                .is_some_and(|b| b.seen.grid == seen.grid)
        {
            self.stale += LOOK;
            if self.stale < WAIT {
                return;
            }
        }
        self.stale = 0;
        // Without probes to show meanwhile, all are made at once.
        let at_once = !self.live
            || per_frame == 0
            || self.probes.as_ref().is_none_or(|b| b.seen.grid != grid);
        let job = self.start(world, still, seen);
        self.go_on(world, job, if at_once { u32::MAX } else { per_frame });
    }

    fn start(&mut self, world: &World, still: Scene, seen: Seen) -> Job {
        let grid = seen.grid;
        self.textures(world, &still);
        let sky = world.sky;
        let lamps = lamps(world);
        let places: Vec<Vec3> = grid.places().collect();
        let probes = places.len() as u32;
        let target = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let (wide, tall) = match sky.local_reflections {
            true => (6 * CAPTURE, probes + CAPTURE),
            false => (6, probes),
        };
        let view = |renderer: &Self, width, height, format| {
            let texture = renderer.texture(width, height, format, target);
            texture.create_view(&Default::default())
        };
        let atlas = view(self, 6 * FACE, FACE * probes, post::WIDE);
        let depth = view(self, 6 * FACE, FACE * probes, DEPTH);
        let dark = view(self, wide, tall, post::WIDE);
        let lit = [0, 1].map(|_| {
            let usage = target | wgpu::TextureUsages::COPY_DST;
            let texture = self.texture(wide, tall, post::WIDE, usage);
            texture.create_view(&Default::default())
        });
        let faces = self.shadows.update(
            &self.device,
            &self.queue,
            &still.cascades,
            &still.lanterns,
            0.0,
        );
        let mut faces = faces;
        faces.resize(faces.len().max(16), 0.0);
        let faces = buffer(&self.device, &faces, wgpu::BufferUsages::STORAGE);
        // shortcut: a `Spot` with an image lights them without it.
        let mut lights = self.lamp_data(&lamps, &still, &[]);
        lights.resize(lights.len().max(super::LAMP_FLOATS), 0.0);
        let lights = buffer(&self.device, &lights, wgpu::BufferUsages::STORAGE);
        // Every lamp for every part: the parts of the screen mean nothing here.
        let reaching = super::tiles::everywhere(lamps.len() as u32);
        let reaching: Vec<f32> = reaching.into_iter().map(f32::from_bits).collect();
        let reaching = buffer(&self.device, &reaching, wgpu::BufferUsages::STORAGE);
        // No marks: they are too small for what a probe sees.
        let (layers, ..) = self
            .decals
            .gather(&self.device, &self.queue, world, Mat4::IDENTITY);
        let marks = buffer(&self.device, &[0.0; 24], wgpu::BufferUsages::STORAGE);
        let marked = buffer(&self.device, &[0.0; 288], wgpu::BufferUsages::STORAGE);
        let blank = self.blank();
        let placed = (!still.instances.is_empty())
            .then(|| buffer(&self.device, &still.instances, wgpu::BufferUsages::VERTEX));
        let pipeline = {
            let wide = self.wide.get_or_insert_with(|| {
                object_pipelines(&self.device, &shader(&self.device), post::WIDE, 1)
            });
            wide[0].clone()
        };

        let ways = ways();
        let near = crate::describe::NEAR;
        let lens = perspective(std::f32::consts::FRAC_PI_2, 1.0, near, crate::describe::FAR);
        // Last, the point of `Sky::local_reflections`: the middle of the box.
        let middle = grid.origin + grid.step * Vec3::from(grid.count.map(|c| (c - 1) as f32)) / 2.0;
        let uniforms: Vec<wgpu::Buffer> = places
            .iter()
            .chain(sky.local_reflections.then_some(&middle))
            .flat_map(|&at| ways.map(|(way, up)| (at, lens * look_to_mat4(at, way, up), way)))
            .map(|(at, seen, way)| {
                let mut frame = seen.to_cols_array().to_vec();
                for cascade in &still.cascades {
                    frame.extend(cascade.matrix.to_cols_array());
                }
                for (i, cascade) in still.cascades.iter().enumerate() {
                    let measures = cascade.measures();
                    // The last one says how much `Sky::sky_shade` takes: nothing.
                    frame.extend(if i < 4 { measures } else { [0.0; 4] });
                }
                let add = sky.toward_sun().extend(1.0);
                frame.extend(at.extend(lamps.len() as f32).to_array());
                frame.extend(add.to_array());
                frame.extend(Vec3::from(sky.sun_color).extend(1.0).to_array());
                frame.extend(Vec3::from(sky.ambient).extend(0.0).to_array());
                frame.extend(way.extend(0.0).to_array());
                // No fog, mirrors or shafts: the light is what is measured.
                frame.extend([0.0; 4]);
                let shown = f32::from(u8::from(self.panorama.0.is_some()));
                frame.extend([0.0, shown, 0.0, 0.0]);
                frame.extend(Vec3::from(sky.ground).extend(0.0).to_array());
                frame.extend(grid.measures(true));
                buffer(&self.device, &frame, wgpu::BufferUsages::UNIFORM)
            })
            .collect();

        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(shaders::source("probes.wgsl").into()),
            });
        let gather = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                    entry_point: Some("gather"),
                    targets: &[Some(post::WIDE.into())],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
        // The sky that shows where a probe sees nothing.
        let above = Vec3::from(sky.ambient).extend(f32::from(u8::from(self.panorama.0.is_some())));
        let below = Vec3::from(sky.ground).extend(0.0);
        let colors: Vec<f32> = [above.to_array(), below.to_array()].concat();
        let colors = buffer(&self.device, &colors, wgpu::BufferUsages::UNIFORM);
        let gathered = group(
            &self.device,
            &gather.get_bind_group_layout(0),
            &[
                wgpu::BindingResource::TextureView(&atlas),
                wgpu::BindingResource::TextureView(&self.panorama.1),
                wgpu::BindingResource::Sampler(&self.around),
                colors.as_entire_binding(),
            ],
        );

        Job {
            seen,
            assets: assets(world),
            still,
            uniforms,
            atlas,
            depth,
            dark,
            lit,
            lights,
            faces,
            reaching,
            layers,
            marks,
            marked,
            blank,
            placed,
            pipeline,
            gather,
            gathered,
            done: 0,
        }
    }

    /// Makes up to `most` more probes of `job`; the last one puts them in use.
    fn go_on(&mut self, world: &World, mut job: Job, most: u32) {
        let still = &job.still;
        self.textures(world, still);
        self.shadows.update(
            &self.device,
            &self.queue,
            &still.cascades,
            &still.lanterns,
            0.0,
        );
        // The probes draw the maps for what stands still.
        self.shadows.forget();
        self.lands.update(&self.device, world, &still.lands);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.meshes(still, &mut encoder);
        let placed = job.placed.as_ref();
        for i in 0..self.shadows.count() {
            self.objects(
                &mut self.shadows.pass(&mut encoder, i),
                still,
                placed,
                Some(i),
            );
        }
        for face in 0..6 * still.lanterns.len() {
            let lamp = shadow::CASCADES + face / 6;
            let mut pass = self.shadows.lamp_pass(&mut encoder, face);
            self.objects(&mut pass, still, placed, Some(lamp));
        }
        let capture = job.seen.sky.local_reflections;
        let probes = job.uniforms.len() as u32 / 6 - u32::from(capture);
        let all = probes * PASSES as u32;
        let end = job.done.saturating_add(most).min(all);
        while job.done < end {
            let pass_at = (job.done / probes) as usize;
            let first = job.done % probes;
            let count = (end - job.done).min(probes - first);
            let before = match pass_at {
                0 => &job.dark,
                i => &job.lit[(i - 1) % 2],
            };
            let after = &job.lit[pass_at % 2];
            let uniforms = &job.uniforms[first as usize * 6..(first + count) as usize * 6];
            let frames = self.probe_frames(&job, uniforms, before);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(cleared(&job.atlas))],
                depth_stencil_attachment: Some(super::depth_to(&job.depth)),
                ..Default::default()
            });
            for (i, frame) in (first * 6..).zip(&frames) {
                let (x, y) = (i % 6 * FACE, i / 6 * FACE);
                pass.set_viewport(x as f32, y as f32, FACE as f32, FACE as f32, 0.0, 1.0);
                pass.set_pipeline(&job.pipeline);
                pass.set_bind_group(0, frame, &[]);
                self.objects(&mut pass, still, placed, None);
            }
            drop(pass);
            // Only the rows of these probes; the others stay.
            let mut kept = cleared(after);
            kept.ops.load = wgpu::LoadOp::Load;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(kept)],
                ..Default::default()
            });
            pass.set_scissor_rect(0, first, 6, count);
            pass.set_pipeline(&job.gather);
            pass.set_bind_group(0, &job.gathered, &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            job.done += count;
        }
        let light = job.lit[(PASSES - 1) % 2].clone();
        if job.done == all && capture {
            self.capture(&job, &mut encoder, &light, probes);
        }
        self.queue.submit([encoder.finish()]);
        if job.done < all {
            self.baking = Some(job);
            return;
        }
        let grid = job.seen.grid;
        self.probes = Some(Baked {
            seen: job.seen,
            grid,
            light,
            capture: if capture { probes } else { 0 },
        });
    }

    /// Draws the six pictures from the middle of the box, lit by `light`, and
    /// copies them under its rows of probes.
    fn capture(
        &mut self,
        job: &Job,
        encoder: &mut wgpu::CommandEncoder,
        light: &wgpu::TextureView,
        probes: u32,
    ) {
        use wgpu::TextureUsages as Use;
        let usage = Use::RENDER_ATTACHMENT | Use::COPY_SRC;
        let color = self.texture(6 * CAPTURE, CAPTURE, post::WIDE, usage);
        let depth = self.texture(6 * CAPTURE, CAPTURE, DEPTH, usage);
        // What is read can not be what is copied into in the same pass.
        let frames = self.probe_frames(job, &job.uniforms[probes as usize * 6..], light);
        let color_view = color.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(cleared(&color_view))],
            depth_stencil_attachment: Some(super::depth_to(
                &depth.create_view(&Default::default()),
            )),
            ..Default::default()
        });
        for (i, frame) in (0u32..).zip(&frames) {
            let side = CAPTURE as f32;
            pass.set_viewport((i * CAPTURE) as f32, 0.0, side, side, 0.0, 1.0);
            pass.set_pipeline(&job.pipeline);
            pass.set_bind_group(0, frame, &[]);
            self.objects(&mut pass, &job.still, job.placed.as_ref(), None);
        }
        drop(pass);
        let mut into = light.texture().as_image_copy();
        into.origin.y = probes;
        encoder.copy_texture_to_texture(color.as_image_copy(), into, color.size());
    }

    fn probe_frames(
        &self,
        job: &Job,
        uniforms: &[wgpu::Buffer],
        before: &wgpu::TextureView,
    ) -> Vec<wgpu::BindGroup> {
        uniforms
            .iter()
            .map(|uniform| {
                group(
                    &self.device,
                    &job.pipeline.get_bind_group_layout(0),
                    &[
                        uniform.as_entire_binding(),
                        wgpu::BindingResource::TextureView(&self.shadows.map),
                        wgpu::BindingResource::Sampler(&self.shadows.compare),
                        job.lights.as_entire_binding(),
                        wgpu::BindingResource::TextureView(&self.panorama.1),
                        wgpu::BindingResource::Sampler(&self.around),
                        wgpu::BindingResource::TextureView(&self.shadows.lamp_map),
                        job.faces.as_entire_binding(),
                        job.reaching.as_entire_binding(),
                        wgpu::BindingResource::TextureView(&job.blank),
                        job.marks.as_entire_binding(),
                        wgpu::BindingResource::TextureView(&job.layers),
                        job.marked.as_entire_binding(),
                        wgpu::BindingResource::TextureView(before),
                    ],
                )
            })
            .collect()
    }
}

impl Grid {
    /// The last three vectors of the frame of `render.wgsl`.
    pub fn measures(&self, on: bool) -> [f32; 12] {
        let [x, y, z] = self.count.map(|c| c as f32);
        let (o, s) = (self.origin, self.step);
        let on = f32::from(u8::from(on));
        [o.x, o.y, o.z, on, s.x, s.y, s.z, 0.0, x, y, z, 0.0]
    }
}

/// What each picture looks at, and its up; `probes.wgsl` has the same.
fn ways() -> [(Vec3, Vec3); 6] {
    [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::Y, Vec3::Z),
        (Vec3::NEG_Y, Vec3::Z),
        (Vec3::Z, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
    ]
}

/// Nothing drawn has an alpha of 0, which `probes.wgsl` reads as the sky.
fn cleared(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_of_probes_reaches_its_edges_and_never_has_too_many() {
        let probes = |size, spacing| Grid::new(Vec3::ONE, Probes { size, spacing });
        let grid = probes([4.0, 2.0, 4.0], 2.0);
        assert_eq!(grid.count, [3, 2, 3]);
        assert_eq!(grid.places().next(), Some(Vec3::new(-1.0, 0.0, -1.0)));
        assert_eq!(grid.places().last(), Some(Vec3::new(3.0, 2.0, 3.0)));
        for spacing in [0.0, -1.0, f32::NAN, 0.001] {
            let count = probes([1000.0, 10.0, 1000.0], spacing).count;
            assert!(count.iter().product::<u32>() <= MOST, "{count:?}");
        }
    }
}
