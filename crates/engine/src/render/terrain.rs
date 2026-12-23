//! Terrains in the scene, and their meshes on the GPU.

use super::scene::instance;
use super::{INSTANCE_FLOATS, buffer};
use crate::describe::View;
use crate::terrain::{BLOCK_VERTICES, block_indices};
use crate::{Color, Id, Pos, Terrain, World};
use glam::{Mat4, Vec3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;

/// A terrain; the renderer keeps its mesh.
pub(super) struct Land {
    id: Id,
    terrain: Terrain,
    instance: u32,
    /// Which of its blocks the camera may see.
    visible: Vec<bool>,
}

/// Adds an instance for each terrain, and counts the visible and the hidden.
pub(super) fn gather(
    world: &World,
    camera: &View,
    count: &mut [usize; 2],
    instances: &mut Vec<f32>,
) -> Vec<Land> {
    let mut lands = vec![];
    for (id, terrain) in world.each::<Terrain>() {
        let Some(Pos(at)) = world.get(id) else {
            continue;
        };
        let sees = |[low, high]: &[Vec3; 2]| {
            let middle = Vec3::from(at) + (*low + *high) / 2.0;
            camera.sees(middle, (*high - *low).length() / 2.0)
        };
        let visible: Vec<bool> = terrain.blocks().iter().map(sees).collect();
        count[usize::from(!visible.contains(&true))] += 1;
        lands.push(Land {
            id,
            terrain,
            instance: (instances.len() / INSTANCE_FLOATS) as u32,
            visible,
        });
        let Color([r, g, b]) = world.get(id).unwrap_or(Color([1.0; 3]));
        let finish = world.get(id).unwrap_or_default();
        let place = Mat4::from_translation(at.into());
        instance(instances, place, [r, g, b, 0.0], finish, true, 0.0);
    }
    lands
}

/// What `describe` tells of the blocks, if there is any terrain.
pub(super) fn count(lands: &[Land]) -> Option<Value> {
    let blocks = || lands.iter().flat_map(|l| &l.visible);
    let drawn = blocks().filter(|v| **v).count();
    (!lands.is_empty()).then(|| json!({"drawn": drawn, "culled": blocks().count() - drawn}))
}

#[derive(Default)]
pub(super) struct Lands {
    /// The mesh of each terrain and what it was made from.
    made: BTreeMap<Id, (Terrain, wgpu::Buffer)>,
    /// The triangles of any block, and how many indices they have.
    indices: Option<(wgpu::Buffer, u32)>,
}

impl Lands {
    /// Remakes only the meshes of terrains that changed.
    pub fn update(&mut self, device: &wgpu::Device, world: &World, lands: &[Land]) {
        self.made
            .retain(|id, (made, _)| world.get::<Terrain>(*id) == Some(*made));
        for land in lands {
            self.indices.get_or_insert_with(|| {
                let indices = block_indices();
                let bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes,
                    usage: wgpu::BufferUsages::INDEX,
                });
                (buffer, indices.len() as u32)
            });
            self.made.entry(land.id).or_insert_with(|| {
                let mesh = buffer(device, &land.terrain.mesh(), wgpu::BufferUsages::VERTEX);
                (land.terrain, mesh)
            });
        }
    }

    /// The camera pass leaves out the blocks that it cannot see; they still cast.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        lands: &[Land],
        camera: bool,
        skin: &wgpu::BindGroup,
    ) {
        let Some((indices, count)) = &self.indices else {
            return;
        };
        pass.set_bind_group(1, skin, &[]);
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
        for land in lands {
            pass.set_vertex_buffer(0, self.made[&land.id].1.slice(..));
            for (i, visible) in land.visible.iter().enumerate() {
                if *visible || !camera {
                    let first = (i * BLOCK_VERTICES) as i32;
                    pass.draw_indexed(0..*count, first, land.instance..land.instance + 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Material;
    use crate::render::Camera2Image;
    use crate::render::scene::Scene;
    use crate::render::tests::{EDGE, look, world};

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_terrain_is_drawn_and_remade_only_when_it_changes() {
        let mut w = world(|w| {
            w.spawn((Pos::default(), Terrain::default()));
        });
        let mut camera = Camera2Image::new().unwrap();
        let mut draw = |w: &World| {
            let png = camera.png(w, 64, 64).unwrap();
            let buffers = camera.0.lands.made.values().map(|l| l.1.clone());
            (png, buffers.collect::<Vec<_>>())
        };
        let first = draw(&w);
        assert_eq!(first, draw(&w));
        let seed = Terrain {
            seed: 2,
            ..Terrain::default()
        };
        w.set(Id(1), seed);
        let other = draw(&w);
        assert!(first.0 != other.0 && first.1 != other.1);
        w.despawn(Id(1));
        let empty = draw(&w);
        assert!(empty.0 != other.0 && empty.1.is_empty());
    }

    /// Every pixel of a frame that a terrain fills, over a sky that shows any hole.
    fn pixels(world: &World) -> [[u8; 3]; (EDGE * EDGE) as usize] {
        let edge = EDGE as usize;
        look(world, std::array::from_fn(|i| [i % edge, i / edge]))
    }

    const SKY: [u8; 3] = [255, 0, 255];

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn only_blocks_out_of_view_are_left_out() {
        let world = world(|w| {
            // Low over a corner, looking down and in: the ground fills the frame.
            w.camera.eye = [-60.0, 30.0, -60.0];
            w.camera.target = [-40.0, 0.0, -40.0];
            w.sky.background = [1.0, 0.0, 1.0];
            let (size, cells) = (256.0, 256);
            w.spawn((
                Pos::default(),
                Terrain {
                    size,
                    cells,
                    ..Terrain::default()
                },
            ));
        });
        let frame = (EDGE, EDGE);
        let request = json!({});
        let told = crate::describe::describe(&world, &request, frame, &mut None).unwrap();
        let [drawn, culled] =
            ["drawn", "culled"].map(|k| told["terrain_blocks"][k].as_u64().unwrap());
        assert_eq!(drawn + culled, 64);
        assert!((2..=24).contains(&drawn), "{drawn}");
        assert_eq!(told["drawn"], 1);
        assert!(!pixels(&world).contains(&SKY), "a hole in the ground");
    }

    #[test]
    #[ignore = "needs a GPU or a software Vulkan driver"]
    fn a_terrain_takes_a_material_and_shades_from_out_of_view() {
        let flat = |size| Terrain {
            size,
            cells: 4,
            height: 0.0,
            ..Terrain::default()
        };
        let ground = |finish: Material, roof: bool| {
            let world = world(|w| {
                w.camera.eye = [0.0, 6.0, -0.1];
                w.sky.sun = [1.0, 0.5, 0.0];
                w.spawn((Pos::default(), flat(20.0), finish));
                if roof {
                    w.spawn((Pos([6.0, 3.0, 0.0]), flat(4.0)));
                }
            });
            let scene = Scene::new(&world, (EDGE, EDGE));
            assert_eq!((scene.drawn, scene.culled), (1, usize::from(roof)));
            look(&world, [[50, 50]])[0]
        };
        let plain = Material::default();
        let (open, shaded) = (ground(plain, false), ground(plain, true));
        assert!(shaded[1] + 20 < open[1], "open {open:?}, shaded {shaded:?}");
        let glow = [0.0, 0.0, 1.0];
        assert_eq!(ground(Material { glow, ..plain }, false)[2], 255);
    }
}
