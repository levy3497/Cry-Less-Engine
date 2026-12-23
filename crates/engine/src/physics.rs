//! Physics is derived from the objects: `Shape` and `Pos` plus one of `Solid`,
//! `Body`, `Walker` or `Sensor` make a collider. Run after the game's systems.

use crate::{Id, Pos, Shape, World};
use rapier3d::control::KinematicCharacterController;
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Never moves; others collide with it. Floors and walls.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Solid;

/// Falls and is pushed around.
// shortcut: rotation is locked while objects have no orientation to draw.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Body;

/// A character: the game sets `velocity` in units per second; the engine adds
/// gravity, stops it at walls and reports `grounded`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Walker {
    pub velocity: [f32; 3],
    pub grounded: bool,
}

/// Blocks nothing; `World::touching` says who is inside it.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Sensor;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Walker,
    Body,
    Sensor,
    Solid,
}

struct Made {
    handle: RigidBodyHandle,
    collider: ColliderHandle,
    kind: Kind,
    shape: Shape,
    /// The `Pos` last seen; a different one means the game moved the object.
    pos: [f32; 3],
}

#[derive(Default)]
pub(crate) struct Physics {
    rapier: PhysicsWorld,
    made: BTreeMap<Id, Made>,
    pub(crate) touching: BTreeMap<Id, Vec<Id>>,
}

fn kind(w: &World, id: Id) -> Option<Kind> {
    if w.get::<Walker>(id).is_some() {
        Some(Kind::Walker)
    } else if w.get::<Body>(id).is_some() {
        Some(Kind::Body)
    } else if w.get::<Sensor>(id).is_some() {
        Some(Kind::Sensor)
    } else {
        w.get::<Solid>(id).map(|_| Kind::Solid)
    }
}

fn vector([x, y, z]: [f32; 3]) -> Vector {
    Vector::new(x, y, z)
}

pub(crate) fn step(w: &mut World) {
    let mut p = std::mem::take(&mut w.physics);
    p.sync(w);
    p.walk(w);
    p.rapier.step();
    p.write_back(w);
    p.sense();
    w.physics = p;
}

impl Physics {
    /// Makes the rapier world match the objects, in creation order.
    fn sync(&mut self, w: &World) {
        let wanted: BTreeMap<Id, (Kind, Shape, [f32; 3])> = w
            .each::<Shape>()
            .into_iter()
            .filter_map(|(id, shape)| Some((id, (kind(w, id)?, shape, w.get::<Pos>(id)?.0))))
            .collect();
        let gone: Vec<Id> = self
            .made
            .iter()
            .filter(|(id, made)| {
                wanted
                    .get(id)
                    .is_none_or(|(kind, shape, _)| *kind != made.kind || *shape != made.shape)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(made) = self.made.remove(&id) {
                self.rapier.remove_body(made.handle);
            }
        }
        for (id, (kind, shape, pos)) in wanted {
            if let Some(made) = self.made.get_mut(&id) {
                if made.pos != pos {
                    made.pos = pos;
                    self.rapier.bodies[made.handle].set_translation(vector(pos), true);
                }
                continue;
            }
            let body = match kind {
                Kind::Walker => RigidBodyBuilder::kinematic_position_based(),
                Kind::Body => RigidBodyBuilder::dynamic().lock_rotations(),
                Kind::Sensor | Kind::Solid => RigidBodyBuilder::fixed(),
            };
            let collider = match shape {
                Shape::Box([x, y, z]) => ColliderBuilder::cuboid(x / 2.0, y / 2.0, z / 2.0),
                Shape::Sphere(r) => ColliderBuilder::ball(r),
            };
            let (handle, collider) = self.rapier.insert(
                body.translation(vector(pos)),
                collider.sensor(kind == Kind::Sensor),
            );
            let made = Made {
                handle,
                collider,
                kind,
                shape,
                pos,
            };
            self.made.insert(id, made);
        }
    }

    fn walk(&mut self, w: &mut World) {
        let dt = self.rapier.integration_parameters.dt;
        let controller = KinematicCharacterController::default();
        for (id, made) in &self.made {
            let Some(mut walker) = w.get::<Walker>(*id) else {
                continue;
            };
            walker.velocity[1] += self.rapier.gravity.y * dt;
            let filter = QueryFilter::default()
                .exclude_rigid_body(made.handle)
                .exclude_sensors();
            let body = &self.rapier.bodies[made.handle];
            let moved = controller.move_shape(
                dt,
                &self.rapier.query_pipeline_with_filter(filter),
                self.rapier.colliders[made.collider].shape(),
                body.position(),
                vector(walker.velocity) * dt,
                |_| {},
            );
            walker.grounded = moved.grounded;
            if moved.grounded {
                walker.velocity[1] = walker.velocity[1].max(0.0);
            }
            let next = body.translation() + moved.translation;
            self.rapier.bodies[made.handle].set_next_kinematic_translation(next);
            w.set(*id, walker);
        }
    }

    fn write_back(&mut self, w: &mut World) {
        for (id, made) in &mut self.made {
            if matches!(made.kind, Kind::Walker | Kind::Body) {
                let at = self.rapier.bodies[made.handle].translation();
                made.pos = [at.x, at.y, at.z];
                w.set(*id, Pos(made.pos));
            }
        }
    }

    fn sense(&mut self) {
        let ids: HashMap<ColliderHandle, Id> = self
            .made
            .iter()
            .filter(|(_, m)| matches!(m.kind, Kind::Walker | Kind::Body))
            .map(|(id, m)| (m.collider, *id))
            .collect();
        self.touching.clear();
        for (id, made) in &self.made {
            if made.kind != Kind::Sensor {
                continue;
            }
            let collider = &self.rapier.colliders[made.collider];
            let inside: BTreeSet<Id> = self
                .rapier
                .intersect_shape(
                    *collider.position(),
                    collider.shape(),
                    QueryFilter::default(),
                )
                .filter_map(|(other, _)| ids.get(&other).copied())
                .collect();
            self.touching.insert(*id, inside.into_iter().collect());
        }
    }
}
