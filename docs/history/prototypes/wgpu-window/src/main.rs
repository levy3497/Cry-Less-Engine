use serde_json::{Value, json};
use std::{process::exit, sync::Arc};
use wgpu::*;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

fn fail(code: &str, cause: impl std::fmt::Display, action: &str) -> ! {
    println!(
        "{}",
        json!({"ok":false,"code":code,"cause":cause.to_string(),"action":action})
    );
    exit(2)
}
struct Probe;
impl ApplicationHandler for Probe {
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let win = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title("Cry Less T0.2 GPU")
                        .with_inner_size(PhysicalSize::new(256, 192))
                        .with_resizable(false),
                )
                .unwrap_or_else(|e| fail("window", e, "Check display")),
        );
        let result =
            render(win).unwrap_or_else(|e| fail("render", e, "Check GPU and capture directory"));
        println!("{result}");
        events.exit();
    }
}
fn main() {
    let events = EventLoop::new().unwrap_or_else(|e| {
        fail(
            "display",
            e,
            "Check display server, WAYLAND_DISPLAY, XDG_RUNTIME_DIR and DISPLAY",
        )
    });
    events
        .run_app(&mut Probe)
        .unwrap_or_else(|e| fail("events", e, "Check window system"));
}
fn render(win: Arc<Window>) -> Result<Value, Box<dyn std::error::Error>> {
    use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    let display = match win.display_handle()?.as_raw() {
        RawDisplayHandle::Wayland(_) => "wayland",
        RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_) => "x11",
        RawDisplayHandle::Windows(_) => "windows",
        _ => "other",
    };
    let mut desc = InstanceDescriptor::new_with_display_handle(Box::new(win.clone()));
    desc.backends = match std::env::args().nth(1).as_deref() {
        Some("gl") => Backends::GL,
        Some("vk") => Backends::VULKAN,
        Some("dx12") => Backends::DX12,
        Some("none") => Backends::empty(),
        _ => Backends::all(),
    };
    let instance = Instance::new(desc);
    let surface = instance
        .create_surface(win.clone())
        .unwrap_or_else(|e| fail("surface", e, "Check backend and display"));
    let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .unwrap_or_else(|e| fail("adapter", e, "Check driver or select another backend"));
    let info = adapter.get_info();
    let (device, q) = pollster::block_on(adapter.request_device(&Default::default()))
        .unwrap_or_else(|e| fail("device", e, "Check device features"));
    let mut cfg = surface
        .get_default_config(&adapter, 256, 192)
        .ok_or("no surface configuration")?;
    cfg.format = surface
        .get_capabilities(&adapter)
        .formats
        .into_iter()
        .find(|f| matches!(f, TextureFormat::Rgba8Unorm | TextureFormat::Bgra8Unorm))
        .ok_or("no linear RGBA/BGRA")?;
    surface.configure(&device, &cfg);
    let size = Extent3d {
        width: 256,
        height: 192,
        depth_or_array_layers: 1,
    };
    let texture = |size, format, usage| {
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
    };
    let output = texture(
        size,
        cfg.format,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
    );
    let paint = texture(
        Extent3d {
            width: 2,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureFormat::Rgba8Unorm,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    q.write_texture(
        paint.as_image_copy(),
        &[255, 64, 0, 255, 0, 192, 255, 255],
        Default::default(),
        paint.size(),
    );
    let sampler = device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        ..Default::default()
    });
    let scope = device.push_error_scope(ErrorFilter::Validation);
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: if std::env::args().any(|a| a == "bad-shader") {
            ShaderSource::Wgsl("oops".into())
        } else {
            ShaderSource::Wgsl(
                r#"
    @group(0) @binding(0) var paint: texture_2d<f32>;
    @group(0) @binding(1) var s: sampler;
    @vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4f {
        let corners=array(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
        return vec4f(corners[i]*0.5,0,1);
    }
    @fragment fn fs(@builtin(position) p:vec4f)->@location(0) vec4f {
        return textureSample(paint,s,p.xy/vec2f(128,96)-vec2f(0.5));
    }"#
                .into(),
            )
        },
    });
    if let Some(e) = pollster::block_on(scope.pop()) {
        let info = pollster::block_on(module.get_compilation_info());
        let diagnostics:Vec<_>=info.messages.iter().map(|m|json!({"message":m.message,"line":m.location.as_ref().map(|l|l.line_number),"column":m.location.as_ref().map(|l|l.line_position)})).collect();
        println!(
            "{}",
            json!({"ok":false,"code":"shader","cause":e.to_string(),"diagnostics":diagnostics,"action":"Fix WGSL source"})
        );
        exit(2)
    };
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
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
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
    let buf = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 256 * 192 * 4,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    for frame in 1..=3 {
        let screen = match surface.get_current_texture() {
            CurrentSurfaceTexture::Success(s) | CurrentSurfaceTexture::Suboptimal(s) => s,
            e => return Err(format!("surface: {e:?}").into()),
        };
        let mut enc = device.create_command_encoder(&Default::default());
        for dest in [&screen.texture, &output] {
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
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..6, 0..1);
        }
        if frame == 3 {
            enc.copy_texture_to_buffer(
                output.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: TexelCopyBufferLayout {
                        bytes_per_row: Some(1024),
                        ..Default::default()
                    },
                },
                size,
            );
        }
        q.submit([enc.finish()]);
        win.pre_present_notify();
        q.present(screen);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..)
        .map_async(MapMode::Read, move |r| tx.send(r).unwrap());
    device.poll(PollType::wait_indefinitely())?;
    rx.recv()??;
    let mut ppm = b"P6\n256 192\n255\n".to_vec();
    for px in buf.slice(..).get_mapped_range()?.chunks_exact(4) {
        if cfg.format == TextureFormat::Bgra8Unorm {
            ppm.extend([px[2], px[1], px[0]])
        } else {
            ppm.extend(&px[..3])
        }
    }
    let rgb = &ppm[15..];
    let count = rgb.chunks_exact(3).filter(|p| *p != [0, 0, 0]).count();
    let sample = |x: usize| &rgb[(96 * 256 + x) * 3..(96 * 256 + x) * 3 + 3];
    if count != 12288 || sample(96)[0] < 200 || sample(160)[2] < 200 {
        return Err("incorrect pixels".into());
    }
    std::fs::write("gpu.ppm", &ppm)?;
    Ok(
        json!({"ok":true,"display":display,"device_type":format!("{:?}",info.device_type),"backend":format!("{:?}",info.backend),"adapter":info.name,"frame":3,"colored":count,"left":sample(96),"right":sample(160)}),
    )
}
