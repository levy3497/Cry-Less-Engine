//! The marks of `Decal`, as `render.wgsl` reads them.

use super::tiles::tiles;
use crate::model::Image;
use crate::{Color, Decal, Id, Opacity, Picture, Pos, Rotation, Spot, World};
use glam::{Mat4, Vec3};
use std::sync::{Arc, Weak};
use wgpu::util::DeviceExt;

/// The side of each picture on the GPU, and how many there may be beside the disk;
/// each drawing of a `load_sheet` is one.
// shortcut: all pictures become this size; keep one texture each when a game needs
// sharper or more of them.
const SIDE: u32 = 256;
const PICTURES: usize = 255;

#[derive(Default)]
pub(super) struct Decals {
    /// The pictures in the layers, the disk before them. Held weakly, so that
    /// no other picture takes the address of one of them.
    made: Option<(Vec<Weak<Image>>, wgpu::TextureView)>,
}

/// A white disk with a soft rim, for a mark without a picture.
fn disk() -> Image {
    let rgba = (0..SIDE * SIDE)
        .flat_map(|i| {
            let at = |v: u32| (v as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            let away = at(i % SIDE).hypot(at(i / SIDE));
            let alpha = ((1.0 - away) * 8.0).clamp(0.0, 1.0);
            [255, 255, 255, (alpha * 255.0) as u8]
        })
        .collect();
    Image {
        width: SIDE,
        height: SIDE,
        rgba,
    }
}

/// The picture at the size of a layer, each texel from the nearest four.
fn sized(image: &Image) -> Image {
    let (width, height) = (image.width as usize, image.height as usize);
    let mut rgba = vec![];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = |v: u32, size: usize| {
                let p = ((v as f32 + 0.5) / SIDE as f32 * size as f32 - 0.5).max(0.0);
                let low = (p as usize).min(size - 1);
                (low, (low + 1).min(size - 1), p.fract())
            };
            let ((left, right, a), (top, bottom, b)) = (at(x, width), at(y, height));
            for c in 0..4 {
                let read = |x: usize, y: usize| f32::from(image.rgba[(y * width + x) * 4 + c]);
                let over = read(left, top) * (1.0 - a) + read(right, top) * a;
                let under = read(left, bottom) * (1.0 - a) + read(right, bottom) * a;
                rgba.push((over * (1.0 - b) + under * b).round() as u8);
            }
        }
    }
    Image {
        width: SIDE,
        height: SIDE,
        rgba,
    }
}

/// For each frame: the layers, the marks, the list of the marks of each part of the
/// screen and, of each `Spot` with an image, its top and its layer.
pub(super) type Gathered = (wgpu::TextureView, Vec<f32>, Vec<u32>, Vec<(Id, [f32; 4])>);

/// The layer of what a picture shows now, which is 0 when it does not fit. All that it
/// may show takes a place, so that the layers are not made again at each drawing.
fn layer(world: &World, used: &mut Vec<usize>, picture: Picture) -> usize {
    let all = world.drawings(picture);
    if all.is_empty() {
        return 0;
    }
    let now = world.drawing(picture, super::scene::moment(world, false)) - all.start;
    let place = used.iter().position(|&one| one == all.start);
    let place = place.or_else(|| {
        (used.len() + all.len() <= PICTURES).then(|| {
            let place = used.len();
            used.extend(all);
            place
        })
    });
    place.map_or(0, |place| place + now + 1)
}

impl Decals {
    pub fn gather(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &World,
        view: Mat4,
    ) -> Gathered {
        let mut used: Vec<usize> = vec![];
        let (mut marks, mut balls) = (vec![], vec![]);
        for (id, mark) in world.each::<Decal>() {
            let Some(Pos(at)) = world.get(id) else {
                continue;
            };
            let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
            let size = Vec3::from(mark.size).abs().max(Vec3::splat(0.001));
            let Color([r, g, b]) = world.get(id).unwrap_or(Color([1.0; 3]));
            let alpha = world.get(id).map_or(1.0, |Opacity(a)| a.clamp(0.0, 1.0));
            let layer = mark.image.map_or(0, |image| layer(world, &mut used, image));
            let place = Mat4::from_scale_rotation_translation(size, turn, at.into());
            marks.extend(place.inverse().to_cols_array());
            marks.extend([r, g, b, alpha]);
            marks.push(layer as f32);
            marks.extend((turn * Vec3::Y).to_array());
            balls.push((Vec3::from(at), size.length() * 0.5));
        }
        let mut thrown = vec![];
        for (id, spot) in world.each::<Spot>() {
            let layer = spot.image.map_or(0, |image| layer(world, &mut used, image));
            let turn = world.get::<Rotation>(id).unwrap_or_default().quat();
            if layer > 0 {
                thrown.push((id, spot.top(turn).extend(layer as f32).to_array()));
            }
        }
        let same = self.made.as_ref().is_some_and(|(old, _)| {
            let now = used.iter().map(|&i| Arc::as_ptr(&world.pictures[i]));
            old.iter().map(Weak::as_ptr).eq(now)
        });
        if !same {
            let pictures = used.iter().map(|&i| sized(&world.pictures[i]));
            let layers: Vec<Image> = std::iter::once(disk()).chain(pictures).collect();
            let key = used.iter().map(|&i| Arc::downgrade(&world.pictures[i]));
            self.made = Some((key.collect(), array(device, queue, &layers)));
        }
        // A binding cannot be empty.
        marks.resize(marks.len().max(24), 0.0);
        let reaching = tiles(view, balls.into_iter());
        let layers = self.made.as_ref().expect("just made").1.clone();
        (layers, marks, reaching, thrown)
    }
}

/// The pictures as layers of one texture, with their smaller copies.
fn array(device: &wgpu::Device, queue: &wgpu::Queue, layers: &[Image]) -> wgpu::TextureView {
    let chains: Vec<(u32, Vec<u8>)> = layers.iter().map(crate::textures::mips).collect();
    let levels = chains[0].0;
    let texels: Vec<u8> = chains.into_iter().flat_map(|(_, texels)| texels).collect();
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: layers.len() as u32,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &texels,
    );
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
