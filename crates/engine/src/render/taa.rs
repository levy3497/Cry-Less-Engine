//! The frames before, mixed with the one drawn now.

use glam::{Mat4, Vec3};
use std::cell::Cell;

/// How many places a pixel is sampled from before they repeat.
pub(super) const PLACES: u32 = 8;

pub(super) struct Taa {
    /// For a narrow scene and for a wide one, each prepared when first used.
    pipelines: [Option<wgpu::RenderPipeline>; 2],
    uniform: wgpu::Buffer,
    /// How many frames the history holds, and the view of the last one.
    frames: Cell<u32>,
    before: Cell<Mat4>,
}

/// The `n`th value of the Halton sequence, evenly spread from 0 to 1.
fn halton(mut n: u32, base: u32) -> f32 {
    let (mut part, mut value) = (1.0, 0.0);
    while n > 0 {
        part /= base as f32;
        value += part * (n % base) as f32;
        n /= base;
    }
    value
}

impl Taa {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            pipelines: Default::default(),
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 208,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            frames: Cell::new(0),
            before: Cell::new(Mat4::IDENTITY),
        }
    }

    pub fn forget(&self) {
        self.frames.set(0);
    }

    /// Which of the two history images this frame writes; the other holds the last.
    pub fn turn(&self) -> usize {
        self.frames.get() as usize % 2
    }

    /// `view` moved by the fraction of a pixel of this frame.
    pub fn aside(&self, view: Mat4, (width, height): (u32, u32)) -> Mat4 {
        let n = self.frames.get() % PLACES + 1;
        let x = (halton(n, 2) - 0.5) * 2.0 / width as f32;
        let y = (halton(n, 3) - 0.5) * 2.0 / height as f32;
        Mat4::from_translation(Vec3::new(x, y, 0.0)) * view
    }

    pub fn prepare(&mut self, device: &wgpu::Device, wide: bool, format: wgpu::TextureFormat) {
        self.pipelines[usize::from(wide)].get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("taa.wgsl"),
                source: wgpu::ShaderSource::Wgsl(super::shaders::source("taa.wgsl").into()),
            });
            super::post::pipeline(device, &module, "resolve", None, format)
        });
    }

    /// The pipeline and the values of this frame, which is then counted. `back`
    /// is of the view moved aside, `now` of the one that was not.
    pub fn next(
        &self,
        queue: &wgpu::Queue,
        wide: bool,
        back: Mat4,
        now: Mat4,
    ) -> Option<(&wgpu::RenderPipeline, &wgpu::Buffer)> {
        let pipeline = self.pipelines[usize::from(wide)].as_ref()?;
        let frames = self.frames.get();
        // The mean of all while they are few, so a still image settles fast.
        let part = (1.0 / (frames + 1) as f32).max(0.1);
        let mut data = back.to_cols_array().to_vec();
        data.extend(now.to_cols_array());
        data.extend(self.before.get().to_cols_array());
        data.extend([part, 0.0, 0.0, 0.0]);
        queue.write_buffer(&self.uniform, 0, &super::bytes(&data));
        self.before.set(now);
        self.frames.set(frames.wrapping_add(1));
        Some((pipeline, &self.uniform))
    }
}
