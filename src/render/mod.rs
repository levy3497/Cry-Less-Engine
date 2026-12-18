use crate::scene::{HEIGHT, Result, WIDTH, error};
use serde_json::{Value, json};
use std::{
    io::Write,
    sync::{Arc, mpsc},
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
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    group: BindGroup,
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

impl Renderer {
    pub fn new(win: Arc<Window>, backend: Option<&str>) -> Result<Self> {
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
        let (sender, errors) = mpsc::channel();
        let lost = sender.clone();
        device.set_device_lost_callback(move |reason, message| {
            let _ = lost.send(format!("{reason:?}: {message}"));
        });
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let _ = sender.send(e.to_string());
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
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(error("pipeline", e, "Check shader bindings"));
        }
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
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
            device,
            surface,
            queue: q,
            pipeline,
            group,
            format: cfg.format,
            display,
            adapter: info,
            errors,
        })
    }

    pub fn report(&self, frame: u32, capture: Option<&str>) -> Value {
        json!({"scene":"orbit","display":self.display,"backend":format!("{:?}",self.adapter.backend),
        "adapter":self.adapter.name,"device_type":format!("{:?}",self.adapter.device_type),
        "driver":self.adapter.driver,"frame":frame,"width":WIDTH,"height":HEIGHT,
        "camera":{"projection":"perspective","fov_y_degrees":40,"target":[0,0,0]},
        "mesh":{"triangles":12,"texture":[128,128]},
        "capture":capture.map(|path|json!({"path":path,"format":"ppm","frame":frame}))})
    }

    pub fn draw(&self, frame: &mut u32, capture: Option<&str>) -> Result<()> {
        let screen = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(s) | CurrentSurfaceTexture::Suboptimal(s) => s,
            status => {
                return Err(error(
                    "surface",
                    format!("{status:?}"),
                    "Check display or reopen window",
                ));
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
        // Draw the background first. Back-face culling suffices for a single convex cube.
        for dest in std::iter::once(&screen.texture).chain(output.iter()) {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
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
            pass.draw(0..39, *frame..*frame + 1);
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
        if let Ok(cause) = self.errors.try_recv() {
            return Err(error("gpu", cause, "Check graphics driver"));
        }
        if let (Some(buffer), Some(path)) = (readback, capture) {
            self.save(&buffer, path).map_err(|e| {
                error(
                    "capture",
                    e,
                    "Choose a new writable .ppm file and check GPU readback",
                )
            })?;
        }
        Ok(())
    }

    fn save(
        &self,
        buf: &Buffer,
        path: &str,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (tx, rx) = mpsc::channel();
        buf.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        let mut ppm = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
        for px in buf.slice(..).get_mapped_range()?.as_chunks::<4>().0 {
            if self.format == TextureFormat::Bgra8Unorm {
                ppm.extend([px[2], px[1], px[0]])
            } else {
                ppm.extend(&px[..3])
            }
        }

        std::fs::File::create_new(path)?.write_all(&ppm)?;
        Ok(())
    }
}
