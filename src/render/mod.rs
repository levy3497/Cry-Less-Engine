use crate::runtime::{Camera, MAX_OBJECTS, Object, State, Transform, face_normal};
use crate::scene::{HEIGHT, Result, WIDTH, error};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use wgpu::*;
use winit::window::Window;

const SIZE: Extent3d = Extent3d {
    width: WIDTH,
    height: HEIGHT,
    depth_or_array_layers: 1,
};
const ROW: u32 = WIDTH * 4;
const _: () = assert!(ROW.is_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT));

pub(super) struct Renderer {
    pub window: Arc<Window>,
    surface: Surface<'static>,
    surface_config: SurfaceConfiguration,
    reconfigured: bool,
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    group: BindGroup,
    uniform: Buffer,
    uniforms: Uniforms,
    uniform_writes: u64,
    uniform_bytes: u64,
    geometry: Geometry,
    depth: TextureView,
    format: TextureFormat,
    display: &'static str,
    adapter: AdapterInfo,
    errors: mpsc::Receiver<String>,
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

// WGSL uniform layout: two camera vec4s, then three vec4s per object.
const SCENE_BYTES: u64 = (2 + 3 * MAX_OBJECTS) as u64 * 16;
fn vector(v: [f32; 3], w: f32) -> [u8; 16] {
    std::array::from_fn(|i| [v[0], v[1], v[2], w][i / 4].to_le_bytes()[i % 4])
}

fn encode_object(state: &State, obj: &Object, style: f32) -> [u8; 48] {
    let t = &obj.transform;
    let angles = t.rotation_degrees.map(f32::to_radians);
    // Project onto world Y using the shader's XYZ rotation. Buried
    // geometry must not cast a shadow on the upper side of the floor.
    let [x, y, z] = angles;
    let (sx, cx) = x.sin_cos();
    let (sy, cy) = y.sin_cos();
    let (sz, cz) = z.sin_cos();
    let row = [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx];
    let [u, v, w] = std::array::from_fn(|i| row[i] * t.scale[i]);
    let above = if let Some(id) = &obj.mesh {
        state
            .meshes
            .iter()
            .find(|m| m.id == *id)
            .expect("validated mesh")
            .triangles
            .iter()
            .flatten()
            .any(|&[a, b, c]| t.position[1] + a * u + b * v + c * w > -1.)
    } else {
        t.position[1] + u.abs() + v.abs() + w.abs() > -1.
    };
    [
        vector(t.position, if above { 1. } else { 0. }),
        vector(angles, style),
        vector(t.scale, 0.),
    ]
    .as_flattened()
    .try_into()
    .unwrap()
}

// Object slots and mesh references belong to Geometry for the lifetime of
// a renderer. Only camera values and per-slot presentation can change here.
struct Uniforms {
    camera: Option<Camera>,
    transforms: Vec<Transform>,
    game: bool,
    won: bool,
}

impl Uniforms {
    fn new(state: &State, game: bool) -> Self {
        Self {
            camera: None,
            transforms: state.objects.iter().map(|o| o.transform.clone()).collect(),
            game,
            won: false,
        }
    }

    fn write_changes(&mut self, state: &State, won: bool, mut write: impl FnMut(u64, &[u8])) {
        let eye = vector(state.camera.position, state.camera.fov_y_degrees);
        let count = state.objects.len() as f32;
        let target = vector(state.camera.target, if self.game { -count } else { count });
        let game = self.game;
        let style = |index| match (game, index, won) {
            (true, 0, true) => 3.,
            (true, 1, _) => 1.,
            (true, 2, _) => 2.,
            _ => 0.,
        };
        if let Some(camera) = self.camera {
            if camera.position != state.camera.position
                || camera.fov_y_degrees != state.camera.fov_y_degrees
            {
                write(0, &eye);
            }
            if camera.target != state.camera.target {
                write(16, &target);
            }
            for (i, obj) in state.objects.iter().enumerate() {
                if self.transforms[i] != obj.transform || (i == 0 && self.won != won) {
                    write(32 + i as u64 * 48, &encode_object(state, obj, style(i)));
                    self.transforms[i] = obj.transform.clone();
                }
            }
        } else {
            let mut initial = Vec::with_capacity(32 + 48 * state.objects.len());
            initial.extend(eye);
            initial.extend(target);
            for (i, obj) in state.objects.iter().enumerate() {
                initial.extend(encode_object(state, obj, style(i)));
            }
            write(0, &initial);
            for (saved, obj) in self.transforms.iter_mut().zip(&state.objects) {
                *saved = obj.transform.clone();
            }
        }

        self.won = won;
        self.camera = Some(state.camera);
    }
}

struct Geometry {
    // Instance zero selects the procedural floor and cubes. Mesh instances
    // address the original object slot plus one, preserving depth tie order.
    draws: Vec<(std::ops::Range<u32>, u32)>,
    bytes: usize,
    triangles: u32,
}

impl Geometry {
    fn prepare(state: &State) -> (Self, Vec<u8>) {
        let mut ranges = Vec::new();
        let mut count = 0;
        for mesh in &state.meshes {
            let start = count;
            if state
                .objects
                .iter()
                .any(|o| o.mesh.as_ref() == Some(&mesh.id))
            {
                count += mesh.triangles.len() as u32 * 3;
            }
            ranges.push(start..count);
        }
        let mut vertices = Vec::with_capacity(count as usize * 16);
        for (mesh, range) in state.meshes.iter().zip(&ranges) {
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
        let mut draws = vec![(0..3, 0)];
        let mut triangles = 0;
        for (index, object) in state.objects.iter().enumerate() {
            if let Some(id) = &object.mesh {
                let slot = state
                    .meshes
                    .iter()
                    .position(|m| m.id == *id)
                    .expect("validated mesh");
                let range = ranges[slot].clone();
                triangles += range.len() as u32 / 3;
                draws.push((range, index as u32 + 1));
            } else {
                let start = 3 + 36 * index as u32;
                let last = draws.last_mut().unwrap();
                if last.1 == 0 {
                    last.0.end += 36;
                } else {
                    draws.push((start..start + 36, 0));
                }
                triangles += 12;
            }
        }
        (
            Self {
                draws,
                bytes: vertices.len(),
                triangles,
            },
            vertices,
        )
    }
}

impl Renderer {
    pub fn new(win: Arc<Window>, backend: Option<&str>, state: &State, game: bool) -> Result<Self> {
        use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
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
        let (device, q) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| error("device", e, "Check device features"))?;
        let mut cfg = surface
            .get_default_config(&adapter, WIDTH, HEIGHT)
            .ok_or_else(|| error("surface", "No compatible surface", "Check driver"))?;
        if display != "wayland" {
            cfg.present_mode = PresentMode::Fifo;
        }
        cfg.format = surface
            .get_capabilities(&adapter)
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

        let paint = texture(
            &device,
            Extent3d {
                width: 128,
                height: 128,
                depth_or_array_layers: 1,
            },
            TextureFormat::Rgba8Unorm,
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
            source: ShaderSource::Wgsl(include_str!("cube.wgsl").into()),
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
                entry_point: None,
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: None,
                targets: &[Some(cfg.format.into())],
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
        let depth = texture(
            &device,
            SIZE,
            TextureFormat::Depth24Plus,
            TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let uniform = device.create_buffer(&BufferDescriptor {
            label: Some("scene"),
            size: SCENE_BYTES,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (geometry, vertices) = Geometry::prepare(state);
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
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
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
            window: win,
            uniform,
            uniforms: Uniforms::new(state, game),
            uniform_writes: 0,
            uniform_bytes: 0,
            geometry,
            depth,
            device,
            surface,
            format: cfg.format,
            surface_config: cfg,
            reconfigured: false,
            queue: q,
            pipeline,
            group,
            display,
            adapter: info,
            errors,
        })
    }

    pub fn report(&self, state: &State, frame: u32, capture: Option<&str>) -> Value {
        json!({
            "scene":state.id,"display":self.display,
            "backend":format!("{:?}",self.adapter.backend),
            "adapter":self.adapter.name,"device_type":format!("{:?}",self.adapter.device_type),
            "driver":self.adapter.driver,"frame":frame,"width":WIDTH,"height":HEIGHT,
            "assets":state.assets(self.uniforms.camera.is_some()),
            "uploads":{"uniform_writes":self.uniform_writes,"uniform_bytes":self.uniform_bytes,"mesh_bytes":self.geometry.bytes},
            "mesh":{"triangles":self.geometry.triangles,"draws_per_pass":self.geometry.draws.len(),"texture":[128,128]},
            "capture":capture.map(|path|json!({"path":path,"format":"ppm","frame":frame}))
        })
    }

    pub fn draw(
        &mut self,
        state: &State,
        frame: &mut u32,
        won: bool,
        capture: Option<(&str, Instant)>,
    ) -> Result<bool> {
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
        let mut enc = self.device.create_command_encoder(&Default::default());
        let output = capture.map(|_| {
            texture(
                &self.device,
                SIZE,
                self.format,
                TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            )
        });
        self.upload(state, won);
        for dest in std::iter::once(&screen.texture).chain(output.iter()) {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth,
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
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            for (range, instance) in &self.geometry.draws {
                pass.draw(range.clone(), *instance..*instance + 1);
            }
        }

        let readback = output.map(|image| {
            let buffer = self.device.create_buffer(&BufferDescriptor {
                label: None,
                size: u64::from(ROW * HEIGHT),
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            enc.copy_texture_to_buffer(
                image.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: TexelCopyBufferLayout {
                        bytes_per_row: Some(ROW),
                        ..Default::default()
                    },
                },
                SIZE,
            );
            buffer
        });
        self.queue.submit([enc.finish()]);
        // Leave frame pacing to the swapchain rather than waiting on a second callback.
        self.queue.present(screen);
        *frame += 1;
        self.check_gpu()?;
        if let (Some(buffer), Some((path, deadline))) = (readback, capture) {
            self.save(&buffer, path, deadline)?;
        }
        Ok(true)
    }

    fn upload(&mut self, state: &State, won: bool) {
        if self.uniforms.game && self.uniforms.won != won {
            self.window.set_title(if won {
                "It Was Right There — You win! · R to restart"
            } else {
                crate::game::TITLE
            });
        }
        self.uniforms.write_changes(state, won, |offset, bytes| {
            self.queue.write_buffer(&self.uniform, offset, bytes);
            self.uniform_bytes += bytes.len() as u64;
            self.uniform_writes += 1;
        });
    }

    fn check_gpu(&self) -> Result<()> {
        check_graphics_errors(&self.errors)
    }

    fn save(&self, buf: &Buffer, path: &str, deadline: Instant) -> Result<()> {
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
        let mut ppm = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
        ppm.reserve_exact((WIDTH * HEIGHT * 3) as usize);
        for px in buf
            .slice(..)
            .get_mapped_range()
            .map_err(|_| readback_error("range"))?
            .as_chunks::<4>()
            .0
        {
            if self.format == TextureFormat::Bgra8Unorm {
                ppm.extend([px[2], px[1], px[0]])
            } else {
                ppm.extend(&px[..3])
            }
        }

        publish_capture(Path::new(path), |file| {
            file.write_all(&ppm)?;
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Capture deadline expired",
                ));
            }
            Ok(())
        })
        .map_err(|err| {
            let mut e = error(
                "capture",
                format!("Cannot save capture ({:?})", err.kind()),
                "Check destination permissions, space and file collisions",
            );
            e["stage"] = json!("file");
            e
        })?;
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

fn publish_capture(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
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
    let result = write(&mut file).and_then(|()| file.flush());
    drop(file);
    // A hard link publishes the completed bytes without replacing an existing name.
    let result = result.and_then(|()| fs::hard_link(&tmp, path));
    if fs::remove_file(&tmp).is_err() {
        let _ = writeln!(
            io::stderr().lock(),
            "Could not remove temporary capture file"
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;

    #[test]
    fn incremental_uniforms_match_a_fresh_upload() {
        let mut state = crate::game::scene().state;
        let original = state.clone();
        let mut updates = Uniforms::new(&state, true);
        let mut buffer = Vec::new();
        let mut writes = Vec::new();
        updates.write_changes(&state, false, |offset, bytes| {
            writes.push((offset, bytes.len()));
            buffer.extend_from_slice(bytes);
        });
        let initial = buffer.clone();
        assert_eq!(writes, [(0, 176)]);

        state.objects[0].transform.position[2] = 1.;
        state.camera.target[0] = 1.;
        writes.clear();
        updates.write_changes(&state, false, |offset, bytes| {
            writes.push((offset, bytes.len()));
            let i = offset as usize;
            buffer[i..i + bytes.len()].copy_from_slice(bytes);
        });
        assert_eq!(writes, [(16, 16), (32, 48)]);
        Uniforms::new(&state, true).write_changes(&state, false, |offset, bytes| {
            assert_eq!(offset, 0);
            assert_eq!(bytes, buffer);
        });
        updates.write_changes(&state, false, |_, _| panic!("unchanged frame"));
        updates.write_changes(&original, false, |offset, bytes| {
            let i = offset as usize;
            buffer[i..i + bytes.len()].copy_from_slice(bytes);
        });
        assert_eq!(buffer, initial);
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
            [(0..3, 0), (0..18, 1), (39..75, 0), (0..18, 3), (18..21, 4)]
        );
        assert_eq!(bytes.len(), 21 * 16);
        assert_eq!(g.triangles, 25);
        assert_eq!(runtime.state.assets(true)[2]["status"], "loaded");
    }
}
