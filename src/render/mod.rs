use crate::runtime::{Camera, Material, Object, State, Transform, face_normal};
use crate::scene::{Result, error};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use wgpu::*;
use winit::window::{Fullscreen, Window};
mod gpu_timing;
mod materials;
mod overlay;
mod resolution;
pub(crate) use resolution::Resolution;

// CPU wall-clock intervals. GPU execution is asynchronous.
struct StageTiming {
    frame: u32,
    passes: u32,
    run: u64,
    dropped: u64,
    timestamp_supported: bool,
    timestamp_enabled: bool,
    capture_mode: Option<&'static str>,
    surface_copy_src: bool,
    last: Option<Instant>,
    stages: Vec<(&'static str, u128)>,
}
impl StageTiming {
    fn new(enabled: bool, frame: u32) -> Self {
        Self {
            frame,
            passes: 0,
            run: 0,
            dropped: 0,
            timestamp_supported: false,
            timestamp_enabled: false,
            capture_mode: None,
            surface_copy_src: false,
            last: enabled.then(Instant::now),
            stages: Vec::new(),
        }
    }
    fn mark(&mut self, stage: &'static str) {
        if let Some(last) = self.last {
            let now = Instant::now();
            self.stages
                .push((stage, now.duration_since(last).as_nanos()));
            self.last = Some(now);
        }
    }
}

// A bounded, best-effort sink keeps slow stderr consumers off the render thread.
struct StageProfile {
    sink: mpsc::SyncSender<StageTiming>,
    run: u64,
    dropped: u64,
    timestamp_supported: bool,
    timestamp_enabled: bool,
}

fn stage_sink(timestamp_supported: bool, timestamp_enabled: bool) -> Option<StageProfile> {
    static SINK: OnceLock<Option<mpsc::SyncSender<StageTiming>>> = OnceLock::new();
    static RUN: AtomicU64 = AtomicU64::new(1);
    std::env::var_os("CRYLESS_STAGE_PROFILE")?;
    let sink = SINK
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<StageTiming>(256);
            std::thread::Builder::new().name("cpu-stage-output".into()).spawn(move || {
            for sample in rx {
                let record = json!({"kind":"cpu_stages","run":sample.run,"frame":sample.frame,
                    "passes":sample.passes,"dropped_before":sample.dropped,
                    "timestamp_supported":sample.timestamp_supported,
                    "timestamp_enabled":sample.timestamp_enabled,
                    "capture_mode":sample.capture_mode,"surface_copy_src":sample.surface_copy_src,
                    "stages_ns":sample.stages,"gpu_timestamps":null});
                if writeln!(io::stderr().lock(), "{record}").is_err() { break; }
            }
        }).ok()?;
            Some(tx)
        })
        .as_ref()?
        .clone();
    Some(StageProfile {
        sink,
        run: RUN.fetch_add(1, Ordering::Relaxed),
        dropped: 0,
        timestamp_supported,
        timestamp_enabled,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CaptureMode {
    Second,
    Direct,
    SurfaceSecond,
}

fn capture_mode(request: Option<&str>, supported: bool) -> CaptureMode {
    match (request, supported) {
        (Some("direct"), true) => CaptureMode::Direct,
        (Some("surface-second"), true) => CaptureMode::SurfaceSecond,
        _ => CaptureMode::Second,
    }
}

struct FrameLayout {
    extent: Extent3d,
    rgba_row: u32,
    padded_row: u32,
    readback_bytes: u64,
    rgb_bytes: usize,
    aspect: f32,
}

impl FrameLayout {
    fn new(size: Resolution) -> Option<Self> {
        let rgba_row = size.width.checked_mul(4)?;
        let alignment = COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = rgba_row.checked_add(alignment - 1)? / alignment * alignment;
        Some(Self {
            extent: Extent3d {
                width: size.width,
                height: size.height,
                depth_or_array_layers: 1,
            },
            rgba_row,
            padded_row,
            readback_bytes: u64::from(padded_row).checked_mul(u64::from(size.height))?,
            rgb_bytes: usize::try_from(size.width.checked_mul(size.height)?.checked_mul(3)?)
                .ok()?,
            aspect: size.aspect(),
        })
    }

    fn ppm(&self, readback: &[u8], bgra: bool) -> Vec<u8> {
        let Extent3d { width, height, .. } = self.extent;
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.reserve_exact(self.rgb_bytes);
        for row in readback.chunks_exact(self.padded_row as usize) {
            for &[r, g, b, _] in row[..self.rgba_row as usize].as_chunks::<4>().0 {
                ppm.extend(if bgra { [b, g, r] } else { [r, g, b] });
            }
        }
        ppm
    }
}

#[derive(PartialEq, Eq)]
enum FullscreenStartup {
    Ready,
    MapWindow,
    AwaitConfigure,
}

pub(super) struct Renderer {
    pub window: Arc<Window>,
    surface: Surface<'static>,
    surface_config: SurfaceConfiguration,
    requested: Resolution,
    layout: FrameLayout,
    reconfigured: bool,
    pending_layout: Option<FrameLayout>,
    suspended: bool,
    occluded: bool,
    minimized: bool,
    resume_configure: bool,
    last_drawn: (u32, u32),
    fullscreen_drawn: bool,
    fullscreen_startup: FullscreenStartup,
    device: Device,
    queue: Queue,
    scene: ScenePass,
    uniforms: Uniforms,
    uniform_writes: u64,
    uniform_bytes: u64,
    depth: TextureView,
    format: TextureFormat,
    display: &'static str,
    adapter: AdapterInfo,
    errors: mpsc::Receiver<String>,
    profile: Option<StageProfile>,
    gpu_timing: Option<gpu_timing::GpuTiming>,
    capture_mode: CaptureMode,
}

fn texture(
    device: &Device,
    size: Extent3d,
    format: TextureFormat,
    usage: TextureUsages,
) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}

// A tile with a dark gasket, four rivets and a pair of ivory slashes.
fn panel() -> Vec<u8> {
    let mut pixels = Vec::with_capacity(128 * 128 * 4);
    for y in 0i32..128 {
        for x in 0i32..128 {
            let u = x.min(127 - x);
            let v = y.min(127 - y);
            let edge = u.min(v);
            let slash = x - (y - 64) / 2;
            let rgb = if (u - 13).pow(2) + (v - 13).pow(2) < 10 {
                [42, 45, 51]
            } else if (38..90).contains(&y)
                && ((41..58).contains(&slash) || (67..84).contains(&slash))
            {
                [255, 243, 203]
            } else if edge < 4 {
                [26, 32, 42]
            } else if edge == 4 || edge == 19 {
                [255, 171, 76]
            } else if edge == 18 {
                [165, 56, 22]
            } else {
                [248, (82 + y / 3) as u8, 26]
            };
            pixels.extend(rgb);
            pixels.push(255);
        }
    }
    pixels
}

// Three camera vectors, one record per object, and one trailing lighting record.
const OBJECTS_OFFSET: u64 = 64;
fn scene_bytes(count: usize, limit: u64) -> Result<u64> {
    (count as u64)
        .checked_mul(48)
        .and_then(|n| n.checked_add(256))
        .filter(|&n| n <= limit && count <= 1 << 24)
        .ok_or_else(|| {
            error(
                "instance_limit",
                "Instance data exceeds the device budget",
                "Reduce instance count",
            )
        })
}
/// Three records after the sun's: ambient, then position and color per light.
/// Scenes that declare neither leave them zero.
fn lights(state: &State) -> Option<[u8; 144]> {
    if state.ambient.is_none() && state.lights.is_empty() {
        return None;
    }
    let mut tail = [0; 144];
    let ambient = state.ambient.unwrap_or([0.18; 3]);
    tail[..16].copy_from_slice(&vector(ambient, state.lights.len() as f32 + 1.));
    for (light, slot) in state.lights.iter().zip(tail[16..].chunks_mut(32)) {
        slot[..16].copy_from_slice(&vector(light.position, light.range));
        slot[16..].copy_from_slice(&vector(light.color, light.intensity));
    }
    Some(tail)
}

fn vector(v: [f32; 3], w: f32) -> [u8; 16] {
    std::array::from_fn(|i| [v[0], v[1], v[2], w][i / 4].to_le_bytes()[i % 4])
}

fn encode_object(state: &State, slot: Option<usize>, obj: &Object, finish: u32) -> [u8; 48] {
    // Only a named material samples the built-in textures; a bare object is flat.
    let surface = f32::from(obj.material.is_some());
    let t = &shown(state, obj);
    let angles = t.rotation_degrees.map(f32::to_radians);
    // Project onto world Y using the shader's XYZ rotation. Buried
    // geometry must not cast a shadow on the upper side of the floor.
    let [x, y, z] = angles;
    let (sx, cx) = x.sin_cos();
    let (sy, cy) = y.sin_cos();
    let (sz, cz) = z.sin_cos();
    let row = [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx];
    let [u, v, w] = std::array::from_fn(|i| row[i] * t.scale[i]);
    let above = if let Some(i) = slot {
        state.meshes[i]
            .triangles
            .iter()
            .flatten()
            .any(|&[a, b, c]| t.position[1] + a * u + b * v + c * w > -1.)
    } else {
        t.position[1] + u.abs() + v.abs() + w.abs() > -1.
    };
    [
        vector(t.position, if above { 1. } else { 0. }),
        vector(angles, surface),
        // The normal float marker preserves index bits even on FTZ devices.
        vector(t.scale, f32::from_bits(0x08000000 | finish)),
    ]
    .as_flattened()
    .try_into()
    .unwrap()
}

/// An object taken out of the game keeps its slot and collapses to nothing.
fn shown(state: &State, obj: &Object) -> Transform {
    let mut transform = obj.transform.clone();
    if state.hidden.contains(&obj.id) {
        transform.scale = [0.; 3];
    }
    transform
}

// Object slots and mesh references belong to Geometry for the lifetime of
// a renderer. Camera, projection and per-slot data can change here.
struct Uniforms {
    material_indices: std::collections::BTreeMap<String, u32>,
    slots: Vec<Option<usize>>,
    camera: Option<Camera>,
    aspect: Option<f32>,
    finishes: std::collections::BTreeMap<String, String>,
    transforms: Vec<Transform>,
}

impl Uniforms {
    fn new(state: &State) -> Self {
        let slots = state
            .meshes
            .iter()
            .enumerate()
            .map(|(i, m)| (m.id.as_str(), i))
            .collect::<std::collections::HashMap<_, _>>();
        Self {
            material_indices: materials::indices(state),
            slots: state
                .objects
                .iter()
                .map(|o| o.mesh.as_deref().map(|id| slots[id]))
                .collect(),
            camera: None,
            aspect: None,
            finishes: state
                .program
                .iter()
                .flat_map(|p| p.actions.values())
                .filter_map(|a| {
                    let (id, _) = a.material.as_ref()?;
                    Some((
                        id.clone(),
                        state.environment.as_ref()?.assignments.get(id)?.clone(),
                    ))
                })
                .collect(),
            transforms: state.objects.iter().map(|o| shown(state, o)).collect(),
        }
    }

    fn write_changes(&mut self, state: &State, aspect: f32, mut write: impl FnMut(u64, &[u8])) {
        let projection = vector(
            [aspect, 0., f32::from(use_indices(state))],
            f32::from(state.environment.as_ref().is_some_and(|e| !e.floor)),
        );
        let eye = vector(state.camera.position, state.camera.fov_y_degrees);
        let target = vector(state.camera.target, state.objects.len() as f32);
        if let Some(camera) = self.camera {
            if camera.position != state.camera.position
                || camera.fov_y_degrees != state.camera.fov_y_degrees
            {
                write(0, &eye);
            }
            if camera.target != state.camera.target {
                write(16, &target);
            }
            if self.aspect != Some(aspect) {
                write(32, &projection);
            }
            let mut moved = false;
            for (i, obj) in state.objects.iter().enumerate() {
                let changed = self.finishes.get_mut(&obj.id).is_some_and(|saved| {
                    let current = &state.environment.as_ref().unwrap().assignments[&obj.id];
                    if saved == current {
                        return false;
                    }
                    saved.clone_from(current);
                    true
                });
                let transform = shown(state, obj);
                if changed || self.transforms[i] != transform {
                    write(
                        OBJECTS_OFFSET + i as u64 * 48,
                        &encode_object(
                            state,
                            self.slots[i],
                            obj,
                            materials::index(&self.material_indices, state, obj),
                        ),
                    );
                    moved = true;
                    self.transforms[i] = transform;
                }
            }
            if moved && state.sun.as_ref().is_some_and(|s| s.shadows) {
                write(
                    OBJECTS_OFFSET + state.objects.len() as u64 * 48 + 32,
                    &shadow::bounds(state),
                );
            }
        } else {
            let mut initial =
                Vec::with_capacity(OBJECTS_OFFSET as usize + 48 * state.objects.len());
            initial.extend(eye);
            initial.extend(target);
            initial.extend(projection);
            // The color space flag, then reserved.
            initial.extend(vector([f32::from(state.linear()), 0., 0.], 0.));
            for (i, obj) in state.objects.iter().enumerate() {
                initial.extend(encode_object(
                    state,
                    self.slots[i],
                    obj,
                    materials::index(&self.material_indices, state, obj),
                ));
            }
            write(0, &initial);
            if let Some(sun) = &state.sun {
                let mut light = [0; 48];
                light[..16].copy_from_slice(&vector(sun.direction, 1.));
                light[16..32].copy_from_slice(&vector(sun.color, sun.intensity));
                if sun.shadows {
                    light[32..].copy_from_slice(&shadow::bounds(state));
                }
                write(OBJECTS_OFFSET + state.objects.len() as u64 * 48, &light);
            }
            if let Some(tail) = lights(state) {
                write(
                    OBJECTS_OFFSET + (state.objects.len() as u64 + 1) * 48,
                    &tail,
                );
            }
            for (saved, obj) in self.transforms.iter_mut().zip(&state.objects) {
                *saved = shown(state, obj);
            }
        }

        self.aspect = Some(aspect);
        self.camera = Some(state.camera);
    }
}

fn use_indices(state: &State) -> bool {
    if state.source_asset.is_some() || !state.resources.is_empty() {
        return true;
    }
    state
        .meshes
        .iter()
        .map(|m| m.triangles.len())
        .sum::<usize>()
        > 1024
}

struct Geometry {
    count: usize,
    indices: Option<Buffer>,
    // Instance zero selects the procedural floor and cubes. Mesh instances
    // address the original object slot plus one, preserving depth tie order.
    draws: Vec<(std::ops::Range<u32>, std::ops::Range<u32>)>,
    bytes: usize,
    triangles: u32,
}

impl Geometry {
    fn draw(
        &self,
        pass: &mut RenderPass<'_>,
        range: std::ops::Range<u32>,
        instances: std::ops::Range<u32>,
    ) {
        if instances.start != 0
            && let Some(indices) = &self.indices
        {
            pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(range, 0, instances);
        } else {
            pass.draw(range, instances);
        }
    }

    fn prepare(state: &State) -> (Self, Vec<u8>) {
        let mut ranges = std::collections::HashMap::new();
        let used = state
            .objects
            .iter()
            .filter_map(|o| o.mesh.as_deref())
            .collect::<std::collections::HashSet<_>>();
        let mut count = 0;
        for mesh in &state.meshes {
            let start = count;
            if used.contains(mesh.id.as_str()) {
                count += mesh.triangles.len() as u32 * 3;
            }
            ranges.insert(mesh.id.as_str(), start..count);
        }
        let mut vertices = Vec::new();
        if !use_indices(state) {
            vertices.reserve(count as usize * 16);
            for mesh in &state.meshes {
                let range = &ranges[mesh.id.as_str()];
                if !range.is_empty() {
                    for &face in &mesh.triangles {
                        // Three spare W slots hold the validated face normal.
                        let normal = face_normal(face).expect("validated triangle");
                        for ([x, y, z], w) in face.into_iter().zip(normal) {
                            vertices.extend([x, y, z, w].into_iter().flat_map(f32::to_le_bytes));
                        }
                    }
                }
            }
        }
        let mut draws = vec![(0..3, 0..1)];
        let mut triangles = 0;
        for (index, object) in state.objects.iter().enumerate() {
            if let Some(id) = &object.mesh {
                let range = ranges[id.as_str()].clone();
                triangles += range.len() as u32 / 3;
                let instance =
                    instance_id(state.objects.len(), index, 0).expect("validated scene capacity");
                let last = draws.last_mut().unwrap();
                if last.1.start != 0 && last.0 == range && last.1.end == instance {
                    last.1.end += 1;
                } else {
                    draws.push((range, instance..instance + 1));
                }
            } else {
                let start = 3 + 36 * index as u32;
                let last = draws.last_mut().unwrap();
                if last.1.start == 0 {
                    last.0.end += 36;
                } else {
                    draws.push((start..start + 36, 0..1));
                }
                triangles += 12;
            }
        }
        (
            Self {
                draws,
                count: state.objects.len(),
                indices: None,
                bytes: vertices.len(),
                triangles,
            },
            vertices,
        )
    }
}

mod indexed;
mod textures;
mod visibility;
// Instance zero is reserved for procedural geometry. Layer blocks have
// exactly one extra slot, matching the lighting record in the storage buffer.
fn instance_id(count: usize, slot: usize, layer: u32) -> Option<u32> {
    if slot >= count || layer > 4 || count > 1 << 24 {
        return None;
    }
    let stride = u32::try_from(count).ok()?.checked_add(1)?;
    layer
        .checked_mul(stride)?
        .checked_add(u32::try_from(slot).ok()?.checked_add(1)?)
}
#[test]
fn layer_addresses_round_trip() {
    for count in [100000, 1 << 24] {
        for slot in [0, 1023, 2046, 2047, 2048, 65535, 99999, count - 1] {
            for layer in 0..=4 {
                let i = instance_id(count, slot, layer).unwrap() as usize;
                assert_eq!(
                    (i / (count + 1), i % (count + 1) - 1),
                    (layer as usize, slot)
                );
            }
        }
        assert_eq!(instance_id(count, count, 0), None);
        assert_eq!(instance_id(count, 0, 5), None);
    }
    assert_eq!(instance_id(usize::MAX, 0, 0), None);
}
mod shadow;

struct Coat {
    object: usize,
    vertices: std::ops::Range<u32>,
    indices: std::ops::Range<u32>,
    cards: bool,
    layers: u32,
}
struct PoseTrack {
    object: usize,
    id: String,
    radius: std::cell::Cell<f32>,
    source: std::sync::Arc<crate::model::Primitive>,
    offset: u64,
    /// Texture selector kept in the W of each posed vertex tint.
    tag: f32,
    phase: u32,
    rate: f32,
    clip: usize,
    mode: crate::animation::PlaybackMode,
}
impl PoseTrack {
    fn upload(
        &self,
        queue: &Queue,
        positions: &Buffer,
        tick: u64,
        layers: Option<&Vec<crate::animation::Layer>>,
    ) -> bool {
        let primitive = &self.source;
        let rig = primitive.rig.as_ref().unwrap();
        let elapsed = (tick as f64 * f64::from(self.rate) + f64::from(self.phase)) / 60.;
        let time = self.mode.time(elapsed, rig.clips[self.clip].duration());
        let clip = (self.mode != crate::animation::PlaybackMode::Rest).then_some(self.clip);
        let posed = match layers {
            Some(layers) => {
                let samples: Option<Vec<_>> = layers.iter().map(|l| rig.sample(l, tick)).collect();
                samples.and_then(|samples| primitive.blend(&samples))
            }
            None => primitive.pose(clip, time),
        };
        let Some(vertices) = posed else {
            return false;
        };
        self.radius.set(
            vertices
                .iter()
                .map(|v| glam::Vec3::from_slice(v).length())
                .fold(0., f32::max),
        );
        let bytes: Vec<_> = vertices
            .into_iter()
            .enumerate()
            .flat_map(|(i, v)| {
                let [r, g, b, _] = primitive.tint(i);
                v.into_iter()
                    .chain([r, g, b, self.tag])
                    .flat_map(f32::to_le_bytes)
            })
            .collect();
        queue.write_buffer(positions, self.offset, &bytes);
        true
    }
}
struct ScenePass {
    overlay: overlay::Overlay,
    visibility: visibility::Visibility,
    coats: Vec<Coat>,
    positions: Buffer,
    tracks: Vec<PoseTrack>,
    shadow: shadow::Shadow,
    pipeline: RenderPipeline,
    group: BindGroup,
    uniform: Buffer,
    geometry: Geometry,
}

impl ScenePass {
    fn upload_animated_shadow_bounds(&self, queue: &Queue, state: &State) -> bool {
        if self.tracks.is_empty() || !state.sun.as_ref().is_some_and(|sun| sun.shadows) {
            return false;
        }
        queue.write_buffer(
            &self.uniform,
            OBJECTS_OFFSET + state.objects.len() as u64 * 48 + 32,
            &shadow::bounds_animated(state, &self.tracks),
        );
        true
    }

    fn new(device: &Device, q: &Queue, state: &State, format: TextureFormat) -> Result<Self> {
        let paint = texture(
            device,
            Extent3d {
                width: 128,
                height: 128,
                depth_or_array_layers: 1,
            },
            // The sampler then decodes before filtering.
            if state.linear() {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            },
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        );
        q.write_texture(
            paint.as_image_copy(),
            &panel(),
            TexelCopyBufferLayout {
                bytes_per_row: Some(512),
                ..Default::default()
            },
            paint.size(),
        );
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        let scope = device.push_error_scope(ErrorFilter::Validation);
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("cube.wgsl"),
            source: ShaderSource::Wgsl(
                format!(
                    "{}\n{}",
                    include_str!("materials.wgsl"),
                    include_str!("cube.wgsl")
                )
                .into(),
            ),
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            let info = pollster::block_on(module.get_compilation_info());
            let diagnostics: Vec<_> = info
                .messages
                .iter()
                .map(|m| {
                    json!({
                        "message": m.message,
                        "line": m.location.as_ref().map(|l|l.line_number),
                        "column": m.location.as_ref().map(|l|l.line_position)
                    })
                })
                .collect();

            return Err(
                json!({"code":"shader","cause":e.to_string(),"diagnostics":diagnostics,"action":"Check cube.wgsl"}),
            );
        }
        let scope = device.push_error_scope(ErrorFilter::Validation);
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: PrimitiveState {
                cull_mode: Some(Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(error("pipeline", e, "Check shader bindings"));
        }
        let uniform = device.create_buffer(&BufferDescriptor {
            label: Some("scene"),
            size: scene_bytes(
                state.objects.len(),
                device
                    .limits()
                    .max_buffer_size
                    .min(device.limits().max_storage_buffer_binding_size),
            )?,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let textures = textures::Textures::collect(state)?;
        // Split animated instances only in the GPU layout. Authoring IDs stay stable.
        let mut expanded;
        let mut tracks = Vec::new();
        let mut coats = Vec::new();
        let state = if state
            .meshes
            .iter()
            .any(|m| m.primitive.as_ref().is_some_and(|p| p.rig.is_some()))
        {
            expanded = state.clone();
            expanded.meshes.clear();
            let mut offset = 0u64;
            let mut faces = 0;
            let slots = state
                .meshes
                .iter()
                .map(|m| (&m.id, m))
                .collect::<std::collections::HashMap<_, _>>();
            for (i, obj) in expanded.objects.iter_mut().enumerate() {
                let Some(id) = &mut obj.mesh else { continue };
                let src = slots[&*id];
                let Some(p) = src.primitive.as_ref().filter(|p| p.rig.is_some()) else {
                    continue;
                };
                if matches!(obj.material, Some(Material::FurCards | Material::FurShell)) {
                    let start = (offset / 48) as u32;
                    coats.push(Coat {
                        object: i,
                        vertices: start..start + p.vertices.len() as u32,
                        indices: faces as u32 * 3..faces as u32 * 3 + p.indices.len() as u32,
                        cards: obj.material == Some(Material::FurCards),
                        layers: 0,
                    });
                }
                faces += src.triangles.len();
                let playback = state.playback.get(&obj.id);
                let rig = p.rig.as_ref().unwrap();
                let clip = playback
                    .map_or(Some(0), |playback| rig.clip_index(&playback.clip))
                    .ok_or_else(|| {
                        error(
                            "invalid_animation",
                            "Unknown clip",
                            "Select an available clip",
                        )
                    })?;
                tracks.push(PoseTrack {
                    object: i,
                    id: obj.id.clone(),
                    radius: Default::default(),
                    source: p.clone(),
                    offset,
                    tag: textures.tag(p),
                    phase: playback.map_or(0, |p| p.phase_ticks),
                    rate: playback
                        .map_or(if state.source_asset.is_some() { 1. } else { 0. }, |p| {
                            p.rate
                        }),
                    clip,
                    mode: playback.map_or(Default::default(), |p| p.mode),
                });
                offset += 48 * p.vertices.len() as u64;
                if offset
                    > device
                        .limits()
                        .max_storage_buffer_binding_size
                        .min(device.limits().max_buffer_size)
                {
                    return Err(error(
                        "asset_limit",
                        "Too many animated instances",
                        "Reduce animated geometry",
                    ));
                }
                *id = format!("@pose{i}");
                let mut mesh = src.clone();
                mesh.id = id.clone();
                expanded.meshes.push(mesh);
            }
            expanded.meshes.extend(
                state
                    .meshes
                    .iter()
                    .filter(|m| !m.primitive.as_ref().is_some_and(|p| p.rig.is_some()))
                    .cloned(),
            );
            &expanded
        } else {
            state
        };
        let (mut geometry, mut vertices) = Geometry::prepare(state);
        if use_indices(state)
            && geometry
                .draws
                .iter()
                .any(|(_, instances)| instances.start != 0)
        {
            let (data, indices) = indexed::prepare(state, &textures, device, q)?;
            geometry.bytes = data.len() + indices.size() as usize;
            geometry.indices = Some(indices);
            vertices = data;
        }
        // One binding per renderer. Even a procedural-only scene needs the
        // minimum binding size for the shader's runtime-sized array.
        let positions = device.create_buffer(&BufferDescriptor {
            label: Some("mesh positions"),
            size: vertices.len().max(16) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !vertices.is_empty() {
            q.write_buffer(&positions, 0, &vertices);
        }
        for track in &tracks {
            if !track.upload(q, &positions, 0, state.layers.get(&track.id)) {
                return Err(error(
                    "invalid_animation",
                    "Cannot evaluate initial pose",
                    "Check skinning weights and clips",
                ));
            }
        }
        let materials = materials::buffer(device, q, state)?;
        let texels = textures.buffer(device, q)?;
        let shadow = shadow::Shadow::new(
            device,
            &module,
            &uniform,
            &positions,
            &materials,
            &texels,
            state.sun.as_ref().is_some_and(|s| s.shadows),
        )?;
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 6,
                    resource: texels.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 5,
                    resource: materials.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::TextureView(&shadow.view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: positions.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&paint.create_view(&Default::default())),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sampler),
                },
            ],
        });

        Ok(Self {
            overlay: overlay::Overlay::new(device, format),
            shadow,
            pipeline,
            group,
            uniform,
            positions,
            visibility: visibility::Visibility::new(state, &geometry),
            coats,
            tracks,
            geometry,
        })
    }

    fn encode(
        &self,
        enc: &mut CommandEncoder,
        dest: &Texture,
        depth: &TextureView,
        timestamp_writes: Option<RenderPassTimestampWrites<'_>>,
    ) {
        self.shadow.encode(enc, &self.geometry, &self.coats);
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.0),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &dest.create_view(&Default::default()),
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            timestamp_writes,
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        for (range, instance) in &self.visibility.draws {
            self.geometry
                .draw(&mut pass, range.clone(), instance.clone());
        }
        for coat in &self.coats {
            if coat.layers == 0 {
                continue;
            }

            if coat.cards {
                let inst =
                    instance_id(self.geometry.count, coat.object, 4).expect("validated coat slot");
                pass.draw(
                    coat.vertices.start * 6..coat.vertices.end * 6,
                    inst..inst + 1,
                );
            } else {
                for layer in 1..=coat.layers {
                    let inst = instance_id(self.geometry.count, coat.object, layer)
                        .expect("validated coat slot");
                    self.geometry
                        .draw(&mut pass, coat.indices.clone(), inst..inst + 1);
                }
            }
        }
        self.overlay.draw(&mut pass);
    }
}

#[cfg(test)]
mod offscreen;

impl Renderer {
    pub fn finish_gpu_profile(&mut self) {
        if let Some(gpu) = &mut self.gpu_timing {
            gpu.finish(&self.device);
        }
    }
    pub fn new(
        win: Arc<Window>,
        backend: Option<&str>,
        state: &State,
        requested: Resolution,
        start_fullscreen: bool,
    ) -> Result<Self> {
        use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

        let initial_size = win.inner_size();
        let display = match win
            .display_handle()
            .map_err(|e| error("display", e, "Check window connection"))?
            .as_raw()
        {
            RawDisplayHandle::Wayland(_) => "wayland",
            RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_) => "x11",
            RawDisplayHandle::Windows(_) => "windows",
            _ => "other",
        };
        let mut desc = InstanceDescriptor::new_with_display_handle(Box::new(win.clone()));

        desc.backends = match backend {
            Some("dx12") => Backends::DX12,
            Some("vulkan") => Backends::VULKAN,
            _ => Backends::VULKAN | Backends::DX12,
        };
        let instance = Instance::new(desc);
        let surface = instance
            .create_surface(win.clone())
            .map_err(|e| error("surface", e, "Check backend and display"))?;
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| error("adapter", e, "Check driver or select another backend"))?;
        let info = adapter.get_info();
        let timestamp_opt_in = std::env::var_os("CRYLESS_GPU_TIMESTAMPS").is_some();
        let required_features =
            gpu_timing::requested_features(timestamp_opt_in, adapter.features());
        let timestamp_supported = required_features.contains(Features::TIMESTAMP_QUERY);
        let copy_timing_enabled =
            required_features.contains(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
        let (device, q) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            required_features,
            ..Default::default()
        }))
        .map_err(|e| error("device", e, "Check device features"))?;
        let limits = device.limits();
        let fullscreen = win.fullscreen().is_some();
        let effective =
            Resolution::effective(initial_size, limits.max_texture_dimension_2d, fullscreen)?;
        let layout = FrameLayout::new(effective)
            .filter(|layout| layout.readback_bytes <= limits.max_buffer_size)
            .ok_or_else(|| {
                error(
                    "surface_size",
                    "Capture layout exceeds buffer limits",
                    "Request a smaller window and retry",
                )
            })?;
        let mut cfg = surface
            .get_default_config(&adapter, effective.width, effective.height)
            .ok_or_else(|| error("surface", "No compatible surface", "Check driver"))?;
        if display != "wayland" {
            cfg.present_mode = PresentMode::Fifo;
        }
        let capabilities = surface.get_capabilities(&adapter);
        let request = std::env::var("CRYLESS_CAPTURE_MODE").ok();
        let capture_mode = capture_mode(
            request.as_deref(),
            capabilities.usages.contains(TextureUsages::COPY_SRC),
        );
        if capture_mode != CaptureMode::Second {
            cfg.usage |= TextureUsages::COPY_SRC;
        }
        cfg.format = capabilities
            .formats
            .into_iter()
            .find(|f| matches!(f, TextureFormat::Rgba8Unorm | TextureFormat::Bgra8Unorm))
            .ok_or_else(|| error("format", "No linear RGBA/BGRA", "Check driver"))?;
        // First fault terminates the renderer. Never block a driver callback.
        let (sender, errors) = mpsc::sync_channel(1);
        let lost = sender.clone();
        device.set_device_lost_callback(move |reason, message| {
            let _ = lost.try_send(format!("{reason:?}: {message}"));
        });
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let _ = sender.try_send(e.to_string());
        }));
        surface.configure(&device, &cfg);

        let scene = ScenePass::new(&device, &q, state, cfg.format)?;
        let depth = texture(
            &device,
            layout.extent,
            TextureFormat::Depth24Plus,
            TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let profile = stage_sink(
            adapter.features().contains(Features::TIMESTAMP_QUERY),
            timestamp_supported,
        );
        let gpu_timing = gpu_timing::GpuTiming::new(
            &device,
            &q,
            timestamp_supported,
            copy_timing_enabled,
            profile.as_ref().map(|p| p.run),
        );
        Ok(Self {
            profile,
            gpu_timing,
            capture_mode,
            window: win,
            scene,
            uniforms: Uniforms::new(state),
            uniform_writes: 0,
            uniform_bytes: 0,
            depth,
            device,
            surface,
            format: cfg.format,
            surface_config: cfg,
            requested,
            layout,
            reconfigured: false,
            pending_layout: None,
            suspended: false,
            occluded: false,
            minimized: false,
            resume_configure: false,
            last_drawn: (effective.width, effective.height),
            fullscreen_drawn: fullscreen,
            fullscreen_startup: if start_fullscreen && !fullscreen {
                FullscreenStartup::MapWindow
            } else {
                FullscreenStartup::Ready
            },
            queue: q,
            display,
            adapter: info,
            errors,
        })
    }

    pub fn report(&self, state: &State, frame: u32, capture: Option<&str>) -> Value {
        let mut data = json!({
            "scene":state.id,"display":self.display,
            "backend":format!("{:?}",self.adapter.backend),
            "adapter":self.adapter.name,"device_type":format!("{:?}",self.adapter.device_type),
            "driver":self.adapter.driver,"frame":frame,"width":self.last_drawn.0,"height":self.last_drawn.1,
            "fullscreen":self.fullscreen_drawn,
            "assets":state.assets(self.uniforms.camera.is_some()),
            "uploads":{"uniform_writes":self.uniform_writes,"uniform_bytes":self.uniform_bytes,"mesh_bytes":self.scene.geometry.bytes},
            "visibility":{"submitted":self.scene.visibility.count,"total":state.objects.len(),"color_draws":self.scene.visibility.draws.len()},"mesh":{"triangles":self.scene.geometry.triangles,"draws_per_pass":self.scene.geometry.draws.len(),"texture":[128,128]},
            "capture":capture.map(|path|json!({"path":path,"format":"ppm","frame":frame}))
        });
        if !self.scene.coats.is_empty() {
            let draws: u32 = self
                .scene
                .coats
                .iter()
                .map(|c| if c.cards { c.layers.min(1) } else { c.layers })
                .sum();
            let triangles: usize = self
                .scene
                .coats
                .iter()
                .map(|c| {
                    if c.cards {
                        c.vertices.len() * 2 * c.layers.min(1) as usize
                    } else {
                        c.indices.len() / 3 * c.layers as usize
                    }
                })
                .sum();
            data["fur"] = json!({"color_draws":draws,"extra_triangles":triangles});
        }
        if (self.requested.width, self.requested.height) != self.dimensions() {
            data["requested_width"] = self.requested.width.into();
            data["requested_height"] = self.requested.height.into();
        }
        data
    }

    pub fn dimensions(&self) -> (u32, u32) {
        self.last_drawn
    }

    pub fn resize(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        let was_suspended = self.suspended();
        let limits = self.device.limits();
        let fullscreen = self.window.fullscreen().is_some();
        self.pending_layout =
            Resolution::effective(size, limits.max_texture_dimension_2d, fullscreen)
                .ok()
                .and_then(FrameLayout::new)
                .filter(|layout| layout.readback_bytes <= limits.max_buffer_size);
        self.suspended = self.pending_layout.is_none();
        if was_suspended && !self.suspended() {
            self.resume_configure = true;
        }
    }

    pub fn occlude(&mut self, occluded: bool) {
        let was_occluded = self.occluded;
        self.occluded = occluded;
        if was_occluded && !occluded {
            self.resize(self.window.inner_size());
            if !self.suspended() {
                self.resume_configure = true;
            }
        }
    }

    pub fn poll_minimized(&mut self) {
        let was_minimized = self.minimized;
        if let Some(minimized) = self.window.is_minimized() {
            self.minimized = minimized;
        }
        if was_minimized && !self.minimized {
            self.resize(self.window.inner_size());
            if !self.suspended() {
                self.resume_configure = true;
            }
        }
    }

    pub fn suspended(&self) -> bool {
        self.suspended || self.occluded || self.minimized
    }

    pub fn toggle_fullscreen(&mut self) {
        let entering = self.fullscreen_startup == FullscreenStartup::Ready
            && self.window.fullscreen().is_none();
        self.fullscreen_startup = FullscreenStartup::Ready;
        let mode = entering.then_some(Fullscreen::Borderless(None));
        self.window.set_fullscreen(mode);
        self.window.request_redraw();
    }

    fn apply_size(&mut self) {
        let Some(layout) = self.pending_layout.take() else {
            return;
        };
        if layout.extent == self.layout.extent {
            if std::mem::take(&mut self.resume_configure) {
                self.surface.configure(&self.device, &self.surface_config);
                self.reconfigured = false;
            }
            return;
        }
        self.resume_configure = false;
        self.surface_config.width = layout.extent.width;
        self.surface_config.height = layout.extent.height;
        self.surface.configure(&self.device, &self.surface_config);
        self.depth = texture(
            &self.device,
            layout.extent,
            TextureFormat::Depth24Plus,
            TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        self.layout = layout;
        self.reconfigured = false;
    }

    pub fn draw(
        &mut self,
        state: &State,
        frame: &mut u32,
        capture: Option<(&str, Instant)>,
    ) -> Result<bool> {
        let fullscreen = self.window.fullscreen().is_some();
        if fullscreen {
            self.fullscreen_startup = FullscreenStartup::Ready;
        }
        if self.fullscreen_startup == FullscreenStartup::AwaitConfigure {
            return Ok(false);
        }
        let mapping = self.fullscreen_startup == FullscreenStartup::MapWindow;
        let capture = capture.filter(|_| !mapping);
        if fullscreen != self.fullscreen_drawn {
            self.resize(self.window.inner_size());
        }
        if self.suspended() {
            return Ok(false);
        }
        self.apply_size();
        let mut timing = StageTiming::new(self.profile.is_some(), frame.saturating_add(1));
        self.check_gpu()?;
        let screen = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(s) | CurrentSurfaceTexture::Suboptimal(s) => {
                self.reconfigured = false;
                s
            }
            status => {
                match surface_recovery(&status, self.reconfigured)? {
                    SurfaceRecovery::Retry => {}
                    SurfaceRecovery::Configure => {
                        self.reconfigured = true;
                        self.surface.configure(&self.device, &self.surface_config);
                    }
                }
                return Ok(false);
            }
        };
        timing.mark("acquire");
        let mut enc = self.device.create_command_encoder(&Default::default());
        let gpu_slot = self.gpu_timing.as_mut().and_then(|gpu| gpu.begin_frame());
        let output = capture
            .filter(|_| self.capture_mode != CaptureMode::Direct)
            .map(|_| {
                texture(
                    &self.device,
                    self.layout.extent,
                    self.format,
                    TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                )
            });
        self.upload(state, &mut timing);
        let mut passes = 0;
        for (pass_index, dest) in std::iter::once(&screen.texture)
            .chain(output.iter())
            .enumerate()
        {
            passes += 1;
            let timestamp_writes = gpu_slot.map(|(_, base)| RenderPassTimestampWrites {
                query_set: self.gpu_timing.as_ref().unwrap().query_set(),
                beginning_of_pass_write_index: Some(base + pass_index as u32 * 2),
                end_of_pass_write_index: Some(base + pass_index as u32 * 2 + 1),
            });
            self.scene
                .encode(&mut enc, dest, &self.depth, timestamp_writes);
        }

        let source = if capture.is_some() && self.capture_mode == CaptureMode::Direct {
            Some(&screen.texture)
        } else {
            output.as_ref()
        };
        let copy_query_base = gpu_slot
            .filter(|_| {
                source.is_some()
                    && self
                        .gpu_timing
                        .as_ref()
                        .is_some_and(|g| g.copy_timing_enabled())
            })
            .map(|(_, base)| base + passes * 2);
        let readback = source.map(|image| {
            let buffer = self.device.create_buffer(&BufferDescriptor {
                label: None,
                size: self.layout.readback_bytes,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            if let Some(base) = copy_query_base {
                enc.write_timestamp(self.gpu_timing.as_ref().unwrap().query_set(), base);
            }
            enc.copy_texture_to_buffer(
                image.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: TexelCopyBufferLayout {
                        bytes_per_row: Some(self.layout.padded_row),
                        ..Default::default()
                    },
                },
                self.layout.extent,
            );
            if let Some(base) = copy_query_base {
                enc.write_timestamp(self.gpu_timing.as_ref().unwrap().query_set(), base + 1);
            }
            buffer
        });
        timing.mark("prepare");
        #[cfg(feature = "gpu-diagnostic-pause")]
        if std::env::var_os("CRYLESS_DIAGNOSTIC_PAUSE").is_some()
            && self.gpu_timing.is_some()
            && *frame == 9
        {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.queue.submit([enc.finish()]);
        if let (Some((slot, _)), Some(gpu)) = (gpu_slot, self.gpu_timing.as_mut()) {
            let mut resolve_encoder = self.device.create_command_encoder(&Default::default());
            gpu.resolve(
                &mut resolve_encoder,
                slot,
                passes,
                copy_query_base.is_some(),
            );
            self.queue.submit([resolve_encoder.finish()]);
            gpu.submitted(
                slot,
                frame.saturating_add(1),
                passes,
                copy_query_base.is_some(),
            );
        }
        timing.mark("submit");
        // Notify the compositor only after a frame is ready for presentation.
        self.window.pre_present_notify();
        self.queue.present(screen);
        if let Some(gpu) = &mut self.gpu_timing {
            gpu.output(&self.device);
        }
        timing.mark("present");
        if mapping {
            // Some compositors only honor a fullscreen request after the surface
            // has a buffer. Keep that mapping frame out of reports and captures.
            self.fullscreen_startup = FullscreenStartup::AwaitConfigure;
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
            self.window.request_redraw();
            return Ok(false);
        }
        *frame += 1;
        self.last_drawn = (self.layout.extent.width, self.layout.extent.height);
        self.fullscreen_drawn = fullscreen;
        self.check_gpu()?;
        if let (Some(buffer), Some((path, deadline))) = (readback, capture) {
            self.save(&buffer, path, deadline, &mut timing)?;
        }
        if let Some(profile) = &mut self.profile {
            timing.run = profile.run;
            timing.timestamp_supported = profile.timestamp_supported;
            timing.timestamp_enabled = profile.timestamp_enabled;
            timing.dropped = profile.dropped;
            timing.passes = passes;
            timing.surface_copy_src = self.capture_mode != CaptureMode::Second;
            timing.capture_mode = capture.map(|_| {
                if self.capture_mode == CaptureMode::Direct {
                    "direct"
                } else {
                    "second"
                }
            });
            match profile.sink.try_send(timing) {
                Ok(()) => profile.dropped = 0,
                Err(_) => profile.dropped += 1,
            }
        }
        Ok(true)
    }

    pub fn pose(&self, tick: u64, state: &State) {
        for track in &self.scene.tracks {
            let layers = state.layers.get(&track.id);
            track.upload(&self.queue, &self.scene.positions, tick, layers);
        }
    }
    fn upload(&mut self, state: &State, timing: &mut StageTiming) {
        let cull = timing.last.map(|_| Instant::now());
        let dirty = self.uniforms.camera != Some(state.camera)
            || self.uniforms.aspect != Some(self.layout.aspect)
            || self
                .uniforms
                .transforms
                .iter()
                .zip(&state.objects)
                .any(|(t, o)| *t != shown(state, o));
        if dirty {
            self.scene
                .visibility
                .update(state, self.layout.aspect, &self.scene.geometry);
        }
        if let Some(start) = cull {
            let phase = if dirty { "cull" } else { "cull_reuse" };
            timing.stages.push((phase, start.elapsed().as_nanos()));
        }
        self.scene
            .overlay
            .update(&self.device, &self.queue, &state.shown, self.layout.extent);
        let update = timing.last.map(|_| Instant::now());
        for coat in &mut self.scene.coats {
            let p = state.objects[coat.object].transform.position;
            let d =
                glam::Vec3::from_array(p).distance(glam::Vec3::from_array(state.camera.position));
            coat.layers = if d < 5. {
                3
            } else if d < 10. {
                1
            } else {
                0
            };
        }
        self.uniforms
            .write_changes(state, self.layout.aspect, |offset, bytes| {
                self.queue.write_buffer(&self.scene.uniform, offset, bytes);
                self.uniform_bytes += bytes.len() as u64;
                self.uniform_writes += 1;
            });
        if self.scene.upload_animated_shadow_bounds(&self.queue, state) {
            self.uniform_writes += 1;
            self.uniform_bytes += 16;
        }
        if let Some(start) = update {
            timing.stages.push(("uniforms", start.elapsed().as_nanos()));
        }
    }

    fn check_gpu(&self) -> Result<()> {
        check_graphics_errors(&self.errors)
    }

    fn save(
        &self,
        buf: &Buffer,
        path: &str,
        deadline: Instant,
        timing: &mut StageTiming,
    ) -> Result<()> {
        if Instant::now() >= deadline {
            return Err(readback_error("poll"));
        }
        let (tx, rx) = mpsc::channel();
        buf.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let readback = wait_readback(
            deadline,
            |remaining| {
                self.device
                    .poll(PollType::Wait {
                        submission_index: None,
                        timeout: Some(remaining),
                    })
                    .map(|_| ())
            },
            |remaining| rx.recv_timeout(remaining),
        );
        self.check_gpu()?;
        readback?;
        timing.mark("readback_wait");
        let ppm = self.layout.ppm(
            &buf.slice(..)
                .get_mapped_range()
                .map_err(|_| readback_error("range"))?,
            self.format == TextureFormat::Bgra8Unorm,
        );

        timing.mark("convert");
        publish_capture_checked(
            Path::new(path),
            |file| file.write_all(&ppm),
            || capture_deadline(deadline, Instant::now),
        )
        .map_err(|err| {
            let mut e = error(
                "capture",
                format!("Cannot save capture ({:?})", err.kind()),
                "Check destination permissions, space and file collisions",
            );
            e["stage"] = json!("file");
            e
        })?;
        timing.mark("publish");
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum SurfaceRecovery {
    Retry,
    Configure,
}

fn surface_recovery(status: &CurrentSurfaceTexture, reconfigured: bool) -> Result<SurfaceRecovery> {
    match status {
        CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
            Ok(SurfaceRecovery::Retry)
        }
        CurrentSurfaceTexture::Outdated if !reconfigured => Ok(SurfaceRecovery::Configure),
        _ => {
            let mut fault = error(
                "surface",
                format!("{status:?}"),
                "Check display or restart the run",
            );
            fault["stage"] = json!("acquire");
            fault["reason"] = json!(match status {
                CurrentSurfaceTexture::Lost => "lost",
                CurrentSurfaceTexture::Outdated => "still_outdated",
                CurrentSurfaceTexture::Validation => "validation",
                _ => "unexpected_status",
            });
            Err(fault)
        }
    }
}

fn check_graphics_errors(errors: &mpsc::Receiver<String>) -> Result<()> {
    match errors.try_recv() {
        Ok(cause) => Err(error(
            "gpu",
            cause,
            "Restart the run and check the graphics driver",
        )),
        Err(_) => Ok(()),
    }
}

fn readback_error(stage: &str) -> Value {
    let mut e = error(
        "capture",
        "GPU readback failed",
        "Retry capture or restart the run and check the graphics driver",
    );
    e["stage"] = json!(stage);
    e
}

fn wait_readback<P, C>(
    deadline: Instant,
    poll: impl FnOnce(Duration) -> std::result::Result<(), P>,
    receive: impl FnOnce(
        Duration,
    ) -> std::result::Result<std::result::Result<(), C>, mpsc::RecvTimeoutError>,
) -> Result<()> {
    poll(deadline.saturating_duration_since(Instant::now())).map_err(|_| readback_error("poll"))?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(readback_error("callback"));
    }
    receive(remaining)
        .map_err(|_| readback_error("callback"))?
        .map_err(|_| readback_error("map"))
}

fn capture_deadline(deadline: Instant, now: impl FnOnce() -> Instant) -> io::Result<()> {
    if now() >= deadline {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Capture deadline expired",
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
fn publish_capture(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    publish_capture_checked(path, write, || Ok(()))
}

fn publish_capture_checked(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    before_link: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    publish_capture_with_flush(path, write, |file| file.flush(), before_link)
}

fn publish_capture_with_flush(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    flush: impl FnOnce(&mut File) -> io::Result<()>,
    before_link: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    static TEMP_ID: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_file_name(format!(".cryless-{}-{id}.part", std::process::id()));
        match File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let identity = crate::project::identity(&file)?;
    let same_temp = || -> io::Result<bool> {
        if !fs::symlink_metadata(&tmp)?.is_file() {
            return Ok(false);
        }
        let current = crate::project::identity(&File::open(&tmp)?)?;
        Ok(current.0 == identity.0 && current.1 == identity.1)
    };
    let result = (|| {
        file.try_lock()?;
        write(&mut file)?;
        flush(&mut file)?;
        before_link()?;
        if !same_temp()? || crate::project::identity(&file)?.2 != 1 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::hard_link(&tmp, path)
    })();
    drop(file);
    if !same_temp().unwrap_or(false) || fs::remove_file(&tmp).is_err() {
        let _ = writeln!(
            io::stderr().lock(),
            "Could not remove temporary capture file"
        );
    }
    result
}

/// Three cubes in a row of depth: the shared scene of the pixel tests.
#[cfg(test)]
fn test_scene() -> State {
    crate::runtime::Runtime::read(&include_bytes!("fixtures/cubes.json")[..])
        .unwrap()
        .state
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;

    #[test]
    fn capture_mode_requires_explicit_request_and_surface_support() {
        assert_eq!(capture_mode(None, true), CaptureMode::Second);
        assert_eq!(capture_mode(Some("direct"), false), CaptureMode::Second);
        assert_eq!(
            capture_mode(Some("surface-second"), false),
            CaptureMode::Second
        );
        assert_eq!(capture_mode(Some("direct"), true), CaptureMode::Direct);
        assert_eq!(
            capture_mode(Some("surface-second"), true),
            CaptureMode::SurfaceSecond
        );
        assert_eq!(capture_mode(Some("unknown"), true), CaptureMode::Second);
    }

    #[test]
    fn stage_timings_are_opt_in_and_do_not_block_on_full_sink() {
        let mut disabled = StageTiming::new(false, 4);
        disabled.mark("acquire");
        assert!(disabled.stages.is_empty());
        let (tx, rx) = mpsc::sync_channel(1);
        let mut timing = StageTiming::new(true, 7);
        timing.mark("acquire");
        timing.mark("prepare");
        timing.passes = 2;
        assert!(tx.try_send(timing).is_ok());
        assert!(tx.try_send(StageTiming::new(true, 8)).is_err());
        let sample = rx.try_recv().unwrap();
        assert_eq!(sample.frame, 7);
        assert_eq!(sample.passes, 2);
        assert_eq!(
            sample.stages.iter().map(|s| s.0).collect::<Vec<_>>(),
            ["acquire", "prepare"]
        );
    }

    #[test]
    #[ignore = "requires a GPU adapter, no window"]
    fn offscreen_pixels() {
        let mut scene = test_scene();
        scene.objects.truncate(1);
        scene.camera.position = [0., 0., 6.];
        scene.camera.target = [0.; 3];
        let obj = &mut scene.objects[0];
        obj.transform.position = [0.; 3];
        obj.transform.scale = [0.5; 3];
        let id = obj.id.clone();
        scene
            .environment
            .as_mut()
            .unwrap()
            .assignments
            .insert(id, "mark".into());
        let gpu = super::offscreen::Offscreen::new();
        // Ambient and point lights change the face; a far light does not.
        let face = |state: &State| {
            let ppm = gpu.render(state, Resolution::default());
            let i = ppm.len() - 3 * (768 * 256 - 384);
            u32::from(ppm[i]) + u32::from(ppm[i + 1]) + u32::from(ppm[i + 2])
        };
        let mut lit = scene.clone();
        lit.environment = None;
        lit.objects[0].material = None;
        lit.ambient = Some([0.1; 3]);
        let dim = face(&lit);
        lit.lights = vec![crate::runtime::Light {
            position: [0., 0., 3.],
            color: [1.; 3],
            intensity: 1.,
            range: 1.,
        }];
        assert_eq!(face(&lit), dim, "a light out of range adds nothing");
        lit.lights[0].range = 20.;
        let near = face(&lit);
        assert!(near > dim + 150, "{near} {dim}");
        lit.lights[0].position = [0., 0., -3.];
        assert_eq!(face(&lit), dim, "a light behind the face adds nothing");
        lit.lights = vec![lit.lights[0].clone(); crate::runtime::MAX_LIGHTS + 1];
        assert!(lit.validate().is_err());

        // A bare object is flat grey; only a named material shows the texture.
        let mut bare = scene.clone();
        bare.environment = None;
        let center = |state: &State| {
            let ppm = gpu.render(state, Resolution::default());
            let i = ppm.len() - 3 * (768 * 256 - 384);
            [ppm[i], ppm[i + 1], ppm[i + 2]]
        };
        bare.objects[0].material = None;
        let [r, g, b] = center(&bare);
        assert!(r == g && g == b && r > 100, "{r} {g} {b}");
        bare.objects[0].material = Some(Material::Panel);
        let [r, _, b] = center(&bare);
        assert!(r > b.saturating_add(60), "the panel is orange: {r} {b}");
        let mut solar =
            crate::runtime::Runtime::read(&include_bytes!("../../examples/scenes/solar.json")[..])
                .unwrap()
                .state;
        let brightness = |state: &State| {
            let ppm = gpu.render(state, Resolution::default());
            let i = ppm.len() - 3 * (768 * 256 - 384);
            ppm[i + 2]
        };
        let lit = brightness(&solar);
        solar.sun.as_mut().unwrap().direction[2] = 1.;
        assert!(lit > brightness(&solar) + 40);
        super::offscreen::check_shadow(&gpu);
        super::offscreen::check_outside_shadow_caster(&gpu);
        super::offscreen::check_contact_shadow_limit(&gpu);
        super::offscreen::check_material_precedence(&gpu);
        super::offscreen::check_texture(&gpu);
        super::offscreen::check_linear(&gpu);
        super::offscreen::check_text(&gpu);
        super::offscreen::check_local_material_coordinates_and_receiving(&gpu);
        super::offscreen::check_slots(&gpu);
        let mut pyramids = crate::runtime::Runtime::read(
            &include_bytes!("../../examples/scenes/pyramids.json")[..],
        )
        .unwrap()
        .state;
        let expected = gpu.render(&pyramids, Resolution::default());
        let faces = &mut pyramids.meshes[0].triangles;
        *faces = faces.repeat(171);
        assert!(gpu.render(&pyramids, Resolution::default()) == expected);

        let mut many = scene.clone();
        for i in 1..100 {
            let mut next = scene.objects[0].clone();
            next.id = format!("obj{i}");
            next.transform.position[0] = 10.;
            many.objects.push(next);
        }
        many.objects.swap(0, 99);
        assert_eq!(
            gpu.render(&many, Resolution::default()),
            gpu.render(&scene, Resolution::default())
        );
        for width in [641, 768] {
            let size = Resolution::request(Some(width), Some(480)).unwrap();
            for x in [0., 1.5] {
                scene.objects[0].transform.position[0] = x;
                let ppm = gpu.render(&scene, size);
                let header = format!("P6\n{width} 480\n255\n");
                let rgb = ppm.strip_prefix(header.as_bytes()).unwrap();
                assert_eq!(rgb.len(), width as usize * 480 * 3);
                let center = (240 * width + width / 2) as usize * 3;
                let pixel = &rgb[center..center + 3];
                if x == 0. {
                    assert!(pixel[1] > 90 && pixel[0] < 20 && pixel[2] < 40);
                } else {
                    assert_eq!(pixel, &rgb[..3]);
                }
                // Neutral background: equal channels and dark.
                assert!(rgb[0] == rgb[1] && rgb[1] == rgb[2] && rgb[1] < 40);
            }
        }
    }

    #[test]
    fn incremental_uniforms_match_a_fresh_upload() {
        let mut state = test_scene();
        let original = state.clone();
        let mut updates = Uniforms::new(&state);
        let mut buffer = Vec::new();
        let mut writes = Vec::new();
        updates.write_changes(&state, 1.5, |offset, bytes| {
            writes.push((offset, bytes.len()));
            buffer.extend_from_slice(bytes);
        });
        let initial = buffer.clone();
        assert_eq!(writes, [(0, 208)]);

        state.objects[0].transform.position[2] = 1.;
        state.camera.target[0] = 1.;
        writes.clear();
        updates.write_changes(&state, 1.5, |offset, bytes| {
            writes.push((offset, bytes.len()));
            let i = offset as usize;
            buffer[i..i + bytes.len()].copy_from_slice(bytes);
        });
        assert_eq!(writes, [(16, 16), (64, 48)]);
        Uniforms::new(&state).write_changes(&state, 1.5, |offset, bytes| {
            assert_eq!(offset, 0);
            assert_eq!(bytes, buffer);
        });
        updates.write_changes(&state, 1.5, |_, _| panic!("unchanged frame"));
        writes.clear();
        updates.write_changes(&state, 16. / 9., |offset, bytes| {
            writes.push((offset, bytes.len()));
            assert_eq!(bytes, vector([16. / 9., 0., 0.], 0.));
        });
        assert_eq!(writes, [(32, 16)]);
        updates.write_changes(&original, 1.5, |offset, bytes| {
            let i = offset as usize;
            buffer[i..i + bytes.len()].copy_from_slice(bytes);
        });
        assert_eq!(buffer, initial);
    }

    #[test]
    fn ppm_skips_aligned_row_padding_and_preserves_channel_order() {
        let resolution = Resolution::request(Some(641), Some(480)).unwrap();
        let layout = FrameLayout::new(resolution).unwrap();
        assert_eq!((layout.rgba_row, layout.padded_row), (2564, 2816));
        let row = layout.padded_row as usize;
        let mut data = vec![0xff; layout.readback_bytes as usize];
        data[0..4].copy_from_slice(&[1, 2, 3, 255]);
        data[640 * 4..641 * 4].copy_from_slice(&[4, 5, 6, 255]);
        data[row..row + 4].copy_from_slice(&[7, 8, 9, 255]);
        let last = 479 * row + 640 * 4;
        data[last..last + 4].copy_from_slice(&[10, 11, 12, 255]);
        let header = b"P6\n641 480\n255\n";
        for bgra in [false, true] {
            let ppm = layout.ppm(&data, bgra);
            assert!(ppm.starts_with(header));
            let rgb = &ppm[header.len()..];
            assert_eq!(rgb.len(), 641 * 480 * 3);
            for (pixel, mut expected) in [
                (0, [1, 2, 3]),
                (640, [4, 5, 6]),
                (641, [7, 8, 9]),
                (641 * 480 - 1, [10, 11, 12]),
            ] {
                if bgra {
                    expected.reverse();
                }
                assert_eq!(rgb[pixel * 3..pixel * 3 + 3], expected);
            }
        }
    }

    #[test]
    fn resolution_respects_the_area_and_device_limits() {
        assert_eq!(
            Resolution::request(None, None).unwrap().physical(),
            (768, 512).into()
        );
        let size = Resolution::request(Some(1920), Some(1080)).unwrap();
        assert_eq!(
            Resolution::effective(size.physical(), 2048, false).unwrap(),
            size
        );
        assert_eq!(
            Resolution::effective(size.physical(), 1024, false).unwrap_err()["code"],
            "surface_size"
        );
        assert_eq!(
            Resolution::effective((0, 480).into(), 2048, false).unwrap_err()["code"],
            "surface_size"
        );
        let uhd = (3840, 2160).into();
        assert!(Resolution::effective(uhd, 4096, true).is_ok());
        assert!(Resolution::effective(uhd, 4096, false).is_err());
        assert!(Resolution::effective(uhd, 2048, true).is_err());
        assert!(Resolution::effective((3840, 2161).into(), 4096, true).is_err());
        assert!(Resolution::request(Some(1920), Some(1081)).is_err());
        assert!(Resolution::request(Some(u32::MAX), Some(u32::MAX)).is_err());
    }
    #[test]
    fn security_capture_rejects_an_extra_link_before_publication() {
        let dir = std::env::temp_dir().join(format!("cryless-publish-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("final.ppm");
        let alias = dir.join("other.ppm");
        let result = publish_capture_checked(
            &path,
            |file| file.write_all(b"test"),
            || {
                let tmp = fs::read_dir(&dir)?.next().unwrap()?.path();
                fs::hard_link(tmp, &alias)
            },
        );
        let published = path.exists();
        if published {
            fs::remove_file(&path).unwrap();
        }
        fs::remove_file(alias).unwrap();
        fs::remove_dir(dir).unwrap();
        assert!(result.is_err() && !published);
    }

    #[test]
    fn capture_write_failure_cleans_temporary_and_preserves_final_name() {
        let dir = std::env::temp_dir().join(format!("cryless-capture-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("frame.ppm");
        let failure = publish_capture(&path, |file| {
            file.write_all(b"P6 partial")?;
            assert!(!path.exists(), "partial data published");
            Err(io::Error::other("injected write failure"))
        });
        assert_eq!(failure.unwrap_err().kind(), io::ErrorKind::Other);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        publish_capture(&path, |file| file.write_all(b"complete")).unwrap();
        assert_eq!(
            publish_capture(&path, |file| file.write_all(b"replacement"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), b"complete");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn expiration_before_link_preserves_destination_and_cleans_temporary() {
        let dir = std::env::temp_dir().join(format!("cryless-expiry-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("frame.ppm");
        let start = Instant::now();
        let deadline = start + Duration::from_secs(1);
        let clock = std::cell::Cell::new(start);
        let phase = std::cell::Cell::new(0);
        let result = publish_capture_with_flush(
            &path,
            |file| {
                assert_eq!(phase.get(), 0);
                capture_deadline(deadline, || clock.get())?;
                file.write_all(b"complete")?;
                phase.set(1);
                Ok(())
            },
            |file| {
                assert_eq!(phase.get(), 1);
                file.flush()?;
                clock.set(deadline);
                phase.set(2);
                Ok(())
            },
            || {
                assert_eq!(phase.get(), 2);
                capture_deadline(deadline, || clock.get())
            },
        );
        let published = path.exists();
        let count = fs::read_dir(&dir).unwrap().count();
        fs::write(&path, b"previous").unwrap();
        let existing = publish_capture_checked(
            &path,
            |file| file.write_all(b"complete"),
            || capture_deadline(deadline, || clock.get()),
        );
        let preserved = fs::read(&path).unwrap();
        let remaining = fs::read_dir(&dir).unwrap().count();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(!published);
        assert_eq!(count, 0);
        assert_eq!(existing.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(preserved, b"previous");
        assert_eq!(remaining, 1);
    }

    #[test]
    fn classify_surface_faults_and_limit_reconfiguration() {
        use CurrentSurfaceTexture::*;
        assert_eq!(
            surface_recovery(&Timeout, false),
            Ok(SurfaceRecovery::Retry)
        );
        assert_eq!(
            surface_recovery(&Occluded, false),
            Ok(SurfaceRecovery::Retry)
        );
        assert_eq!(
            surface_recovery(&Outdated, false),
            Ok(SurfaceRecovery::Configure)
        );
        for (status, reason) in [
            (Lost, "lost"),
            (Outdated, "still_outdated"),
            (Validation, "validation"),
        ] {
            let error = surface_recovery(&status, true).unwrap_err();
            assert_eq!(error["code"], "surface");
            assert_eq!(error["stage"], "acquire");
            assert_eq!(error["reason"], reason);
        }
    }

    #[test]
    fn readback_faults_share_deadline_and_discard_late_callback() {
        let soon = || Instant::now() + Duration::from_secs(1);
        assert_eq!(
            wait_readback(
                soon(),
                |_| Err(()),
                |_| -> std::result::Result<std::result::Result<(), ()>, _> {
                    panic!("poll failed")
                }
            )
            .unwrap_err()["stage"],
            "poll"
        );
        let timeout = wait_readback(
            soon(),
            |_| Ok::<_, ()>(()),
            |_| Err::<std::result::Result<(), ()>, _>(mpsc::RecvTimeoutError::Timeout),
        );
        assert_eq!(timeout.unwrap_err()["stage"], "callback");
        let mapping = wait_readback(soon(), |_| Ok::<_, ()>(()), |_| Ok(Err(())));
        assert_eq!(mapping.unwrap_err()["stage"], "map");

        let deadline = Instant::now() + Duration::from_millis(5);
        let (tx, rx) = mpsc::channel();
        let start = Instant::now();
        let expired = wait_readback(
            deadline,
            |_| {
                while Instant::now() < deadline {
                    std::thread::yield_now();
                }
                Ok::<_, ()>(())
            },
            |_| rx.try_recv().map_err(|_| mpsc::RecvTimeoutError::Timeout),
        );
        assert_eq!(expired.unwrap_err()["stage"], "callback");
        drop(rx);
        assert!(
            tx.send(Ok::<_, ()>(())).is_err(),
            "late callback has no consumer"
        );
        assert!(start.elapsed() >= Duration::from_millis(4));
        assert_eq!(
            wait_readback(soon(), |_| Ok::<_, ()>(()), |_| Ok(Ok::<_, ()>(()))),
            Ok(())
        );
    }

    #[test]
    fn gpu_fault_queue_consumes_first_error_once() {
        let (send, errors) = mpsc::sync_channel(1);
        send.try_send("device lost".into()).unwrap();
        assert!(send.try_send("duplicate".into()).is_err());
        assert_eq!(check_graphics_errors(&errors).unwrap_err()["code"], "gpu");
        assert!(check_graphics_errors(&errors).is_ok());
    }

    #[test]
    fn indexed_mesh_validates_before_upload() {
        let face = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
        let mut mesh = super::indexed::Primitive::from_faces(&vec![face; 1025]).unwrap();
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.indices.len(), 3075);
        assert_eq!(mesh.bounds().unwrap(), [[0., 0., 0.], [1., 1., 0.]]);
        mesh.indices[0] = 3;
        assert!(mesh.validate().is_err());
        let reverse = [face[0], face[2], face[1]];
        let split = super::indexed::Primitive::from_faces(&[face, reverse]).unwrap();
        assert_eq!(split.vertices.len(), 6);
    }

    #[test]
    fn thin_triangle_normal_uses_existing_padding() {
        let mut doc: Value =
            serde_json::from_str(include_str!("../../examples/scenes/pyramids.json")).unwrap();
        let mut face = [[0., 0., 0.], [999., 998.9375, 0.], [999.0625, 999., 0.]];
        for direction in [1., -1.] {
            for _ in 0..3 {
                doc["state"]["meshes"][0]["triangles"] = json!([face]);
                let runtime = Runtime::read(doc.to_string().as_bytes()).unwrap();
                let (_, bytes) = Geometry::prepare(&runtime.state);
                assert_eq!(bytes.len(), 48);
                let n: [f32; 3] = std::array::from_fn(|i| {
                    f32::from_le_bytes(bytes[i * 16 + 12..i * 16 + 16].try_into().unwrap())
                });
                assert_eq!(n, [0., 0., direction]);
                face.rotate_left(1);
            }
            face.swap(1, 2);
        }
    }

    #[test]
    fn shared_instances_batch_without_duplicating_vertices() {
        assert_eq!(scene_bytes(100, 5056).unwrap(), 5056);
        assert!(scene_bytes(100, 5055).is_err());
        assert!(scene_bytes(usize::MAX, u64::MAX).is_err());
        let mut scene = crate::runtime::Runtime::read(
            &include_bytes!("../../examples/scenes/pyramids.json")[..],
        )
        .unwrap()
        .state;
        let template = scene.objects[0].clone();
        for count in [0, 32, 33, 100] {
            scene.objects = (0..count)
                .map(|i| {
                    let mut obj = template.clone();
                    obj.id = format!("instance{i}");
                    obj
                })
                .collect();
            let (geometry, bytes) = Geometry::prepare(&scene);
            assert_eq!(geometry.draws.len(), if count == 0 { 1 } else { 2 });
            assert_eq!(geometry.triangles, count * 6);
            assert_eq!(bytes.len(), if count == 0 { 0 } else { 288 });
        }
    }

    #[test]
    fn pack_only_referenced_meshes_and_preserve_object_order() {
        let mut scene: Value =
            serde_json::from_str(include_str!("../../examples/scenes/pyramids.json")).unwrap();
        let state = &mut scene["state"];
        let mut second = state["meshes"][0].clone();
        second["id"] = json!("single");
        second["triangles"].as_array_mut().unwrap().truncate(1);
        state["meshes"].as_array_mut().unwrap().push(second.clone());
        second["id"] = json!("unused");
        state["meshes"].as_array_mut().unwrap().push(second);
        let objects = state["objects"].as_array_mut().unwrap();
        let mut cube = objects[0].clone();
        cube["id"] = json!("cube");
        cube.as_object_mut().unwrap().remove("mesh");
        objects.insert(1, cube);
        let mut obj = objects[0].clone();
        obj["id"] = json!("end");
        obj["mesh"] = json!("single");
        objects.push(obj);
        let runtime = Runtime::read(scene.to_string().as_bytes()).unwrap();
        let (g, bytes) = Geometry::prepare(&runtime.state);
        assert_eq!(
            g.draws,
            [
                (0..3, 0..1),
                (0..18, 1..2),
                (39..75, 0..1),
                (0..18, 3..4),
                (18..21, 4..5)
            ]
        );
        assert_eq!(bytes.len(), 21 * 16);
        assert_eq!(g.triangles, 25);
        assert_eq!(runtime.state.assets(true)[2]["status"], "loaded");
    }
}
