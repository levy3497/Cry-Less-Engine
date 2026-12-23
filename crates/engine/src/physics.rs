//! Physics is derived from the objects: `Shape` and `Pos` plus one of `Solid`,
//! `Body`, `Walker` or `Sensor` make a collider, and so does `Terrain`. Run after
//! the game's systems.

use crate::{Id, Pos, Rotation, Shape, Terrain, World};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::query::{ShapeCastOptions, cast_shapes, contact, intersection_test};
use rapier3d::parry::shape::HeightFieldFlags;
use rapier3d::parry::utils::Array2;
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const WALKER_MASS: f32 = 80.0;
const GROUND_PROBE: f32 = 0.003;
const MAX_FALL: f32 = 100.0;
/// Objects put side by side may be this deep in one another.
const TOUCH: f32 = 0.01;
/// So may objects that already met: a landing or a push goes this deep for a moment.
const CRASH: f32 = 0.2;
/// The highest step a `Walker` goes up without jumping.
pub(crate) const STEP: f32 = 0.3;
/// Bodies and walkers stop at this distance from the origin, on each axis.
pub(crate) const EDGE: f32 = 1000.0;

/// Others collide with it. The game may move it, and walkers on top go along.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Solid;

/// Falls, turns and is pushed around. Mass in kilograms.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Body {
    pub mass: f32,
    pub friction: f32,
    /// How much it bounces, from 0 to 1.
    pub restitution: f32,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            mass: 10.0,
            friction: 0.5,
            restitution: 0.0,
        }
    }
}

/// A character: the game sets `velocity` in units per second; the engine adds
/// gravity, stops it at walls, goes up steps of up to 0.3, pushes bodies and
/// reports `grounded`. To jump,
/// set a positive `velocity[1]` while grounded.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Walker {
    pub velocity: [f32; 3],
    pub grounded: bool,
}

/// Blocks nothing; `World::touching` says who is inside it.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Sensor;

/// What `World::ray` found.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Hit {
    pub id: Id,
    pub distance: f32,
    pub point: [f32; 3],
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Walker,
    Body,
    Sensor,
    Solid,
}

/// What an object collides as.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Form {
    Shape(Shape),
    Terrain(Terrain),
}

struct Made {
    handle: RigidBodyHandle,
    collider: ColliderHandle,
    kind: Kind,
    form: Form,
    /// Last seen; different ones mean that the game moved the object.
    pos: [f32; 3],
    turn: [f32; 3],
    /// Where the last step started.
    before: Pose,
}

/// A solid that the game moved in this step.
struct Mover {
    collider: ColliderHandle,
    from: Pose,
    to: Pose,
}

#[derive(Default)]
pub(crate) struct Physics {
    rapier: PhysicsWorld,
    made: BTreeMap<Id, Made>,
    pub(crate) touching: BTreeMap<Id, Vec<Id>>,
}

pub(crate) fn kind(w: &World, id: Id) -> Option<Kind> {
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

fn array(v: Vector) -> [f32; 3] {
    [v.x, v.y, v.z]
}

// Explicit arrays keep the engine's math crate independent of Rapier's.
fn pose(pos: [f32; 3], turn: [f32; 3]) -> Pose {
    let [x, y, z, w] = Rotation(turn).quat().to_array();
    Pose::from_parts(vector(pos), rapier3d::math::Rotation::from_xyzw(x, y, z, w))
}

pub(crate) fn step(w: &mut World) {
    let mut p = std::mem::take(&mut w.physics);
    let movers = p.sync(w);
    for made in p.made.values_mut() {
        made.before = *p.rapier.bodies[made.handle].position();
    }
    p.walk(w, &movers);
    p.rapier.step();
    p.write_back(w);
    p.sense();
    w.physics = p;
}

/// Starts over from the components, for a world that was loaded. Rays and
/// `touching` answer at once.
pub(crate) fn rebuild(w: &mut World) {
    let mut p = Physics::default();
    p.sync(w);
    p.sense();
    w.physics = p;
}

impl Physics {
    /// Makes the rapier world match the objects, in creation order.
    fn sync(&mut self, w: &World) -> Vec<Mover> {
        let wanted: BTreeMap<Id, (Kind, Form, [f32; 3], [f32; 3])> = w
            .each::<Shape>()
            .into_iter()
            .filter_map(|(id, shape)| {
                let turn = w.get::<Rotation>(id).unwrap_or_default().0;
                let form = Form::Shape(shape);
                Some((id, (kind(w, id)?, form, w.get::<Pos>(id)?.0, turn)))
            })
            // After the shapes, so that a terrain replaces its object's shape.
            .chain(w.each().into_iter().filter_map(|(id, terrain)| {
                let form = Form::Terrain(terrain);
                Some((id, (Kind::Solid, form, w.get::<Pos>(id)?.0, [0.0; 3])))
            }))
            .collect();
        let gone: Vec<Id> = self
            .made
            .iter()
            .filter(|(id, made)| {
                wanted
                    .get(id)
                    .is_none_or(|(kind, form, ..)| *kind != made.kind || *form != made.form)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(made) = self.made.remove(&id) {
                self.rapier.remove_body(made.handle);
            }
        }
        let mut movers = vec![];
        let mut fresh = vec![];
        for (id, (kind, form, pos, turn)) in wanted {
            let to = pose(pos, turn);
            if let Some(made) = self.made.get_mut(&id) {
                if made.pos != pos || made.turn != turn {
                    let body = &mut self.rapier.bodies[made.handle];
                    if kind == Kind::Solid {
                        movers.push(Mover {
                            collider: made.collider,
                            from: *body.position(),
                            to,
                        });
                    }
                    body.set_position(to, true);
                    // A body that left the world comes back at rest where it is put.
                    if !body.is_enabled() {
                        body.set_linvel(Vector::ZERO, true);
                        body.set_angvel(Vector::ZERO, true);
                        body.set_enabled(true);
                    }
                    (made.pos, made.turn) = (pos, turn);
                    fresh.push(made.collider);
                }
                continue;
            }
            let rigid = match kind {
                Kind::Walker => RigidBodyBuilder::kinematic_position_based(),
                Kind::Body => RigidBodyBuilder::dynamic()
                    .can_sleep(false)
                    .ccd_enabled(true),
                Kind::Sensor | Kind::Solid => RigidBodyBuilder::fixed(),
            };
            let mut collider = match form {
                Form::Terrain(terrain) => {
                    let heights = terrain.heights();
                    ColliderBuilder::heightfield_with_flags(
                        Array2::new(heights.side, heights.side, heights.values),
                        Vector::new(terrain.size, 1.0, terrain.size),
                        // A rolling body must not bump on the edges between triangles.
                        HeightFieldFlags::FIX_INTERNAL_EDGES,
                    )
                }
                Form::Shape(Shape::Box([x, y, z])) => {
                    ColliderBuilder::cuboid(x / 2.0, y / 2.0, z / 2.0)
                }
                Form::Shape(Shape::Sphere(r)) => ColliderBuilder::ball(r),
                Form::Shape(Shape::Capsule { radius, height }) => {
                    ColliderBuilder::capsule_y((height / 2.0 - radius).max(0.0), radius)
                }
            }
            .sensor(kind == Kind::Sensor);
            if let Some(body) = w.get::<Body>(id) {
                collider = collider
                    .mass(body.mass)
                    .friction(body.friction)
                    .restitution(body.restitution);
            }
            let (handle, collider) = self.rapier.insert(rigid.pose(to), collider);
            fresh.push(collider);
            let made = Made {
                handle,
                collider,
                kind,
                form,
                pos,
                turn,
                before: to,
            };
            self.made.insert(id, made);
        }
        // Walkers move before the solver step and must see these where they are now.
        let r = &mut self.rapier;
        r.bodies
            .propagate_modified_body_positions_to_colliders(&mut r.colliders);
        for collider in fresh {
            let aabb = r.colliders[collider].compute_aabb();
            r.broad_phase
                .set_aabb(&r.integration_parameters, collider, aabb);
        }
        movers
    }

    /// How far solids that moved take a walker: along when it stands on one, out
    /// of the way when it is now inside one, as far as the others allow.
    // shortcut: a walker squeezed against a wall overlaps; add a crush rule when
    // a game needs it.
    fn carry(
        &self,
        controller: &KinematicCharacterController,
        made: &Made,
        movers: &[Mover],
    ) -> Vector {
        let dt = self.rapier.integration_parameters.dt;
        let shape = self.rapier.colliders[made.collider].shape();
        let start = self.rapier.bodies[made.handle].position();
        let mut current = *start;
        for mover in movers {
            let solid = self.rapier.colliders[mover.collider].shape();
            let rides = cast_shapes(
                &current,
                Vector::new(0.0, -2.0 * GROUND_PROBE, 0.0),
                shape,
                &mover.from,
                Vector::ZERO,
                solid,
                ShapeCastOptions::with_max_time_of_impact(1.0),
            )
            .is_ok_and(|hit| hit.is_some_and(|h| h.normal2.y > 0.5));
            let pushes = intersection_test(&current, shape, &mover.to, solid)
                .is_ok_and(|hit| hit.intersecting);
            if !(rides || pushes) {
                continue;
            }
            let others = |handle: ColliderHandle, _: &Collider| handle != mover.collider;
            let filter = QueryFilter::default()
                .exclude_rigid_body(made.handle)
                .exclude_sensors()
                .predicate(&others);
            let moved = controller.move_shape(
                dt,
                &self.rapier.query_pipeline_with_filter(filter),
                shape,
                &current,
                mover.to.translation - mover.from.translation,
                |_| {},
            );
            current.translation += moved.translation;
        }
        current.translation - start.translation
    }

    fn walk(&mut self, w: &mut World, movers: &[Mover]) {
        let dt = self.rapier.integration_parameters.dt;
        let gravity = self.rapier.gravity.y;
        let controller = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.001),
            snap_to_ground: None,
            autostep: Some(CharacterAutostep {
                max_height: CharacterLength::Absolute(STEP),
                min_width: CharacterLength::Absolute(0.1),
                // Those are pushed instead.
                include_dynamic_bodies: false,
            }),
            ..Default::default()
        };
        for (id, made) in &self.made {
            let Some(mut walker) = w.get::<Walker>(*id) else {
                continue;
            };
            let mut start = *self.rapier.bodies[made.handle].position();
            start.translation += self.carry(&controller, made, movers);
            let [x, fall, z] = &mut walker.velocity;
            let resting = walker.grounded && *fall <= 0.0;
            let rise = if resting {
                // At rest a probe keeps contact with the ground.
                *fall = 0.0;
                -GROUND_PROBE
            } else {
                *fall = (*fall + gravity * dt).max(-MAX_FALL);
                *fall * dt
            };
            let filter = QueryFilter::default()
                .exclude_rigid_body(made.handle)
                .exclude_sensors();
            let shape = self.rapier.colliders[made.collider].shared_shape().clone();
            let mut hits = vec![];
            let queries = self.rapier.query_pipeline_with_filter(filter);
            let mut moved = controller.move_shape(
                dt,
                &queries,
                &*shape,
                &start,
                Vector::new(*x * dt, rise, *z * dt),
                |hit| hits.push(hit),
            );
            // Sweeps can miss an almost tangent contact. Rapier resolves residual
            // penetration when called at the candidate pose with zero movement.
            // A step that met no ground goes downhill: follow it, on any slope that
            // can be climbed, instead of hopping.
            let downhill = resting && moved.translation.y < -0.9 * GROUND_PROBE;
            let follow = if downhill { x.hypot(*z) * dt } else { 0.0 };
            let down = Vector::new(0.0, -follow, 0.0);
            let mut candidate = start;
            candidate.translation += moved.translation;
            moved.translation += controller
                .move_shape(dt, &queries, &*shape, &candidate, down, |_| {})
                .translation;
            let rising = *fall > 0.0;
            // A ceiling ends the rise, and the ground the fall.
            if moved.translation.y.abs() < rise.abs() * 0.5 {
                *fall = 0.0;
            }
            walker.grounded = !rising && moved.grounded;
            let next = start.translation + moved.translation;
            if next.abs().max_element() <= EDGE {
                self.rapier.bodies[made.handle].set_next_kinematic_translation(next);
            }
            let r = &mut self.rapier;
            let mut queries = r.broad_phase.as_query_pipeline_mut(
                r.narrow_phase.query_dispatcher(),
                &mut r.bodies,
                &mut r.colliders,
                filter,
            );
            controller.solve_character_collision_impulses(
                dt,
                &mut queries,
                &*shape,
                WALKER_MASS,
                &hits,
            );
            w.set(*id, walker);
        }
    }

    fn write_back(&mut self, w: &mut World) {
        for (id, made) in &mut self.made {
            if !matches!(made.kind, Kind::Walker | Kind::Body) {
                continue;
            }
            let body = &mut self.rapier.bodies[made.handle];
            let at = body.position();
            // A body leaving the world stays where it was, switched off.
            if !at.translation.is_finite() || at.translation.abs().max_element() > EDGE {
                body.set_position(made.before, false);
                body.set_enabled(false);
                continue;
            }
            made.pos = array(at.translation);
            w.set(*id, Pos(made.pos));
            if made.kind == Kind::Body && at.rotation != made.before.rotation {
                let q = at.rotation;
                let turn = Rotation::from_quat(glam::Quat::from_xyzw(q.x, q.y, q.z, q.w));
                made.turn = turn.0;
                w.set(*id, turn);
            }
        }
    }

    fn sense(&mut self) {
        self.touching.clear();
        for (id, sensor) in &self.made {
            if sensor.kind != Kind::Sensor {
                continue;
            }
            let area = &self.rapier.colliders[sensor.collider];
            let inside = self
                .made
                .iter()
                .filter(|(_, m)| matches!(m.kind, Kind::Walker | Kind::Body))
                .filter(|(_, m)| {
                    let mover = &self.rapier.colliders[m.collider];
                    let now = self.rapier.bodies[m.handle].position();
                    // Fast objects must not jump over a thin sensor.
                    intersection_test(now, mover.shape(), area.position(), area.shape())
                        .is_ok_and(|hit| hit.intersecting)
                        || cast_shapes(
                            &m.before,
                            now.translation - m.before.translation,
                            mover.shape(),
                            area.position(),
                            Vector::ZERO,
                            area.shape(),
                            ShapeCastOptions::with_max_time_of_impact(1.0),
                        )
                        .is_ok_and(|hit| hit.is_some_and(|h| h.time_of_impact > 0.0))
                })
                .map(|(id, _)| *id)
                .collect();
            self.touching.insert(*id, inside);
        }
    }

    /// Bodies switched off for leaving the world, until the game moves them.
    pub(crate) fn lost(&self) -> impl Iterator<Item = Id> {
        self.made
            .iter()
            .filter(|(_, made)| !self.rapier.bodies[made.handle].is_enabled())
            .map(|(id, _)| *id)
    }

    pub(crate) fn impulse(&mut self, id: Id, push: [f32; 3]) -> bool {
        match self.made.get(&id) {
            Some(made) if made.kind == Kind::Body => {
                self.rapier.bodies[made.handle].apply_impulse(vector(push), true);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn ray(
        &self,
        from: [f32; 3],
        to: [f32; 3],
        radius: f32,
        ignore: Option<Id>,
    ) -> Option<Hit> {
        let origin = vector(from);
        let delta = vector(to) - origin;
        let length = delta.length();
        if length <= 0.0 || !length.is_finite() {
            return None;
        }
        let ray = Ray::new(origin, delta / length);
        let ball = (radius > 0.0).then(|| SharedShape::ball(radius));
        self.made
            .iter()
            .filter(|(id, made)| ignore != Some(**id) && made.kind != Kind::Sensor)
            .filter_map(|(id, made)| {
                let shape = self.rapier.colliders[made.collider].shape();
                let at = self.rapier.bodies[made.handle].position();
                let distance = match &ball {
                    None => shape.cast_ray(at, &ray, length, true)?,
                    Some(ball) => {
                        let start = Pose::from_translation(origin);
                        let options = ShapeCastOptions::with_max_time_of_impact(1.0);
                        cast_shapes(&start, delta, &**ball, at, Vector::ZERO, shape, options)
                            .ok()??
                            .time_of_impact
                            * length
                    }
                };
                Some((*id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, distance)| Hit {
                id,
                distance,
                point: array(ray.point_at(distance)),
            })
    }

    /// Pairs that are inside each other, and how deep. Two solids may cross. It reads
    /// the components, so it also answers before the first step.
    pub(crate) fn overlaps(w: &World) -> Vec<(Id, Id, f32)> {
        let mut now = Self::default();
        now.sync(w);
        let blocks: Vec<_> = now
            .made
            .iter()
            .filter(|(_, made)| made.kind != Kind::Sensor)
            .map(|(id, made)| {
                let stepped = w.physics.made.get(id).is_some_and(|m| m.pos == made.pos);
                let collider = &now.rapier.colliders[made.collider];
                (*id, made.kind, stepped, collider, collider.compute_aabb())
            })
            .collect();
        let mut found = vec![];
        for (i, (a, kind, stepped, one, near)) in blocks.iter().enumerate() {
            for (b, other_kind, other_stepped, other, far) in &blocks[i + 1..] {
                if (*kind, *other_kind) == (Kind::Solid, Kind::Solid) || !near.intersects(far) {
                    continue;
                }
                let limit = if *stepped && *other_stepped {
                    CRASH
                } else {
                    TOUCH
                };
                let (at, to) = (one.position(), other.position());
                let hit = contact(at, one.shape(), to, other.shape(), 0.0);
                if let Ok(Some(hit)) = hit
                    && hit.dist < -limit
                {
                    found.push((*a, *b, -hit.dist));
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, Name};
    use serde_json::json;

    fn run(game: &mut Game, steps: u32) {
        game.handle(&json!({"op": "step", "n": steps}));
    }

    fn floor(w: &mut World) {
        w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([40.0, 1.0, 40.0]), Solid));
    }

    fn person(w: &mut World, at: [f32; 3], velocity: [f32; 3]) -> Id {
        let shape = Shape::Capsule {
            radius: 0.3,
            height: 1.8,
        };
        let walker = Walker {
            velocity,
            grounded: false,
        };
        w.spawn((Name("person".into()), Pos(at), shape, walker))
    }

    #[test]
    fn a_walker_pushes_a_body_and_a_blow_turns_it() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 2.0]);
            w.spawn((Pos([0.0, 0.5, 2.0]), Shape::Box([1.0; 3]), Body::default()));
        });
        let id = Id(3);
        run(&mut g, 90);
        let pushed = g.world.get::<Pos>(id).unwrap().0;
        assert!(pushed[2] > 2.5, "{pushed:?}");
        assert!(g.world.impulse(id, [20.0, 60.0, 0.0]));
        assert!(!g.world.impulse(Id(1), [1.0; 3]), "a solid ignores it");
        run(&mut g, 20);
        let thrown = g.world.get::<Pos>(id).unwrap().0;
        assert!(thrown[1] > 0.8 && thrown[0] > 0.3, "{thrown:?}");
    }

    #[test]
    fn a_jump_leaves_the_ground_ends_at_a_ceiling_and_lands() {
        let top = |ceiling: bool| {
            let mut g = Game::new().setup(move |w| {
                floor(w);
                person(w, [0.0, 0.9, 0.0], [0.0; 3]);
                if ceiling {
                    w.spawn((Pos([0.0, 2.5, 0.0]), Shape::Box([4.0, 1.0, 4.0]), Solid));
                }
            });
            run(&mut g, 5);
            let mut walker = g.world.get::<Walker>(Id(2)).unwrap();
            assert!(walker.grounded);
            walker.velocity[1] = 5.0;
            g.world.set(Id(2), walker);
            let (mut top, mut airborne) = (0.0f32, 0);
            for _ in 0..90 {
                run(&mut g, 1);
                top = top.max(g.world.get::<Pos>(Id(2)).unwrap().0[1]);
                airborne += u32::from(!g.world.get::<Walker>(Id(2)).unwrap().grounded);
            }
            assert!(g.world.get::<Walker>(Id(2)).unwrap().grounded);
            (top, airborne)
        };
        let (open, under) = (top(false), top(true));
        assert!(open.0 > 2.0 && open.1 > 50, "{open:?}");
        // The rise ends at the ceiling instead of holding the walker against it.
        assert!(under.0 < 1.11 && under.1 < 20, "{under:?}");
    }

    #[test]
    fn a_walker_climbs_stairs_and_small_edges_but_not_a_tall_one() {
        // Steps of this height, each 0.5 deep, then back down on the other side.
        let walk = |rise: f32, count: usize| {
            let mut g = Game::new().setup(move |w| {
                floor(w);
                for i in 1..=count {
                    let (top, half) = (rise * i as f32, 1.0 + (count - i) as f32 * 0.5);
                    let size = [4.0, top, half * 2.0];
                    w.spawn((Pos([0.0, top / 2.0, 5.0]), Shape::Box(size), Solid));
                }
                person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
            });
            let id = Id(count as u64 + 2);
            let mut top = 0.0f32;
            for _ in 0..240 {
                run(&mut g, 1);
                top = top.max(g.world.get::<Pos>(id).unwrap().0[1] - 0.9);
            }
            let [_, y, z] = g.world.get::<Pos>(id).unwrap().0;
            (top, y - 0.9, z)
        };
        for (rise, count) in [(0.04, 1), (0.2, 5), (0.29, 4)] {
            let (top, end, z) = walk(rise, count);
            let height = rise * count as f32;
            assert!((top - height).abs() < 0.05, "{rise}: reached {top}");
            assert!(z > 10.0 && end.abs() < 0.02, "{rise}: ended at {end} {z}");
        }
        let (top, _, z) = walk(0.4, 1);
        assert!(top < 0.05 && z < 4.0, "{top} {z}");
    }

    #[test]
    fn a_moving_solid_carries_who_stands_on_it() {
        let mut g = Game::new()
            .setup(|w| {
                w.spawn((Pos([0.0, -0.5, 0.0]), Shape::Box([2.0, 1.0, 2.0]), Solid));
                person(w, [0.0, 0.9, 0.0], [0.0; 3]);
            })
            .tick(|w| {
                if w.tick() > 10 {
                    let Pos([x, y, z]) = w.get(Id(1)).unwrap();
                    // First flat, then also up.
                    let up = if w.tick() > 60 { 0.01 } else { 0.0 };
                    w.set(Id(1), Pos([x + 0.05, y + up, z]));
                }
            });
        run(&mut g, 110);
        let [x, y, _] = g.world.get::<Pos>(Id(2)).unwrap().0;
        assert!((x - 5.0).abs() < 0.1 && (y - 1.4).abs() < 0.05, "{x} {y}");
    }

    #[test]
    fn a_body_that_left_the_world_comes_back_when_the_game_moves_it() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            w.spawn((Pos([0.0, 0.5, 0.0]), Shape::Box([1.0; 3]), Body::default()));
        });
        let id = Id(2);
        let warned = |g: &mut Game| {
            let seen = g.handle(&json!({"op": "describe"}));
            seen["warnings"].to_string().contains("left_world")
        };
        // Far beside the floor, just above the lower edge of the world.
        g.world.set(id, Pos([50.0, -990.0, 0.0]));
        run(&mut g, 120);
        let stopped = g.world.get::<Pos>(id).unwrap().0;
        assert!(warned(&mut g));
        run(&mut g, 5);
        assert_eq!(g.world.get::<Pos>(id).unwrap().0, stopped);
        g.world.set(id, Pos([0.0, 3.0, 0.0]));
        run(&mut g, 90);
        let [x, y, _] = g.world.get::<Pos>(id).unwrap().0;
        assert!(x.abs() < 0.01 && (y - 0.5).abs() < 0.05, "{x} {y}");
        assert!(!warned(&mut g));
    }

    #[test]
    fn a_fast_body_does_not_skip_a_thin_sensor_and_rays_find_the_nearest() {
        let mut g = Game::new().setup(|w| {
            let bullet = (Pos([0.0, 5.0, 0.0]), Shape::Sphere(0.1), Body::default());
            w.spawn(bullet);
            w.spawn((Pos([0.0, 5.0, 3.0]), Shape::Box([2.0, 2.0, 0.01]), Sensor));
            w.spawn((Pos([0.0, 5.0, 50.0]), Shape::Box([4.0, 4.0, 1.0]), Solid));
        });
        run(&mut g, 1);
        let see = |g: &Game, ignore| g.world.ray([0.0, 5.0, -5.0], [0.0, 5.0, 60.0], ignore);
        assert_eq!(see(&g, None).unwrap().id, Id(1));
        let wall = see(&g, Some(Id(1))).unwrap();
        assert_eq!(wall.id, Id(3), "a sensor does not block");
        assert!((wall.distance - 54.5).abs() < 0.01);
        g.world.impulse(Id(1), [0.0, 0.0, 1200.0]);
        let mut noticed = false;
        for _ in 0..5 {
            run(&mut g, 1);
            noticed |= g.world.touching(Id(2)) == [Id(1)];
        }
        assert!(noticed);
    }
}
