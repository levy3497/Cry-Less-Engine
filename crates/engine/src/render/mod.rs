//! Draws the world's shapes and models, with one sun and its shadows and any
//! number of lamps, into a window or into an image for the agent.

#[cfg(feature = "effects")]
mod air;
#[cfg(feature = "effects")]
mod backdrop;
mod culling;
mod decals;
#[cfg(feature = "ui")]
mod menus;
#[cfg(feature = "effects")]
mod mist;
#[cfg(feature = "effects")]
mod motion;
mod msaa;
#[cfg(feature = "effects")]
mod post;
#[cfg(feature = "effects")]
mod probes;
mod scene;
pub(crate) mod shaders;
mod shadow;
#[cfg(feature = "effects")]
mod taa;
mod terrain;
mod tiles;
#[cfg(feature = "effects")]
mod weather;

pub(crate) use scene::{Scene, meshes, pieces};

#[cfg(feature = "ui")]
use crate::Text;
use crate::World;
use crate::describe::{FAR, Lamp, lamps};
use crate::model::{Asset, Image};
use glam::Mat4;
use glam::camera::rh::proj::directx::{orthographic, perspective};
use glam::camera::rh::view::look_to_mat4;
use shadow::Shadows;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Weak};
use terrain::Lands;
use wgpu::util::DeviceExt;

pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// Position, normal, texture coordinate and color per vertex; model matrix, color,
/// finish and sides per instance. `render.wgsl` says what each holds.
const VERTEX: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];
const INSTANCE: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
    9 => Float32x4, 10 => Float32x4, 11 => Float32x4, 12 => Float32x4];
/// Of an emitter of particles, in place of an instance.
const EMITTER: [wgpu::VertexAttribute; 11] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x3, 8 => Uint32,
    9 => Float32x4, 10 => Float32x4, 11 => Float32x4, 12 => Float32x4, 13 => Float32x4,
    14 => Float32x4];
pub(crate) const VERTEX_FLOATS: usize = 12;
const INSTANCE_FLOATS: usize = 36;
/// The view, a matrix and a vector for each cascade, and eleven vectors.
const FRAME_BYTES: u64 = 64 + 80 * shadow::CASCADES as u64 + 176;
const LAMP_FLOATS: usize = 16;

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn buffer(device: &wgpu::Device, data: &[f32], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &bytes(data),
        usage,
    })
}

fn view(camera: crate::Camera, aspect: f32) -> Mat4 {
    let [_, up, forward] = camera.basis();
    let project = if camera.span == 0.0 {
        perspective(
            camera.fov_degrees.to_radians(),
            aspect,
            camera.near_plane(),
            FAR,
        )
    } else {
        let up = camera.span * 0.5;
        let side = up * aspect;
        orthographic(-side, side, -up, up, camera.near_plane(), FAR)
    };
    project * look_to_mat4(camera.eye.into(), forward, up)
}

/// A texture as the camera pass and as the shadow pass bind it.
type Skin = [wgpu::BindGroup; 2];
type Skins = HashMap<[Option<usize>; 4], Skin>;

/// What a loaded model keeps on the GPU: its vertices at rest, as `skin.wgsl` reads
/// them, its indices and its textures, one skin for each set of color, normal map,
/// map of finish and glow that its parts use.
struct Body {
    rest: wgpu::Buffer,
    indices: wgpu::Buffer,
    skins: Skins,
}

/// What one surface of the game is drawn with.
struct Own {
    of: Arc<crate::surface::Loaded>,
    module: wgpu::ShaderModule,
    caster: wgpu::RenderPipeline,
    /// The pipelines of `object_pipelines`, for each format and samples so far.
    lit: Vec<((wgpu::TextureFormat, u32), [wgpu::RenderPipeline; 4])>,
}

pub(crate) struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    /// The pipelines of the game's surfaces, by their place in `World`.
    own: Vec<Option<Own>>,
    /// The format and samples that the camera draws them into now.
    own_seen: (wgpu::TextureFormat, u32),
    clear: wgpu::RenderPipeline,
    sparks: wgpu::RenderPipeline,
    /// Particles with a picture.
    sprites: wgpu::RenderPipeline,
    /// The same three, drawing into the 16 bits of the realistic look.
    wide: Option<[wgpu::RenderPipeline; 4]>,
    /// Made while `Sky::msaa` asks.
    msaa: Option<msaa::Msaa>,
    mesh: wgpu::Buffer,
    /// Vertices of each mesh in `mesh`.
    sizes: [u32; 4],
    #[cfg(feature = "ui")]
    texts: menus::Texts,
    uniform: wgpu::Buffer,
    shadows: Shadows,
    white: Skin,
    /// The normal map of what has none.
    flat: wgpu::TextureView,
    /// A glow that changes nothing.
    black: wgpu::TextureView,
    /// Of each loaded model, uploaded on first use, and of which file.
    bodies: Vec<Option<(Weak<Asset>, Body)>>,
    /// Moves the vertices of a model to a pose.
    skinning: wgpu::ComputePipeline,
    /// None when the GPU cannot choose what is seen.
    culler: Option<culling::Culler>,
    decals: decals::Decals,
    /// The pictures of `load_image` on the GPU, and the groups of each with its
    /// normal map, as `scene::picture` names them.
    pictures: Vec<(Weak<Image>, wgpu::TextureView)>,
    tiles: HashMap<(usize, usize), Skin>,
    /// The `World::pixelated` that `tiles` were made with.
    pixelated: std::collections::BTreeSet<usize>,
    lands: Lands,
    /// Made on the first frame that asks for an effect.
    #[cfg(feature = "effects")]
    post: Option<post::Post>,
    /// Made when a frame first needs the movement of its points, and the view of the
    /// last frame.
    #[cfg(feature = "effects")]
    motion: Option<motion::Motion>,
    #[cfg(feature = "effects")]
    last_view: Option<Mat4>,
    /// Made on the first frame with `Sky::shafts`.
    #[cfg(feature = "effects")]
    mist: Option<mist::Mist>,
    /// Made on the first frame with `Sky::mist` or `Sky::clouds`.
    #[cfg(feature = "effects")]
    weather: Option<weather::Weather>,
    format: wgpu::TextureFormat,
    #[cfg(feature = "effects")]
    backdrop: Option<backdrop::Backdrop>,
    /// The panorama on the GPU and which one it is; one white pixel without any.
    panorama: (Option<Weak<Image>>, wgpu::TextureView),
    /// The panorama of `Sky::atmosphere`, while it is asked for.
    #[cfg(feature = "effects")]
    air: Option<(air::Key, Arc<Image>)>,
    /// The sky being made in another thread.
    #[cfg(feature = "effects")]
    making: Option<(air::Key, std::thread::JoinHandle<Image>)>,
    /// Frames since what the probes see changed.
    #[cfg(feature = "effects")]
    stale: u32,
    #[cfg(feature = "effects")]
    /// Frames since the probes last looked for a change.
    unseen: u32,
    around: wgpu::Sampler,
    poses: scene::Poses,
    /// The light of `Probes`, while a box of them is in the scene, and the poses of
    /// what they see.
    #[cfg(feature = "effects")]
    probes: Option<probes::Baked>,
    /// The next ones, being made.
    #[cfg(feature = "effects")]
    baking: Option<probes::Job>,
    #[cfg(feature = "effects")]
    still: scene::Poses,
    #[cfg(feature = "ui")]
    menus: menus::Menus,
    /// The instances of the last frame, on the GPU and as they were sent.
    placed: Option<(wgpu::Buffer, Vec<f32>)>,
    /// Whether the last `place` found an instance that changed.
    moved: bool,
    /// Draw calls of objects, in every pass, since the renderer was made.
    draws: std::cell::Cell<usize>,
    /// Where `paint` notes the GPU time between its parts, while one is timed.
    marks: Option<wgpu::QuerySet>,
    /// Whether this draws for a window: a frame may then keep the sky or the light
    /// of the probes of a moment ago instead of stopping to make them again. A
    /// drawing without a window always shows the world as it is.
    pub live: bool,
    frame_buffers: [Option<wgpu::Buffer>; 5],
    /// Instances sent for frames, since the renderer was made.
    #[cfg(test)]
    sent: usize,
}

/// All that a frame takes from the world. What is left to do with it does not see
/// the game, which may take its next step meanwhile.
pub(crate) struct Gathered {
    scene: Scene,
    lamps: Vec<Lamp>,
    size: (u32, u32),
    camera: crate::Camera,
    sky: crate::Sky,
    /// What the camera sees, moved aside for `Sky::taa`.
    seen: Mat4,
    decals: decals::Gathered,
    /// None in the image of a single object.
    #[cfg(feature = "ui")]
    menus: Option<menus::Ready>,
    #[cfg(feature = "effects")]
    straight: Mat4,
    #[cfg(feature = "effects")]
    before: Option<crate::Camera>,
    #[cfg(feature = "effects")]
    tick: u64,
    #[cfg(feature = "effects")]
    scale: f32,
    #[cfg(feature = "effects")]
    passes: Vec<crate::ScreenPass>,
}

impl Gathered {
    /// Objects drawn and objects left out of the frame.
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.scene.drawn, self.scene.culled)
    }
}

impl Renderer {
    /// Draw commands since it was made.
    pub(crate) fn drawn(&self) -> usize {
        self.draws.get()
    }

    pub fn new(
        adapter: &wgpu::Adapter,
        format: wgpu::TextureFormat,
    ) -> Result<Self, wgpu::RequestDeviceError> {
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: adapter.features()
                    & (wgpu::Features::INDIRECT_FIRST_INSTANCE
                        | wgpu::Features::TEXTURE_COMPRESSION_BC
                        | wgpu::Features::TIMESTAMP_QUERY
                        | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
                // A GPU below the usual limits still opens, asking only for its own.
                required_limits: wgpu::Limits::default().or_worse_values_from(&adapter.limits()),
                ..Default::default()
            }))?;
        let module = shader(&device);
        let caster = object_pipeline(&device, &module, None, "shadow", 1);
        // Both draw with the same bind groups, so the layout is written once.
        let [pipeline, clear, sparks, sprites] = object_pipelines(&device, &module, format, 1);
        let meshes = meshes();
        let sizes = [0, 1, 2, 3].map(|i| (meshes[i].len() / VERTEX_FLOATS) as u32);
        let mesh = buffer(&device, &meshes.concat(), wgpu::BufferUsages::VERTEX);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadows = Shadows::new(&device, caster);
        let skinning = skinning(&device);
        let culler = culling::Culler::new(&device);
        let repeat = [wgpu::AddressMode::Repeat; 2];
        let blank = upload(&device, &queue, &blank());
        // A normal map that changes nothing.
        let flat = Image {
            width: 1,
            height: 1,
            rgba: vec![128, 128, 255, 255],
        };
        let flat = upload(&device, &queue, &flat);
        let black = Image {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 255],
        };
        let black = upload(&device, &queue, &black);
        let white = skin(
            &device,
            [&pipeline, &shadows.pipeline],
            [&blank, &flat, &blank, &black],
            repeat,
            false,
        );
        #[cfg(feature = "ui")]
        let texts = menus::Texts::new(&device, format);
        #[cfg(feature = "ui")]
        let menus = menus::Menus::new(&device, format);
        let panorama = (None, upload(&device, &queue, &self::blank()));
        let around = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            own: vec![],
            own_seen: (format, 1),
            clear,
            sparks,
            sprites,
            wide: None,
            msaa: None,
            flat,
            black,
            mesh,
            sizes,
            #[cfg(feature = "ui")]
            texts,
            uniform,
            shadows,
            white,
            decals: Default::default(),
            pictures: vec![],
            tiles: HashMap::new(),
            pixelated: Default::default(),
            bodies: vec![],
            skinning,
            culler,
            lands: Lands::default(),
            #[cfg(feature = "effects")]
            post: None,
            #[cfg(feature = "effects")]
            motion: None,
            #[cfg(feature = "effects")]
            last_view: None,
            #[cfg(feature = "effects")]
            mist: None,
            #[cfg(feature = "effects")]
            weather: None,
            format,
            #[cfg(feature = "effects")]
            backdrop: None,
            panorama,
            #[cfg(feature = "effects")]
            air: None,
            around,
            poses: Default::default(),
            #[cfg(feature = "effects")]
            probes: None,
            #[cfg(feature = "effects")]
            baking: None,
            #[cfg(feature = "effects")]
            still: Default::default(),
            #[cfg(feature = "ui")]
            menus,
            placed: None,
            moved: true,
            draws: Default::default(),
            marks: None,
            live: false,
            #[cfg(feature = "effects")]
            making: None,
            #[cfg(feature = "effects")]
            stale: 0,
            #[cfg(feature = "effects")]
            unseen: 0,
            frame_buffers: Default::default(),
            #[cfg(test)]
            sent: 0,
        })
    }

    pub fn depth(&self, width: u32, height: u32) -> wgpu::TextureView {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        self.texture(width, height, DEPTH, usage)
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
        })
    }

    /// Puts on the GPU the panorama of the game, or that of `Sky::atmosphere`.
    fn surroundings(&mut self, world: &World) {
        #[cfg(feature = "effects")]
        let panorama = {
            let key = air::wanted(&world.sky).filter(|_| world.panorama.is_none());
            if self.making.as_ref().is_some_and(|(_, m)| m.is_finished()) {
                let (key, made) = self.making.take().expect("just seen");
                if let Ok(image) = made.join() {
                    self.air = Some((key, Arc::new(image)));
                }
            }
            if self.air.as_ref().map(|a| a.0) != key {
                match key {
                    // A sun that moves: the sky before stays until the new one is made.
                    Some(key) if self.live && self.air.is_some() => {
                        if self.making.is_none() {
                            let made = std::thread::spawn(move || air::image(key));
                            self.making = Some((key, made));
                        }
                    }
                    _ => self.air = key.map(|key| (key, Arc::new(air::image(key)))),
                }
            }
            world.panorama.as_ref().or(self.air.as_ref().map(|a| &a.1))
        };
        #[cfg(not(feature = "effects"))]
        let panorama: Option<&Arc<Image>> = None;
        if self.panorama.0.as_ref().map(Weak::as_ptr) != panorama.map(Arc::as_ptr) {
            let image = match panorama {
                Some(image) => upload(&self.device, &self.queue, image),
                None => upload(&self.device, &self.queue, &blank()),
            };
            self.panorama = (panorama.map(Arc::downgrade), image);
        }
        let _ = world;
    }

    /// One white pixel, for a binding with nothing to show.
    fn blank(&self) -> wgpu::TextureView {
        upload(&self.device, &self.queue, &blank())
    }

    /// Sends the textures of models and pictures that the scene uses, once each.
    fn textures(&mut self, world: &World, scene: &Scene) {
        for (i, asset) in world.parts.models.iter().enumerate() {
            let now = asset.as_ref().map(Arc::as_ptr);
            let was = self.bodies.get(i);
            if was.is_some_and(|was| was.as_ref().map(|(was, _)| was.as_ptr()) == now) {
                continue;
            }
            let entry = asset.as_ref().map(|asset| {
                let mut groups = Skins::new();
                let images = model_images(&self.device, &self.queue, asset);
                for part in &asset.parts {
                    let key = [part.texture, part.relief, part.finish, part.shine];
                    if key == [None; 4] {
                        continue;
                    }
                    let [color, bumps, finish, shine] = key.map(|t| t.map(|t| &asset.textures[t]));
                    groups.entry(key).or_insert_with(|| {
                        let white = || upload(&self.device, &self.queue, &blank());
                        // shortcut: all are sampled as the color one asks, if there is one.
                        let wrap = color
                            .or(bumps)
                            .or(finish)
                            .or(shine)
                            .map_or([wgpu::AddressMode::Repeat; 2], |t| t.wrap);
                        let first = color.or(bumps).or(finish).or(shine);
                        let nearest = first.is_some_and(|t| t.nearest);
                        let color = color.map_or_else(white, |t| images[t.image].clone());
                        let bumps = bumps.map_or(&self.flat, |t| &images[t.image]);
                        let finish = finish.map_or_else(white, |t| images[t.image].clone());
                        let shine = shine.map_or(&self.black, |t| &images[t.image]);
                        let pipelines = [&self.pipeline, &self.shadows.pipeline];
                        skin(
                            &self.device,
                            pipelines,
                            [&color, bumps, &finish, shine],
                            wrap,
                            nearest,
                        )
                    });
                }
                let indices: Vec<u8> = asset
                    .indices()
                    .iter()
                    .flat_map(|i| i.to_le_bytes())
                    .collect();
                let body = Body {
                    rest: buffer(&self.device, &asset.at_rest(), wgpu::BufferUsages::STORAGE),
                    indices: self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: None,
                            contents: &indices,
                            usage: wgpu::BufferUsages::INDEX,
                        }),
                    skins: groups,
                };
                (Arc::downgrade(asset), body)
            });
            match self.bodies.get_mut(i) {
                Some(old) => *old = entry,
                None => self.bodies.push(entry),
            }
        }
        let same = self.pictures.len() <= world.pictures.len()
            && self
                .pictures
                .iter()
                .zip(&world.pictures)
                .all(|((was, _), now)| was.as_ptr() == Arc::as_ptr(now));
        if !same {
            self.pictures.clear();
            self.tiles.clear();
        }
        if self.pixelated != world.pixelated {
            self.pixelated.clone_from(&world.pixelated);
            self.tiles.clear();
        }
        for image in &world.pictures[self.pictures.len()..] {
            let view = upload(&self.device, &self.queue, image);
            self.pictures.push((Arc::downgrade(image), view));
        }
        let count = (scene.instances.len() / INSTANCE_FLOATS) as u32;
        let shapes = (0..count).filter_map(|i| scene::picture(&scene.instances, i));
        let sprites = scene.sparks.iter().flat_map(|one| &one.2);
        let sprites = sprites.map(|(_, image)| (*image, 0));
        for key in shapes.chain(sprites) {
            let Some((_, color)) = self.pictures.get(key.0) else {
                continue;
            };
            self.tiles.entry(key).or_insert_with(|| {
                let bumps = key.1.checked_sub(1).and_then(|i| self.pictures.get(i));
                let bumps = bumps.map_or(&self.flat, |(_, view)| view);
                let pipelines = [&self.pipeline, &self.shadows.pipeline];
                let repeat = [wgpu::AddressMode::Repeat; 2];
                let none = upload(&self.device, &self.queue, &blank());
                skin(
                    &self.device,
                    pipelines,
                    [color, bumps, &none, &self.black],
                    repeat,
                    world.pixelated.contains(&key.0),
                )
            });
        }
    }

    /// The lamps as `render.wgsl` reads them.
    fn lamp_data(
        &self,
        lamps: &[Lamp],
        scene: &Scene,
        thrown: &[(crate::Id, [f32; 4])],
    ) -> Vec<f32> {
        lamps
            .iter()
            .flat_map(|(id, [x, y, z], l, [i, j, k, rim])| {
                let [r, g, b] = l.color;
                // In the w of the color, 1 + which maps are its; 0 without a shadow.
                let maps = scene.lanterns.iter().position(|one| one.id == *id);
                let maps = maps.map_or(0.0, |i| (i + 1) as f32);
                let image = thrown.iter().find(|one| one.0 == *id);
                let [up_x, up_y, up_z, layer] = image.map_or([0.0; 4], |one| one.1);
                [
                    *x, *y, *z, l.range, r, g, b, maps, *i, *j, *k, *rim, up_x, up_y, up_z, layer,
                ]
            })
            .collect()
    }

    /// Sends the instances that differ from those of the frame before.
    fn place(&mut self, instances: &[f32]) -> Option<wgpu::Buffer> {
        if instances.is_empty() {
            return None;
        }
        let size = instances.len() as u64 * 4;
        let fits = |(old, _): &(wgpu::Buffer, _)| old.size() >= size;
        if !self.placed.as_ref().is_some_and(fits) {
            let new = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size.next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.placed = Some((new, vec![]));
        }
        let (buffer, kept) = self.placed.as_mut().expect("just made");
        let resized = kept.len() != instances.len();
        let place = |i: usize| i * INSTANCE_FLOATS..(i + 1) * INSTANCE_FLOATS;
        let changed: Vec<usize> = (0..instances.len() / INSTANCE_FLOATS)
            .filter(|&i| kept.get(place(i)) != Some(&instances[place(i)]))
            .collect();
        self.moved = resized || !changed.is_empty();
        kept.resize(instances.len(), 0.0);
        // Those near each other go together, with the few between them.
        for run in changed.chunk_by(|a, b| b - a <= 8) {
            let range = place(run[0]).start..place(run[run.len() - 1]).end;
            #[cfg(test)]
            {
                self.sent += range.len() / INSTANCE_FLOATS;
            }
            let start = range.start as u64 * 4;
            self.queue
                .write_buffer(buffer, start, &bytes(&instances[range.clone()]));
            kept[range.clone()].copy_from_slice(&instances[range]);
        }
        Some(buffer.clone())
    }

    /// Has the GPU make the vertices of the poses of the scene, once each.
    fn meshes(&mut self, scene: &Scene, encoder: &mut wgpu::CommandEncoder) {
        let see_through = scene.clear.iter().filter_map(|one| one.part.as_ref());
        let mut bones = vec![];
        let mut fresh = vec![];
        let freed = &mut self.poses.freed;
        for part in scene.posed.iter().chain(see_through) {
            let Some((_, body)) = &self.bodies[part.asset] else {
                continue;
            };
            let vertices = part.pose.asset.rig().vertices;
            part.pose.buffer.get_or_init(|| {
                let mut usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX;
                if cfg!(test) {
                    usage |= wgpu::BufferUsages::COPY_SRC;
                }
                // A character that moves is a new pose at each step.
                let size = (vertices * VERTEX_FLOATS * 4) as u64;
                let posed = match freed.iter().position(|one| one.size() == size) {
                    Some(at) => freed.swap_remove(at),
                    None => self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: None,
                        size,
                        usage,
                        mapped_at_creation: false,
                    }),
                };
                let from = bones.len();
                bones.extend(&part.pose.skeleton.bones);
                fresh.push((body, posed.clone(), vertices, from..bones.len()));
                // Each binding starts at a multiple of 256 bytes.
                bones.resize(bones.len().next_multiple_of(64), 0.0);
                posed
            });
        }
        if !fresh.is_empty() {
            let bones = buffer(&self.device, &bones, wgpu::BufferUsages::STORAGE);
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.skinning);
            for (body, posed, vertices, own) in fresh {
                let own = wgpu::BufferBinding {
                    buffer: &bones,
                    offset: own.start as u64 * 4,
                    size: wgpu::BufferSize::new(own.len() as u64 * 4),
                };
                let resources = [
                    body.rest.as_entire_binding(),
                    wgpu::BindingResource::Buffer(own),
                    posed.as_entire_binding(),
                ];
                let layout = self.skinning.get_bind_group_layout(0);
                pass.set_bind_group(0, &group(&self.device, &layout, &resources), &[]);
                pass.dispatch_workgroups(vertices.div_ceil(64) as u32, 1, 1);
            }
        }
    }

    /// Draws the objects for the camera, or for one shadow map: a cascade, or a lamp's.
    fn objects(
        &self,
        pass: &mut wgpu::RenderPass,
        scene: &Scene,
        placed: Option<&wgpu::Buffer>,
        cascade: Option<usize>,
    ) {
        let camera = cascade.is_none();
        let casts = |i: u32| cascade.is_none_or(|c| scene.casts[i as usize][c]);
        let Some(placed) = placed else { return };
        let chosen = scene.chosen.as_ref();
        let chosen = chosen.filter(|_| cascade.is_none_or(|c| c < shadow::CASCADES));
        if let Some(chosen) = chosen {
            self.chosen(pass, scene, placed, chosen, cascade);
        }
        pass.set_vertex_buffer(1, placed.slice(..));
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        let skin = usize::from(!camera);
        pass.set_bind_group(1, &self.white[skin], &[]);
        // The instances from `first` that this pass takes, a draw for each range.
        let taken = |first, count| {
            let instances: Vec<u32> = (first..first + count).collect();
            let runs = instances.chunk_by(|a, b| casts(*a) == casts(*b));
            let taken = runs.filter(|run| casts(run[0]));
            let taken: Vec<Range<u32>> =
                taken.map(|run| run[0]..run[0] + run.len() as u32).collect();
            self.draws.set(self.draws.get() + taken.len());
            taken
        };
        // The same for plain shapes, each run with its picture.
        // shortcut: neighbors with different pictures are a draw each; sort the
        // instances by picture when a game has thousands of them.
        let tile = |i: u32| self.tile(scene, i, skin);
        let tiled = |pass: &mut wgpu::RenderPass, vertices: Range<u32>, first, count| {
            let instances: Vec<u32> = (first..first + count).collect();
            for run in instances.chunk_by(|a, b| tile(*a).map(|t| t.0) == tile(*b).map(|t| t.0)) {
                let group = tile(run[0]).map_or(&self.white[skin], |t| t.1);
                pass.set_bind_group(1, group, &[]);
                for instances in taken(run[0], run.len() as u32) {
                    pass.draw(vertices.clone(), instances);
                }
            }
            pass.set_bind_group(1, &self.white[skin], &[]);
        };
        let (mut vertex, mut instance) = (0, 0);
        if chosen.is_none() {
            for (size, [visible, all]) in self.sizes.into_iter().zip(scene.shapes) {
                let count = if camera { visible } else { all };
                tiled(pass, vertex..vertex + size, instance, count);
                (vertex, instance) = (vertex + size, instance + all);
            }
            for part in scene.posed.iter().filter(|part| part.surface.is_none()) {
                let [visible, all] = part.count;
                let count = if camera { visible } else { all };
                if self.model(pass, part, skin) {
                    for instances in taken(part.instance, count) {
                        pass.draw_indexed(part.indices.clone(), part.vertex, instances);
                    }
                }
            }
            self.lands.draw(pass, &scene.lands, cascade, |i| {
                tile(i).map_or(&self.white[skin], |t| t.1)
            });
        }
        // Last, for they change the pipeline.
        let own = |i: usize| match cascade {
            Some(_) => self.own.get(i)?.as_ref().map(|own| &own.caster),
            None => self.own_lit(i).map(|own| &own[0]),
        };
        if !scene.own.is_empty() {
            pass.set_vertex_buffer(0, self.mesh.slice(..));
        }
        for one in &scene.own {
            let Some(pipeline) = own(one.surface) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            let [visible, all] = one.count;
            let count = if camera { visible } else { all };
            let first: u32 = self.sizes[..one.mesh].iter().sum();
            tiled(
                pass,
                first..first + self.sizes[one.mesh],
                one.instance,
                count,
            );
        }
        for part in &scene.posed {
            let Some(pipeline) = part.surface.and_then(own) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            let [visible, all] = part.count;
            let count = if camera { visible } else { all };
            if self.model(pass, part, skin) {
                for instances in taken(part.instance, count) {
                    pass.draw_indexed(part.indices.clone(), part.vertex, instances);
                }
            }
        }
    }

    /// Makes what the surfaces of a scene are drawn with, once each.
    fn own_pipelines(&mut self, scene: &Scene, seen: (wgpu::TextureFormat, u32)) {
        self.own_seen = seen;
        let posed = scene.posed.iter().map(|part| part.surface);
        let clear = scene.clear.iter().map(|one| one.surface);
        let shapes = scene.own.iter().map(|one| Some(one.surface));
        let sparks = scene.sparks.iter().map(|one| one.3);
        for i in shapes.chain(posed).chain(clear).chain(sparks).flatten() {
            let loaded = &scene.surfaces[i];
            if self.own.len() <= i {
                self.own.resize_with(i + 1, || None);
            }
            // Of another world, or not made yet.
            let stale = self.own[i]
                .as_ref()
                .is_none_or(|own| !Arc::ptr_eq(&own.of, loaded));
            if stale {
                let code = crate::surface::whole(&loaded.code, &shaders::source("render.wgsl"));
                let module = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("surface"),
                        source: wgpu::ShaderSource::Wgsl(code.into()),
                    });
                self.own[i] = Some(Own {
                    of: loaded.clone(),
                    caster: object_pipeline(&self.device, &module, None, "shadow", 1),
                    module,
                    lit: vec![],
                });
            }
            let own = self.own[i].as_mut().expect("just made");
            if !own.lit.iter().any(|one| one.0 == seen) {
                let pipelines = object_pipelines(&self.device, &own.module, seen.0, seen.1);
                own.lit.push((seen, pipelines));
            }
        }
    }

    /// The pipelines of a surface for what is drawn now, as `object_pipelines`.
    fn own_lit(&self, i: usize) -> Option<&[wgpu::RenderPipeline; 4]> {
        let own = self.own.get(i)?.as_ref()?;
        let lit = own.lit.iter().find(|one| one.0 == self.own_seen);
        lit.map(|one| &one.1)
    }

    /// `objects`, where the GPU chose what this pass takes.
    fn chosen(
        &self,
        pass: &mut wgpu::RenderPass,
        scene: &Scene,
        placed: &wgpu::Buffer,
        chosen: &culling::Chosen,
        cascade: Option<usize>,
    ) {
        let skin = usize::from(cascade.is_some());
        let tile = |i: u32| self.tile(scene, i, skin).map_or(&self.white[skin], |t| t.1);
        pass.set_vertex_buffer(1, chosen.instances.slice(..));
        for (i, batch) in chosen.batches.iter().enumerate() {
            let taken = match cascade {
                Some(_) => batch.shades,
                None => batch.seen,
            };
            if !taken {
                continue;
            }
            self.draws.set(self.draws.get() + 1);
            let draw = chosen.draw(cascade.map_or(0, |c| c + 1), i);
            match batch.what {
                culling::What::Shape(first) => {
                    pass.set_vertex_buffer(0, self.mesh.slice(..));
                    pass.set_bind_group(1, tile(first), &[]);
                    pass.draw_indirect(&chosen.draws, draw);
                }
                culling::What::Part(part) => {
                    if self.model(pass, &scene.posed[part], skin) {
                        pass.draw_indexed_indirect(&chosen.draws, draw);
                    }
                }
            }
        }
        pass.set_vertex_buffer(1, placed.slice(..));
        self.lands.draw(pass, &scene.lands, cascade, tile);
    }

    /// The picture of a shape or terrain, by its instance, and how a pass binds it.
    fn tile(
        &self,
        scene: &Scene,
        i: u32,
        skin: usize,
    ) -> Option<((usize, usize), &wgpu::BindGroup)> {
        let key = scene::picture(&scene.instances, i)?;
        Some((key, &self.tiles.get(&key)?[skin]))
    }

    /// Fills `to` with how far each point of the image moved since the frame before.
    #[cfg(feature = "effects")]
    fn movement(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        to: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &Scene,
        views: motion::Views,
    ) {
        if self.motion.is_none() {
            self.motion = Some(motion::Motion::new(&self.device));
        }
        let motion = self.motion.as_ref().expect("just made");
        let places = motion::Motion::places(&scene.moved);
        let places =
            (!places.is_empty()).then(|| buffer(&self.device, &places, wgpu::BufferUsages::VERTEX));
        let mut pass = motion.begin(&self.device, &self.queue, encoder, to, depth, views);
        let Some(places) = places else { return };
        for (i, one) in scene.moved.iter().enumerate() {
            pass.set_vertex_buffer(1, places.slice(i as u64 * motion::PLACES_BYTES..));
            self.draws.set(self.draws.get() + 1);
            if let Some(part) = &one.part {
                if self.model(&mut pass, part, 0) {
                    pass.draw_indexed(part.indices.clone(), part.vertex, 0..1);
                }
                continue;
            }
            pass.set_vertex_buffer(0, self.mesh.slice(..));
            let first: u32 = self.sizes[..one.mesh].iter().sum();
            pass.draw(first..first + self.sizes[one.mesh], 0..1);
        }
    }

    /// Readies a pass to draw one part of a model, if it is on the GPU.
    fn model(&self, pass: &mut wgpu::RenderPass, part: &scene::Posed, skin: usize) -> bool {
        let (Some(vertices), Some((_, body))) = (part.pose.buffer.get(), &self.bodies[part.asset])
        else {
            return false;
        };
        let texture = body
            .skins
            .get(&[part.texture, part.relief, part.finish, part.shine]);
        pass.set_bind_group(1, &texture.unwrap_or(&self.white)[skin], &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(body.indices.slice(..), wgpu::IndexFormat::Uint32);
        true
    }

    fn mark(&self, encoder: &mut wgpu::CommandEncoder, at: u32) {
        if let Some(marks) = &self.marks {
            encoder.write_timestamp(marks, at);
        }
    }

    /// A storage buffer of `paint` with `data`: the one of the frame before when it
    /// is just as large, so that a scene that keeps its size makes none.
    fn kept(&mut self, slot: usize, data: &[f32]) -> wgpu::Buffer {
        let data = bytes(data);
        match &self.frame_buffers[slot] {
            Some(old) if old.size() == data.len() as u64 => {
                self.queue.write_buffer(old, 0, &data);
                old.clone()
            }
            _ => {
                let new = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: &data,
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    });
                self.frame_buffers[slot] = Some(new.clone());
                new
            }
        }
    }

    pub fn draw(
        &mut self,
        world: &World,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: (u32, u32),
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let gathered = self.gather(world, size, encoder);
        self.paint(gathered, target, depth, encoder);
    }

    /// The first half of `draw`: reads the world, and sends what is new in it.
    pub fn gather(
        &mut self,
        world: &World,
        size: (u32, u32),
        encoder: &mut wgpu::CommandEncoder,
    ) -> Gathered {
        let (width, height) = size;
        // Before the frame: it uses the same shadow maps.
        self.surroundings(world);
        #[cfg(feature = "effects")]
        self.bake(world);
        let straight = view(world.camera, width as f32 / height as f32);
        // With TAA, moved by a fraction of a pixel that changes each frame.
        #[allow(unused_mut)]
        let mut seen = straight;
        #[cfg(feature = "effects")]
        if world.sky.taa {
            let format = self.format;
            let post = self
                .post
                .get_or_insert_with(|| post::Post::new(&self.device, format));
            let part = taa::part(world.render_scale);
            let small = [width, height].map(|v| ((v as f32 * part) as u32).max(1));
            let places = taa::places(world.render_scale);
            seen = post.taa.aside(straight, small.into(), places);
        }
        self.poses.culled_by_gpu = self.culler.is_some();
        let scene = Scene::new(world, size, &mut self.poses);
        self.textures(world, &scene);
        self.lands.update(&self.device, world, &scene.lands);
        let decals = self.decals.gather(&self.device, &self.queue, world, seen);
        #[cfg(feature = "ui")]
        let menus = self
            .menus
            .update(&self.device, &self.queue, world, size, encoder);
        // The image of a single object has no text.
        #[cfg(feature = "ui")]
        let lines: Vec<Text> = world
            .each()
            .into_iter()
            .filter(|_| world.only.is_none())
            .map(|(_, text)| text)
            .collect();
        #[cfg(feature = "ui")]
        self.texts.update(
            &self.device,
            &self.queue,
            lines,
            &world.fonts,
            size,
            encoder,
        );
        #[cfg(not(feature = "ui"))]
        let _ = encoder;
        Gathered {
            scene,
            lamps: lamps(world),
            size,
            camera: world.camera,
            sky: world.sky,
            seen,
            decals,
            #[cfg(feature = "ui")]
            menus: world.only.is_none().then_some(menus),
            #[cfg(feature = "effects")]
            straight,
            #[cfg(feature = "effects")]
            before: world.before,
            #[cfg(feature = "effects")]
            tick: world.tick,
            #[cfg(feature = "effects")]
            scale: world.render_scale,
            #[cfg(feature = "effects")]
            passes: world.passes.clone(),
        }
    }

    /// The second half: draws what was gathered.
    // Without text and menus, nothing draws in the pass after the effects.
    #[cfg_attr(not(feature = "ui"), allow(unused_assignments))]
    pub fn paint(
        &mut self,
        gathered: Gathered,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let Gathered {
            mut scene,
            lamps,
            size,
            camera,
            sky,
            seen,
            decals: (layers, marks, marked, thrown),
            #[cfg(feature = "ui")]
            menus,
            #[cfg(feature = "effects")]
            straight,
            #[cfg(feature = "effects")]
            before,
            #[cfg(feature = "effects")]
            tick,
            #[cfg(feature = "effects")]
            scale,
            #[cfg(feature = "effects")]
            passes,
        } = gathered;
        #[cfg(feature = "effects")]
        let (width, height) = size;
        let mut frame = seen.to_cols_array().to_vec();
        for cascade in &scene.cascades {
            frame.extend(cascade.matrix.to_cols_array());
        }
        for cascade in &scene.cascades {
            frame.extend(cascade.measures());
        }
        let faces = self.shadows.update(
            &self.device,
            &self.queue,
            &scene.cascades,
            &scene.lanterns,
            scene.time,
        );
        // Above 0 is the realistic look, whose light always adds up linearly.
        let real = cfg!(feature = "effects") && sky.exposure > 0.0;
        let real_w = f32::from(u8::from(real));
        let add = f32::from(u8::from(sky.linear || real));
        for (rgb, w) in [
            (camera.eye, lamps.len() as f32),
            (sky.toward_sun().to_array(), add),
            (sky.sun_color, real_w),
            (sky.ambient, scene.time),
        ] {
            frame.extend(rgb);
            frame.push(w);
        }
        // Which way a straight view looks; 1 in w when the view is straight.
        let [.., forward] = camera.basis();
        frame.extend(forward.to_array());
        frame.push(f32::from(u8::from(camera.span != 0.0)));
        frame.extend(sky.fog.color);
        frame.push(sky.fog.start);
        let panorama = self.panorama.0.is_some();
        let shown = f32::from(u8::from(panorama));
        // Whether `fs` notes in the alpha how much each pixel mirrors.
        let mirrors = cfg!(feature = "effects") && sky.reflections > 0.0;
        let shafts = match cfg!(feature = "effects") {
            true => sky.shafts.clamp(0.0, 8.0),
            false => 0.0,
        };
        frame.extend([sky.fog.end, shown, f32::from(u8::from(mirrors)), shafts]);
        frame.extend(sky.ground);
        frame.push(match cfg!(feature = "effects") {
            true => sky.soft.clamp(0.0, 8.0),
            false => 0.0,
        });
        #[cfg(feature = "effects")]
        if let Some(baked) = &self.probes {
            frame.extend(baked.measures());
        }
        frame.resize(FRAME_BYTES as usize / 4, 0.0);
        self.queue.write_buffer(&self.uniform, 0, &bytes(&frame));
        let mut lights = self.lamp_data(&lamps, &scene, &thrown);
        // A binding cannot be empty.
        lights.resize(lights.len().max(LAMP_FLOATS), 0.0);
        let lights = self.kept(0, &lights);
        let reaching = tiles::layered(
            seen,
            glam::Vec3::from(camera.eye),
            lamps.iter().map(|&(_, at, l, _)| (at.into(), l.range)),
        );
        let reaching: Vec<f32> = reaching.into_iter().map(f32::from_bits).collect();
        let reaching = self.kept(1, &reaching);
        let mut faces = faces;
        faces.resize(faces.len().max(16), 0.0);
        let faces = self.kept(2, &faces);
        let marks = self.kept(3, &marks);
        let marked: Vec<f32> = marked.into_iter().map(f32::from_bits).collect();
        let marked = self.kept(4, &marked);
        let blank = self.blank();
        #[cfg(feature = "effects")]
        let probed = self.probes.as_ref().map(|baked| baked.light.clone());
        #[cfg(feature = "effects")]
        let probed = probed.unwrap_or_else(|| blank.clone());
        #[cfg(not(feature = "effects"))]
        let probed = blank.clone();
        // The bindings of the frame, with what glass bends.
        let bound = |renderer: &Renderer, behind: &wgpu::TextureView| {
            group(
                &renderer.device,
                &renderer.pipeline.get_bind_group_layout(0),
                &[
                    renderer.uniform.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&renderer.shadows.map),
                    wgpu::BindingResource::Sampler(&renderer.shadows.compare),
                    lights.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&renderer.panorama.1),
                    wgpu::BindingResource::Sampler(&renderer.around),
                    wgpu::BindingResource::TextureView(&renderer.shadows.lamp_map),
                    faces.as_entire_binding(),
                    reaching.as_entire_binding(),
                    wgpu::BindingResource::TextureView(behind),
                    marks.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&layers),
                    marked.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&probed),
                ],
            )
        };
        let frame = bound(self, &blank);
        let placed = self.place(&scene.instances);
        self.meshes(&scene, encoder);
        if let (Some(culler), Some(placed), true) = (&mut self.culler, &placed, scene.unsorted) {
            let known = |key: &(usize, usize)| self.tiles.contains_key(key);
            let batches = culling::batches(&scene, self.sizes, known);
            let mut views = vec![culling::planes(seen, false)];
            let cascades = scene.cascades.iter();
            views.extend(cascades.map(|one| culling::planes(one.matrix, one.off)));
            scene.chosen = culler.choose(&self.device, encoder, placed, &views, batches);
        }
        let into = match real {
            true => wgpu::TextureFormat::Rgba16Float,
            false => self.format,
        };
        self.own_pipelines(&scene, (into, if sky.msaa { msaa::SAMPLES } else { 1 }));
        self.mark(encoder, 0);
        let old = self.shadows.old(&scene, self.moved);
        for i in (0..self.shadows.count()).filter(|&i| old[i]) {
            self.objects(
                &mut self.shadows.pass(encoder, i),
                &scene,
                placed.as_ref(),
                Some(i),
            );
        }
        self.mark(encoder, 1);
        let stale = self.shadows.stale(&scene);
        for face in (0..6 * scene.lanterns.len()).filter(|face| stale[face / 6]) {
            let lamp = shadow::CASCADES + face / 6;
            let mut pass = self.shadows.lamp_pass(encoder, face);
            self.objects(&mut pass, &scene, placed.as_ref(), Some(lamp));
        }
        self.mark(encoder, 2);
        // With something to do to the whole image, the scene goes to one of its own.
        #[allow(unused_mut)]
        let (mut drawn, mut after) = (target.clone(), false);
        #[allow(unused_mut)]
        let mut deep = depth.clone();
        #[allow(unused_mut)]
        let mut extent = size;
        // Glass needs the solid things as an image of their own.
        #[cfg_attr(not(feature = "effects"), allow(unused_variables))]
        let glass = cfg!(feature = "effects")
            && scene
                .clear
                .iter()
                .any(|one| scene::bends(&scene.instances, one.instance));
        // Below 1, a scene with fewer pixels than the window.
        #[cfg(feature = "effects")]
        let scale = match scale > 0.0 && scale < 1.0 {
            true => scale.max(0.25),
            false => 1.0,
        };
        #[cfg(feature = "effects")]
        if real
            || scale < 1.0
            || glass
            || sky.smooth
            || !passes.is_empty()
            || sky.antialias > 0.0
            || sky.taa
            || sky.smaa
            || whole_image(&sky)
        {
            let format = self.format;
            let post = self
                .post
                .get_or_insert_with(|| post::Post::new(&self.device, format));
            let run = post.passes(&self.device, &passes, real);
            after = real || run || sky.smooth;
            after |= whole_image(&sky) || sky.taa || sky.smaa || glass;
            // As large as the device takes.
            let most = self.device.limits().max_texture_dimension_2d;
            let times = 1.0
                + if sky.antialias > 0.0 {
                    sky.antialias.min(1.0)
                } else {
                    0.0
                };
            let times = times.min(most as f32 / width.max(height) as f32).max(1.0) * scale;
            let large = [width, height].map(|v| ((v as f32 * times) as u32).max(1));
            after |= large != [width, height];
            if after {
                drawn = post.scene(&self.device, large.into(), size, real, &sky, glass);
                deep = post.depth().unwrap_or(deep);
                extent = large.into();
            }
            if real {
                self.wide.get_or_insert_with(|| {
                    object_pipelines(&self.device, &shader(&self.device), post::WIDE, 1)
                });
            }
        }
        let [solid, mixed, sparks, sprites] = match &self.wide {
            Some(wide) if real => wide.each_ref(),
            _ => [&self.pipeline, &self.clear, &self.sparks, &self.sprites],
        };
        // The background is a color as it should look; as light it is darker.
        let background = sky.background.map(|c| {
            let c = f64::from(c);
            match real {
                true if c <= 0.04045 => c / 12.92,
                true => ((c + 0.055) / 1.055).powf(2.4),
                false => c,
            }
        });
        // With MSAA the scene goes to four samples, mixed into `drawn` at the end.
        let many = sky.msaa.then(|| {
            let format = match real {
                true => wgpu::TextureFormat::Rgba16Float,
                false => self.format,
            };
            if self.msaa.as_ref().is_none_or(|one| one.format != format) {
                let module = shader(&self.device);
                let pipelines = object_pipelines(&self.device, &module, format, msaa::SAMPLES);
                self.msaa = Some(msaa::Msaa::new(&self.device, format, pipelines));
            }
            let msaa = self.msaa.as_mut().expect("just made");
            msaa.images(&self.device, extent)
        });
        let [solid, mixed, sparks, sprites] = match &self.msaa {
            Some(msaa) if many.is_some() => msaa.pipelines.each_ref(),
            _ => [solid, mixed, sparks, sprites],
        };
        let (color, resolve, hidden) = match &many {
            Some([color, hidden]) => (color, Some(&drawn), hidden),
            None => (&drawn, None, &deep),
        };
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: background[0],
                            g: background[1],
                            b: background[2],
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(depth_to(hidden)),
                ..Default::default()
            })
            .forget_lifetime();
        #[cfg(feature = "effects")]
        if panorama {
            let backdrop = self
                .backdrop
                .get_or_insert_with(|| backdrop::Backdrop::new(&self.device));
            let format = if real { post::WIDE } else { self.format };
            let (pipeline, group) = backdrop.prepare(
                &self.device,
                &self.queue,
                (format, real, if many.is_some() { msaa::SAMPLES } else { 1 }),
                seen.inverse(),
                &self.panorama.1,
                &self.around,
            );
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        pass.set_pipeline(solid);
        pass.set_bind_group(0, &frame, &[]);
        self.objects(&mut pass, &scene, placed.as_ref(), None);
        #[cfg(feature = "effects")]
        if shafts > 0.0 || sky.mist > 0.0 || sky.clouds > 0.0 {
            drop(pass);
            let samples = self.msaa.as_ref().filter(|_| many.is_some());
            if let Some(msaa) = samples {
                msaa.resolve_depth(&self.device, encoder, &deep);
            }
            let into = if real { post::WIDE } else { self.format };
            if shafts > 0.0 {
                let mist = self
                    .mist
                    .get_or_insert_with(|| mist::Mist::new(&self.device, shader(&self.device)));
                let lit = mist::Lit {
                    frame: &self.uniform,
                    shadows: &self.shadows.map,
                    compare: &self.shadows.compare,
                    lamps: &lights,
                    reaching: &reaching,
                    layers: &layers,
                    sampler: &self.around,
                    depth: &deep,
                    samples: samples.and_then(msaa::Msaa::samples),
                    back: seen.inverse(),
                };
                mist.draw(
                    &self.device,
                    &self.queue,
                    encoder,
                    color,
                    resolve,
                    into,
                    extent,
                    lit,
                );
            }
            if sky.mist > 0.0 || sky.clouds > 0.0 {
                let high = if sky.mist_height > 0.0 {
                    sky.mist_height
                } else {
                    4.0
                };
                let mut data = seen.inverse().to_cols_array().to_vec();
                for (rgb, w) in [
                    (camera.eye, scene.time),
                    (sky.toward_sun().to_array(), sky.mist.clamp(0.0, 8.0)),
                    (sky.sun_color, high),
                    (sky.ambient, sky.clouds.clamp(0.0, 1.0)),
                ] {
                    data.extend(rgb);
                    data.push(w);
                }
                data.extend([sky.mist_samples() as f32, 0.0, 0.0, 0.0]);
                let samples = if many.is_some() { msaa::SAMPLES } else { 1 };
                self.weather
                    .get_or_insert_with(|| weather::Weather::new(&self.device))
                    .draw(
                        &self.device,
                        &self.queue,
                        encoder,
                        (color, resolve),
                        (into, samples),
                        &deep,
                        data.try_into().expect("a mat4 and five vectors"),
                    );
            }
            pass = again(encoder, color, resolve, hidden);
            pass.set_bind_group(0, &frame, &[]);
        }
        let emitters: Vec<f32> = scene.sparks.iter().flat_map(|one| one.1).collect();
        let emitters = (!emitters.is_empty())
            .then(|| buffer(&self.device, &emitters, wgpu::BufferUsages::VERTEX));
        let own = |i: usize| (i * scene::EMITTER_FLOATS * 4) as u64;
        if let Some(emitters) = &emitters {
            pass.set_bind_group(1, &self.white[0], &[]);
            pass.set_vertex_buffer(0, self.mesh.slice(..));
            for (i, (count, _, runs, surface)) in scene.sparks.iter().enumerate() {
                if !runs.is_empty() {
                    continue;
                }
                let flown = surface.and_then(|i| self.own_lit(i));
                pass.set_pipeline(flown.map_or(sparks, |own| &own[2]));
                self.draws.set(self.draws.get() + 1);
                pass.set_vertex_buffer(1, emitters.slice(own(i)..));
                pass.draw(0..self.sizes[0], 0..*count);
            }
        }
        // With glass, the solid things are copied aside and the pass starts again.
        #[cfg(feature = "effects")]
        if glass {
            drop(pass);
            let kept = self
                .post
                .as_ref()
                .and_then(|post| post.keep_behind(encoder));
            let second = bound(self, kept.as_ref().unwrap_or(&blank));
            pass = again(encoder, color, resolve, hidden);
            pass.set_bind_group(0, &second, &[]);
        }
        // From the farthest, so that the nearer ones mix over them.
        if let Some(placed) = placed.as_ref().filter(|_| !scene.clear.is_empty()) {
            pass.set_vertex_buffer(1, placed.slice(..));
            for one in &scene.clear {
                let own = one.surface.and_then(|i| self.own_lit(i));
                pass.set_pipeline(own.map_or(mixed, |own| &own[1]));
                self.draws.set(self.draws.get() + 1);
                let instances = one.instance..one.instance + 1;
                if let Some(part) = &one.part {
                    if self.model(&mut pass, part, 0) {
                        pass.draw_indexed(part.indices.clone(), part.vertex, instances);
                    }
                    continue;
                }
                pass.set_vertex_buffer(0, self.mesh.slice(..));
                let first: u32 = self.sizes[..one.shape].iter().sum();
                let key = scene::picture(&scene.instances, one.instance);
                let texture = key.and_then(|key| self.tiles.get(&key));
                pass.set_bind_group(1, &texture.unwrap_or(&self.white)[0], &[]);
                pass.draw(first..first + self.sizes[one.shape], instances);
            }
        }
        // shortcut: over everything half seen through, even what is nearer than
        // they are; sort them together when a game shows smoke behind a window.
        if let Some(emitters) = &emitters {
            pass.set_vertex_buffer(0, self.mesh.slice(..));
            for (i, (_, _, runs, surface)) in scene.sparks.iter().enumerate() {
                let flown = surface.and_then(|i| self.own_lit(i));
                pass.set_pipeline(flown.map_or(sprites, |own| &own[3]));
                pass.set_vertex_buffer(1, emitters.slice(own(i)..));
                for (run, image) in runs {
                    let Some(picture) = self.tiles.get(&(*image, 0)) else {
                        continue;
                    };
                    self.draws.set(self.draws.get() + 1);
                    pass.set_bind_group(1, &picture[0], &[]);
                    pass.draw(0..6, run.clone());
                }
            }
        }
        // Text and menus go over the finished image, as sharp as they are.
        let aside = after || many.is_some();
        if aside {
            drop(pass);
            self.mark(encoder, 3);
            if let (Some(msaa), true) = (&self.msaa, many.is_some()) {
                msaa.resolve_depth(&self.device, encoder, &deep);
            }
            #[cfg(feature = "effects")]
            let last = self.last_view.replace(straight).unwrap_or(straight);
            #[cfg(feature = "effects")]
            if let Some(to) = self
                .post
                .as_ref()
                .filter(|_| after)
                .and_then(post::Post::motion)
            {
                let views = motion::Views {
                    seen,
                    now: straight,
                    before: last,
                };
                self.movement(encoder, &to, &deep, &scene, views);
            }
            #[cfg(feature = "effects")]
            if let Some(post) = self.post.as_ref().filter(|_| after) {
                let shown = post::Seen {
                    depth: &deep,
                    back: seen.inverse(),
                    before: before.map_or(straight, |camera| {
                        view(camera, width as f32 / height as f32)
                    }),
                    eye: camera.eye,
                    seconds: tick as f32 / 60.0,
                };
                post.run(&self.device, &self.queue, encoder, target, &sky, shown);
            }
            pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(depth_to(depth)),
                    ..Default::default()
                })
                .forget_lifetime();
        }
        #[cfg(feature = "ui")]
        self.texts.draw(&mut pass);
        #[cfg(feature = "ui")]
        if let Some(menus) = &menus {
            self.menus.draw(&mut pass, menus);
        }
        drop(pass);
        if !aside {
            self.mark(encoder, 3);
        }
        self.mark(encoder, 4);
        self.poses.reuse(scene);
    }
}

/// Whether something asked for is done to the image after the scene.
#[cfg(feature = "effects")]
fn whole_image(sky: &crate::Sky) -> bool {
    let added = [
        sky.bloom,
        sky.contact,
        sky.focus,
        sky.reflections,
        sky.bounce,
        sky.motion_blur,
    ];
    let changed = [sky.saturation, sky.contrast, sky.warmth];
    added.iter().any(|&v| v > 0.0) || changed.iter().any(|&v| v != 0.0 && v.is_finite())
}

/// At most how many times a frame reads a picture or a map for each thing that
/// costs by the pixel: pixels of the step times its samples. A count to compare
/// before and after, not a time.
fn pixel_reads(
    sky: &crate::Sky,
    shadows: bool,
    lamps: usize,
    size: (u32, u32),
) -> serde_json::Value {
    let all = u64::from(size.0) * u64::from(size.1);
    // What runs on one pixel of each four.
    let quarter = u64::from(size.0 / 2) * u64::from(size.1 / 2);
    let effects = |on: f32| cfg!(feature = "effects") && on > 0.0;
    let soft = effects(sky.soft);
    let sunny = shadows && sky.sun_color.iter().any(|&c| c > 0.0);
    let steps = [
        ("sun_shadow", sunny, all * if soft { 16 } else { 1 }),
        // As if every lamp reached every pixel.
        (
            "lamp_shadows",
            lamps > 0,
            all * lamps as u64 * if soft { 16 } else { 8 },
        ),
        ("shafts", effects(sky.shafts), quarter * 32),
        (
            "mist",
            effects(sky.mist),
            all * u64::from(sky.mist_samples()),
        ),
        ("clouds", effects(sky.clouds), all * 2),
        ("contact", effects(sky.contact), quarter * 16),
        ("reflections", effects(sky.reflections), quarter * 96),
        ("bounce", effects(sky.bounce), quarter * 32),
        ("focus", effects(sky.focus), all * 24),
        ("motion_blur", effects(sky.motion_blur), all * 16),
    ];
    let on = steps.into_iter().filter(|step| step.1);
    on.map(|(name, _, reads)| (name.to_owned(), reads.into()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// The pipeline of `skin.wgsl`.
fn skinning(device: &wgpu::Device) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("skin.wgsl"),
        source: wgpu::ShaderSource::Wgsl(shaders::source("skin.wgsl").into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("pose"),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// The shader of the objects.
fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(shaders::source("render.wgsl").into()),
    })
}

/// The pipelines that draw objects into `format`: the solid ones, the ones half
/// seen through and particles.
fn object_pipelines(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    samples: u32,
) -> [wgpu::RenderPipeline; 4] {
    let layout = layout(device);
    let kinds = [
        (false, "vs"),
        (true, "vs"),
        (false, "spark"),
        (true, "sprite"),
    ];
    kinds.map(|(clear, entry)| {
        let seen = Some((format, clear, &layout));
        object_pipeline(device, module, seen, entry, samples)
    })
}

/// With `seen`, the camera's: into its format, mixing with what is behind when
/// `clear`. Without, the one of the shadows.
fn object_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    seen: Option<(wgpu::TextureFormat, bool, &wgpu::PipelineLayout)>,
    entry: &str,
    samples: u32,
) -> wgpu::RenderPipeline {
    let sprites = entry == "sprite";
    let sparks = entry == "spark" || sprites;
    let buffers = [
        Some(wgpu::VertexBufferLayout {
            array_stride: VERTEX_FLOATS as u64 * 4,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX,
        }),
        Some(wgpu::VertexBufferLayout {
            // Every particle reads the same emitter.
            array_stride: if sparks {
                0
            } else {
                INSTANCE_FLOATS as u64 * 4
            },
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: if sparks { &EMITTER } else { &INSTANCE },
        }),
    ];
    let (fragment, depth) = match seen {
        Some(_) if sprites => ("sprite_color", DEPTH),
        Some(_) => ("fs", DEPTH),
        None => ("cut", shadow::FORMAT),
    };
    // What is half seen through mixes with what is behind and does not hide it.
    let clear = seen.is_some_and(|(_, clear, _)| clear);
    let targets = [seen.map(|(format, ..)| wgpu::ColorTargetState {
        blend: clear.then_some(match sprites {
            // So that each one may cover what is behind or add to it.
            true => wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            false => wgpu::BlendState::ALPHA_BLENDING,
        }),
        ..format.into()
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        // Written down for the shadows too: the surfaces of the game share it.
        layout: Some(seen.map_or(&caster_layout(device), |(.., layout)| layout)),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entry),
            buffers: &buffers,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            targets: if seen.is_some() { &targets } else { &[] },
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth,
            depth_write_enabled: Some(!clear),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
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
}

/// What `shadow` and `cut` bind: the map's view and time, then the image.
fn caster_layout(device: &wgpu::Device) -> wgpu::PipelineLayout {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let group = |entries: &[wgpu::BindGroupLayoutEntry]| {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries,
        })
    };
    let turn = group(&[entry(
        0,
        wgpu::ShaderStages::VERTEX_FRAGMENT,
        wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
    )]);
    let image = group(&[
        entry(
            0,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        ),
        entry(
            1,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        ),
    ]);
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&turn), Some(&image)],
        immediate_size: 0,
    })
}

/// One white pixel, for what has no color image.
fn blank() -> Image {
    Image {
        width: 1,
        height: 1,
        rgba: vec![255; 4],
    }
}

/// What `vs` and `fs` of the shader bind: the frame, then the image.
fn layout(device: &wgpu::Device) -> wgpu::PipelineLayout {
    use wgpu::{BindingType as Type, BufferBindingType as Buffer, ShaderStages as Stages};
    let group = |entries: &[(Stages, Type)]| {
        let entries: Vec<_> = (0..)
            .zip(entries)
            .map(|(binding, &(visibility, ty))| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty,
                count: None,
            })
            .collect();
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        })
    };
    let buffer = |ty| Type::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let texture = |sample_type, view_dimension| Type::Texture {
        sample_type,
        view_dimension,
        multisampled: false,
    };
    use wgpu::TextureViewDimension as Shape;
    use wgpu::{SamplerBindingType as Sampler, TextureSampleType as Sample};
    let frame = group(&[
        (Stages::VERTEX_FRAGMENT, buffer(Buffer::Uniform)),
        (Stages::FRAGMENT, texture(Sample::Depth, Shape::D2Array)),
        (Stages::FRAGMENT, Type::Sampler(Sampler::Comparison)),
        (
            Stages::FRAGMENT,
            buffer(Buffer::Storage { read_only: true }),
        ),
        (
            Stages::FRAGMENT,
            texture(Sample::Float { filterable: true }, Shape::D2),
        ),
        (Stages::FRAGMENT, Type::Sampler(Sampler::Filtering)),
        (Stages::FRAGMENT, texture(Sample::Depth, Shape::D2Array)),
        (
            Stages::FRAGMENT,
            buffer(Buffer::Storage { read_only: true }),
        ),
        (
            Stages::FRAGMENT,
            buffer(Buffer::Storage { read_only: true }),
        ),
        (
            Stages::FRAGMENT,
            texture(Sample::Float { filterable: true }, Shape::D2),
        ),
        (
            Stages::FRAGMENT,
            buffer(Buffer::Storage { read_only: true }),
        ),
        (
            Stages::FRAGMENT,
            texture(Sample::Float { filterable: true }, Shape::D2Array),
        ),
        (
            Stages::FRAGMENT,
            buffer(Buffer::Storage { read_only: true }),
        ),
        (
            Stages::FRAGMENT,
            texture(Sample::Float { filterable: true }, Shape::D2),
        ),
    ]);
    let float = Sample::Float { filterable: true };
    let image = group(&[
        (Stages::VERTEX_FRAGMENT, texture(float, Shape::D2)),
        (Stages::VERTEX_FRAGMENT, Type::Sampler(Sampler::Filtering)),
        (Stages::FRAGMENT, texture(float, Shape::D2)),
        (Stages::FRAGMENT, texture(float, Shape::D2)),
        (Stages::FRAGMENT, texture(float, Shape::D2)),
    ]);
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&frame), Some(&image)],
        immediate_size: 0,
    })
}

/// Clears the depth and keeps what the pass writes.
fn depth_to(view: &wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(1.0),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

/// The pass of the scene once more, over what it has drawn so far.
#[cfg(feature = "effects")]
fn again(
    encoder: &mut wgpu::CommandEncoder,
    color: &wgpu::TextureView,
    resolve: Option<&wgpu::TextureView>,
    depth: &wgpu::TextureView,
) -> wgpu::RenderPass<'static> {
    let keep = wgpu::StoreOp::Store;
    encoder
        .begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: keep,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: keep,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
        .forget_lifetime()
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

/// The groups of one image, its normal map, map of finish and glow, for the camera
/// and for shadows, which look at the image alone.
fn skin(
    device: &wgpu::Device,
    [camera, shadow]: [&wgpu::RenderPipeline; 2],
    [color, bumps, finish, shine]: [&wgpu::TextureView; 4],
    [across, down]: [wgpu::AddressMode; 2],
    nearest: bool,
) -> Skin {
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: across,
        address_mode_v: down,
        mag_filter: if nearest {
            wgpu::FilterMode::Nearest
        } else {
            wgpu::FilterMode::Linear
        },
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let resources = [
        wgpu::BindingResource::TextureView(color),
        wgpu::BindingResource::Sampler(&sampler),
        wgpu::BindingResource::TextureView(bumps),
        wgpu::BindingResource::TextureView(finish),
        wgpu::BindingResource::TextureView(shine),
    ];
    [
        group(device, &camera.get_bind_group_layout(1), &resources),
        group(device, &shadow.get_bind_group_layout(1), &resources[..2]),
    ]
}

/// The images of a model on the GPU: its compressed ones where the GPU reads them.
fn model_images(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    asset: &crate::model::Asset,
) -> Vec<wgpu::TextureView> {
    #[cfg(feature = "models")]
    if device
        .features()
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        && let Some(added) = asset.source.as_ref().and_then(|s| s.cooked.as_ref())
        && let Ok((_, Some(images))) = crate::cooked::split(added)
    {
        let images = images.iter();
        return images.map(|i| upload_blocks(device, queue, i)).collect();
    }
    let images = asset.take_images();
    images.iter().map(|i| upload(device, queue, i)).collect()
}

#[cfg(feature = "models")]
fn upload_blocks(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &crate::cooked::Cooked,
) -> wgpu::TextureView {
    // The levels too large for this GPU are left out, as in `upload`.
    let most = device.limits().max_texture_dimension_2d;
    let mut levels = crate::cooked::levels(image.width, image.height).peekable();
    let mut start = 0;
    while let Some(&(width, height, size)) = levels.peek()
        && width.max(height) > most
    {
        start += size;
        levels.next();
    }
    let levels: Vec<_> = levels.collect();
    let (width, height, _) = levels[0];
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bc7RgbaUnorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        Default::default(),
        &image.blocks[start..],
    );
    texture.create_view(&Default::default())
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, image: &Image) -> wgpu::TextureView {
    let (levels, texels) = crate::textures::mips(image);
    let most = device.limits().max_texture_dimension_2d;
    let (width, height, skipped, start) = crate::textures::fitting(image.width, image.height, most);
    let (levels, texels) = (levels - skipped, &texels[start..]);
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        Default::default(),
        texels,
    );
    texture.create_view(&Default::default())
}

/// Renders one frame without a window and returns it as PNG.
/// With it, how many shader changes it was made after.
pub(crate) struct Camera2Image(Renderer, u64);

impl Camera2Image {
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(|e| format!("no GPU adapter: {e}; install a graphics driver"))?;
        Renderer::new(&adapter, wgpu::TextureFormat::Rgba8Unorm)
            .map(|renderer| Self(renderer, shaders::changes()))
            .map_err(|e| format!("no GPU device: {e}"))
    }

    /// The one in `kept`, made now if there is none or its shaders are old.
    pub fn of(kept: &mut Option<Self>) -> Result<&mut Self, String> {
        if kept.as_ref().is_none_or(|one| one.1 != shaders::changes()) {
            *kept = Some(Self::new()?);
        }
        Ok(kept.as_mut().expect("just made"))
    }

    /// The video memory in use, where the driver tells it.
    pub fn memory(&self) -> Option<u64> {
        let report = self.0.device.generate_allocator_report()?;
        Some(report.total_allocated_bytes)
    }

    /// The GPU time of each part of one frame, in milliseconds. Empty where the
    /// GPU cannot say.
    pub fn parts(
        &mut self,
        world: &World,
        width: u32,
        height: u32,
    ) -> Result<Vec<(&'static str, f64)>, String> {
        const PARTS: [&str; 4] = ["sun_shadows", "lamp_shadows", "scene", "effects"];
        let needed =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        if !self.0.device.features().contains(needed) {
            return Ok(vec![]);
        }
        let count = PARTS.len() as u32 + 1;
        self.0.marks = Some(self.0.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count,
        }));
        let drawn = self.time(world, width, height);
        let marks = self.0.marks.take().expect("just made");
        drawn?;
        let r = &self.0;
        let buffer = |usage| {
            r.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(count) * 8,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolved = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut encoder = r.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&marks, 0..count, &resolved, 0);
        encoder.copy_buffer_to_buffer(&resolved, 0, &read, 0, u64::from(count) * 8);
        r.queue.submit([encoder.finish()]);
        read.map_async(wgpu::MapMode::Read, .., |_| ());
        r.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("cannot read the times: {e}"))?;
        let bytes = read
            .get_mapped_range(..)
            .map_err(|e| format!("cannot read the times: {e}"))?;
        let at: Vec<u64> = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|&b| u64::from_le_bytes(b))
            .collect();
        let ms = f64::from(r.queue.get_timestamp_period()) / 1e6;
        let parts = PARTS.iter().zip(at.windows(2));
        Ok(parts
            .map(|(&name, pair)| (name, pair[1].saturating_sub(pair[0]) as f64 * ms))
            .collect())
    }

    /// Draw calls made so far, in every pass.
    pub fn draws(&self) -> usize {
        self.0.draws.get()
    }

    /// The work of the frame drawn since `draws` was `since`. Counts, not times:
    /// the same scene gives the same ones however busy the computer is.
    pub fn work(&mut self, world: &World, size: (u32, u32), since: usize) -> serde_json::Value {
        // With the poses of the images drawn, so that `remade` says what a frame after
        // them does not take from the last.
        let scene = Scene::new(world, size, &mut self.0.poses);
        let reply = serde_json::json!({
            "draws": self.draws() - since,
            "objects": scene.drawn,
            "remade": scene.remade,
            "culled": scene.culled,
            "shadow_objects": scene.shadows,
            "model_triangles": scene.model_triangles,
            // Memory of the GPU that the engine holds; null where the driver
            // does not say.
            "gpu_bytes": self.0.device.generate_allocator_report()
                .map(|report| report.total_allocated_bytes),
            "pixel_reads": pixel_reads(&world.sky, world.shadows > 0.0, scene.lanterns.len(), size),
        });
        self.0.poses.reuse(scene);
        reply
    }

    /// How long one frame takes, from the scene to the GPU done with it.
    pub fn time(
        &mut self,
        world: &World,
        width: u32,
        height: u32,
    ) -> Result<std::time::Duration, String> {
        let r = &mut self.0;
        let color = r.texture(
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let depth = r.depth(width, height);
        let start = std::time::Instant::now();
        let mut encoder = r.device.create_command_encoder(&Default::default());
        r.draw(
            world,
            &color.create_view(&Default::default()),
            &depth,
            (width, height),
            &mut encoder,
        );
        r.queue.submit([encoder.finish()]);
        r.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("cannot draw the frame: {e}"))?;
        Ok(start.elapsed())
    }

    /// A frame, drawn and sent to the device by itself.
    #[cfg(feature = "effects")]
    fn alone(r: &mut Renderer, world: &World, size: (u32, u32), color: &wgpu::TextureView) {
        let mut encoder = r.device.create_command_encoder(&Default::default());
        let depth = r.depth(size.0, size.1);
        r.draw(world, color, &depth, size, &mut encoder);
        r.queue.submit([encoder.finish()]);
    }

    pub fn png(
        &mut self,
        world: &World,
        width: u32,
        height: u32,
        lines: &[([[f32; 2]; 2], [f32; 3])],
    ) -> Result<Vec<u8>, String> {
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
        // TAA mixes frames, so an image takes all the places of a pixel, from none:
        // the same world always gives the same image.
        #[cfg(feature = "effects")]
        if let Some(post) = &r.post {
            post.forget();
        }
        #[cfg(feature = "effects")]
        if world.sky.taa {
            let view = color.create_view(&Default::default());
            for _ in 1..taa::places(world.render_scale) {
                Self::alone(r, world, (width, height), &view);
            }
        }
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
        let mut pixels: Vec<u8> = mapped
            .chunks(row as usize)
            .flat_map(|line| &line[..width as usize * 4])
            .copied()
            .collect();
        for &(ends, color) in lines {
            crate::lines::draw(&mut pixels, (width, height), ends, color);
        }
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
pub(crate) mod tests {
    use super::*;
    use crate::{Color, Light, Material, Pattern, Pos, Rotation, Shape};
    use gltf::texture::WrappingMode;

    pub(crate) const EDGE: u32 = 101;
    /// A camera on +Z that looks at the origin; one metre there is 21.7 pixels.
    pub(crate) const FRONT: [f32; 3] = [0.0, 0.0, 5.0];

    pub(crate) fn world(setup: impl FnOnce(&mut World)) -> World {
        let mut world = World::default();
        crate::lit(&mut world);
        setup(&mut world);
        world
    }

    /// The pixels of a PNG, four bytes each.
    pub(crate) fn decode(png: Vec<u8>) -> Vec<u8> {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    }

    /// Red, green and blue of some pixels of a square frame.
    pub(crate) fn look<const N: usize>(world: &World, at: [[usize; 2]; N]) -> [[u8; 3]; N] {
        let png = Camera2Image::new()
            .unwrap()
            .png(world, EDGE, EDGE, &[])
            .unwrap();
        let pixels = decode(png);
        at.map(|[x, y]| {
            let i = (y * EDGE as usize + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        })
    }

    #[cfg(feature = "physics")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn particles_land_on_a_solid_box_and_take_the_light() {
        let drawn = |lit: bool, bounce: Option<f32>, sun: f32| {
            let world = world(|w| {
                (w.camera.eye, w.camera.target) = (FRONT, [0.0; 3]);
                (w.sky.sun_color, w.sky.ambient) = ([sun; 3], [0.0; 3]);
                w.sky.background = [0.0; 3];
                // A thin floor, seen edge on in the middle of the image.
                w.spawn((
                    Pos([0.0, -0.05, 0.0]),
                    crate::Collider::Box([6.0, 0.1, 6.0]),
                    crate::Solid,
                ));
                let falling = crate::Particles {
                    rate: 60.0,
                    life: 2.0,
                    velocity: [0.0, -2.0, 0.0],
                    size: 0.4,
                    end: 1.0,
                    color: [0.0, 1.0, 0.0],
                    ..Default::default()
                };
                let made = crate::ParticleBody { lit, bounce };
                w.spawn((Pos([0.0, 1.0, 0.0]), falling, made));
                w.tick = 200;
            });
            // Over the floor and under it.
            let [over, under] = look(&world, [[50, 45], [50, 70]]);
            (over[1], under[1])
        };
        let (over, under) = drawn(false, None, 1.0);
        assert!(over > 200 && under > 200, "{over} {under}");
        let (over, under) = drawn(false, Some(0.0), 1.0);
        assert!(over > 200 && under < 50, "{over} {under}");
        let (dark, _) = drawn(true, None, 0.0);
        assert!(dark < 50, "{dark}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn mist_hides_what_is_far_and_low_and_clouds_cover_the_sky() {
        let picture = |mist: f32, clouds: f32, msaa: bool| {
            let world = world(|w| {
                (w.sky.mist, w.sky.clouds, w.sky.msaa) = (mist, clouds, msaa);
                w.sky.background = [0.0, 0.0, 0.6];
                w.camera.eye = [0.0, 3.0, 10.0];
                w.camera.target = [0.0, 8.0, -20.0];
                w.spawn((
                    Pos([0.0, 1.0, -25.0]),
                    Shape::Box([60.0, 4.0, 1.0]),
                    Color([0.0; 3]),
                ));
            });
            let png = Camera2Image::new()
                .unwrap()
                .png(&world, EDGE, EDGE, &[])
                .unwrap();
            decode(png)
        };
        // Red of the black wall, and how much the sky varies.
        let wall = |image: &[u8]| {
            let rows = image.chunks(EDGE as usize * 4);
            rows.map(|row| u32::from(row[50 * 4]))
                .skip(50)
                .min()
                .unwrap()
        };
        let sky = |image: &[u8]| {
            let reds = image[..EDGE as usize * 4 * 40].iter().step_by(4);
            reds.clone().max().unwrap() - reds.min().unwrap()
        };
        let clear = picture(0.0, 0.0, false);
        for msaa in [false, true] {
            assert!(wall(&picture(1.0, 0.0, msaa)) > wall(&clear) + 30);
            assert!(sky(&picture(0.0, 0.6, msaa)) > sky(&clear) + 40);
        }
        // The same world at the same time gives the same image.
        assert_eq!(picture(1.0, 0.6, false), picture(1.0, 0.6, false));
    }

    fn near(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance)
    }

    #[test]
    #[cfg(feature = "effects")]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_scene_with_fewer_pixels_fills_the_same_window() {
        let picture = |scale: f32| {
            let world = world(|w| {
                w.render_scale = scale;
                w.spawn((Pos::default(), Shape::Box([2.0; 3]), Color([1.0; 3])));
            });
            look(&world, [[50, 50], [2, 2]])
        };
        let (whole, half) = (picture(0.0), picture(0.5));
        for (a, b) in whole.into_iter().zip(half) {
            assert!(near(a, b, 3), "{whole:?} {half:?}");
        }
    }

    /// No sun and no ambient light.
    fn dark(w: &mut World) {
        w.sky.sun_color = [0.0; 3];
        w.sky.ambient = [0.0; 3];
    }

    #[test]
    #[cfg(feature = "effects")]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_models_own_finish_shows_only_in_the_realistic_look() {
        let drawn = |exposure: f32, pbr: serde_json::Value, material: Option<Material>| {
            let wrap = WrappingMode::Repeat;
            let glb = crate::model::sheet_with(wrap, true, [2.0; 3], |t| {
                for (key, value) in pbr.as_object().unwrap() {
                    t["materials"][0]["pbrMetallicRoughness"][key] = value.clone();
                }
            });
            let world = world(|w| {
                w.camera.eye = FRONT;
                w.sky.exposure = exposure;
                let model = w.load_model(&glb);
                let id = w.spawn((crate::Pos::default(), model));
                if let Some(material) = material {
                    w.set(id, material);
                }
            });
            look(&world, [[40, 50]])[0]
        };
        use serde_json::json;
        let silent = || json!({});
        let metal = || json!({"metallicFactor": 1.0, "roughnessFactor": 0.3});
        assert_eq!(drawn(0.0, silent(), None), drawn(0.0, metal(), None));
        let matte = drawn(1.0, silent(), None);
        assert_ne!(matte, drawn(1.0, metal(), None));
        // What the `Material` of the object says wins over the file.
        let (roughness, metal_of) = (Some(1.0), Some(0.0));
        let all = Some(Material {
            roughness,
            metal: metal_of,
            ..Material::default()
        });
        assert_eq!(drawn(1.0, silent(), all), drawn(1.0, metal(), all));
        // What it leaves out stays as the file says.
        let nothing = Some(Material::default());
        assert_eq!(drawn(1.0, metal(), nothing), drawn(1.0, metal(), None));
        let half = |roughness| {
            Some(Material {
                roughness,
                ..Material::default()
            })
        };
        assert_eq!(
            drawn(1.0, metal(), half(Some(0.3))),
            drawn(1.0, metal(), None)
        );
        assert_ne!(
            drawn(1.0, metal(), half(Some(0.3))),
            drawn(1.0, silent(), half(Some(0.3)))
        );
        // A map whose green and blue are 0 takes the metal and the roughness away.
        let mapped = json!({"metallicFactor": 1.0, "metallicRoughnessTexture": {"index": 0}});
        assert_ne!(drawn(1.0, mapped.clone(), None), drawn(1.0, metal(), None));
        assert_eq!(
            drawn(1.0, mapped.clone(), nothing),
            drawn(1.0, mapped, None)
        );
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_gpu_poses_a_model_as_the_processor_does() {
        let bear: &[u8] = include_bytes!("../../../demo/assets/bear.glb");
        let uneven = |x: f32| crate::model::sheet(WrappingMode::Repeat, false, [x, 1.0, 1.0], None);
        for (glb, clip) in [
            (bear, "0"),
            (include_bytes!("../../fixtures/clips.glb"), "reach"),
            (include_bytes!("../../fixtures/clips.glb"), "turn"),
            (&uneven(2.0), ""),
            (&uneven(-1.0), ""),
        ] {
            let mut w = world(|_| ());
            let mut model = w.load_model(glb);
            if !clip.is_empty() {
                model = model.play(clip);
            }
            model.time = 0.4;
            // Near enough to be whole.
            w.detail = 0.0;
            w.spawn((Pos::default(), model.clone()));
            let r = &mut Camera2Image::new().unwrap().0;
            // With a clip, the pose read is written over the buffer of an earlier one.
            if !clip.is_empty() {
                let id = w.each::<crate::Model>()[0].0;
                let mut early = model.clone();
                early.time = 0.1;
                w.set(id, early);
                let scene = Scene::new(&w, (EDGE, EDGE), &mut r.poses);
                r.textures(&w, &scene);
                let mut encoder = r.device.create_command_encoder(&Default::default());
                r.meshes(&scene, &mut encoder);
                r.queue.submit([encoder.finish()]);
                r.poses.reuse(scene);
                w.set(id, model.clone());
            }
            let mut poses = std::mem::take(&mut r.poses);
            let scene = Scene::new(&w, (EDGE, EDGE), &mut poses);
            r.poses = poses;
            let spare = r.poses.freed.len();
            r.textures(&w, &scene);
            let mut encoder = r.device.create_command_encoder(&Default::default());
            r.meshes(&scene, &mut encoder);
            assert_eq!(
                (spare, r.poses.freed.len()),
                (usize::from(!clip.is_empty()), 0)
            );
            let posed = scene.posed[0].pose.buffer.get().unwrap();
            let read = r.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: posed.size(),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            encoder.copy_buffer_to_buffer(posed, 0, &read, 0, posed.size());
            r.queue.submit([encoder.finish()]);
            read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let floats: Vec<f32> = read
                .slice(..)
                .get_mapped_range()
                .unwrap()
                .chunks(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            let asset = w.asset(&model).unwrap();
            let (all, expected) = (asset.indices(), asset.pose(&model));
            assert_eq!(scene.posed.len(), expected.len());
            for (part, corners) in scene.posed.iter().zip(expected) {
                assert_eq!(part.indices.len(), corners.len());
                for (at, v) in part.indices.clone().zip(corners) {
                    let first = (all[at as usize] as usize + part.vertex as usize) * VERTEX_FLOATS;
                    let told = &floats[first..first + VERTEX_FLOATS];
                    let near =
                        |a: &[f32], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
                    assert!(near(&told[..3], v.position.to_array()), "{clip} {told:?}");
                    assert!(near(&told[3..6], v.normal.to_array()), "{clip} {told:?}");
                    assert_eq!((&told[6..8], &told[8..]), (&v.uv[..], &v.color[..]));
                }
            }
        }
    }

    /// The measure of `docs/project/gpu-plan.md`: models in different poses,
    /// objects, lamps and particles. Counts are checked; times are only shown.
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver; times with --release --nocapture"]
    fn a_heavy_scene_is_counted_and_timed() {
        use std::io::Write;
        const MODELS: usize = 50;
        const FRAME: (u32, u32) = (640, 360);
        let heavy = || {
            world(|w| {
                (w.camera.eye, w.tick) = ([0.0, 15.0, 30.0], 600);
                let bear = w.load_model(include_bytes!("../../../demo/assets/bear.glb"));
                for i in 0..MODELS {
                    let mut one = bear.clone().play("0");
                    one.time = i as f64 * 0.05;
                    let (x, z) = ((i % 10) as f32, (i / 10) as f32);
                    w.spawn((Pos([x * 2.0 - 9.0, 0.0, z * -2.0]), one));
                }
                for i in 0..2000 {
                    let (x, z) = ((i % 50) as f32, (i / 50) as f32);
                    w.spawn((Pos([x - 25.0, -0.5, z - 30.0]), Shape::Box([0.4; 3])));
                }
                for i in 0..100 {
                    let (x, z) = ((i % 10) as f32, (i / 10) as f32);
                    let lamp = Light {
                        color: [1.0; 3],
                        range: 3.0,
                        shadow: false,
                    };
                    w.spawn((Pos([x * 4.0 - 18.0, 1.0, z * -3.0]), lamp));
                }
                let sparks = crate::Particles {
                    rate: 1000.0,
                    life: 2.0,
                    spread: 2.0,
                    size: 0.05,
                    ..Default::default()
                };
                w.spawn((Pos([0.0, 3.0, 0.0]), sparks));
            })
        };
        let step = |w: &mut World| {
            let models: Vec<_> = w.each::<crate::Model>().into_iter().collect();
            for (id, mut model) in models {
                model.time += 1.0 / 60.0;
                w.set(id, model);
            }
        };
        // Of a first frame, one where every model moved, one where nothing did and
        // one where a box did.
        let counted = || {
            let mut w = heavy();
            let mut camera = Camera2Image::new().unwrap();
            let mut poses = Default::default();
            let mut kept: Vec<Arc<scene::Pose>> = vec![];
            [0, 1, 2, 3].map(|frame| {
                if frame == 1 {
                    step(&mut w);
                }
                if frame == 3 {
                    let id = w.each::<Shape>()[1000].0;
                    let Pos([x, y, z]) = w.get(id).unwrap();
                    w.set(id, Pos([x, y + 0.01, z]));
                }
                let scene = Scene::new(&w, FRAME, &mut poses);
                let before = (camera.0.draws.get(), camera.0.sent);
                camera.time(&w, FRAME.0, FRAME.1).unwrap();
                let asset = w.parts.models[0].as_ref().unwrap();
                let vertices: usize = asset.parts.iter().map(|p| p.vertices.len()).sum();
                let mut sent = 0;
                for part in &scene.posed {
                    if !kept.iter().any(|k| Arc::ptr_eq(k, &part.pose)) {
                        sent += part.pose.skeleton.bones.len() * 4;
                        kept.push(part.pose.clone());
                    }
                }
                [
                    scene.new_poses,
                    scene.new_poses * vertices,
                    sent,
                    camera.0.sent - before.1,
                    camera.0.draws.get() - before.0,
                ]
            })
        };
        let counts = counted();
        assert_eq!(counts, counted());
        for (name, [poses, vertices, bytes, instances, draws]) in
            ["first", "moving", "still", "one moved"]
                .into_iter()
                .zip(counts)
        {
            // Not `println`, which a passing test hides: the CI log keeps the counts.
            writeln!(
                std::io::stdout(),
                "{name}: {poses} poses, {vertices} vertices posed, {bytes} bytes of poses sent, \
                 {instances} instances sent, {draws} draw calls"
            )
            .unwrap();
        }
        assert_eq!((counts[0][0], counts[1][0]), (MODELS, MODELS));
        // Poses, vertices, bytes and instances.
        assert_eq!(counts[2][..4], [0; 4]);
        assert_eq!(counts[3][..4], [0, 0, 0, 1]);

        let w = heavy();
        let mut camera = Camera2Image::new().unwrap();
        let before = camera.draws();
        camera.time(&w, FRAME.0, FRAME.1).unwrap();
        let work = camera.work(&w, FRAME, before);
        assert!(work["draws"].as_u64() > Some(0) && work["objects"].as_u64() > Some(0));
        assert!(
            work["pixel_reads"].is_object() && !work["gpu_bytes"].is_string(),
            "{work}"
        );

        let mut w = heavy();
        let mut camera = Camera2Image::new().unwrap();
        let mut poses = Default::default();
        let mut times = [std::time::Duration::ZERO; 2];
        for frame in 0..=20 {
            step(&mut w);
            let start = std::time::Instant::now();
            std::hint::black_box(Scene::new(&w, FRAME, &mut poses));
            let scene = start.elapsed();
            let whole = camera.time(&w, FRAME.0, FRAME.1).unwrap();
            // The first one also loads.
            if frame > 0 {
                times = [times[0] + scene, times[1] + whole];
            }
        }
        let [scene, whole] = times.map(|t| t.as_secs_f64() * 1000.0 / 20.0);
        println!("scene {scene:.2} ms, whole frame {whole:.2} ms");
    }

    /// What choosing objects and lamps costs, beside the scene and the frame that
    /// it is a part of.
    #[test]
    #[ignore = "a measure, not a check: run with --release --nocapture"]
    fn choosing_time() {
        const FRAME: (u32, u32) = (640, 360);
        let time = |mut what: Box<dyn FnMut() + '_>| {
            what();
            let start = std::time::Instant::now();
            for _ in 0..10 {
                what();
            }
            start.elapsed().as_secs_f64() * 100.0
        };
        for (objects, lit) in [
            (1000, 100),
            (4000, 100),
            (16_000, 100),
            (1000, 400),
            (1000, 1600),
        ] {
            let mut w = world(|w| {
                w.camera.eye = [0.0, 15.0, 30.0];
                let side = f64::from(objects).sqrt() as i32;
                for i in 0..objects {
                    let at = [
                        (i % side - side / 2) as f32,
                        -0.5,
                        (i / side - side / 2) as f32,
                    ];
                    w.spawn((Pos(at), Shape::Box([0.4; 3])));
                }
                let side = f64::from(lit).sqrt() as i32;
                for i in 0..lit {
                    let at = [
                        (i % side - side / 2) as f32,
                        1.0,
                        (i / side - side / 2) as f32,
                    ];
                    let lamp = Light {
                        color: [1.0; 3],
                        range: 3.0,
                        shadow: false,
                    };
                    w.spawn((Pos(at), lamp));
                }
            });
            let places: Vec<glam::Vec3> = w
                .each::<Shape>()
                .iter()
                .map(|(id, _)| w.get::<Pos>(*id).unwrap().0.into())
                .collect();
            let seen = crate::describe::View::new(&w, FRAME);
            let maps = shadow::cascades(&w, FRAME);
            let culling = time(Box::new(|| {
                for &at in &places {
                    std::hint::black_box((
                        seen.sees(at, 0.35),
                        maps.each_ref().map(|map| map.catches(at, 0.35)),
                    ));
                }
            }));
            let seen = view(w.camera, 16.0 / 9.0);
            let lamps = lamps(&w);
            let reaching = time(Box::new(|| {
                let lamps = lamps.iter().map(|&(_, at, l, _)| (at.into(), l.range));
                std::hint::black_box(tiles::layered(seen, glam::Vec3::ZERO, lamps));
            }));
            let mut poses = scene::Poses::default();
            let [scene, cores] = [false, true].map(|on| {
                w.multithread = on;
                time(Box::new(|| {
                    let scene = Scene::new(&w, FRAME, &mut poses);
                    poses.reuse(scene);
                }))
            });
            w.multithread = false;
            let mut camera = Camera2Image::new().unwrap();
            let frame = time(Box::new(|| {
                camera.time(&w, FRAME.0, FRAME.1).unwrap();
            }));
            println!(
                "{objects} objects, {lit} lamps: culling {culling:.3} ms, lamps {reaching:.3} ms, \
                 scene {scene:.3} ms, on every core {cores:.3} ms, frame {frame:.3} ms"
            );
        }
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_new_world_draws_black() {
        let mut world = World::default();
        world.spawn((Pos::default(), Shape::Box([1.0; 3])));
        assert_eq!(look(&world, [[50, 50]]), [[0; 3]]);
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
    fn a_straight_camera_draws_near_and_far_the_same_size_and_text_over_them() {
        let world = world(|w| {
            w.camera = crate::Camera::orthographic(4.0);
            (w.camera.eye, w.camera.target) = (FRONT, [0.0; 3]);
            w.sky.background = [0.0; 3];
            for at in [[-1.0, 0.0, 2.0], [1.0, 0.0, -30.0]] {
                w.spawn((Pos(at), Shape::Box([1.0; 3]), Color([1.0; 3])));
            }
            w.spawn((Text {
                color: [1.0, 0.0, 0.0],
                size: 6,
                ..Text::new("MMMM", [0.5, 0.15])
            },));
        });
        // Both cubes are 25 pixels wide, from 13 to 38 and from 63 to 88.
        let inside = look(&world, [[15, 50], [36, 50], [65, 50], [86, 50]]);
        let beside = look(&world, [[10, 50], [41, 50], [60, 50], [91, 50]]);
        assert!(inside.iter().all(|c| c[0] > 80), "{inside:?}");
        assert_eq!(beside, [[0; 3]; 4]);
        // Some of the letters is their own color, and above it is only the sky.
        let strip: [[usize; 2]; 101] = std::array::from_fn(|x| [x, 15]);
        let strip = look(&world, strip);
        assert!(strip.iter().any(|c| c[0] > 180 && c[1] < 30), "{strip:?}");
        assert_eq!(look(&world, [[50, 1]]), [[0; 3]]);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_realistic_look_keeps_light_past_white_and_shines_metal() {
        let cube = |exposure: f32, sun: f32, metal: f32| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                (w.sky.sun, w.sky.sun_color) = (FRONT, [sun; 3]);
                (w.sky.ambient, w.sky.exposure) = ([0.3; 3], exposure);
                let finish = Material {
                    roughness: Some(0.6),
                    metal: Some(metal),
                    ..Material::default()
                };
                w.spawn((
                    Pos::default(),
                    Shape::Box([2.0; 3]),
                    Color([0.8; 3]),
                    finish,
                ));
            });
            look(&world, [[50, 50]])[0][0]
        };
        // In 8 bits both suns are white; with the tone curve they still differ.
        assert_eq!(cube(0.0, 3.0, 0.0), cube(0.0, 9.0, 0.0));
        assert!(
            cube(1.0, 4.0, 0.0) > cube(1.0, 1.5, 0.0),
            "{} {}",
            cube(1.0, 4.0, 0.0),
            cube(1.0, 1.5, 0.0)
        );
        // Out of the sun a metal shows only what it mirrors, darker than paint.
        assert!(cube(1.0, 0.0, 1.0) != cube(1.0, 0.0, 0.0));
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_normal_map_tilts_the_light_to_the_side_it_says() {
        // The blue half of the map leans left and down.
        let glb = crate::model::sheet_with(WrappingMode::ClampToEdge, false, [1.0; 3], |text| {
            text["materials"][0]["normalTexture"] = serde_json::json!({"index": 0});
        });
        let blue = |sun: [f32; 3]| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                (w.sky.sun, w.sky.sun_color, w.sky.exposure) = (sun, [1.0; 3], 1.0);
                let model = w.load_model(&glb);
                w.spawn((Pos::default(), model));
            });
            look(&world, [[66, 50]])[0][2]
        };
        let [left, right] = [-1.0, 1.0].map(|x| blue([x, 0.0, 1.0]));
        assert!(left > right.saturating_add(40), "{left} {right}");
        let [below, above] = [-1.0, 1.0].map(|y| blue([0.0, y, 1.0]));
        assert!(below > above.saturating_add(40), "{below} {above}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn contact_shade_darkens_the_corner_and_focus_blurs_the_far() {
        let mut world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
            w.sky.ambient = [1.0; 3];
            let wall = Pos([0.0, 0.0, -0.5]);
            w.spawn((wall, Shape::Box([20.0, 20.0, 1.0]), Color([0.8; 3])));
            let near = Pos([0.0, 0.0, 0.1]);
            w.spawn((near, Shape::Box([1.0, 1.0, 0.2]), Color([0.8; 3])));
        });
        let row: [[usize; 2]; 101] = std::array::from_fn(|x| [x, 50]);
        let plain = look(&world, row);
        world.sky.contact = 1.0;
        let shaded = look(&world, row);
        let darkest = |row: &[[u8; 3]]| row.iter().map(|c| c[0]).min();
        assert!(darkest(&shaded) < darkest(&plain), "{shaded:?}");
        // Far from the box the wall stays as it was.
        assert!(near(shaded[3], plain[3], 8), "{shaded:?}");
        (world.sky.contact, world.sky.focus) = (0.0, 1.0);
        world.sky.background = [0.0; 3];
        let tilted = Rotation([0.0, 0.0, 30.0]);
        let ids: Vec<_> = world
            .each::<Shape>()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            world.despawn(id);
        }
        world.spawn((
            Pos::default(),
            Shape::Box([1.0; 3]),
            Color([1.0; 3]),
            tilted,
        ));
        let between = |row: &[[u8; 3]]| row.iter().filter(|c| (20..235).contains(&c[0])).count();
        let blurred = look(&world, row);
        world.sky.focus = 0.0;
        assert!(
            between(&blurred) > between(&look(&world, row)),
            "{blurred:?}"
        );
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_games_own_passes_run_in_order_and_a_broken_one_is_left_out() {
        use crate::ScreenPass;
        let mut world = world(|w| {
            dark(w);
            w.sky.background = [0.0; 3];
        });
        let invert = "fn effect(uv: vec2f) -> vec3f { return 1.0 - color(uv); }";
        world.passes = vec![ScreenPass::new(invert)];
        assert!(near(look(&world, [[50, 50]])[0], [255; 3], 2));
        // The second reads what the first drew, and its own numbers.
        let tint = "fn effect(uv: vec2f) -> vec3f { return color(uv) * value().rgb; }";
        let tint = ScreenPass {
            values: [1.0, 0.0, 0.0, 0.0],
            ..ScreenPass::new(tint)
        };
        world.passes.push(tint.clone());
        assert!(near(look(&world, [[50, 50]])[0], [255, 0, 0], 2));
        // One before the tone runs first, wherever it is in the list.
        world.passes = vec![
            tint,
            ScreenPass {
                before_tone: true,
                ..ScreenPass::new(invert)
            },
        ];
        assert!(near(look(&world, [[50, 50]])[0], [255, 0, 0], 2));
        // Nothing is there, so it is far; the camera is at a known place.
        let far = "fn effect(uv: vec2f) -> vec3f { return vec3f(step(50.0, depth(uv))); }";
        world.passes = vec![ScreenPass::new(far)];
        assert!(near(look(&world, [[50, 50]])[0], [255; 3], 2));
        // The second one compiles, but nothing fills its texture.
        for bad in [
            "fn effect(uv: vec2f) -> vec3f { return nothing; }",
            "@group(0) @binding(9) var t: texture_2d<f32>;
            fn effect(uv: vec2f) -> vec3f { return textureLoad(t, vec2i(), 0).rgb; }",
        ] {
            world.passes = vec![ScreenPass::new(bad)];
            assert!(near(look(&world, [[50, 50]])[0], [0; 3], 2));
        }
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_pass_reads_what_it_wrote_the_frame_before() {
        use crate::ScreenPass;
        let mut world = world(|w| {
            dark(w);
            w.sky.background = [0.0; 3];
        });
        let adds = "fn effect(uv: vec2f) -> vec3f { return previous(uv) + vec3f(0.25, 0.0, 0.0); }";
        // Alone, and with one after it that reads it.
        for after in [false, true] {
            world.passes = vec![ScreenPass::new(adds)];
            if after {
                let same = "fn effect(uv: vec2f) -> vec3f { return color(uv); }";
                world.passes.push(ScreenPass::new(same));
            }
            let mut image = Camera2Image::new().unwrap();
            let mut red = |world: &World| {
                let pixels = decode(image.png(world, EDGE, EDGE, &[]).unwrap());
                pixels[(EDGE as usize / 2 * EDGE as usize + EDGE as usize / 2) * 4]
            };
            let [first, second, third] = [red(&world), red(&world), red(&world)];
            assert!(
                first > 30 && second > first + 30 && third > second + 30,
                "{after}: {first} {second} {third}"
            );
        }
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_pass_reads_the_normal_and_what_moved_on_screen() {
        use crate::ScreenPass;
        let mut world = world(|w| {
            w.sky.background = [0.0; 3];
            w.spawn((Pos::default(), Shape::Box([2.0; 3])));
        });
        world.camera = crate::Camera::perspective(60.0);
        world.camera.eye = [0.0, 0.0, 4.0];
        world.camera.target = [0.0; 3];
        let mut image = Camera2Image::new().unwrap();
        let mut middle = |world: &World| {
            let pixels = decode(image.png(world, EDGE, EDGE, &[]).unwrap());
            let at = (EDGE as usize / 2 * EDGE as usize + EDGE as usize / 2) * 4;
            [pixels[at], pixels[at + 1], pixels[at + 2]]
        };
        // The face in sight looks at the camera, along z.
        let normal = "fn effect(uv: vec2f) -> vec3f { return normal(uv) * 0.5 + 0.5; }";
        world.passes = vec![ScreenPass::new(normal)];
        assert!(near(middle(&world), [128, 128, 255], 3));
        // Red for what moved to the right, green for what moved to the left.
        let moved = "fn effect(uv: vec2f) -> vec3f {
            let way = motion(uv).x * 100.0;
            return vec3f(way, -way, 0.0);
        }";
        world.passes = vec![ScreenPass::new(moved)];
        assert_eq!(middle(&world), [0; 3]);
        let id = world.find::<(Shape, Pos)>()[0].0;
        world.set(id, Pos([0.3, 0.0, 0.0]));
        let [right, left, _] = middle(&world);
        assert!(right > 200 && left == 0, "{right} {left}");
        // Still again, and then the camera alone goes right: the box goes left.
        assert_eq!(middle(&world), [0; 3]);
        world.camera.eye[0] += 0.3;
        world.camera.target[0] += 0.3;
        let [right, left, _] = middle(&world);
        assert!(left > 200 && right == 0, "{right} {left}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn taa_builds_a_sharper_image_from_a_smaller_scene() {
        // Thin bars, which a scene of half the size cannot hold in one frame.
        let picture = |scale: f32, taa: bool| {
            let mut world = world(|w| {
                w.render_scale = scale;
                w.sky.taa = taa;
                w.sky.background = [0.0; 3];
                for i in 0..12 {
                    let x = i as f32 * 0.37 - 2.0;
                    w.spawn((Pos([x, 0.0, 0.0]), Shape::Box([0.07, 3.0, 0.1])));
                }
            });
            world.camera = crate::Camera::perspective(60.0);
            world.camera.eye = [0.0, 0.0, 4.0];
            world.camera.target = [0.0; 3];
            let png = Camera2Image::new()
                .unwrap()
                .png(&world, EDGE, EDGE, &[])
                .unwrap();
            decode(png)
        };
        // Against the whole scene with TAA, whose edges are smooth.
        let whole = picture(1.0, true);
        let off = |other: Vec<u8>| {
            let apart = whole
                .iter()
                .zip(other)
                .map(|(a, b)| u64::from(a.abs_diff(b)));
            apart.sum::<u64>()
        };
        let (stretched, built) = (off(picture(0.5, false)), off(picture(0.5, true)));
        assert!(built * 6 < stretched * 5, "{built} {stretched}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_panorama_is_behind_and_a_metal_mirrors_it() {
        // Red above the horizon and blue below.
        let mut image = vec![];
        let mut encoder = png::Encoder::new(&mut image, 8, 4);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        let [red, blue] = [[255u8, 0, 0], [0, 0, 255]].map(|c| c.repeat(16));
        writer.write_image_data(&[red, blue].concat()).unwrap();
        writer.finish().unwrap();
        let mut world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
        });
        world.set_panorama(&image);
        let [above, below] = [[50, 10], [50, 90]].map(|at| look(&world, [at])[0]);
        assert!(near(above, [255, 0, 0], 30), "{above:?}");
        assert!(near(below, [0, 0, 255], 30), "{below:?}");
        world.sky.exposure = 1.0;
        let finish = Material {
            metal: Some(1.0),
            roughness: Some(0.0),
            ..Material::default()
        };
        world.spawn((Pos::default(), Shape::Sphere(1.0), Color([1.0; 3]), finish));
        let [top, bottom] = [[50, 38], [50, 62]].map(|at| look(&world, [at])[0]);
        assert!(top[0] > top[2], "{top:?}");
        assert!(bottom[2] > bottom[0], "{bottom:?}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn soft_shadows_have_a_wide_edge() {
        let mut world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
            (w.sky.sun, w.sky.sun_color) = ([1.0, 0.0, 1.0], [1.0; 3]);
            w.shadows = 40.0;
            let wall = Pos([0.0, 0.0, -0.5]);
            w.spawn((wall, Shape::Box([20.0, 20.0, 1.0]), Color([1.0; 3])));
            let near = Pos([0.0, 0.0, 1.0]);
            w.spawn((near, Shape::Box([1.0, 1.0, 0.2]), Color([1.0; 3])));
        });
        let row: [[usize; 2]; 101] = std::array::from_fn(|x| [x, 50]);
        let steps = |row: &[[u8; 3]]| {
            row.windows(2)
                .filter(|w| w[0][0].abs_diff(w[1][0]) > 90)
                .count()
        };
        let hard = look(&world, row);
        world.sky.soft = 4.0;
        let soft = look(&world, row);
        assert!(steps(&soft) < steps(&hard), "{hard:?} {soft:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_normal_map_shows_without_the_realistic_look() {
        let one_color = |rgb: [u8; 3]| {
            let mut image = vec![];
            let mut encoder = png::Encoder::new(&mut image, 4, 4);
            encoder.set_color(png::ColorType::Rgb);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgb.repeat(16)).unwrap();
            writer.finish().unwrap();
            image
        };
        let mut world = world(|w| {
            w.camera.eye = FRONT;
            w.sky.ambient = [0.0; 3];
            // From the right of the wall and from its front.
            (w.sky.sun, w.sky.sun_color) = ([1.0, 0.0, 1.0], [0.8; 3]);
        });
        assert_eq!(world.sky.exposure, 0.0);
        let image = world.load_image(&one_color([255; 3]));
        let [level, right, left] = [[128, 128, 255], [218, 128, 218], [37, 128, 218]]
            .map(|slope| world.load_image(&one_color(slope)));
        let wall = Shape::Box([4.0, 4.0, 1.0]);
        let id = world.spawn((Pos::default(), wall, Color([1.0; 3])));
        let mut lit = |relief| {
            let pattern = Some(Pattern::Image {
                image,
                size: 1.0,
                relief,
            });
            world.set(
                id,
                Material {
                    pattern,
                    ..Material::default()
                },
            );
            look(&world, [[50, 50]])[0][0]
        };
        let [none, level, right, left] = [None, Some(level), Some(right), Some(left)].map(&mut lit);
        assert!(none.abs_diff(level) < 3, "{none} {level}");
        assert!(
            right > none + 20 && left + 20 < none,
            "{left} {none} {right}"
        );
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_picture_is_upright_on_a_box_and_a_missing_one_is_white() {
        // Red over blue, green to the right of red.
        let mut image = vec![];
        let mut encoder = png::Encoder::new(&mut image, 64, 64);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        let row = |a: [u8; 3], b: [u8; 3]| [a.repeat(32), b.repeat(32)].concat().repeat(32);
        let top = row([255, 0, 0], [0, 255, 0]);
        let bottom = row([0, 0, 255], [0, 0, 255]);
        writer.write_image_data(&[top, bottom].concat()).unwrap();
        writer.finish().unwrap();
        let mut world = world(|w| {
            (w.sky.sun_color, w.sky.ambient) = ([0.0; 3], [1.0; 3]);
            w.camera.eye = FRONT;
        });
        let picture = world.load_image(&image);
        let painted = |image| Material {
            pattern: Some(Pattern::Image {
                image,
                size: 4.0,
                relief: None,
            }),
            ..Material::default()
        };
        let wall = Shape::Box([4.0, 4.0, 1.0]);
        let id = world.spawn((Pos::default(), wall, Color([1.0; 3]), painted(picture)));
        let at = [[40, 40], [60, 40], [40, 60]];
        let [left, right, below] = look(&world, at);
        assert!(left[0] > 200 && left[1] < 60, "{left:?}");
        assert!(right[1] > 200 && right[0] < 60, "{right:?}");
        assert!(below[2] > 200 && below[0] < 60, "{below:?}");
        world.set(id, painted(crate::Picture(7)));
        let [plain] = look(&world, [[40, 40]]);
        assert!(near(plain, [255; 3], 4), "{plain:?}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn bloom_spreads_the_bright_and_smoothing_softens_an_edge() {
        let mut world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
            w.sky.ambient = [1.0; 3];
            w.sky.background = [0.0; 3];
            let tilted = Rotation([0.0, 0.0, 30.0]);
            w.spawn((
                Pos::default(),
                Shape::Box([1.0; 3]),
                Color([1.0; 3]),
                tilted,
            ));
        });
        let row: [[usize; 2]; 101] = std::array::from_fn(|x| [x, 50]);
        let plain = look(&world, row);
        world.sky.bloom = 1.0;
        let glowing = look(&world, row);
        let lit = |row: &[[u8; 3]]| row.iter().map(|c| u32::from(c[0])).sum::<u32>();
        assert!(lit(&glowing) > lit(&plain), "{glowing:?}");
        (world.sky.bloom, world.sky.smooth) = (0.0, true);
        let between = |row: &[[u8; 3]]| row.iter().filter(|c| (20..235).contains(&c[0])).count();
        assert!(between(&look(&world, row)) > between(&plain));
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn fog_hides_what_is_far_and_opacity_mixes() {
        let mut world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
            w.sky.ambient = [1.0; 3];
            w.sky.background = [0.0; 3];
            w.spawn((Pos::default(), Shape::Box([1.0; 3]), Color([1.0; 3])));
        });
        world.spawn((
            Pos([0.0, 0.0, 1.0]),
            Shape::Box([1.0, 1.0, 0.1]),
            Color([1.0, 0.0, 0.0]),
            crate::Opacity(0.5),
        ));
        let [mixed] = look(&world, [[50, 50]]);
        assert!(near(mixed, [255, 128, 128], 3), "{mixed:?}");
        world.sky.fog = crate::Fog {
            color: [0.0, 0.0, 1.0],
            start: 0.0,
            end: 0.5,
        };
        let [far] = look(&world, [[50, 50]]);
        assert!(near(far, [0, 0, 255], 3), "{far:?}");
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
    fn a_linear_sky_adds_light_and_not_written_colors() {
        let face = |linear: bool, lit: f32, color: [f32; 3], glow: [f32; 3]| {
            let world = world(|w| {
                dark(w);
                w.sky.linear = linear;
                w.sky.ambient = [lit; 3];
                w.camera.eye = FRONT;
                let finish = Material {
                    glow,
                    ..Material::default()
                };
                w.spawn((Pos::default(), Shape::Box([1.0; 3]), Color(color), finish));
            });
            look(&world, [[50, 50]])[0]
        };
        let (white, none, half) = ([1.0; 3], [0.0; 3], [0.5; 3]);
        // Half the light is brighter than half the value.
        assert!(near(face(false, 0.5, white, none), [128; 3], 1));
        assert!(near(face(true, 0.5, white, none), [188; 3], 1));
        // Under a full light a color is what was written, and so is a glow.
        for linear in [false, true] {
            assert!(near(
                face(linear, 1.0, [0.2, 0.5, 0.8], none),
                [51, 128, 204],
                1
            ));
            assert!(near(face(linear, 0.0, white, half), [128; 3], 1));
        }
        // 0.5 as written is 0.214 of the light, twice.
        assert!(near(face(true, 1.0, half, half), [176; 3], 1));
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn auto_exposure_lifts_the_dark_lowers_the_bright_and_repeats() {
        let wall = |light: f32, auto: f32| {
            world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.sky.ambient = [light; 3];
                (w.sky.exposure, w.sky.auto_exposure) = (1.0, auto);
                w.spawn((Pos::default(), Shape::Box([20.0; 3]), Color([0.8; 3])));
            })
        };
        // The same renderer for all: an image owes nothing to the one before.
        let mut kept = Camera2Image::new().unwrap();
        let mut shot = |light, auto| {
            let png = kept.png(&wall(light, auto), EDGE, EDGE, &[]).unwrap();
            decode(png)[((EDGE / 2 * EDGE + EDGE / 2) * 4) as usize]
        };
        let (night, noon) = (shot(0.05, 0.0), shot(3.0, 0.0));
        let (seen_night, half, seen_noon) = (shot(0.05, 1.0), shot(0.05, 0.5), shot(3.0, 1.0));
        assert!(
            night < half && half < seen_night,
            "{night} {half} {seen_night}"
        );
        assert!(seen_noon < noon, "{noon} {seen_noon}");
        assert!(
            seen_night.abs_diff(seen_noon) < 12,
            "{seen_night} {seen_noon}"
        );
        assert_eq!(shot(0.05, 1.0), seen_night);
        assert_eq!(shot(0.05, 0.0), night);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn taa_smooths_an_edge_and_gives_the_same_image_again() {
        let tilted = |taa: bool| {
            let world = world(|w| {
                w.sky.background = [0.0; 3];
                w.sky.taa = taa;
                let turn = Rotation([0.0, 0.0, 10.0]);
                let glow = Material {
                    glow: [1.0; 3],
                    ..Material::default()
                };
                w.spawn((Pos::default(), turn, Shape::Box([2.0; 3]), glow));
            });
            let mut kept = Camera2Image::new().unwrap();
            let mut shot = || decode(kept.png(&world, EDGE, EDGE, &[]).unwrap());
            [shot(), shot()]
        };
        let grays = |pixels: &[u8]| {
            let mixed = pixels.chunks(4).filter(|p| (20..235).contains(&p[0]));
            mixed.count()
        };
        let [plain, _] = tilted(false);
        let [first, again] = tilted(true);
        assert!(first == again);
        assert!(grays(&first) > grays(&plain) + 40);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn smaa_turns_a_stair_into_a_slope_and_leaves_the_rest() {
        let tilted = |smaa: bool| {
            let world = world(|w| {
                w.sky.background = [0.0; 3];
                w.sky.smaa = smaa;
                let turn = Rotation([0.0, 0.0, 10.0]);
                let glow = Material {
                    glow: [1.0; 3],
                    ..Material::default()
                };
                w.spawn((Pos::default(), turn, Shape::Box([2.0; 3]), glow));
            });
            decode(
                Camera2Image::new()
                    .unwrap()
                    .png(&world, EDGE, EDGE, &[])
                    .unwrap(),
            )
        };
        let grays = |pixels: &[u8]| {
            let mixed = pixels.chunks(4).filter(|p| (20..235).contains(&p[0]));
            mixed.count()
        };
        let (plain, smooth) = (tilted(false), tilted(true));
        assert!(grays(&smooth) > grays(&plain) + 40);
        // Only edges change.
        let changed = plain.chunks(4).zip(smooth.chunks(4));
        let changed = changed.filter(|(a, b)| a != b).count();
        assert!(changed < 600, "{changed}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn glass_bends_what_is_behind_it() {
        use crate::Opacity;
        // A white bar behind a ball of glass, seen from the front.
        let shot = |refraction: f32| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                let glow = Material {
                    glow: [1.0; 3],
                    ..Material::default()
                };
                let bar = Pos([0.3, 0.0, -1.5]);
                w.spawn((bar, Shape::Box([0.15, 4.0, 0.1]), glow));
                let finish = Material {
                    refraction,
                    ..Material::default()
                };
                let ball = Shape::Sphere(0.8);
                w.spawn((Pos::default(), ball, finish, Opacity(0.05)));
            });
            let png = Camera2Image::new().unwrap().png(&world, EDGE, EDGE, &[]);
            decode(png.unwrap())
        };
        // Where the bar is on the middle row.
        let bar = |pixels: &[u8]| {
            let row = (EDGE / 2 * EDGE) as usize;
            (0..EDGE as usize)
                .filter(|x| pixels[(row + x) * 4] > 150)
                .collect::<Vec<_>>()
        };
        let (thin, bent) = (bar(&shot(0.0)), bar(&shot(1.0)));
        assert!(!thin.is_empty() && thin != bent, "{thin:?} {bent:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_decal_paints_only_what_is_inside_its_box() {
        let shot = |height: f32| {
            let world = world(|w| {
                dark(w);
                w.sky.ambient = [1.0; 3];
                w.camera.eye = FRONT;
                w.spawn((Pos::default(), Shape::Box([4.0, 4.0, 0.5]), Color([1.0; 3])));
                // Turned to look at the face that the camera sees.
                let turn = Rotation([90.0, 0.0, 0.0]);
                let mark = crate::Decal::default();
                let at = Pos([0.0, height, 0.25]);
                w.spawn((at, turn, mark, Color([1.0, 0.0, 0.0])));
            });
            look(&world, [[50, 50], [5, 50]])
        };
        let [middle, beside] = shot(0.0);
        assert!(middle[0] > 200 && middle[1] < 60, "{middle:?}");
        assert!(beside[1] > 200, "{beside:?}");
        // Out of its box, nothing.
        assert!(shot(3.0)[0][1] > 200);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn antialias_mixes_the_pixels_of_an_edge() {
        // A tilted white box on black: how many pixels are neither.
        let grays = |antialias: f32, msaa: bool| {
            let world = world(|w| {
                w.sky.background = [0.0; 3];
                w.sky.antialias = antialias;
                w.sky.msaa = msaa;
                let turn = Rotation([0.0, 0.0, 10.0]);
                let glow = Material {
                    glow: [1.0; 3],
                    ..Material::default()
                };
                w.spawn((Pos::default(), turn, Shape::Box([2.0; 3]), glow));
            });
            let png = Camera2Image::new().unwrap().png(&world, EDGE, EDGE, &[]);
            let pixels = decode(png.unwrap());
            pixels
                .chunks(4)
                .filter(|p| (20..235).contains(&p[0]))
                .count()
        };
        let (plain, mixed) = (grays(0.0, false), grays(1.0, false));
        assert!(mixed > plain + 40, "{plain} {mixed}");
        let sampled = grays(0.0, true);
        assert!(sampled > plain + 40, "{plain} {sampled}");
        // With the larger image too.
        assert!(grays(1.0, true) > plain + 40);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn color_correction_shafts_and_motion_blur_change_the_image() {
        // A red box on black, in the middle and beside it.
        let shot = |change: &dyn Fn(&mut World)| {
            let world = world(|w| {
                w.sky.background = [0.0; 3];
                let glow = Material {
                    glow: [0.6, 0.1, 0.1],
                    ..Material::default()
                };
                w.spawn((Pos::default(), Shape::Box([2.0; 3]), glow));
                change(w);
            });
            let png = Camera2Image::new().unwrap().png(&world, EDGE, EDGE, &[]);
            decode(png.unwrap())
        };
        let middle = |pixels: &[u8]| {
            let at = ((EDGE / 2 * EDGE + EDGE / 2) * 4) as usize;
            [pixels[at], pixels[at + 1], pixels[at + 2]]
        };
        let plain = shot(&|_| {});
        let gray = middle(&shot(&|w| w.sky.saturation = -1.0));
        assert!(gray[0].abs_diff(gray[1]) < 3, "{gray:?}");
        let misty = middle(&shot(&|w| {
            w.sky.shafts = 4.0;
            w.sky.sun = [0.0, 1.0, -1.0];
        }));
        assert!(misty[1] > middle(&plain)[1] + 5, "{misty:?}");
        // With MSAA the mist is added to each sample.
        let many = middle(&shot(&|w| {
            w.sky.shafts = 4.0;
            w.sky.sun = [0.0, 1.0, -1.0];
            w.sky.msaa = true;
        }));
        assert!(many[1].abs_diff(misty[1]) < 4, "{many:?} {misty:?}");
        // The camera came from the side: inside its edge the box mixes with what is
        // behind.
        let blurred = shot(&|w| {
            w.sky.motion_blur = 1.0;
            let mut old = w.camera;
            old.eye[0] += 0.5;
            old.target[0] += 0.5;
            w.before = Some(old);
        });
        let reds = |pixels: &[u8]| {
            let soft = pixels.chunks(4).filter(|p| (30..240).contains(&p[0]));
            soft.count()
        };
        assert!(reds(&blurred) > reds(&plain) + 30);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_red_wall_reddens_the_floor_beside_it() {
        let floor = |bounce: f32| {
            let world = world(|w| {
                w.camera.eye = [0.0, 2.0, -6.0];
                w.sky.sun = [0.0, 1.0, -1.0];
                w.sky.bounce = bounce;
                let floor = Shape::Box([20.0, 1.0, 20.0]);
                w.spawn((Pos([0.0, -0.5, 0.0]), floor, Color([0.8; 3])));
                let wall = Shape::Box([4.0, 4.0, 0.5]);
                w.spawn((Pos([0.0, 2.0, 2.0]), wall, Color([1.0, 0.0, 0.0])));
            });
            // Just before the foot of the wall.
            look(&world, [[50, 44]])[0]
        };
        let red = |c: [u8; 3]| i32::from(c[0]) - i32::from(c[1]);
        let (without, with) = (floor(0.0), floor(1.0));
        assert!(red(with) > red(without) + 10, "{without:?} {with:?}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn probes_made_a_few_at_a_time_end_as_those_made_at_once() {
        let room = |sky: f32, per_frame: u32| {
            world(|w| {
                (w.sky.exposure, w.sky.probes_per_frame) = (1.0, per_frame as f32);
                w.sky.ambient = [sky; 3];
                let (size, spacing) = ([4.0, 2.0, 4.0], 2.0);
                w.spawn((Pos([0.0, 1.0, 0.0]), crate::Probes { size, spacing }));
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([6.0, 1.0, 6.0])));
                w.spawn((Pos([0.0, 2.5, 0.0]), Shape::Box([3.0, 0.2, 3.0])));
            })
        };
        let drawn =
            |camera: &mut Camera2Image, w: &World| decode(camera.png(w, EDGE, EDGE, &[]).unwrap());
        let mut window = Camera2Image::new().unwrap();
        window.0.live = true;
        let before = drawn(&mut window, &room(0.1, 4));
        let after = room(0.9, 4);
        let whole = drawn(&mut Camera2Image::new().unwrap(), &room(0.9, 0));
        let mut passed = 0;
        while drawn(&mut window, &after) != whole {
            passed += 1;
            assert!(passed < 100, "the probes never ended");
        }
        // Not all in the frame that saw the change.
        assert!(passed > 5, "{passed}");
        assert_ne!(before, whole);
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_smooth_floor_in_a_box_mirrors_the_wall_and_not_the_sky() {
        let floor = |local: bool| {
            let world = world(|w| {
                (w.sky.exposure, w.sky.local_reflections) = (1.0, local);
                (w.sky.ambient, w.sky.ground) = ([0.1, 0.1, 0.9], [0.1, 0.1, 0.9]);
                w.camera.eye = [0.0, 2.0, 2.0];
                w.camera.target = [0.0, 0.0, -0.5];
                let size = [6.0, 3.0, 6.0];
                w.spawn((Pos([0.0, 1.5, 0.0]), crate::Probes { size, spacing: 2.0 }));
                let smooth = crate::Material {
                    roughness: Some(0.0),
                    metal: Some(1.0),
                    ..Default::default()
                };
                w.spawn((
                    Pos([0.0, -0.5, 0.0]),
                    Shape::Box([8.0, 1.0, 8.0]),
                    Color([0.8; 3]),
                    smooth,
                ));
                w.spawn((
                    Pos([0.0, 2.0, -3.0]),
                    Shape::Box([8.0, 4.0, 0.2]),
                    Color([0.9, 0.05, 0.05]),
                ));
            });
            // Where the floor mirrors the wall.
            look(&world, [[50, 55]])[0]
        };
        let (sky, room) = (floor(false), floor(true));
        assert!(sky[2] > sky[0], "{sky:?}");
        assert!(room[0] > room[2], "{room:?}");
    }

    #[test]
    #[cfg(feature = "effects")]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn the_horizon_shade_darkens_the_corner_and_not_the_open_floor() {
        let looked = |contact: f32| {
            let world = world(|w| {
                (w.sky.contact, w.sky.horizon_contact) = (contact, true);
                w.camera.eye = [0.0, 3.0, 4.0];
                w.camera.target = [0.0, 0.5, 0.0];
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([8.0, 1.0, 8.0])));
                w.spawn((Pos([0.0, 1.0, -1.0]), Shape::Box([8.0, 2.0, 0.2])));
            });
            look(&world, [[50, 52], [50, 90]]).map(|c| i32::from(c[1]))
        };
        let ([corner, open], [shaded, left]) = (looked(0.0), looked(1.0));
        assert!(corner - shaded > 8, "{corner} {shaded}");
        assert!((open - left).abs() <= 2, "{open} {left}");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn probes_shade_under_a_roof_carry_color_and_repeat() {
        use crate::Probes;
        let scene = |probes: bool, roof: bool| {
            world(|w| {
                w.camera.eye = [0.0, 1.5, -7.0];
                w.sky.exposure = 1.0;
                w.sky.sun = [0.0, 1.0, -1.0];
                let floor = Shape::Box([20.0, 1.0, 20.0]);
                w.spawn((Pos([0.0, -0.5, 0.0]), floor, Color([0.8; 3])));
                let wall = Shape::Box([6.0, 3.0, 0.5]);
                w.spawn((Pos([0.0, 1.5, 2.0]), wall, Color([1.0, 0.0, 0.0])));
                if roof {
                    let roof = Shape::Box([8.0, 0.5, 8.0]);
                    w.spawn((Pos([0.0, 3.25, 0.0]), roof, Color([0.8; 3])));
                }
                if probes {
                    let size = [6.0, 2.5, 4.0];
                    w.spawn((Pos([0.0, 1.5, -0.5]), Probes { size, spacing: 1.5 }));
                }
            })
        };
        // The floor just before the wall, in the shade of the roof when there is one.
        let floor = |probes, roof| look(&scene(probes, roof), [[50, 49]])[0];
        let [open, open_probed] = [false, true].map(|p| floor(p, false));
        let [roofed, roofed_probed] = [false, true].map(|p| floor(p, true));
        let red = |c: [u8; 3]| i32::from(c[0]) - i32::from(c[1]);
        assert!(red(open_probed) > red(open) + 5, "{open:?} {open_probed:?}");
        assert!(
            roofed_probed[1] + 15 < roofed[1],
            "{roofed:?} {roofed_probed:?}"
        );
        assert!(
            open_probed[1] > roofed_probed[1],
            "{open_probed:?} {roofed_probed:?}"
        );

        // Kept between images, as a game keeps it: the same scene, the same image,
        // also after it changed and came back.
        let mut kept = None;
        let camera = Camera2Image::of(&mut kept).unwrap();
        let mut image = |w: &World| camera.png(w, EDGE, EDGE, &[]).unwrap();
        let first = image(&scene(true, true));
        assert_ne!(first, image(&scene(true, false)));
        assert!(first == image(&scene(true, true)), "history shows");
    }

    #[cfg(feature = "effects")]
    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_polished_floor_mirrors_what_stands_on_it() {
        let floor = |reflections: f32, roughness: f32| {
            let world = world(|w| {
                w.camera.eye = [0.0, 2.0, -6.0];
                w.sky.reflections = reflections;
                let finish = Material {
                    roughness: Some(roughness),
                    metal: Some(1.0),
                    ..Material::default()
                };
                let floor = Shape::Box([20.0, 1.0, 20.0]);
                w.spawn((Pos([0.0, -0.5, 0.0]), floor, Color([0.9; 3]), finish));
                let wall = Shape::Box([4.0, 4.0, 0.5]);
                w.spawn((Pos([0.0, 2.0, 2.0]), wall, Color([1.0, 0.0, 0.0])));
            });
            // Below the foot of the wall.
            look(&world, [[50, 68]])[0]
        };
        let red = |c: [u8; 3]| i32::from(c[0]) - i32::from(c[1]);
        let plain = red(floor(0.0, 0.0));
        assert!(red(floor(1.0, 0.0)) > plain + 40, "{:?}", floor(1.0, 0.0));
        assert!((red(floor(1.0, 1.0)) - red(floor(0.0, 1.0))).abs() <= 2);
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_cooked_model_looks_as_the_one_it_came_from() {
        let edge = gltf::texture::WrappingMode::ClampToEdge;
        let glb = crate::model::sheet(edge, true, [1.0; 3], None);
        let cooked = crate::model::cook_model(&glb).unwrap();
        assert!(
            crate::model::cook_model(&cooked).unwrap() == cooked,
            "cooked twice"
        );
        let seen = |file: &[u8]| {
            let world = world(|w| {
                w.camera.eye = FRONT;
                w.sky.ambient = [1.0; 3];
                let model = w.load_model(file);
                w.spawn((Pos::default(), model));
            });
            look(&world, [[35, 50], [50, 50], [65, 50], [5, 5]])
        };
        let (plain, ready) = (seen(&glb), seen(&cooked));
        // Its two texels are stretched to a whole block, so the first point, near
        // where they meet, mixes them less.
        for (i, (a, b)) in plain.iter().zip(&ready).enumerate() {
            let by = if i == 0 { 40 } else { 8 };
            assert!(near(*a, *b, by), "{plain:?} {ready:?}");
        }
        assert!(!near(ready[0], ready[2], 40), "{ready:?}");
    }

    #[test]
    fn a_model_is_cooked_to_another_file_only() {
        let folder = std::env::temp_dir().join(format!("cle-cook-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [from, to] = ["a.glb", "b.glb"].map(|name| folder.join(name));
        let edge = gltf::texture::WrappingMode::ClampToEdge;
        std::fs::write(&from, crate::model::sheet(edge, true, [1.0; 3], None)).unwrap();
        let kept = crate::model::cook_file(&from, &from).unwrap_err();
        assert!(kept.contains("another file"), "{kept}");
        crate::model::cook_file(&from, &to).unwrap();
        let cooked = crate::model::load(&std::fs::read(&to).unwrap()).unwrap();
        let added = cooked.source.as_ref().unwrap().cooked.as_ref().unwrap();
        assert!(crate::cooked::split(added).unwrap().1.is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn texels_are_let_go_and_decoded_again_for_another_gpu() {
        let edge = gltf::texture::WrappingMode::ClampToEdge;
        let glb = crate::model::sheet(edge, true, [1.0; 3], None);
        let world = world(|w| {
            w.camera.eye = FRONT;
            w.sky.ambient = [1.0; 3];
            let model = w.load_model(&glb);
            w.spawn((Pos::default(), model));
        });
        let asset = world.parts.models[0].as_ref().unwrap();
        let held = asset.bytes();
        let first = look(&world, [[35, 50], [65, 50]]);
        // Two texels of 4 bytes.
        assert_eq!(asset.bytes(), held - 8);
        assert_eq!(look(&world, [[35, 50], [65, 50]]), first);
        assert_eq!(asset.bytes(), held - 8, "decoded and not kept");
    }

    /// A PNG with a red pixel and a blue one beside it.
    fn red_then_blue() -> Vec<u8> {
        let mut image = vec![];
        let mut encoder = png::Encoder::new(&mut image, 2, 1);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[255, 0, 0, 0, 0, 255]).unwrap();
        writer.finish().unwrap();
        image
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_moving_picture_moves_on_a_surface_a_mark_a_beam_and_a_light() {
        type Put = fn(&mut World, crate::Picture);
        let screen: Put = |w, image| {
            // It shines through the picture, with no light at all.
            let finish = Material {
                glow: [1.0; 3],
                pattern: Some(Pattern::Image {
                    image,
                    size: 1.0,
                    relief: None,
                }),
                ..Material::default()
            };
            w.spawn((Pos::default(), Shape::Box([2.0; 3]), finish));
        };
        let mark: Put = |w, image| {
            w.sky.ambient = [1.0; 3];
            w.spawn((Pos::default(), Shape::Box([9.0, 9.0, 0.2]), Color([1.0; 3])));
            let mark = crate::Decal {
                image: Some(image),
                size: [2.0; 3],
            };
            w.spawn((Pos::default(), Rotation([90.0, 0.0, 0.0]), mark));
        };
        let beam: Put = |w, image| {
            let beam = crate::Beam {
                to: [2.0, 0.0, 0.0],
                width: 1.0,
                glow: 1.0,
                image: Some(image),
                ..Default::default()
            };
            w.spawn((Pos([-2.0, 0.0, 0.0]), Color([1.0; 3]), beam));
        };
        let light: Put = |w, image| {
            w.spawn((Pos::default(), Shape::Box([9.0, 9.0, 0.2]), Color([1.0; 3])));
            let lamp = Light {
                color: [3.0; 3],
                range: 9.0,
                shadow: false,
            };
            let spot = crate::Spot {
                way: [0.0, 0.0, -1.0],
                image: Some(image),
                ..Default::default()
            };
            w.spawn((Pos([0.0, 0.0, 2.1]), lamp, spot));
        };
        for (what, put) in [
            ("surface", screen),
            ("mark", mark),
            ("beam", beam),
            ("light", light),
        ] {
            let mut world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                let image = w.load_sheet(&red_then_blue(), [2, 1], 1.0);
                put(w, image);
            });
            for (tick, [r, b]) in [(30, [255, 0]), (90, [0, 255]), (150, [255, 0])] {
                world.tick = tick;
                let [seen] = look(&world, [[50, 50]]);
                assert!(near(seen, [r, 0, b], 4), "{what} at {tick}: {seen:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_spot_throws_its_picture_upright() {
        // Red at the left, blue at the right, in one picture.
        let world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
            w.spawn((Pos::default(), Shape::Box([9.0, 9.0, 0.2]), Color([1.0; 3])));
            let lamp = Light {
                color: [3.0; 3],
                range: 9.0,
                shadow: false,
            };
            let image = Some(w.load_image(&red_then_blue()));
            let spot = crate::Spot {
                way: [0.0, 0.0, -1.0],
                image,
                ..Default::default()
            };
            w.spawn((Pos([0.0, 0.0, 2.1]), lamp, spot));
        });
        let [left, right] = look(&world, [[42, 50], [58, 50]]);
        assert!(left[0] > 150 && left[2] < 60, "{left:?}");
        assert!(right[2] > 150 && right[0] < 60, "{right:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_particle_shows_the_drawings_of_its_picture_and_covers_or_adds() {
        let image = red_then_blue();
        let at = |tick: u64, add: bool| {
            let mut world = world(|w| {
                w.camera.eye = FRONT;
                w.sky.background = [0.0, 1.0, 0.0];
                let image = Some(w.load_sheet(&image, [2, 1], 2.0));
                let one = crate::Particles {
                    rate: 1.0,
                    life: 1.0,
                    size: 2.0,
                    end: 1.0,
                    color: [1.0; 3],
                    image,
                    add,
                    ..Default::default()
                };
                w.spawn((Pos::default(), one));
            });
            world.tick = tick;
            look(&world, [[50, 50], [90, 50]])
        };
        // A quarter of its life, with a green background around it.
        let [middle, beside] = at(75, false);
        assert!(near(middle, [255, 0, 0], 3), "{middle:?}");
        assert_eq!(beside, [0, 255, 0]);
        assert!(near(at(75, true)[0], [255, 255, 0], 3));
        // At three quarters it is the second one, and a quarter gone.
        let [middle, _] = at(105, false);
        assert!(near(middle, [0, 64, 191], 4), "{middle:?}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_spot_lights_only_inside_its_cone_and_turns_with_its_object() {
        let wall = |turn: [f32; 3], edge: f32| {
            let world = world(|w| {
                dark(w);
                w.camera.eye = FRONT;
                w.spawn((Pos::default(), Shape::Box([9.0, 9.0, 0.2]), Color([1.0; 3])));
                let color = [2.0; 3];
                let (range, shadow) = (9.0, false);
                w.spawn((
                    Pos([0.0, 0.0, 2.1]),
                    Light {
                        color,
                        range,
                        shadow,
                    },
                    crate::Spot {
                        way: [0.0, 0.0, -1.0],
                        cone: 40.0,
                        edge,
                        image: None,
                    },
                    Rotation(turn),
                ));
            });
            // The rim is 0.73 m from the middle, 16 pixels.
            look(&world, [[50, 50], [60, 50], [74, 50], [26, 50]]).map(|c| c[0])
        };
        let [middle, inside, right, left] = wall([0.0; 3], 0.0);
        assert!(middle > 100 && inside > 100, "{middle} {inside}");
        assert_eq!([right, left], [0; 2]);
        // It fades toward the rim, and the middle keeps all of it.
        let soft = wall([0.0; 3], 0.9);
        assert!(soft[0].abs_diff(middle) < 3 && soft[1] < inside, "{soft:?}");
        // To the left by 30 degrees: 1.15 m, 25 pixels.
        let [_, _, right, left] = wall([0.0, 30.0, 0.0], 0.0);
        assert!(left > 50 && right == 0, "{left} {right}");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_file_glows_where_its_picture_says_and_mixes_by_its_alpha() {
        let sheet = |edit: fn(&mut serde_json::Value)| {
            crate::model::sheet_with(WrappingMode::ClampToEdge, false, [1.0; 3], edit)
        };
        let seen = |glb: &[u8], light: [f32; 3]| {
            let world = world(|w| {
                dark(w);
                w.sky.ambient = light;
                w.sky.background = [0.0, 1.0, 0.0];
                w.camera.eye = FRONT;
                let model = w.load_model(glb);
                w.spawn((Pos::default(), model));
            });
            // Its red part, then the blue one, whose alpha is a quarter.
            look(&world, [[33, 50], [66, 50]])
        };
        // Only the red of the picture passes a red glow, with no light at all.
        let glows = sheet(|t| {
            t["materials"][0]["emissiveFactor"] = serde_json::json!([1, 0, 0]);
            t["materials"][0]["emissiveTexture"] = serde_json::json!({"index": 0});
        });
        let [red, blue] = seen(&glows, [0.0; 3]);
        assert!(
            near(red, [255, 0, 0], 3) && near(blue, [0; 3], 3),
            "{red:?} {blue:?}"
        );
        let mixes = sheet(|t| t["materials"][0]["alphaMode"] = "BLEND".into());
        let [red, blue] = seen(&mixes, [1.0; 3]);
        assert!(near(red, [255, 0, 0], 3), "{red:?}");
        assert!(near(blue, [0, 191, 64], 4), "{blue:?}");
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
                    w.spawn((
                        Pos(at),
                        Light {
                            color,
                            range,
                            shadow: false,
                        },
                    ));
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
                    Material {
                        roughness: Some(roughness),
                        ..plain
                    },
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
    fn a_file_swapped_on_disk_is_drawn_with_its_new_texture() {
        let name = format!("cle-swap-{}.glb", std::process::id());
        let path = std::env::temp_dir().join(name).display().to_string();
        let sheet = |mode| crate::model::sheet(mode, false, [1.0; 3], None);
        std::fs::write(&path, sheet(WrappingMode::Repeat)).unwrap();
        let mut world = world(|w| {
            dark(w);
            w.camera.eye = FRONT;
            w.sky.ambient = [1.0; 3];
            let model = w.model_file(&path);
            w.finish_loading();
            w.spawn((Pos::default(), model));
        });
        // One renderer for both frames, as a window has.
        let mut image = Camera2Image::new().unwrap();
        let mut seen = |world: &World| {
            let pixels = decode(image.png(world, EDGE, EDGE, &[]).unwrap());
            let i = (50 * EDGE as usize + 55) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        assert!(near(seen(&world), [255, 0, 0], 15));
        std::fs::write(&path, sheet(WrappingMode::ClampToEdge)).unwrap();
        assert_eq!(world.reload_files().0, std::slice::from_ref(&path));
        assert!(near(seen(&world), [0, 0, 255], 15));
        std::fs::remove_file(path).unwrap();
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
}
