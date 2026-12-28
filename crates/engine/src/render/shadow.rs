//! Shadows: depth maps drawn from the side of the sun, each for a farther and
//! wider part of the view, and six around each lamp that casts one.

use super::scene::Scene;
use super::{INSTANCE_FLOATS, bytes, depth_to, group};
use crate::describe::{FAR, Lamp, lamps};
use crate::{Id, World};
use glam::camera::rh::proj::directx::{orthographic, perspective};
use glam::camera::rh::view::look_to_mat4;
use glam::{Mat4, Vec3};
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
/// Four of the sun, the last only with `Sky::fine_shadows`, then the one seen
/// from above for `Sky::sky_shade`.
pub(super) const CASCADES: usize = SUNS + 1;
const SUNS: usize = 4;
/// From the middle to a side of the map seen from above, in metres.
const OVERHEAD: f32 = 40.0;
/// How far each map reaches, as a part of `World::shadows`. A camera whose target
/// is farther than that stretches the last one.
/// How many lamps cast a shadow, the side of each of their six maps and how near
/// to the lamp they begin.
pub(crate) const LAMPS: usize = 16;
const LAMP_SIZE: u32 = 512;
const LAMP_NEAR: f32 = 0.05;
/// The maps that the casters are told apart for: the cascades, then the lamps.
pub(crate) const PASSES: usize = CASCADES + LAMPS;
const ENDS: [f32; SUNS] = [15.0 / 160.0, 50.0 / 160.0, 1.0, 1.0];
const FINE_ENDS: [f32; SUNS] = [7.0 / 160.0, 20.0 / 160.0, 55.0 / 160.0, 1.0];
/// The last part of each map mixes with the next one; `render.wgsl` has the same.
const BLEND: f32 = 0.1;
/// How far toward the sun an object still casts a shadow into the view.
const REACH: f32 = 1000.0;

/// The part of the view that one map covers, as the sun sees it.
pub(crate) struct Cascade {
    pub matrix: Mat4,
    end: f32,
    half: f32,
    fine: bool,
    /// `World::shadows` is zero: nothing is drawn into the map.
    pub off: bool,
}

impl Cascade {
    fn texel(&self) -> f32 {
        2.0 * self.half / SHADOW_SIZE as f32
    }

    fn depth(&self) -> f32 {
        REACH + self.half
    }

    /// One map over a ball, wherever the camera is: for the light probes.
    #[cfg(feature = "effects")]
    pub fn around(world: &World, center: Vec3, radius: f32) -> Self {
        let half = radius.max(1.0);
        let turn = turned(world);
        let sides = orthographic(-half, half, -half, half, -REACH, half);
        Self {
            matrix: sides * Mat4::from_translation(-turn.transform_point3(center)) * turn,
            end: 1.0e9,
            half,
            fine: false,
            off: world.shadows.is_nan() || world.shadows <= 0.0,
        }
    }

    /// The map seen from above, with `Sky::sky_shade` in place of how far it
    /// reaches.
    pub fn overhead(world: &World) -> Self {
        let much = if world.sky.sky_shade > 0.0 {
            world.sky.sky_shade.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let turn = look_to_mat4(Vec3::ZERO, Vec3::NEG_Y, Vec3::X);
        // In steps of 5 m, which are whole texels: the map is drawn again only
        // when the eye goes past one.
        let eye = turn.transform_point3(world.camera.eye.into());
        let center = (eye / 5.0).round() * 5.0;
        let half = OVERHEAD;
        let sides = orthographic(-half, half, -half, half, -REACH, half);
        Self {
            matrix: sides * Mat4::from_translation(-center) * turn,
            end: much,
            half,
            fine: true,
            off: much <= 0.0,
        }
    }

    /// What the shader needs to choose this map and to read it.
    pub fn measures(&self) -> [f32; 4] {
        // A surface must not shade itself: the bias is 8 cm toward the sun, and
        // the offset along the normal grows with the texels.
        let (bias, offset) = (0.08 / self.depth(), 0.02 + 1.4 * self.texel());
        let metre = if self.fine { 0.5 / self.half } else { 0.0 };
        [self.end, bias, offset, metre]
    }

    /// Whether a ball may shade what this map covers. In doubt, such as with NaN, it may.
    pub fn catches(&self, center: Vec3, radius: f32) -> bool {
        let p = self.matrix.transform_point3(center);
        let (beside, along) = (1.0 + radius / self.half, radius / self.depth());
        let outside = p.x.abs() > beside || p.y.abs() > beside || p.z < -along || p.z > 1.0 + along;
        !self.off && !outside
    }
}

/// Into the sun's view.
fn turned(world: &World) -> Mat4 {
    let sun = world.sky.toward_sun();
    let up = if sun.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
    look_to_mat4(Vec3::ZERO, -sun, up)
}

pub(crate) fn cascades(world: &World, (width, height): (u32, u32)) -> [Cascade; CASCADES] {
    let camera = world.camera;
    let eye = Vec3::from(camera.eye);
    let [_, _, forward] = camera.basis();
    let turn = turned(world);
    let aspect = width.max(1) as f32 / height.max(1) as f32;
    // From the middle to a corner of a straight frame.
    let corner = camera.span.abs() * 0.5 * aspect.hypot(1.0);
    let tangent = (camera.fov_degrees.to_radians() * 0.5).tan() * aspect.hypot(1.0);
    // Of the angle between the middle and a corner of the frame.
    let cos = 1.0 / tangent.hypot(1.0);
    let target = eye.distance(camera.target.into());
    let off = world.shadows.is_nan() || world.shadows <= 0.0;
    // The maps still need a size when off.
    let reach = if off { 1.0 } else { world.shadows.min(FAR) };
    let fine = world.sky.fine_shadows;
    let used = if fine { SUNS } else { SUNS - 1 };
    let mut ends = if fine { FINE_ENDS } else { ENDS }.map(|part| part * reach);
    ends[used - 1] = ends[used - 1].max(target * 1.25).min(FAR);
    ends[SUNS - 1] = ends[used - 1];
    std::array::from_fn(|i| {
        if i == SUNS {
            return Cascade::overhead(world);
        }
        let start = if i == 0 {
            0.0
        } else {
            ends[i - 1] * (1.0 - BLEND)
        };
        let end = ends[i];
        // The smallest ball around this part of the view. It keeps its size when the
        // camera turns, and so do the texels.
        let (middle, radius) = if camera.span == 0.0 {
            let middle = ((start + end) / (2.0 * cos)).min(end * cos);
            let radius = (end * end + middle * middle - 2.0 * end * middle * cos).sqrt();
            (middle, radius)
        } else {
            // The nearest depth that is this far from the eye inside the frame.
            let near = (start * start - corner * corner).max(0.0).sqrt();
            ((near + end) * 0.5, ((end - near) * 0.5).hypot(corner))
        };
        let half = radius * 1.01;
        // In whole texels, or the edges of the shadows crawl when the camera moves.
        let texel = 2.0 * half / SHADOW_SIZE as f32;
        let center = turn.transform_point3(eye + forward * middle);
        let center = (center / texel).round() * texel;
        let sides = orthographic(-half, half, -half, half, -REACH, half);
        Cascade {
            matrix: sides * Mat4::from_translation(-center) * turn,
            end,
            half,
            fine,
            off: off || i >= used,
        }
    })
}

/// A lamp that casts a shadow, and its object, which does not shade it.
pub(crate) struct Lantern {
    pub id: Id,
    at: Vec3,
    range: f32,
}

impl Lantern {
    /// Whether a ball of the object `id` may shade what the lamp lights.
    pub fn catches(&self, id: Option<Id>, center: Vec3, radius: f32) -> bool {
        id != Some(self.id) && self.at.distance(center) <= self.range + radius
    }

    /// What each of its maps sees, along +x, -x, +y, -y, +z and -z. A little wider
    /// than a face of a cube, so that no seam shows between two.
    fn faces(&self) -> [Mat4; 6] {
        let far = self.range.clamp(2.0 * LAMP_NEAR, FAR);
        let lens = perspective(92f32.to_radians(), 1.0, LAMP_NEAR, far);
        [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ]
        .map(|way| {
            let up = if way.y == 0.0 { Vec3::Y } else { Vec3::Z };
            lens * look_to_mat4(self.at, way, up)
        })
    }
}

/// The lamps that cast a shadow, in the order of their maps. With more than there
/// are maps, those whose light reaches nearest to the camera.
pub(crate) fn lanterns(world: &World) -> Vec<Lantern> {
    let mut shading = lamps(world);
    shading.retain(|(_, _, l, _): &Lamp| l.shadow);
    if shading.len() > LAMPS {
        let eye = Vec3::from(world.camera.eye);
        let far = |(_, at, l, _): &Lamp| eye.distance((*at).into()) - l.range;
        shading.sort_by(|a, b| far(a).total_cmp(&far(b)));
    }
    let lantern = |(id, at, l, _): Lamp| Lantern {
        id,
        at: at.into(),
        range: l.range,
    };
    shading.into_iter().take(LAMPS).map(lantern).collect()
}

fn hash(write: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut hasher = DefaultHasher::new();
    write(&mut hasher);
    hasher.finish()
}

/// The matrix of one map, its binding and the map.
type Layer = (wgpu::Buffer, wgpu::BindGroup, wgpu::TextureView);

/// `count` maps of `size`, and the view of them all.
fn layers(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    size: u32,
    count: usize,
) -> (Vec<Layer>, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: count as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let layer = |i| {
        let matrix = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bound = group(
            device,
            &pipeline.get_bind_group_layout(0),
            &[matrix.as_entire_binding()],
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: i as u32,
            array_layer_count: Some(1),
            ..Default::default()
        });
        (matrix, bound, view)
    };
    let all = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    ((0..count).map(layer).collect(), all)
}

/// For each lamp, everything that its maps are drawn from.
fn lamp_keys(scene: &Scene) -> Vec<u64> {
    if scene.lanterns.is_empty() {
        return vec![];
    }
    let instances: Vec<u64> = scene
        .instances
        .chunks(INSTANCE_FLOATS)
        .map(|one| hash(|h| one.iter().for_each(|v| v.to_bits().hash(h))))
        .collect();
    let lanterns = scene.lanterns.iter().enumerate();
    let keys = lanterns.map(|(l, lantern)| {
        let takes = |i: usize| scene.casts.get(i).is_some_and(|c| c[CASCADES + l]);
        hash(|h| {
            lantern.id.0.hash(h);
            lantern.at.to_array().map(f32::to_bits).hash(h);
            lantern.range.to_bits().hash(h);
            scene.stamp.hash(h);
            for land in &scene.lands {
                land.hash_cast(CASCADES + l, h);
            }
            for (i, one) in instances.iter().enumerate() {
                if takes(i) {
                    one.hash(h);
                }
            }
            for part in &scene.posed {
                let [_, all] = part.count;
                let taken = part.instance..part.instance + all;
                if taken.into_iter().any(|i| takes(i as usize)) {
                    (part.pose.serial, part.indices.start, part.indices.end).hash(h);
                    (part.vertex, part.texture, part.instance).hash(h);
                }
            }
        })
    });
    keys.collect()
}

pub(super) struct Shadows {
    pub pipeline: wgpu::RenderPipeline,
    /// The maps of the cascades, then six for each lamp.
    cascades: Vec<Layer>,
    lamps: Vec<Layer>,
    /// What the six maps of each lamp were last drawn from.
    drawn: Vec<Option<u64>>,
    /// The same for the maps of the sun, but for the instances themselves.
    sun: [Option<u64>; CASCADES],
    pub map: wgpu::TextureView,
    pub lamp_map: wgpu::TextureView,
    pub compare: wgpu::Sampler,
}

impl Shadows {
    pub fn new(device: &wgpu::Device, pipeline: wgpu::RenderPipeline) -> Self {
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The others are made when something asks for them.
        let (cascades, map) = layers(device, &pipeline, SHADOW_SIZE, SUNS - 1);
        // Next to nothing until a lamp asks for a shadow.
        let (_, lamp_map) = layers(device, &pipeline, 1, 1);
        Self {
            pipeline,
            cascades,
            lamps: vec![],
            drawn: vec![],
            sun: [None; CASCADES],
            map,
            lamp_map,
            compare,
        }
    }

    /// Gets the maps ready, and gives the matrices of those of the lamps.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cascades: &[Cascade; CASCADES],
        lanterns: &[Lantern],
        time: f32,
    ) -> Vec<f32> {
        let needed = match cascades.iter().rposition(|one| !one.off) {
            Some(last) => (last + 1).max(SUNS - 1),
            None => SUNS - 1,
        };
        if self.cascades.len() < needed {
            (self.cascades, self.map) = layers(device, &self.pipeline, SHADOW_SIZE, needed);
            self.sun = [None; CASCADES];
        }
        for (cascade, (matrix, ..)) in cascades.iter().zip(&self.cascades) {
            queue.write_buffer(matrix, 0, &bytes(&cascade.matrix.to_cols_array()));
            queue.write_buffer(matrix, 64, &bytes(&[time, 0.0, 0.0, 0.0]));
        }
        if self.lamps.len() < 6 * lanterns.len() {
            let count = 6 * lanterns.len();
            (self.lamps, self.lamp_map) = layers(device, &self.pipeline, LAMP_SIZE, count);
            self.drawn.clear();
        }
        let mut all = vec![];
        for (face, (matrix, ..)) in lanterns.iter().flat_map(Lantern::faces).zip(&self.lamps) {
            let face = face.to_cols_array();
            queue.write_buffer(matrix, 0, &bytes(&face));
            queue.write_buffer(matrix, 64, &bytes(&[time, 0.0, 0.0, 0.0]));
            all.extend(face);
        }
        all
    }

    /// Which lamps have to draw their maps again: those whose own place or casters
    /// changed since the last time. The others keep what is in them.
    pub fn stale(&mut self, scene: &Scene) -> Vec<bool> {
        self.drawn.resize(scene.lanterns.len(), None);
        let stale = lamp_keys(scene).into_iter().zip(&mut self.drawn);
        let stale = stale.map(|(key, drawn)| {
            let changed = Some(key) != *drawn;
            *drawn = Some(key);
            changed
        });
        stale.collect()
    }

    /// Which maps of the sun have to be drawn again. `moved` says whether an
    /// instance changed since the frame before, which the upload already saw, so
    /// nothing is compared twice; the others keep what is in them.
    pub fn old(&mut self, scene: &Scene, moved: bool) -> [bool; CASCADES] {
        std::array::from_fn(|i| {
            let cascade = &scene.cascades[i];
            let key = hash(|h| {
                cascade.matrix.to_cols_array().map(f32::to_bits).hash(h);
                (cascade.off, scene.instances.len(), scene.stamp).hash(h);
                // The same instances cut in other shapes are another shadow.
                scene.shapes.iter().for_each(|[_, all]| all.hash(h));
                for land in &scene.lands {
                    land.hash_cast(i, h);
                }
                for part in &scene.posed {
                    let [_, all] = part.count;
                    (part.pose.serial, part.indices.start, part.indices.end).hash(h);
                    (part.vertex, part.texture, part.instance, all).hash(h);
                }
            });
            let same = self.sun[i] == Some(key);
            self.sun[i] = Some(key);
            moved || !same
        })
    }

    /// Something else drew in the maps.
    #[cfg(feature = "effects")]
    pub fn forget(&mut self) {
        self.drawn.clear();
        self.sun = [None; CASCADES];
    }

    /// How many maps of the sun there are now.
    pub fn count(&self) -> usize {
        self.cascades.len()
    }

    /// The pass that fills one map of the sun; the caller draws the casters in it.
    pub fn pass<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        cascade: usize,
    ) -> wgpu::RenderPass<'a> {
        self.fill(encoder, &self.cascades[cascade])
    }

    /// The same for one face of one lamp.
    pub fn lamp_pass<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        face: usize,
    ) -> wgpu::RenderPass<'a> {
        self.fill(encoder, &self.lamps[face])
    }

    fn fill<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        (_, matrix, map): &Layer,
    ) -> wgpu::RenderPass<'a> {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(depth_to(map)),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, matrix, &[]);
        pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Camera2Image;
    use crate::render::tests::{EDGE, look, world};
    use crate::{Light, Pos, Rotation, Shape, Terrain};
    use gltf::texture::WrappingMode;

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn sky_shade_darkens_under_a_roof_and_not_the_open_floor() {
        let floor = |sky_shade: f32| {
            let world = world(|w| {
                (w.sky.sky_shade, w.shadows) = (sky_shade, 0.0);
                // Only the light from all around.
                w.sky.sun_color = [0.0; 3];
                w.camera.eye = [0.0, 1.0, 6.0];
                w.camera.target = [0.0, 0.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                w.spawn((Pos([0.0, 2.0, 0.0]), Shape::Box([2.0, 0.2, 4.0])));
            });
            // Under the roof, then beside it.
            look(&world, [[50, 50], [2, 50]]).map(|c| i32::from(c[1]))
        };
        let ([under, open], [shaded, left]) = (floor(0.0), floor(1.0));
        assert!(under - shaded > 20, "{under} {shaded}");
        assert!((open - left).abs() <= 2, "{open} {left}");
    }

    /// Smaller moves than a texel, in every direction and also with a turn.
    #[test]
    fn a_moving_camera_moves_the_maps_by_whole_texels() {
        let frame = (160, 90);
        let mut w = World::default();
        crate::lit(&mut w);
        (w.camera.eye, w.camera.target) = ([3.0, 7.0, -9.0], [1.0, 0.0, 4.0]);
        let before = cascades(&w, frame);
        let mut moved = 0;
        for step in 1..200 {
            let way = Vec3::new(0.0004, 0.0003, -0.0007) * step as f32;
            w.camera.eye = (Vec3::new(3.0, 7.0, -9.0) + way).to_array();
            // Half of the steps also turn it.
            let turn = if step % 2 == 0 { Vec3::ZERO } else { way };
            w.camera.target = (Vec3::new(1.0, 0.0, 4.0) + way + turn).to_array();
            for (a, b) in before.iter().zip(&cascades(&w, frame)) {
                let (a, b) = (a.matrix, b.matrix);
                assert_eq!(
                    [a.x_axis, a.y_axis, a.z_axis],
                    [b.x_axis, b.y_axis, b.z_axis]
                );
                let texels = (b.w_axis - a.w_axis) * SHADOW_SIZE as f32 / 2.0;
                for v in [texels.x, texels.y] {
                    assert!((v - v.round()).abs() < 0.01, "{step}: {v} texels");
                    moved += u32::from(v.round() != 0.0);
                }
            }
        }
        assert!(moved > 100, "the maps follow the camera: {moved}");
    }

    #[test]
    fn each_map_covers_its_part_of_the_view() {
        for (fov, frame) in [(50.0, (160, 90)), (20.0, (90, 160)), (110.0, (100, 100))] {
            for eye in [[0.0, 6.0, -8.0], [5.0, 90.0, 0.1], [0.0, 400.0, 1.0]] {
                let mut w = World::default();
                crate::lit(&mut w);
                (w.camera.eye, w.camera.fov_degrees) = (eye, fov);
                let view = crate::describe::View::new(&w, frame);
                let mut start = 0.0;
                for (i, cascade) in cascades(&w, frame).iter().take(SUNS).enumerate() {
                    for n in 0..27 {
                        let [x, y, z] = [n % 3, n / 3 % 3, n / 9].map(|v| v as f32 / 2.0);
                        let (from, to) = view.ray([x, y]);
                        let way = (Vec3::from(to) - Vec3::from(from)).normalize();
                        let at = Vec3::from(from) + way * (start + (cascade.end - start) * z);
                        let p = cascade.matrix.transform_point3(at);
                        let inside = p.x.abs() < 1.0 && p.y.abs() < 1.0 && p.z > 0.0 && p.z < 1.0;
                        assert!(inside, "{fov} {eye:?} {i}: {p}");
                    }
                    start = cascade.end * (1.0 - BLEND);
                }
                assert!(start > Vec3::from(eye).length(), "the target has shadows");
            }
        }
    }

    #[test]
    fn a_map_takes_only_what_can_shade_its_part_of_the_view() {
        let count = |at: Vec3| {
            let mut w = World::default();
            crate::lit(&mut w);
            w.sky.sun = [0.0, 1.0, 0.0];
            w.spawn((Pos(at.to_array()), Shape::Box([1.0; 3])));
            let told = crate::describe::describe(&w, &serde_json::json!({}), (160, 90), &mut None);
            told.unwrap()["shadow_casters"].clone()
        };
        for (at, told) in [
            ([0.0, 0.0, 0.0], [1, 1, 1]),
            // Out of view, toward the sun.
            ([0.0, 600.0, 0.0], [1, 1, 1]),
            ([0.0, -600.0, 0.0], [0, 0, 0]),
            ([0.0, 0.0, 30.0], [0, 1, 1]),
            ([0.0, 0.0, 90.0], [0, 0, 1]),
            ([900.0, 0.0, 0.0], [0, 0, 0]),
        ] {
            assert_eq!(count(at.into()), serde_json::json!(told), "{at:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_far_from_the_camera_and_its_target_shades_the_floor() {
        let floor = |roof: bool| {
            let world = world(|w| {
                // The middle of the view is 60 metres away, at [0, 0, 45].
                w.camera.eye = [0.0, 40.0, 0.0];
                w.camera.target = [0.0, 36.0, 4.5];
                w.sky.sun = [1.0, 1.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 45.0]), Shape::Box([40.0, 1.0, 40.0])));
                if roof {
                    w.spawn((Pos([4.0, 4.0, 45.0]), Shape::Box([4.0, 0.2, 6.0])));
                }
            });
            look(&world, [[50, 50]])[0][0]
        };
        let (open, shaded) = (floor(false), floor(true));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
    }

    /// Down the middle of the view, from 6 to 130 metres: a floor in the shadow of a
    /// long wall, and without it, is all of one brightness.
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn no_seam_shows_where_a_map_gives_way_to_the_next() {
        let column = |wall: bool| {
            let world = world(|w| {
                w.camera.eye = [0.0, 7.0, 0.0];
                w.camera.target = [0.0, 0.0, 14.0];
                w.sky.sun = [1.0, 1.0, 0.0];
                w.spawn((Pos([0.0, -0.5, 100.0]), Shape::Box([80.0, 1.0, 300.0])));
                if wall {
                    w.spawn((Pos([5.0, 5.0, 100.0]), Shape::Box([1.0, 10.0, 300.0])));
                }
            });
            // The first of these rows sees the floor 130 metres away.
            look(&world, std::array::from_fn::<_, 98, _>(|i| [50, i + 3])).map(|c| c[0])
        };
        let (open, shaded) = (column(false), column(true));
        let even = |c: &[u8]| c.iter().all(|v| v.abs_diff(c[97]) <= 1);
        assert!(even(&open), "{open:?}");
        assert!(even(&shaded), "{shaded:?}");
        assert!(shaded[97] + 30 < open[97]);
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
    fn a_box_under_a_lamp_shades_the_floor_only_when_the_lamp_asks() {
        let floor = |boxed: bool, shadow: bool| {
            let world = world(|w| {
                w.camera.eye = [0.0, 12.0, -0.1];
                w.sky.sun_color = [0.0; 3];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
                let light = Light {
                    color: [1.0; 3],
                    range: 12.0,
                    shadow,
                };
                // The bulb around the lamp does not shade it.
                w.spawn((Pos([3.0, 4.0, 0.0]), light, Shape::Sphere(0.2)));
                if boxed {
                    w.spawn((Pos([1.5, 2.0, 0.0]), Shape::Box([1.0, 0.2, 1.0])));
                }
            });
            look(&world, [[50, 50]])[0][0]
        };
        let open = floor(false, true);
        assert!(
            open.abs_diff(floor(false, false)) <= 2,
            "no shade on itself"
        );
        assert!(floor(true, true) + 20 < open, "open {open}");
        assert!(floor(true, false).abs_diff(open) <= 2);
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_lamp_map_is_drawn_again_only_when_its_casters_change() {
        let mut boxed = None;
        let mut w = world(|w| {
            w.camera.eye = [0.0, 12.0, -0.1];
            w.sky.sun_color = [0.0; 3];
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            let light = Light {
                color: [1.0; 3],
                range: 12.0,
                shadow: true,
            };
            w.spawn((Pos([3.0, 4.0, 0.0]), light));
            boxed = Some(w.spawn((Pos([30.0, 2.0, 0.0]), Shape::Box([1.0, 0.2, 1.0]))));
        });
        let mut camera = Camera2Image::new().unwrap();
        let mut seen = |w: &World| camera.png(w, EDGE, EDGE, &[]).unwrap();
        let open = seen(&w);
        assert_eq!(seen(&w), open, "kept maps draw the same");
        w.set(boxed.unwrap(), Pos([1.5, 2.0, 0.0]));
        let shaded = seen(&w);
        assert!(shaded != open, "a caster that moved in shades");
        w.set(boxed.unwrap(), Pos([30.0, 2.0, 0.0]));
        assert_eq!(seen(&w), open, "and its shadow leaves with it");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_maps_of_the_sun_are_drawn_again_only_when_something_changes() {
        let mut boxed = None;
        let mut w = world(|w| {
            w.camera.eye = [0.0, 12.0, -0.1];
            w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([20.0, 1.0, 20.0])));
            boxed = Some(w.spawn((Pos([30.0, 3.0, 0.0]), Shape::Box([2.0, 0.2, 2.0]))));
        });
        let mut camera = Camera2Image::new().unwrap();
        let mut seen = |w: &World| {
            let before = camera.draws();
            let png = camera.png(w, EDGE, EDGE, &[]).unwrap();
            (png, camera.draws() - before)
        };
        let (open, first) = seen(&w);
        let (again, kept) = seen(&w);
        assert_eq!(again, open, "kept maps draw the same");
        assert!(kept < first, "{kept} {first}");
        w.set(boxed.unwrap(), Pos([0.0, 3.0, 0.0]));
        assert!(seen(&w).0 != open, "a caster that moved in shades");
        w.set(boxed.unwrap(), Pos([30.0, 3.0, 0.0]));
        assert_eq!(seen(&w).0, open, "and its shadow leaves with it");
        w.sky.sun = [-0.5, 1.0, 0.2];
        assert_eq!(seen(&w).1, first, "another sun draws them all");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_box_above_shades_the_floor() {
        let sun = crate::Sky::day().sun;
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
            let scene = Scene::new(&world, (EDGE, EDGE), &mut Default::default());
            assert_eq!((scene.drawn, scene.culled), (1, usize::from(wall)));
            look(&world, [[50, 50]])[0][0]
        };
        let (open, shaded) = (floor(false), floor(true));
        assert!(shaded + 30 < open, "open {open}, shaded {shaded}");
    }

    #[test]
    fn a_lamp_over_still_terrain_keeps_its_maps() {
        let lamp = Light {
            color: [1.0; 3],
            range: 100.0,
            shadow: true,
        };
        let mut w = World::default();
        crate::lit(&mut w);
        w.spawn((Pos::default(), Terrain::default()));
        w.spawn((Pos([0.0, 40.0, 0.0]), lamp));
        let keys = |w: &World| lamp_keys(&Scene::new(w, (EDGE, EDGE), &mut Default::default()));
        let first = keys(&w);
        assert_eq!(first.len(), 1);
        assert_eq!(first, keys(&w));
        let seed = Terrain {
            seed: 2,
            ..Terrain::default()
        };
        w.set(Id(1), seed);
        assert_ne!(first, keys(&w));
    }
}
