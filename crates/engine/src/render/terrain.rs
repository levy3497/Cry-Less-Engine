//! Terrains in the scene, and their meshes on the GPU.

use super::scene::instance;
use super::{INSTANCE_FLOATS, buffer};
use crate::describe::View;
use crate::{Color, Id, Pos, Terrain, World};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;

/// A terrain; the renderer keeps its mesh.
pub(super) struct Land {
    id: Id,
    terrain: Terrain,
    instance: u32,
    visible: bool,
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
        let size = Vec3::new(terrain.size, terrain.height, terrain.size);
        let middle = Vec3::from(at) + Vec3::Y * terrain.height / 2.0;
        let visible = camera.sees(middle, size.length() / 2.0);
        count[usize::from(!visible)] += 1;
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

/// The mesh of each terrain and what it was made from.
#[derive(Default)]
pub(super) struct Lands(BTreeMap<Id, (Terrain, wgpu::Buffer)>);

impl Lands {
    /// Remakes only the meshes of terrains that changed.
    pub fn update(&mut self, device: &wgpu::Device, world: &World, lands: &[Land]) {
        self.0
            .retain(|id, (made, _)| world.get::<Terrain>(*id) == Some(*made));
        for land in lands {
            self.0.entry(land.id).or_insert_with(|| {
                let mesh = buffer(device, &land.terrain.mesh(), wgpu::BufferUsages::VERTEX);
                (land.terrain, mesh)
            });
        }
    }

    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        lands: &[Land],
        camera: bool,
        skin: &wgpu::BindGroup,
    ) {
        for land in lands.iter().filter(|l| l.visible || !camera) {
            pass.set_bind_group(1, skin, &[]);
            pass.set_vertex_buffer(0, self.0[&land.id].1.slice(..));
            let count = land.terrain.cells * land.terrain.cells * 6;
            pass.draw(0..count, land.instance..land.instance + 1);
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
            let buffers = camera.0.lands.0.values().map(|l| l.1.clone());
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
