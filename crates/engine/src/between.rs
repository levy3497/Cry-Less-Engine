//! What a window draws between two steps. The game steps 60 times a second and a
//! screen may draw at another pace: places and the camera are drawn part of the way
//! from the step before to the last one, and put back before anything else reads them.

use crate::{Camera, Pos, World};

/// Farther than this in one step is a jump, drawn where it landed.
const JUMP: f32 = 4.0;

#[derive(Default)]
pub(crate) struct Between {
    /// By the number of the entity: looked up once for each object in a frame.
    places: Vec<Option<(hecs::Entity, [f32; 3])>>,
    camera: Option<Camera>,
    /// What `apply` changed, for `undo`.
    moved: Vec<(hecs::Entity, [f32; 3])>,
    held: Option<Camera>,
}

fn part(from: [f32; 3], to: [f32; 3], far: f32) -> [f32; 3] {
    if (0..3).any(|i| (to[i] - from[i]).abs() > JUMP) {
        return to;
    }
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * far)
}

impl Between {
    /// Notes where everything is, before a step moves it.
    pub fn remember(&mut self, world: &mut World) {
        self.places.clear();
        let places = world.ecs.query_mut::<(hecs::Entity, &Pos)>();
        for (entity, at) in places {
            let slot = entity.id() as usize;
            if slot >= self.places.len() {
                self.places.resize(slot + 1, None);
            }
            self.places[slot] = Some((entity, at.0));
        }
        self.camera = Some(world.camera);
    }

    /// Puts the world `far` of the way, 0 to 1, from what was noted to what is.
    /// Written past the change detection: the game did not move anything.
    pub fn apply(&mut self, world: &mut World, far: f32) {
        for (entity, at) in world.ecs.query_mut::<(hecs::Entity, &mut Pos)>() {
            // A number given again, to another entity, is a new object.
            let from = self.places.get(entity.id() as usize).copied().flatten();
            if let Some((_, from)) = from.filter(|&(was, from)| was == entity && from != at.0) {
                self.moved.push((entity, at.0));
                at.0 = part(from, at.0, far);
            }
        }
        if let Some(from) = self.camera {
            self.held = Some(world.camera);
            world.camera.eye = part(from.eye, world.camera.eye, far);
            world.camera.target = part(from.target, world.camera.target, far);
        }
    }

    pub fn undo(&mut self, world: &mut World) {
        for (entity, at) in self.moved.drain(..) {
            if let Ok(mut place) = world.ecs.get::<&mut Pos>(entity) {
                place.0 = at;
            }
        }
        if let Some(camera) = self.held.take() {
            world.camera = camera;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawn_part_of_the_way_and_put_back() {
        let mut w = World::default();
        let walks = w.spawn((Pos([0.0; 3]),));
        let jumps = w.spawn((Pos([0.0; 3]),));
        let mut between = Between::default();
        between.remember(&mut w);
        w.set(walks, Pos([1.0, 0.0, 0.0]));
        w.set(jumps, Pos([50.0, 0.0, 0.0]));
        between.apply(&mut w, 0.25);
        assert_eq!(w.get::<Pos>(walks), Some(Pos([0.25, 0.0, 0.0])));
        assert_eq!(w.get::<Pos>(jumps), Some(Pos([50.0, 0.0, 0.0])));
        between.undo(&mut w);
        assert_eq!(w.get::<Pos>(walks), Some(Pos([1.0, 0.0, 0.0])));
    }
}
