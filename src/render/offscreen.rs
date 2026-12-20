use super::*;

pub(super) struct Offscreen {
    device: Device,
    queue: Queue,
}

impl Offscreen {
    pub(super) fn new() -> Self {
        let mut desc = InstanceDescriptor::new_without_display_handle();
        desc.backends = match std::env::var("WGPU_BACKEND").as_deref() {
            Ok("dx12") => Backends::DX12,
            _ => Backends::VULKAN,
        };
        let instance = Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .expect("offscreen test requires a real or software adapter");
        eprintln!("Offscreen backend {:?}", adapter.get_info().backend);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        Self { device, queue }
    }

    pub(super) fn render(&self, state: &State, size: Resolution) -> Vec<u8> {
        let layout = FrameLayout::new(size).unwrap();
        let device = &self.device;
        let format = TextureFormat::Rgba8Unorm;
        let scene = ScenePass::new(device, &self.queue, state, format).unwrap();
        Uniforms::new(state, None).write_changes(state, false, layout.aspect, |offset, bytes| {
            self.queue.write_buffer(&scene.uniform, offset, bytes);
        });
        let color = texture(
            device,
            layout.extent,
            format,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        );
        let depth = texture(
            device,
            layout.extent,
            TextureFormat::Depth24Plus,
            TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        scene.encode(&mut enc, &color, &depth, None);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: layout.readback_bytes,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            color.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(layout.padded_row),
                    ..Default::default()
                },
            },
            layout.extent,
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer
            .slice(..)
            .map_async(MapMode::Read, move |result| tx.send(result).unwrap());
        let timeout = Duration::from_secs(10);
        device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: Some(timeout),
            })
            .unwrap();
        rx.recv_timeout(timeout).unwrap().unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        layout.ppm(&mapped, false)
    }
}
