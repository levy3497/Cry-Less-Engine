//! Physics is derived from the objects: `Shape` and `Pos` plus one of `Solid`,
//! `Body`, `Walker` or `Sensor` make a collider, and so does `Terrain`. Run after
//! the game's systems.

use crate::{Id, Pos, Rotation, Shape, Terrain, World};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::query::{
    DefaultQueryDispatcher, PersistentQueryDispatcher, ShapeCastOptions, cast_shapes, contact,
    intersection_test,
};
use rapier3d::parry::shape::HeightFieldFlags;
use rapier3d::parry::utils::Array2;
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const WALKER_MASS: f32 = 80.0;
const GROUND_PROBE: f32 = 0.003;
/// A walker touches what is this close: Rapier says `grounded` at this distance.
const WALKER_REACH: f32 = 0.051;
const MAX_FALL: f32 = 100.0;
/// Objects put side by side may be this deep in one another.
const PLACED_DEPTH: f32 = 0.01;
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Walker {
    pub velocity: [f32; 3],
    pub grounded: bool,
}

/// Blocks nothing; `World::touching` says who is inside it.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Sensor;

/// Who an object collides with: bits, 32 groups at most. Two objects see each
/// other only when the `mask` of each has a bit of the other's `group`. It holds for
/// solids, bodies, walkers, sensors, terrain and rays, and may change at any time.
/// A shot that goes through its team: `Groups { group: SHOT, mask: !TEAM }`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Groups {
    pub group: u32,
    pub mask: u32,
}

/// The same as an object without `Groups`: in the first group, collides with all.
impl Default for Groups {
    fn default() -> Self {
        Self {
            group: 1,
            mask: u32::MAX,
        }
    }
}

impl Groups {
    fn rapier(self) -> InteractionGroups {
        InteractionGroups::new(
            Group::from_bits_retain(self.group),
            Group::from_bits_retain(self.mask),
            InteractionTestMode::And,
        )
    }
}

/// What `World::contacts` found.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Contact {
    /// The other object.
    pub id: Id,
    /// How hard, in kilogram metres per second: the speed at which they met times the
    /// mass, or times `m1 * m2 / (m1 + m2)` when both can move. A `Walker` weighs
    /// 80 kg. Bounce and spin do not count.
    pub impulse: f32,
}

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
    /// Where the last step started, and how fast.
    before: Pose,
    speed: Vector,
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
    /// Pairs touching after the last step, both ways round.
    pairs: BTreeMap<(Id, Id), Touch>,
}

#[derive(Default)]
struct Touch {
    impulse: f32,
    /// They were not touching one step before.
    started: bool,
}

fn touch(pairs: &mut BTreeMap<(Id, Id), Touch>, a: Id, b: Id, impulse: f32) {
    for key in [(a, b), (b, a)] {
        let touch = pairs.entry(key).or_default();
        touch.impulse = touch.impulse.max(impulse);
    }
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

/// Numbers that the simulation can take; anything else would stop the game.
fn sane(w: &World, id: Id) -> bool {
    let finite = |v: [f32; 3]| v.iter().all(|v| v.is_finite());
    let size = |v: f32| v.is_finite() && v > 0.0;
    let shape = w.get::<Shape>(id).is_none_or(|shape| match shape {
        Shape::Box(sides) => sides.into_iter().all(size),
        Shape::Sphere(radius) => size(radius),
        Shape::Capsule { radius, height } => size(radius) && size(height),
    });
    let body = w
        .get::<Body>(id)
        .is_none_or(|b| size(b.mass) && b.friction.is_finite() && b.restitution.is_finite());
    shape
        && body
        && finite(w.get::<Pos>(id).unwrap_or_default().0)
        && finite(w.get::<Rotation>(id).unwrap_or_default().0)
}

pub(crate) fn check(w: &World, out: &mut Vec<Value>) {
    for &id in w.ids.keys() {
        let parts = [
            ("Walker", w.has::<Walker>(id)),
            ("Body", w.has::<Body>(id)),
            ("Sensor", w.has::<Sensor>(id)),
            ("Solid", w.has::<Solid>(id)),
        ];
        let parts: Vec<&str> = parts.iter().filter(|p| p.1).map(|p| p.0).collect();
        let Some(used) = parts.first() else {
            continue;
        };
        if parts.len() > 1 {
            out.push(json!({"code": "conflict", "id": id, "parts": parts, "used": used}));
        }
        if !w.has::<Pos>(id) {
            out.push(json!({"code": "no_position", "id": id}));
        }
        if !w.has::<Shape>(id) && !w.has::<Terrain>(id) {
            out.push(json!({"code": "no_shape", "id": id}));
        }
        let walker = w.get::<Walker>(id);
        if !sane(w, id) || walker.is_some_and(|k| !k.velocity.iter().all(|v| v.is_finite())) {
            out.push(json!({"code": "bad_value", "id": id}));
        }
        let turn = w.get::<Rotation>(id).unwrap_or_default().0;
        if walker.is_some() && (turn[0] != 0.0 || turn[2] != 0.0) {
            out.push(json!({"code": "tilted_walker", "id": id}));
        }
    }
}

pub(crate) fn step(w: &mut World) {
    let mut p = std::mem::take(&mut w.parts.physics);
    let movers = p.sync(w);
    for made in p.made.values_mut() {
        let body = &mut p.rapier.bodies[made.handle];
        (made.before, made.speed) = (*body.position(), body.linvel());
        if made.kind == Kind::Walker {
            // To one another they are solids while they walk: Rapier's controller goes
            // along with a kinematic body, at its speed of the previous step.
            body.set_body_type(RigidBodyType::Fixed, false);
        }
    }
    let dt = p.rapier.integration_parameters.dt;
    for mover in &movers {
        let id = Id(p.rapier.colliders[mover.collider].user_data as u64);
        if let Some(made) = p.made.get_mut(&id) {
            made.speed = (mover.to.translation - mover.from.translation) / dt;
        }
    }
    let pairs = p.walk(w, &movers);
    p.rapier.step();
    p.meet(pairs);
    p.write_back(w);
    let before = p.touching.clone();
    p.sense();
    w.parts.physics = p;
    w.tell_physics(&before);
}

/// Starts over from the components, for a world that was loaded. Rays and
/// `touching` answer at once.
pub(crate) fn rebuild(w: &mut World) {
    let mut p = Physics::default();
    p.sync(w);
    p.sense();
    w.parts.physics = p;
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
            .filter(|(id, _)| sane(w, *id))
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
            let groups = w.get::<Groups>(id).unwrap_or_default().rapier();
            if let Some(made) = self.made.get_mut(&id) {
                if self.rapier.colliders[made.collider].collision_groups() != groups {
                    self.rapier.colliders[made.collider].set_collision_groups(groups);
                }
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
                Kind::Walker => RigidBodyBuilder::kinematic_velocity_based(),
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
            .sensor(kind == Kind::Sensor)
            .collision_groups(groups)
            .user_data(id.0.into());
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
                speed: Vector::ZERO,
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
        let groups = self.rapier.colliders[made.collider].collision_groups();
        let start = self.rapier.bodies[made.handle].position();
        let mut current = *start;
        for mover in movers {
            let solid = &self.rapier.colliders[mover.collider];
            if !groups.test(solid.collision_groups()) {
                continue;
            }
            let solid = solid.shape();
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
                .groups(groups)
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

    /// Says what the walkers ran into.
    fn walk(&mut self, w: &mut World, movers: &[Mover]) -> BTreeMap<(Id, Id), Touch> {
        let mut pairs = BTreeMap::new();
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
            if !walker.velocity.iter().all(|v| v.is_finite()) {
                continue;
            }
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
                .exclude_sensors()
                .groups(self.rapier.colliders[made.collider].collision_groups());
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
            // The solver leaves out walkers against solids and each other, and the
            // sweeps above miss some landings.
            let velocity = Vector::new(*x, *fall, *z);
            let mut end = start;
            end.translation += moved.translation;
            let near = shape.compute_aabb(&end).loosened(WALKER_REACH);
            for (_, other) in queries.intersect_aabb_conservative(near) {
                let id2 = Id(other.user_data as u64);
                let place = end.inv_mul(other.position());
                let mut found: Vec<ContactManifold> = vec![];
                // An unsupported pair of shapes leaves `found` empty.
                let _ = DefaultQueryDispatcher.contact_manifolds(
                    &place,
                    &*shape,
                    other.shape(),
                    WALKER_REACH,
                    &mut found,
                    &mut None,
                );
                let other = &self.made[&id2];
                for manifold in found {
                    if manifold.points.iter().any(|p| p.dist <= WALKER_REACH) {
                        let normal = end.rotation * manifold.local_n1;
                        let closing = (velocity - other.speed).dot(normal);
                        touch(&mut pairs, *id, id2, self.blow(made, other, closing));
                    }
                }
            }
            let rising = *fall > 0.0;
            // A ceiling ends the rise, and the ground the fall.
            if moved.translation.y.abs() < rise.abs() * 0.5 {
                *fall = 0.0;
            }
            walker.grounded = !rising && moved.grounded;
            let next = start.translation + moved.translation;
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
            // The next walkers must see this one where it is now, or two that push each
            // other both take the same place.
            if next.abs().max_element() <= EDGE {
                let collider = &mut r.colliders[made.collider];
                collider.set_position(end);
                r.broad_phase.set_aabb(
                    &r.integration_parameters,
                    made.collider,
                    collider.compute_aabb(),
                );
            }
            w.update(*id, walker);
        }
        // The solver moves them again, from where they were, to push the bodies.
        for made in self.made.values().filter(|m| m.kind == Kind::Walker) {
            let body = &mut self.rapier.bodies[made.handle];
            let collider = &mut self.rapier.colliders[made.collider];
            let from = *body.position();
            body.set_body_type(RigidBodyType::KinematicVelocityBased, true);
            body.set_linvel((collider.translation() - from.translation) / dt, true);
            collider.set_position(from);
        }
        pairs
    }

    /// The impulse that stops two objects closing in at this speed.
    fn blow(&self, a: &Made, b: &Made, closing: f32) -> f32 {
        let lightness = |made: &Made| match made.kind {
            Kind::Walker => 1.0 / WALKER_MASS,
            Kind::Body => 1.0 / self.rapier.bodies[made.handle].mass(),
            Kind::Sensor | Kind::Solid => 0.0,
        };
        closing.max(0.0) / (lightness(a) + lightness(b))
    }

    /// Adds the solver's contacts to those of the walkers.
    fn meet(&mut self, mut pairs: BTreeMap<(Id, Id), Touch>) {
        for pair in self.rapier.contact_pairs() {
            let [a, b] = [pair.collider1, pair.collider2]
                .map(|c| Id(self.rapier.colliders[c].user_data as u64));
            if !pair.has_any_active_contact() {
                continue;
            }
            let (one, two) = (&self.made[&a], &self.made[&b]);
            let now = |made: &Made| self.rapier.bodies[made.handle].linvel();
            let known = self.pairs.contains_key(&(a, b)) || pair.total_impulse_magnitude() > 0.0;
            for manifold in pair.solver_manifolds() {
                // A fast hit may be split over two steps, so the speed before it tells
                // how hard it is.
                let closing = (one.speed - two.speed).dot(manifold.data.normal);
                let after = (now(one) - now(two)).dot(manifold.data.normal);
                // Rapier also counts what is only about to touch, or passes close by.
                if known || after < closing * 0.5 {
                    touch(&mut pairs, a, b, self.blow(one, two, closing));
                }
            }
        }
        for (key, touch) in &mut pairs {
            touch.started = !self.pairs.contains_key(key);
        }
        self.pairs = pairs;
    }

    /// Nothing starts to touch in a step without physics.
    pub(crate) fn wait(&mut self) {
        for touch in self.pairs.values_mut() {
            touch.started = false;
        }
    }

    /// Who started to touch in the last step, each pair once.
    pub(crate) fn hits(&self) -> Vec<(Id, Id, f32)> {
        let new = self.pairs.iter().filter(|((a, b), t)| a < b && t.started);
        new.map(|((a, b), t)| (*a, *b, t.impulse)).collect()
    }

    pub(crate) fn contacts(&self, id: Id) -> Vec<Contact> {
        self.pairs
            .range((id, Id(0))..=(id, Id(u64::MAX)))
            .filter(|(_, touch)| touch.started)
            .map(|((_, id), touch)| Contact {
                id: *id,
                impulse: touch.impulse,
            })
            .collect()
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
            w.update(*id, Pos(made.pos));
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
                    if !area.collision_groups().test(mover.collision_groups()) {
                        return false;
                    }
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
        w: &World,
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
        let groups = ignore.map(|id| w.get::<Groups>(id).unwrap_or_default().rapier());
        let ball = (radius > 0.0).then(|| SharedShape::ball(radius));
        self.made
            .iter()
            .filter(|(id, made)| ignore != Some(**id) && made.kind != Kind::Sensor)
            .filter_map(|(id, made)| {
                let collider = &self.rapier.colliders[made.collider];
                if groups.is_some_and(|g| !g.test(collider.collision_groups())) {
                    return None;
                }
                let shape = collider.shape();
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

    /// Pairs that are inside each other, and how deep. Two solids may cross, and so may
    /// what `Groups` keep from colliding. It reads the components, so it also answers before the first step.
    pub(crate) fn overlaps(w: &World) -> Vec<(Id, Id, f32)> {
        let mut now = Self::default();
        now.sync(w);
        let blocks: Vec<_> = now
            .made
            .iter()
            .filter(|(_, made)| made.kind != Kind::Sensor)
            .map(|(id, made)| {
                let stepped = w
                    .parts
                    .physics
                    .made
                    .get(id)
                    .is_some_and(|m| m.pos == made.pos);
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
                if !one.collision_groups().test(other.collision_groups()) {
                    continue;
                }
                let limit = if *stepped && *other_stepped {
                    CRASH
                } else {
                    PLACED_DEPTH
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

impl World {
    /// Who is inside a `Sensor` after the last step, in creation order.
    pub fn touching(&self, sensor: Id) -> Vec<Id> {
        let mut inside = self
            .parts
            .physics
            .touching
            .get(&sensor)
            .cloned()
            .unwrap_or_default();
        inside.retain(|id| self.ids.contains_key(id));
        inside
    }

    /// What started to touch this object in the last step, in creation order: for
    /// damage and hit sounds. A `Walker` touches what is up to 5 cm away. Sensors have
    /// `touching` instead. After a load, what was already touching starts again.
    pub fn contacts(&self, id: Id) -> Vec<Contact> {
        let mut contacts = self.parts.physics.contacts(id);
        contacts.retain(|c| self.ids.contains_key(&id) && self.ids.contains_key(&c.id));
        contacts
    }

    /// Pushes a `Body` through its center, in kilogram metres per second. False
    /// for anything else, and before the body's first step.
    pub fn impulse(&mut self, id: Id, push: [f32; 3]) -> bool {
        self.parts.physics.impulse(id, push)
    }

    /// The first object on the way, as of the last step. Sensors do not block. The
    /// ray also passes what the `Groups` of `ignore` do not collide with; an object
    /// with only `Groups` serves, for a shot with groups of its own. With `None` it
    /// sees every group.
    pub fn ray(&self, from: [f32; 3], to: [f32; 3], ignore: Option<Id>) -> Option<Hit> {
        self.parts.physics.ray(self, from, to, 0.0, ignore)
    }

    /// Like `ray` with a ball; the hit is where its center stops.
    pub fn sweep(
        &self,
        from: [f32; 3],
        to: [f32; 3],
        radius: f32,
        ignore: Option<Id>,
    ) -> Option<Hit> {
        self.parts.physics.ray(self, from, to, radius, ignore)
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

    const RED: u32 = 2;
    const SHOT: u32 = 4;

    fn block(at: [f32; 3], size: [f32; 3], groups: Groups) -> (Pos, Shape, Solid, Groups) {
        (Pos(at), Shape::Box(size), Solid, groups)
    }

    /// Everyone except these groups.
    fn except(group: u32, not: u32) -> Groups {
        Groups { group, mask: !not }
    }

    #[test]
    fn a_shot_goes_through_its_team_and_hits_the_others() {
        let mut g = Game::new().setup(|w| {
            let shape = Shape::Sphere(0.1);
            w.spawn((
                Pos([0.0, 1.0, 0.0]),
                shape,
                Body::default(),
                except(SHOT, RED),
            ));
            // A mate and a stranger, both in the way.
            let mate = person(w, [0.0, 1.0, 2.0], [0.0; 3]);
            w.set(mate, except(RED, 0));
            person(w, [0.0, 1.0, 4.0], [0.0; 3]);
            floor(w);
        });
        run(&mut g, 1);
        let from = [0.0, 1.0, 0.0];
        let to = [0.0, 1.0, 9.0];
        let seen = |g: &Game, ignore| {
            let ray = g.world.ray(from, to, ignore).unwrap().id;
            assert_eq!(g.world.sweep(from, to, 0.05, ignore).unwrap().id, ray);
            ray
        };
        assert_eq!(seen(&g, Some(Id(1))), Id(3));
        assert_eq!(seen(&g, Some(Id(4))), Id(1), "no groups: hits everyone");
        g.world.impulse(Id(1), [0.0, 0.0, 200.0]);
        let mut hits = vec![];
        for _ in 0..30 {
            run(&mut g, 1);
            hits.extend(g.world.contacts(Id(1)));
        }
        assert_eq!(hits[0].id, Id(3), "{hits:?}");
        assert!((hits[0].impulse - 200.0 / 1.125).abs() < 5.0, "{hits:?}");
        assert!(hits.iter().all(|hit| hit.id != Id(2)), "{hits:?}");
        // One side is enough, and it may change during the game.
        let shot = regroup(&mut g, Id(1), Groups::default());
        assert_eq!(seen(&g, shot), Id(2));
        regroup(&mut g, Id(2), except(RED, 1));
        assert_eq!(seen(&g, shot), Id(3));
        assert_eq!(g.world.ray([0.0, 1.0, 1.0], to, None).unwrap().id, Id(2));
    }

    fn regroup(g: &mut Game, id: Id, groups: Groups) -> Option<Id> {
        assert!(g.world.set(id, groups));
        run(g, 1);
        Some(id)
    }

    #[test]
    fn walkers_carriers_and_sensors_follow_the_groups() {
        // Where the walker ends, and who the sensor saw.
        let play = |not: u32| {
            let mut g = Game::new()
                .setup(move |w| {
                    floor(w);
                    let id = person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
                    w.set(id, except(RED, 0));
                    w.spawn(block([0.0, 1.0, 3.0], [4.0, 2.0, 0.2], except(1, not)));
                    let area = Shape::Box([4.0; 3]);
                    w.spawn((Pos([0.0; 3]), area, Sensor, except(1, not)));
                    // Rises through the feet of another one, who stands still.
                    let id = person(w, [9.0, 0.9, 0.0], [0.0; 3]);
                    w.set(id, except(RED, 0));
                    w.spawn(block([9.0, -0.6, 0.0], [2.0, 1.0, 2.0], except(1, not)));
                })
                .tick(|w| {
                    let Pos([x, y, z]) = w.get(Id(6)).unwrap();
                    w.set(Id(6), Pos([x, y + 0.01, z]));
                });
            run(&mut g, 5);
            let inside = g.world.touching(Id(4));
            run(&mut g, 95);
            let at = |id| g.world.get::<Pos>(id).unwrap().0;
            (at(Id(2))[2], at(Id(5))[1], inside)
        };
        let (z, y, inside) = play(0);
        assert!(z < 2.7 && (y - 1.8).abs() < 0.05, "{z} {y}");
        assert_eq!(inside, [Id(2)]);
        let (z, y, inside) = play(RED);
        assert!(z > 4.5 && (y - 0.9).abs() < 0.05, "{z} {y}");
        assert_eq!(inside, []);
    }

    #[test]
    fn a_lift_takes_a_walker_through_what_it_does_not_collide_with() {
        let rise = |not: u32| {
            let mut g = Game::new()
                .setup(move |w| {
                    w.spawn(block([0.0, -0.5, 0.0], [2.0, 1.0, 2.0], except(1, 0)));
                    let id = person(w, [0.0, 0.9, 0.0], [0.0; 3]);
                    w.set(id, except(RED, 0));
                    w.spawn(block([0.0, 2.5, 0.0], [2.0, 1.0, 2.0], except(1, not)));
                })
                .tick(|w| {
                    let Pos([x, y, z]) = w.get(Id(1)).unwrap();
                    w.set(Id(1), Pos([x, y + 0.01, z]));
                });
            run(&mut g, 50);
            g.world.get::<Pos>(Id(2)).unwrap().0[1]
        };
        let (free, held) = (rise(RED), rise(0));
        assert!((free - 1.4).abs() < 0.05 && held < 1.2, "{free} {held}");
    }

    #[test]
    fn groups_can_be_queried_and_saved() {
        let mut g = Game::new()
            .saves("groups")
            .setup(|w| {
                w.spawn(block([0.0; 3], [1.0; 3], except(RED, SHOT)));
            })
            .tick(|w| match w.tick() {
                1 => w.save("a"),
                2 => {
                    w.set(Id(1), Groups::default());
                    w.load("a");
                }
                _ => {}
            });
        run(&mut g, 2);
        assert_eq!(g.world.save_error(), None);
        let seen = g.handle(&json!({"op": "query"}));
        let wanted = json!({"group": RED, "mask": !SHOT});
        assert_eq!(seen["objects"][0]["Groups"], wanted);
    }

    #[test]
    fn contacts_tell_once_who_was_hit_and_how_hard() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            // Falls 2 m: 6.3 m/s.
            person(w, [0.0, 2.9, 0.0], [0.0; 3]);
            let mass = Body {
                mass: 2.0,
                ..Body::default()
            };
            w.spawn((Pos([5.0, 2.5, 0.0]), Shape::Box([1.0; 3]), mass));
            // Two that walk into each other.
            person(w, [-5.0, 0.9, 0.0], [0.0, 0.0, 1.0]);
            person(w, [-5.0, 0.9, 2.0], [0.0, 0.0, -1.0]);
        });
        let mut seen = vec![];
        for _ in 0..60 {
            run(&mut g, 1);
            let floor = g.world.contacts(Id(1));
            assert!(floor.is_sorted_by(|a, b| a.id < b.id));
            for hit in &floor {
                let back = Contact { id: Id(1), ..*hit };
                assert!(g.world.contacts(hit.id).contains(&back));
            }
            seen.extend(floor);
            seen.extend(g.world.contacts(Id(4)).iter().filter(|c| c.id != Id(1)));
        }
        seen.sort_by_key(|hit| hit.id);
        let ids: Vec<u64> = seen.iter().map(|hit| hit.id.0).collect();
        assert_eq!(ids, [2, 3, 4, 5, 5], "{seen:?}");
        let near = |i: usize, wanted: f32| {
            let got = seen[i].impulse;
            assert!((got - wanted).abs() < wanted * 0.1, "{seen:?}");
        };
        near(0, 80.0 * 6.3);
        near(1, 2.0 * 6.3);
    }

    /// Runs walkers, from `Id(2)` on, and tells how often each pair started to touch,
    /// how near two of them came, and how far each went in the last second.
    fn meet(g: &mut Game, count: u64, steps: u32) -> (BTreeMap<(u64, u64), u32>, f32, Vec<f32>) {
        let (mut started, mut nearest) = (BTreeMap::new(), f32::MAX);
        let mut paths = vec![0.0; count as usize];
        let places = |g: &Game| -> Vec<glam::Vec3> {
            let place = |i| g.world.get::<Pos>(Id(i)).unwrap().0.into();
            (2..2 + count).map(place).collect()
        };
        let mut last = places(g);
        for step in 0..steps {
            run(g, 1);
            let now = places(g);
            for (i, a) in now.iter().enumerate() {
                let others = now[i + 1..].iter().map(|b| a.distance(*b));
                nearest = others.fold(nearest, f32::min);
                if step + 60 >= steps {
                    paths[i] += a.distance(last[i]);
                }
                let id = i as u64 + 2;
                for hit in g.world.contacts(Id(id)) {
                    if hit.id.0 > id {
                        *started.entry((id, hit.id.0)).or_default() += 1;
                    }
                }
            }
            last = now;
        }
        (started, nearest, paths)
    }

    #[test]
    fn walkers_that_push_each_other_touch_once_and_do_not_shake() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 1.0]);
            person(w, [0.0, 0.9, 2.0], [0.0, 0.0, -1.0]);
        });
        let (started, nearest, _) = meet(&mut g, 2, 300);
        assert_eq!(started, [((2, 3), 1)].into());
        assert!(nearest > 0.59, "{nearest}");

        // Three push a wall, whoever was made first.
        for order in [[0.0, 1.0, 2.0], [2.0, 1.0, 0.0]] {
            let mut g = Game::new().setup(move |w| {
                floor(w);
                for z in order {
                    person(w, [0.0, 0.9, z], [0.0, 0.0, 2.0]);
                }
                w.spawn((Pos([0.0, 1.0, 4.0]), Shape::Box([9.0, 2.0, 0.2]), Solid));
            });
            let (started, nearest, paths) = meet(&mut g, 3, 400);
            assert!(started.values().all(|n| *n == 1), "{started:?}");
            assert!(nearest > 0.59, "{nearest}");
            assert!(paths.iter().all(|p| *p < 0.02), "{paths:?}");
        }
    }

    #[test]
    fn who_walks_away_is_not_held_by_who_follows() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
            person(w, [0.0, 0.9, 1.0], [0.0, 0.0, 1.0]);
            // Too narrow to pass.
            for x in [-0.85, 0.85] {
                w.spawn((Pos([x, 1.0, 5.0]), Shape::Box([1.0, 2.0, 14.0]), Solid));
            }
        });
        let (started, nearest, _) = meet(&mut g, 2, 300);
        assert_eq!(started[&(2, 3)], 1);
        assert!(nearest > 0.59, "{nearest}");
        let [behind, ahead] = [2, 3].map(|i| g.world.get::<Pos>(Id(i)).unwrap().0[2]);
        assert!((5.7..6.1).contains(&ahead), "{ahead}");
        assert!(ahead - behind < 0.65, "{behind} {ahead}");
    }

    #[test]
    fn a_crowd_around_one_point_keeps_apart_and_repeats_exactly() {
        let play = || {
            let mut g = Game::new()
                .setup(|w| {
                    floor(w);
                    for i in 0..12 {
                        let (z, x) = (i as f32 * std::f32::consts::TAU / 12.0).sin_cos();
                        person(w, [4.0 * x, 0.9, 4.0 * z], [0.0; 3]);
                    }
                })
                .tick(|w| {
                    for (id, mut walker) in w.each::<Walker>() {
                        let Pos([x, _, z]) = w.get(id).unwrap();
                        let away = x.hypot(z).max(0.1);
                        walker.velocity[0] = -2.0 * x / away;
                        walker.velocity[2] = -2.0 * z / away;
                        w.set(id, walker);
                    }
                });
            meet(&mut g, 12, 400)
        };
        let (started, nearest, paths) = play();
        // Before, a pair could start again every few steps.
        assert!(started.values().all(|n| *n <= 3), "{started:?}");
        assert!(nearest > 0.55, "{nearest}");
        assert_eq!((started, nearest, paths), play());
    }

    #[test]
    fn a_solid_that_the_game_moves_hits_with_its_speed() {
        let mut g = Game::new()
            .setup(|w| {
                floor(w);
                person(w, [0.0, 0.9, 0.0], [0.0; 3]);
                w.spawn((Pos([0.0, 1.0, 2.0]), Shape::Box([1.0, 2.0, 1.0]), Solid));
            })
            .tick(|w| {
                let Pos([x, y, z]) = w.get(Id(3)).unwrap();
                w.set(Id(3), Pos([x, y, z - 0.05]));
            });
        let mut hits = vec![];
        for _ in 0..40 {
            run(&mut g, 1);
            let new = g.world.contacts(Id(2));
            hits.extend(new.into_iter().filter(|c| c.id == Id(3)));
        }
        // 80 kg at 3 metres per second, once.
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!((hits[0].impulse - 240.0).abs() < 5.0, "{hits:?}");
    }

    #[test]
    fn a_pause_does_not_repeat_a_hit() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            w.spawn((Pos([0.0, 0.6, 0.0]), Shape::Box([1.0; 3]), Body::default()));
        });
        while g.world.contacts(Id(2)).is_empty() {
            assert!(g.world.tick() < 60, "it never landed");
            run(&mut g, 1);
        }
        g.world.pause(true);
        run(&mut g, 1);
        assert_eq!(g.world.contacts(Id(2)), []);
        g.world.pause(false);
        run(&mut g, 1);
        assert_eq!(g.world.contacts(Id(2)), []);
    }

    #[test]
    fn a_hit_is_as_hard_wherever_the_step_ends() {
        for speed in [5.0, 20.0, 60.0] {
            for part in 0..5 {
                let z = 1.0 + speed / 60.0 * part as f32 / 5.0;
                let mut g = Game::new().setup(|w| {
                    person(w, [0.0, 1.0, z], [0.0; 3]);
                    let body = Body {
                        mass: 1.0,
                        ..Body::default()
                    };
                    w.spawn((Pos([0.0, 1.0, 0.0]), Shape::Sphere(0.1), body));
                });
                run(&mut g, 1);
                g.world.impulse(Id(2), [0.0, 0.0, speed]);
                let mut hits = vec![];
                for _ in 0..20 {
                    run(&mut g, 1);
                    hits.extend(g.world.contacts(Id(2)));
                }
                let hit = hits.first().expect("a hit").impulse;
                let wanted = speed / (1.0 + 1.0 / WALKER_MASS);
                assert!(
                    (hit / wanted - 1.0).abs() < 0.05,
                    "{speed} {part}: {hits:?}"
                );
            }
        }
    }

    #[test]
    fn a_walker_on_the_ground_does_not_land_again_and_again() {
        for tilt in [0.0, 20.0, -20.0] {
            let mut g = Game::new().setup(move |w| {
                let turn = Rotation([tilt, 0.0, 0.0]);
                w.spawn((Pos([0.0; 3]), turn, Shape::Box([9.0, 1.0, 60.0]), Solid));
                person(w, [0.0, 2.0, 0.0], [0.0, 0.0, 3.0]);
            });
            let mut landed = vec![];
            for _ in 0..200 {
                run(&mut g, 1);
                landed.extend(g.world.contacts(Id(2)));
            }
            assert_eq!(landed.len(), 1, "{tilt}: {landed:?}");
            assert!(landed[0].impulse > 200.0, "{tilt}: {landed:?}");
        }
    }

    #[test]
    fn friction_and_restitution_change_only_what_declares_them() {
        // On a slope of 20 degrees, only the one without friction slides.
        let mut g = Game::new().setup(|w| {
            let turn = Rotation([0.0, 0.0, 20.0]);
            w.spawn((Pos([0.0; 3]), turn, Shape::Box([20.0, 0.2, 9.0]), Solid));
            for (z, friction) in [(-1.0, 0.0), (1.0, 0.5)] {
                let body = Body {
                    friction,
                    ..Body::default()
                };
                w.spawn((Pos([0.0, 0.66, z]), turn, Shape::Box([1.0; 3]), body));
            }
        });
        run(&mut g, 60);
        let x = [2, 3].map(|id| g.world.get::<Pos>(Id(id)).unwrap().0[0]);
        assert!(x[0] < -0.4 && x[1] > -0.1, "{x:?}");

        // How high each gets after it first reaches the floor.
        let mut g = Game::new().setup(|w| {
            floor(w);
            for (x, restitution) in [(-2.0, 0.9), (2.0, 0.0)] {
                let body = Body {
                    restitution,
                    ..Body::default()
                };
                w.spawn((Pos([x, 2.5, 0.0]), Shape::Sphere(0.5), body));
            }
        });
        let (mut landed, mut top) = ([false; 2], [0.0f32; 2]);
        for _ in 0..180 {
            run(&mut g, 1);
            for i in 0..2 {
                let id = Id(i as u64 + 2);
                landed[i] |= !g.world.contacts(id).is_empty();
                if landed[i] {
                    top[i] = top[i].max(g.world.get::<Pos>(id).unwrap().0[1]);
                }
            }
        }
        assert!(top[0] > 0.8 && top[1] < 0.6, "{top:?}");
    }

    #[test]
    fn dropped_boxes_stack_and_stay() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            for i in 0..4 {
                let at = Pos([0.0, 0.5 + 1.2 * i as f32, 0.0]);
                w.spawn((at, Shape::Box([1.0; 3]), Body::default()));
            }
        });
        for steps in [180, 300] {
            run(&mut g, steps);
            for i in 0..4 {
                let [x, y, z] = g.world.get::<Pos>(Id(i + 2)).unwrap().0;
                let off = (y - 0.5 - i as f32).abs().max(x.abs()).max(z.abs());
                assert!(off < 0.03, "{i}: {x} {y} {z}");
            }
        }
    }

    #[test]
    fn the_rotation_of_a_body_survives_the_round_trip() {
        for turn in [[30.0, 40.0, 50.0], [-120.0, 5.0, 170.0], [10.0, 90.0, 0.0]] {
            let mut g = Game::new().setup(move |w| {
                let body = (Shape::Box([1.0; 3]), Body::default());
                w.spawn((Pos([0.0; 3]), Rotation(turn), body.0, body.1));
            });
            // A spin too small to see makes the engine write the rotation back.
            run(&mut g, 1);
            let made = &g.world.parts.physics.made[&Id(1)];
            let spin = Vector::new(0.001, 0.0, 0.0);
            g.world.parts.physics.rapier.bodies[made.handle].set_angvel(spin, true);
            run(&mut g, 1);
            let now = g.world.get::<Rotation>(Id(1)).unwrap();
            assert_ne!(now.0, turn, "it was not written back");
            let apart = now.quat().dot(Rotation(turn).quat()).abs();
            assert!(apart > 0.99999, "{turn:?} {now:?}");
        }
    }
}
