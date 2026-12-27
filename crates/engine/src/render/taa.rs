//! The frames before, mixed with the one drawn now.

use glam::{Mat4, Vec3};
use std::cell::Cell;

/// How many places a pixel is sampled from before they repeat.
pub(super) const PLACES: u32 = 8;

/// The part of the screen that `World::render_scale` draws along each side.
pub(super) fn part(scale: f32) -> f32 {
    match scale > 0.0 && scale < 1.0 {
        true => scale.max(0.25),
        false => 1.0,
    }
}

/// A smaller scene takes more frames to sample every pixel of the screen.
pub(super) fn places(scale: f32) -> u32 {
    let part = part(scale);
    ((PLACES as f32 / (part * part)).ceil() as u32).min(64)
}

pub(super) struct Taa {
    /// For a narrow scene and for a wide one, as large as the screen or smaller,
    /// each prepared when first used.
    pipelines: [[Option<wgpu::RenderPipeline>; 2]; 2],
    uniform: wgpu::Buffer,
    /// How many frames the history holds, and how far the last one was drawn to the
    /// side, as a part of the image.
    frames: Cell<u32>,
    jitter: Cell<[f32; 2]>,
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
                size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            frames: Cell::new(0),
            jitter: Cell::new([0.0; 2]),
        }
    }

    pub fn forget(&self) {
        self.frames.set(0);
    }

    /// Which of the two history images this frame writes; the other holds the last.
    pub fn turn(&self) -> usize {
        self.frames.get() as usize % 2
    }

    /// `view` moved by the fraction of a pixel of this frame, of an image of `size`
    /// that repeats after `places` frames.
    pub fn aside(&self, view: Mat4, (width, height): (u32, u32), places: u32) -> Mat4 {
        let n = self.frames.get() % places + 1;
        let x = (halton(n, 2) - 0.5) * 2.0 / width as f32;
        let y = (halton(n, 3) - 0.5) * 2.0 / height as f32;
        self.jitter.set([x * 0.5, y * -0.5]);
        Mat4::from_translation(Vec3::new(x, y, 0.0)) * view
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        wide: bool,
        upscale: bool,
        format: wgpu::TextureFormat,
    ) {
        self.pipelines[usize::from(wide)][usize::from(upscale)].get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("taa.wgsl"),
                source: wgpu::ShaderSource::Wgsl(super::shaders::source("taa.wgsl").into()),
            });
            let entry = if upscale { "upscale" } else { "resolve" };
            super::post::pipeline(device, &module, entry, None, format)
        });
    }

    /// The pipeline and the values of this frame, which is then counted. `ratio` is
    /// of the pixels of the screen to those of the scene, along a side.
    pub fn next(
        &self,
        queue: &wgpu::Queue,
        wide: bool,
        ratio: f32,
    ) -> Option<(&wgpu::RenderPipeline, &wgpu::Buffer)> {
        let upscale = usize::from(ratio > 1.0);
        let pipeline = self.pipelines[usize::from(wide)][upscale].as_ref()?;
        let frames = self.frames.get();
        // The mean of all while they are few, so a still image settles fast.
        let part = (1.0 / (frames + 1) as f32).max(0.1);
        let [x, y] = self.jitter.get();
        let data = [part, ratio, 0.0, 0.0, x, y, 0.0, 0.0];
        queue.write_buffer(&self.uniform, 0, &super::bytes(&data));
        self.frames.set(frames.wrapping_add(1));
        Some((pipeline, &self.uniform))
    }
}
