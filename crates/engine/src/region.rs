//! Pieces of the world that are there only near the camera, so that what is in
//! memory does not grow with the size of the map.

use crate::{Game, Id, Stage, World};
use serde::{Deserialize, Serialize};

/// The region an object belongs to: it is removed when the camera leaves it.
/// Take it off with `World::remove` to keep an object.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Region(pub String);

/// A region is left this much farther than it is entered, so that standing at
/// its edge does not build it again and again.
const LEFT: f32 = 1.25;

impl Game {
    /// A piece of the world. When `camera.target` is within `radius` of `center`,
    /// `build` runs; when it goes farther, what it spawned is removed, along with
    /// the models that only it asked for. Nothing in it is saved as it was:
    /// `build` runs again, so keep in a global what has to be remembered.
    #[track_caller]
    pub fn region(
        mut self,
        name: &'static str,
        center: [f32; 3],
        radius: f32,
        mut build: impl FnMut(&mut World) + 'static,
    ) -> Self {
        assert!(radius > 0.0, "a region needs a radius");
        assert!(
            !self.regions.contains(&name),
            "two regions are called `{name}`"
        );
        if self.regions.is_empty() {
            self = self.register::<Region>();
            // What was saved of a region is built anew.
            self = self.on_load(|w| {
                let members = w.ecs.query_mut::<(hecs::Entity, &Region)>();
                let members: Vec<_> = members.into_iter().map(|(e, _)| e).collect();
                let ids: Vec<Id> = members.into_iter().filter_map(|e| w.named(e)).collect();
                for id in ids {
                    w.despawn(id);
                }
            });
        }
        self.regions.push(name);
        // The object that says the region is built.
        let mut mark: Option<Id> = None;
        self.system(Stage::Input, move |w| {
            let built = mark.is_some_and(|id| w.get::<Region>(id).is_some_and(|r| r.0 == name));
            let from = glam::Vec3::from(w.camera.target).distance(center.into());
            if !built && from <= radius {
                mark = Some(w.build_region(name, &mut build));
            } else if built && from > radius * LEFT {
                w.drop_region(name);
            }
        })
    }
}

impl World {
    fn build_region(&mut self, name: &str, build: &mut dyn FnMut(&mut World)) -> Id {
        let mark = self.spawn((Region(name.to_owned()),));
        let first = mark.0 + 1;
        let asked = self.parts.files.count();
        build(self);
        let spawned: Vec<Id> = (first..=self.next).map(Id).collect();
        for id in spawned {
            if let Some(entity) = self.ids.get(&id) {
                let _ = self.ecs.insert_one(*entity, Region(name.to_owned()));
                self.changes
                    .wrote(std::any::TypeId::of::<Region>(), id, true);
            }
        }
        self.regional_files(asked);
        self.finish_loading();
        mark
    }

    fn drop_region(&mut self, name: &str) {
        let members = self.ecs.query_mut::<(hecs::Entity, &Region)>();
        let members: Vec<_> = members
            .into_iter()
            .filter(|(_, region)| region.0 == name)
            .map(|(entity, _)| entity)
            .collect();
        let ids: Vec<Id> = members.into_iter().filter_map(|e| self.named(e)).collect();
        for id in ids {
            self.despawn(id);
        }
        self.unload_unused_regional();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;

    fn play(game: &mut Game, x: f32) {
        game.world.camera.target = [x, 0.0, 0.0];
        game.step();
    }

    fn count(game: &Game) -> usize {
        game.world.ids.len()
    }

    #[test]
    fn only_what_is_near_is_in_the_world() {
        let row = |w: &mut World| {
            for _ in 0..3 {
                w.spawn((Pos::default(),));
            }
        };
        let mut game = Game::empty().region("west", [0.0; 3], 10.0, row).region(
            "east",
            [100.0, 0.0, 0.0],
            10.0,
            row,
        );
        play(&mut game, 0.0);
        // The mark and its three.
        assert_eq!(count(&game), 4);
        play(&mut game, 0.0);
        assert_eq!(count(&game), 4, "built once");
        play(&mut game, 11.0);
        assert_eq!(count(&game), 4, "not left at the edge");
        play(&mut game, 50.0);
        assert_eq!(count(&game), 0);
        play(&mut game, 100.0);
        assert_eq!(count(&game), 4);
    }

    #[test]
    fn a_model_that_only_a_region_asked_for_leaves_memory_with_it() {
        let root = std::env::temp_dir().join(format!("cle-region-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let glb = include_bytes!("../fixtures/clips.glb");
        let [own, shared] = ["own.glb", "shared.glb"].map(|name| {
            let path = root.join(name).display().to_string();
            std::fs::write(&path, glb).unwrap();
            path
        });
        let mut game = Game::new();
        game.world.model_file(&shared);
        game.world.finish_loading();
        let asked = [own.clone(), shared.clone()];
        let mut game = game.region("far", [0.0; 3], 10.0, move |w| {
            for name in &asked {
                let model = w.model_file(name);
                w.spawn((Pos::default(), model));
            }
        });
        let loaded = |game: &Game| game.world.parts.models.iter().flatten().count();
        for _ in 0..2 {
            play(&mut game, 0.0);
            assert_eq!(loaded(&game), 2);
            play(&mut game, 50.0);
            assert_eq!(loaded(&game), 1, "only its own");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_loaded_game_builds_its_regions_anew() {
        let root = std::env::temp_dir().join(format!("cle-region-save-{}", std::process::id()));
        let row = |w: &mut World| {
            w.spawn((Pos::default(),));
        };
        let mut game = Game::new()
            .saves("test")
            .region("west", [0.0; 3], 10.0, row);
        game.store.place = crate::save::Place::Folder(Some(root.clone()));
        play(&mut game, 0.0);
        game.world.save("a");
        play(&mut game, 0.0);
        play(&mut game, 50.0);
        assert_eq!(count(&game), 0);
        game.world.load("a");
        play(&mut game, 50.0);
        assert_eq!(count(&game), 0, "what was saved of it is gone");
        play(&mut game, 0.0);
        assert_eq!(count(&game), 2);
        assert_eq!(game.world.save_error(), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
