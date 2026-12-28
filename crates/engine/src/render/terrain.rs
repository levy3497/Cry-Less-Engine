//! Terrains in the scene, and their meshes on the GPU.

use super::scene::instance;
use super::shadow::{CASCADES, Cascade, Lantern, PASSES};
use super::{INSTANCE_FLOATS, buffer};
use crate::describe::View;
use crate::terrain::{BLOCK, BLOCK_VERTICES, STEPS, block_indices};
use crate::{Color, Id, Pos, Terrain, World};
use glam::{Mat4, Vec3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::Range;
use wgpu::util::DeviceExt;

/// A terrain; the renderer keeps its mesh.
pub(super) struct Land {
    id: Id,
    terrain: Terrain,
    instance: u32,
    blocks: Vec<Block>,
}

impl Land {
    #[cfg(feature = "effects")]
    pub fn terrain(&self) -> &Terrain {
        &self.terrain
    }

    /// Everything that what this terrain casts in one pass depends on.
    pub fn hash_cast(&self, pass: usize, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        let t = &self.terrain;
        let floats = [t.size, t.height, t.hills, t.roughness].map(f32::to_bits);
        (self.id.0, t.seed, t.cells, t.octaves, floats).hash(h);
        t.map.as_ref().map(std::sync::Arc::as_ptr).hash(h);
        for (i, block) in self.blocks_in(Some(pass)) {
            (i, block.level).hash(h);
        }
    }

    /// The blocks that one pass draws, with their places in the mesh: that of the
    /// camera, or that of the shadows of one cascade.
    pub fn blocks_in(&self, cascade: Option<usize>) -> impl Iterator<Item = (usize, &Block)> {
        let blocks = self.blocks.iter().enumerate();
        blocks.filter(move |(_, b)| cascade.map_or(b.visible, |c| b.casts[c]))
    }
}

pub(super) struct Block {
    /// Whether the camera may see it.
    visible: bool,
    /// Which shadow maps it may shade.
    casts: [bool; PASSES],
    /// Which of `STEPS` it is drawn with, in every pass: else it shades itself.
    level: usize,
}

/// Halves the detail each time the distance doubles, from two blocks away.
fn level(distance: f32, side: f32) -> usize {
    [2.0, 4.0, 8.0]
        .iter()
        .filter(|far| distance > **far * side)
        .count()
}

/// Adds an instance for each terrain, and counts the visible and the hidden.
pub(super) fn gather(
    world: &World,
    camera: &View,
    (cascades, lanterns): (&[Cascade; CASCADES], &[Lantern]),
    // All of every terrain, whole, for the light probes.
    all: bool,
    count: &mut [usize; 2],
    instances: &mut Vec<f32>,
) -> Vec<Land> {
    let seconds = super::scene::moment(world, all);
    let mut lands = vec![];
    for (id, terrain) in world.each::<Terrain>() {
        #[cfg(feature = "physics")]
        if all && world.get::<crate::Body>(id).is_some() {
            continue;
        }
        if world.hides(id) {
            continue;
        }
        let Some(Pos(at)) = world.get(id) else {
            continue;
        };
        let side = terrain.size / terrain.cells as f32 * BLOCK as f32;
        let eye = Vec3::from(world.camera.eye) - Vec3::from(at);
        let block = |[low, high]: &[Vec3; 2]| {
            let middle = Vec3::from(at) + (*low + *high) / 2.0;
            let ball = (*high - *low).length() / 2.0;
            Block {
                visible: all || camera.sees(middle, ball),
                casts: std::array::from_fn(|i| match cascades.get(i) {
                    Some(cascade) => cascade.catches(middle, ball),
                    None => lanterns
                        .get(i - CASCADES)
                        .is_some_and(|l| l.catches(None, middle, ball)),
                }),
                level: if world.detail > 0.0 && !all {
                    level(eye.distance(eye.max(*low).min(*high)), side)
                } else {
                    0
                },
            }
        };
        let blocks: Vec<Block> = terrain.blocks().iter().map(block).collect();
        count[usize::from(!blocks.iter().any(|b| b.visible))] += 1;
        lands.push(Land {
            id,
            terrain,
            instance: (instances.len() / INSTANCE_FLOATS) as u32,
            blocks,
        });
        let Color([r, g, b]) = world.get(id).unwrap_or(Color([1.0; 3]));
        let finish = world.finish_at(world.get(id).unwrap_or_default(), seconds);
        let place = Mat4::from_translation(at.into());
        instance(instances, place, [r, g, b, 0.0], finish, true, 0.0);
    }
    lands
}

/// What `describe` tells of the blocks, if there is any terrain.
pub(super) fn count(lands: &[Land]) -> Option<Value> {
    if lands.is_empty() {
        return None;
    }
    let blocks = || lands.iter().flat_map(|l| &l.blocks);
    let drawn = blocks().filter(|b| b.visible).count();
    let ranges = block_indices().1;
    let levels: Vec<Value> = (0..STEPS.len())
        .filter_map(|level| {
            let seen = |b: &&Block| b.visible && b.level == level;
            let blocks = blocks().filter(seen).count();
            let triangles = blocks * ranges[level].len() / 3;
            let told = json!({"step": STEPS[level], "blocks": blocks, "triangles": triangles});
            (blocks > 0).then_some(told)
        })
        .collect();
    let culled = blocks().count() - drawn;
    Some(json!({"drawn": drawn, "culled": culled, "levels": levels}))
}

#[derive(Default)]
pub(super) struct Lands {
    /// The mesh of each terrain and what it was made from.
    made: BTreeMap<Id, (Terrain, wgpu::Buffer)>,
    /// The triangles of any block, and which of them each level draws.
    indices: Option<(wgpu::Buffer, [Range<u32>; 4])>,
}

impl Lands {
    /// Remakes only the meshes of terrains that changed.
    pub fn update(&mut self, device: &wgpu::Device, world: &World, lands: &[Land]) {
        self.made
            .retain(|id, (made, _)| world.get::<Terrain>(*id).as_ref() == Some(made));
        for land in lands {
            self.indices.get_or_insert_with(|| {
                let (indices, levels) = block_indices();
                let bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes,
                    usage: wgpu::BufferUsages::INDEX,
                });
                (buffer, levels)
            });
            self.made.entry(land.id).or_insert_with(|| {
                let mesh = buffer(device, &land.terrain.mesh(), wgpu::BufferUsages::VERTEX);
                (land.terrain.clone(), mesh)
            });
        }
    }

    /// Draws what the pass of the camera, or of one cascade, needs.
    pub fn draw<'a>(
        &self,
        pass: &mut wgpu::RenderPass,
        lands: &[Land],
        cascade: Option<usize>,
        skin: impl Fn(u32) -> &'a wgpu::BindGroup,
    ) {
        let Some((indices, levels)) = &self.indices else {
            return;
        };
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
        for land in lands {
            pass.set_bind_group(1, skin(land.instance), &[]);
            pass.set_vertex_buffer(0, self.made[&land.id].1.slice(..));
            for (i, block) in land.blocks_in(cascade) {
                let first = (i * BLOCK_VERTICES) as i32;
                let level = levels[block.level].clone();
                pass.draw_indexed(level, first, land.instance..land.instance + 1);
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
            let png = camera.png(w, 64, 64, &[]).unwrap();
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
    fn no_sky_shows_between_levels_of_detail() {
        let mut steps = std::collections::BTreeSet::new();
        for (eye, target) in [
            ([-100.0, 90.0, 5.0], [0.0, 10.0, 0.0]),
            ([-180.0, 210.0, 5.0], [0.0, 10.0, 0.0]),
            ([5.0, 90.0, 100.0], [0.0, 10.0, 0.0]),
        ] {
            let world = world(|w| {
                w.camera.eye = eye;
                w.camera.target = target;
                w.camera.fov_degrees = 20.0;
                w.sky.background = [1.0, 0.0, 1.0];
                // Sharp hills, so that the levels differ by metres.
                let land = Terrain {
                    size: 256.0,
                    cells: 256,
                    height: 40.0,
                    hills: 20.0,
                    ..Terrain::default()
                };
                w.spawn((Pos::default(), land));
            });
            let frame = (EDGE, EDGE);
            let told = crate::describe::describe(&world, &json!({}), frame, &mut None).unwrap();
            let blocks = &told["terrain_blocks"];
            let levels = blocks["levels"].as_array().unwrap();
            assert!(levels.len() > 1, "one level has no cracks: {levels:?}");
            let sum = |key| levels.iter().map(|l| l[key].as_u64().unwrap()).sum::<u64>();
            assert_eq!(sum("blocks"), blocks["drawn"].as_u64().unwrap());
            assert!(sum("triangles") < sum("blocks") * 2304);
            steps.extend(levels.iter().map(|l| l["step"].as_u64().unwrap()));
            let holes = pixels(&world).iter().filter(|p| **p == SKY).count();
            assert_eq!(holes, 0, "from {eye:?}");
        }
        assert!(steps.len() >= 3, "{steps:?}");
    }

    #[test]
    fn a_cascade_leaves_out_the_blocks_that_shade_nothing_in_it() {
        let mut w = world(|w| {
            w.camera.eye = [-100.0, 10.0, -100.0];
            w.camera.target = [-90.0, 0.0, -90.0];
            let (size, cells) = (512.0, 256);
            let land = Terrain {
                size,
                cells,
                ..Terrain::default()
            };
            w.spawn((Pos::default(), land));
        });
        let count = |w: &World| {
            let scene = Scene::new(w, (EDGE, EDGE), &mut Default::default());
            let blocks = [0, 1, 2].map(|c| scene.lands[0].blocks_in(Some(c)).count());
            (blocks, scene.shadows)
        };
        let ([near, middle, far], shadows) = count(&w);
        assert!(
            0 < near && near < middle && middle < far && far < 64,
            "{near} {middle} {far}"
        );
        // The last two maps are off without what asks for them.
        assert_eq!(shadows, [1, 1, 1, 0, 0]);
        // Another country.
        w.set(Id(1), Pos([5000.0, 0.0, 0.0]));
        assert_eq!(count(&w), ([0; 3], [0; 5]));
    }

    #[test]
    fn detail_falls_with_the_distance() {
        let at = |distance| level(distance, 32.0);
        assert_eq!([0.0, 64.0, 65.0, 128.0].map(at), [0, 0, 1, 1]);
        assert_eq!([129.0, 256.0, 257.0, 1e9].map(at), [2, 2, 3, 3]);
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
            let scene = Scene::new(&world, (EDGE, EDGE), &mut Default::default());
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
