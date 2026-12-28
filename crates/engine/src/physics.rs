//! Physics is derived from the objects: `Collider` and `Pos` plus one of `Solid`,
//! `Body`, `Walker` or `Sensor`, and so does `Terrain`. `Shape` only draws. Run
//! after the game's systems.

use crate::model::Geometry;
use crate::{Id, Model, Pos, Rotation, Shape, Terrain, World, threads};
use rapier3d::control::{
    CharacterAutostep, CharacterCollision, CharacterLength, KinematicCharacterController,
};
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
use std::collections::{BTreeMap, BTreeSet};

mod joint;
pub use joint::{Hold, Joint};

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

/// What an object collides as; it draws nothing. `Mesh` is for `Solid` and
/// `Sensor`; `Hull`, the model wrapped tight, serves any of them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Collider {
    /// Full width, height and depth.
    Box([f32; 3]),
    Sphere(f32),
    /// Upright; `height` is the total, caps included.
    Capsule {
        radius: f32,
        height: f32,
    },
    Mesh(MeshOf),
    Hull(MeshOf),
    /// Upright, with flat ends.
    Cylinder {
        radius: f32,
        height: f32,
    },
}

/// The triangles of a model at rest, as it was scaled and offset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshOf {
    pub asset: usize,
    pub scale: f32,
    #[serde(default = "crate::model::whole")]
    pub stretch: [f32; 3],
    pub offset: [f32; 3],
}

impl Collider {
    pub fn capsule(radius: f32, height: f32) -> Self {
        Self::Capsule { radius, height }
    }

    pub fn mesh(model: &Model) -> Self {
        Self::Mesh(MeshOf::of(model))
    }

    pub fn hull(model: &Model) -> Self {
        Self::Hull(MeshOf::of(model))
    }
}

impl MeshOf {
    fn of(model: &Model) -> Self {
        let &Model {
            asset,
            scale,
            stretch,
            offset,
            ..
        } = model;
        Self {
            asset,
            scale,
            stretch,
            offset,
        }
    }
}

/// The same as what is drawn, without repeating the numbers.
impl From<Shape> for Collider {
    fn from(shape: Shape) -> Self {
        match shape {
            Shape::Box(size) => Self::Box(size),
            Shape::Sphere(radius) => Self::Sphere(radius),
            Shape::Capsule { radius, height } => Self::Capsule { radius, height },
            Shape::Cylinder { radius, height } => Self::Cylinder { radius, height },
        }
    }
}

/// Takes along the walkers and bodies on it, as it moves or turns. For a `Solid`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Carry;

/// Times the world's gravity on this `Body` or `Walker`: 0 floats, negative rises.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fall(pub f32);

/// Others collide with it. The game may move it; it pushes walkers out of the way.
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

impl Body {
    /// No friction and no bounce until the game sets them.
    pub fn new(mass: f32) -> Self {
        Self {
            mass,
            friction: 0.0,
            restitution: 0.0,
        }
    }
}

/// A character: the game sets `velocity` in units per second; the engine stops it
/// at walls, pushes bodies and reports `grounded`. The world's gravity, if any,
/// pulls it; without it, `velocity` moves it in all directions, to fly or swim.
/// To jump, set a positive `velocity[1]` while grounded.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Walker {
    pub velocity: [f32; 3],
    pub grounded: bool,
    /// In kilograms, to push bodies.
    pub mass: f32,
    /// The highest step it goes up without jumping; 0 goes up none.
    pub step: f32,
    /// The steepest slope it climbs, in degrees; 0 climbs none.
    pub slope: f32,
}

impl Walker {
    pub fn new(mass: f32) -> Self {
        Self {
            velocity: [0.0; 3],
            grounded: false,
            mass,
            step: 0.0,
            slope: 0.0,
        }
    }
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
    /// mass, or times `m1 * m2 / (m1 + m2)` when both can move. Bounce and spin do not count.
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
#[derive(Clone, PartialEq)]
pub(crate) enum Form {
    /// Never `Mesh` or `Hull`.
    Collider(Collider),
    Model {
        triangles: Geometry,
        /// `scale` times `stretch`.
        scale: [f32; 3],
        offset: [f32; 3],
        hull: bool,
    },
    Terrain(Terrain),
}

/// The collider of an object; none when its numbers are bad or its model is empty.
pub(crate) fn form(w: &World, collider: Collider) -> Option<Form> {
    let size = |v: f32| v.is_finite() && v > 0.0;
    let (of, hull) = match collider {
        Collider::Box(sides) => {
            return sides
                .into_iter()
                .all(size)
                .then_some(Form::Collider(collider));
        }
        Collider::Sphere(radius) => return size(radius).then_some(Form::Collider(collider)),
        Collider::Capsule { radius, height } | Collider::Cylinder { radius, height } => {
            return (size(radius) && size(height)).then_some(Form::Collider(collider));
        }
        Collider::Mesh(of) => (of, false),
        Collider::Hull(of) => (of, true),
    };
    let scale = of.stretch.map(|v| v * of.scale);
    if !scale.into_iter().all(size) || !of.offset.iter().all(|v| v.is_finite()) {
        return None;
    }
    let triangles = w.parts.models.get(of.asset)?.as_ref()?.geometry();
    (!triangles.0.is_empty()).then_some(Form::Model {
        triangles,
        scale,
        offset: of.offset,
        hull,
    })
}

impl Form {
    /// The corners of a `Model`, from `Pos`.
    pub(crate) fn corners(triangles: &Geometry, scale: [f32; 3], offset: [f32; 3]) -> Vec<Vector> {
        let (scale, offset) = (vector(scale), vector(offset));
        let corners = triangles.0.iter().flatten();
        corners
            .map(|p| vector(p.to_array()) * scale + offset)
            .collect()
    }

    fn rapier(&self) -> Option<ColliderBuilder> {
        Some(match self {
            Form::Terrain(terrain) => {
                let heights = terrain.heights();
                ColliderBuilder::heightfield_with_flags(
                    Array2::new(heights.side, heights.side, heights.values),
                    Vector::new(terrain.size, 1.0, terrain.size),
                    // A rolling body must not bump on the edges between triangles.
                    HeightFieldFlags::FIX_INTERNAL_EDGES,
                )
            }
            &Form::Collider(Collider::Box([x, y, z])) => {
                ColliderBuilder::cuboid(x / 2.0, y / 2.0, z / 2.0)
            }
            &Form::Collider(Collider::Sphere(r)) => ColliderBuilder::ball(r),
            &Form::Collider(Collider::Capsule { radius, height }) => {
                ColliderBuilder::capsule_y((height / 2.0 - radius).max(0.0), radius)
            }
            &Form::Collider(Collider::Cylinder { radius, height }) => {
                ColliderBuilder::cylinder(height / 2.0, radius)
            }
            Form::Collider(_) => return None,
            &Form::Model {
                ref triangles,
                scale,
                offset,
                hull,
            } => {
                let points = Self::corners(triangles, scale, offset);
                if hull {
                    ColliderBuilder::convex_hull(&points)?
                } else {
                    let faces = (0..points.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
                    let faces = faces.collect();
                    ColliderBuilder::trimesh(points, faces).ok()?
                }
            }
        })
    }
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
    /// Its `Walker::mass`; 0 for the others.
    mass: f32,
    /// As Rapier has them: asking it for each object costs more.
    fall: f32,
    groups: InteractionGroups,
}

/// An object that takes part, as its components say now.
struct Wanted {
    id: Id,
    kind: Kind,
    form: Form,
    pos: [f32; 3],
    turn: [f32; 3],
    mass: f32,
    fall: f32,
    groups: InteractionGroups,
}

/// What the sweeps of one walker found, to put in the world.
struct Stride {
    id: Id,
    walker: Walker,
    start: Pose,
    moved: Vector,
    hits: Vec<CharacterCollision>,
    touches: Vec<(Id, f32)>,
}

/// A solid that the game moved in this step.
struct Mover {
    collider: ColliderHandle,
    from: Pose,
    to: Pose,
    carry: bool,
}

#[derive(Default)]
pub(crate) struct Physics {
    rapier: PhysicsWorld,
    made: BTreeMap<Id, Made>,
    /// By the object that has the `Joint`.
    joints: BTreeMap<Id, ImpulseJointHandle>,
    pub(crate) touching: BTreeMap<Id, Vec<Id>>,
    /// Pairs touching after the last step, both ways round.
    pairs: BTreeMap<(Id, Id), Touch>,
    /// Bodies with a force or torque that lasts only the next step.
    forced: Vec<RigidBodyHandle>,
    /// Impulses on a `Body` not yet made: the point of the world, when not its
    /// center. The next step gives them.
    // shortcut: not in saves; a game saves between steps, after they were given.
    early: Vec<(Id, Vector, Option<Vector>)>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Touch {
    impulse: f32,
    /// They were not touching one step before.
    started: bool,
}

fn up_of(gravity: Vector) -> Vector {
    let strength = gravity.length();
    if strength > 0.0 {
        -gravity / strength
    } else {
        Vector::Y
    }
}

fn touch(pairs: &mut BTreeMap<(Id, Id), Touch>, a: Id, b: Id, impulse: f32) {
    for key in [(a, b), (b, a)] {
        let touch = pairs.entry(key).or_default();
        touch.impulse = touch.impulse.max(impulse);
    }
}

pub(crate) fn kind(w: &World, id: Id) -> Option<Kind> {
    kind_of(
        w.has::<Walker>(id),
        w.has::<Body>(id),
        w.has::<Sensor>(id),
        w.has::<Solid>(id),
    )
}

fn kind_of(walker: bool, body: bool, sensor: bool, solid: bool) -> Option<Kind> {
    if walker {
        Some(Kind::Walker)
    } else if body {
        Some(Kind::Body)
    } else if sensor {
        Some(Kind::Sensor)
    } else {
        solid.then_some(Kind::Solid)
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
fn sane(
    body: Option<&Body>,
    walker: Option<&Walker>,
    fall: Option<&Fall>,
    pos: [f32; 3],
    turn: [f32; 3],
) -> bool {
    let finite = |v: [f32; 3]| v.iter().all(|v| v.is_finite());
    let size = |v: f32| v.is_finite() && v > 0.0;
    let zero_up = |v: f32| v.is_finite() && v >= 0.0;
    let body =
        body.is_none_or(|b| size(b.mass) && b.friction.is_finite() && b.restitution.is_finite());
    let walker = walker.is_none_or(|k| size(k.mass) && zero_up(k.step) && zero_up(k.slope));
    body && walker && fall.is_none_or(|f| f.0.is_finite()) && finite(pos) && finite(turn)
}

pub(crate) fn check(w: &World, out: &mut Vec<Value>) {
    joint::check(w, out);
    if !w.gravity.iter().all(|v| v.is_finite()) {
        out.push(json!({"code": "bad_gravity"}));
    }
    for &id in w.ids.keys() {
        let parts = [
            ("Walker", w.has::<Walker>(id)),
            ("Body", w.has::<Body>(id)),
            ("Sensor", w.has::<Sensor>(id)),
            ("Solid", w.has::<Solid>(id)),
        ];
        let parts: Vec<&str> = parts.iter().filter(|p| p.1).map(|p| p.0).collect();
        let collider = w.get::<Collider>(id);
        if w.has::<Carry>(id) && !w.has::<Solid>(id) {
            out.push(json!({"code": "no_solid", "id": id}));
        }
        let Some(used) = parts.first() else {
            if collider.is_some() {
                out.push(json!({"code": "no_role", "id": id}));
            }
            continue;
        };
        if parts.len() > 1 {
            out.push(json!({"code": "conflict", "id": id, "parts": parts, "used": used}));
        }
        if !w.has::<Pos>(id) {
            out.push(json!({"code": "no_position", "id": id}));
        }
        if collider.is_none() && !w.has::<Terrain>(id) {
            out.push(json!({"code": "no_collider", "id": id}));
        }
        let walker = w.get::<Walker>(id);
        if matches!(collider, Some(Collider::Mesh(_))) && (walker.is_some() || w.has::<Body>(id)) {
            out.push(json!({"code": "mesh_body", "id": id}));
        }
        let turn = w.get::<Rotation>(id).unwrap_or_default().0;
        if !sane(
            w.get::<Body>(id).as_ref(),
            walker.as_ref(),
            w.get::<Fall>(id).as_ref(),
            w.get::<Pos>(id).unwrap_or_default().0,
            turn,
        ) || collider.is_some_and(|c| form(w, c).is_none())
            || walker.is_some_and(|k| !k.velocity.iter().all(|v| v.is_finite()))
        {
            out.push(json!({"code": "bad_value", "id": id}));
        }
        if walker.is_some() && (turn[0] != 0.0 || turn[2] != 0.0) {
            out.push(json!({"code": "tilted_walker", "id": id}));
        }
    }
}

pub(crate) fn step(w: &mut World) {
    let mut p = std::mem::take(&mut w.parts.physics);
    let gravity = vector(w.gravity);
    p.rapier.gravity = if gravity.is_finite() {
        gravity
    } else {
        Vector::ZERO
    };
    let touched = std::mem::take(&mut w.changes.touched);
    w.count("physics_read", touched.len());
    let movers = p.sync(w, touched);
    #[cfg(test)]
    p.matches(w);
    joint::sync(&mut p, w);
    for made in p.made.values_mut() {
        // Only the solver moves these; `sync` tells where the others are. Rapier goes
        // again over every body opened to change, so a level at rest must not be.
        if !matches!(made.kind, Kind::Walker | Kind::Body) {
            made.speed = Vector::ZERO;
            continue;
        }
        let body = &mut p.rapier.bodies[made.handle];
        (made.before, made.speed) = (*body.position(), body.linvel());
        // In a light crowd they stay out of each other's sweeps instead.
        if made.kind == Kind::Walker && !w.light_crowd {
            // To one another they are solids while they walk: Rapier's controller goes
            // along with a kinematic body, at its speed of the previous step.
            body.set_body_type(RigidBodyType::Fixed, false);
        }
    }
    p.rapier.integration_parameters.dt = w.delta();
    let dt = p.rapier.integration_parameters.dt;
    for mover in &movers {
        let id = Id(p.rapier.colliders[mover.collider].user_data as u64);
        if let Some(made) = p.made.get_mut(&id) {
            made.speed = (mover.to.translation - mover.from.translation) / dt;
        }
    }
    p.ride(&movers);
    let pairs = p.walk(w, &movers);
    p.rapier.step();
    for handle in p.forced.drain(..) {
        if let Some(body) = p.rapier.bodies.get_mut(handle) {
            body.reset_forces(false);
            body.reset_torques(false);
        }
    }
    p.meet(pairs);
    p.write_back(w);
    let before = p.touching.clone();
    p.sense();
    w.parts.physics = p;
    w.tell_physics(&before);
}

/// One `Made` in a save; `kind` and `form` come again from the components.
type Kept = (
    Id,
    RigidBodyHandle,
    ColliderHandle,
    [f32; 3],
    [f32; 3],
    Pose,
    Vector,
    f32,
);

/// Physics as a save has it: Rapier's world, the objects made in it, the pairs
/// touching and who is in each sensor.
pub(crate) type Snapshot = (
    PhysicsWorld,
    Vec<Kept>,
    Vec<((Id, Id), Touch)>,
    BTreeMap<Id, Vec<Id>>,
);

/// All of physics, so that a loaded game goes on exactly like the saved one.
pub(crate) fn save(p: &Physics) -> Result<Vec<u8>, String> {
    let made: Vec<Kept> = p
        .made
        .iter()
        .map(|(id, m)| {
            let (body, collider) = (m.handle, m.collider);
            (
                *id, body, collider, m.pos, m.turn, m.before, m.speed, m.mass,
            )
        })
        .collect();
    let pairs: Vec<_> = p.pairs.iter().map(|(k, v)| (*k, *v)).collect();
    let mut bytes = vec![];
    ciborium::into_writer(&(&p.rapier, made, pairs, &p.touching), &mut bytes)
        .map_err(|e| format!("physics: {e}"))?;
    Ok(bytes)
}

pub(crate) fn read(bytes: &[u8]) -> Result<Snapshot, String> {
    ciborium::from_reader(bytes).map_err(|_| "the physics in the file is damaged".into())
}

/// Puts a snapshot in a world whose objects were already loaded. Rays and
/// `touching` answer at once.
// shortcut: a collider changed during a pause and saved before any step keeps its
// old shape; keep the shape in the save when a game needs that.
pub(crate) fn restore(w: &mut World, (rapier, made, pairs, touching): Snapshot) {
    // What the file has may be behind the components: the first step looks at all.
    w.touch_all();
    let mut p = Physics {
        joints: joint::known(&rapier),
        rapier,
        made: BTreeMap::new(),
        touching,
        pairs: pairs.into_iter().collect(),
        forced: vec![],
        early: vec![],
    };
    for (id, handle, collider, pos, turn, before, speed, mass) in made {
        let (Some(body), Some(shape)) = (
            p.rapier.bodies.get(handle),
            p.rapier.colliders.get(collider),
        ) else {
            continue;
        };
        let (fall, groups) = (body.gravity_scale(), shape.collision_groups());
        let Some(Wanted { kind, form, .. }) = wanted(w, id) else {
            p.rapier.remove_body(handle);
            continue;
        };
        let made = Made {
            handle,
            collider,
            kind,
            form,
            pos,
            turn,
            before,
            speed,
            mass,
            fall,
            groups,
        };
        p.made.insert(id, made);
    }
    w.parts.physics = p;
}

/// What an object takes part with, as its components say now.
fn wanted(w: &World, id: Id) -> Option<Wanted> {
    type Parts<'a> = (
        &'a Pos,
        hecs::Or<&'a Collider, &'a Terrain>,
        Option<&'a Walker>,
        Option<&'a Body>,
        Option<&'a Sensor>,
        Option<&'a Solid>,
        Option<&'a Rotation>,
        Option<&'a Fall>,
        Option<&'a Groups>,
    );
    let mut one = w.ecs.query_one::<Parts>(*w.ids.get(&id)?);
    let (pos, shape, walker, body, sensor, solid, turn, fall, groups) = one.get().ok()?;
    let turn = turn.copied().unwrap_or_default().0;
    if !sane(body, walker, fall, pos.0, turn) {
        return None;
    }
    // A terrain replaces the collider of its object.
    let (kind, form, turn) = match shape {
        hecs::Or::Right(terrain) | hecs::Or::Both(_, terrain) => {
            (Kind::Solid, Form::Terrain(terrain.clone()), [0.0; 3])
        }
        hecs::Or::Left(collider) => {
            let kind = kind_of(
                walker.is_some(),
                body.is_some(),
                sensor.is_some(),
                solid.is_some(),
            )?;
            // A hollow mesh cannot move by itself.
            if matches!(collider, Collider::Mesh(_)) && matches!(kind, Kind::Walker | Kind::Body) {
                return None;
            }
            (kind, form(w, *collider)?, turn)
        }
    };
    Some(Wanted {
        id,
        kind,
        form,
        pos: pos.0,
        turn,
        mass: walker.map_or(0.0, |k| k.mass),
        fall: fall.map_or(1.0, |f| f.0),
        groups: groups.copied().unwrap_or_default().rapier(),
    })
}

impl Made {
    /// Nothing to change in the rapier world.
    fn is(&self, one: &Wanted) -> bool {
        self.kind == one.kind
            && self.form == one.form
            && self.pos == one.pos
            && self.turn == one.turn
            && self.mass == one.mass
            && self.fall == one.fall
            && self.groups == one.groups
    }
}

impl Physics {
    /// Makes the rapier world match the objects, in creation order.
    fn sync(&mut self, w: &World, touched: BTreeSet<Id>) -> Vec<Mover> {
        // Only what was written can differ: in a level at rest, nothing. Both
        // lists come out in creation order.
        let (mut gone, mut now) = (vec![], vec![]);
        for id in touched {
            let one = wanted(w, id);
            match (self.made.get(&id), one) {
                (Some(made), Some(one)) if made.is(&one) => {}
                (Some(made), Some(one)) => {
                    if made.kind != one.kind || made.form != one.form {
                        gone.push(id);
                    }
                    now.push(one);
                }
                (Some(_), None) => gone.push(id),
                (None, one) => now.extend(one),
            }
        }
        for id in gone {
            if let Some(made) = self.made.remove(&id) {
                self.rapier.remove_body(made.handle);
            }
        }
        let mut movers = vec![];
        let mut fresh = vec![];
        for one in now {
            let Wanted {
                id,
                kind,
                form,
                pos,
                turn,
                mass,
                fall,
                groups,
            } = one;
            let to = pose(pos, turn);
            if let Some(made) = self.made.get_mut(&id) {
                made.mass = mass;
                if made.fall != fall {
                    self.rapier.bodies[made.handle].set_gravity_scale(fall, true);
                    made.fall = fall;
                }
                if made.groups != groups {
                    self.rapier.colliders[made.collider].set_collision_groups(groups);
                    made.groups = groups;
                }
                if made.pos != pos || made.turn != turn {
                    let body = &mut self.rapier.bodies[made.handle];
                    if kind == Kind::Solid {
                        movers.push(Mover {
                            collider: made.collider,
                            from: *body.position(),
                            to,
                            carry: w.has::<Carry>(id),
                        });
                    }
                    body.set_position(to, true);
                    // A body that left the world comes back at rest where it is put.
                    if !body.is_enabled() {
                        body.set_linvel(Vector::ZERO, true);
                        body.set_angvel(Vector::ZERO, true);
                        body.set_enabled(true);
                    }
                    (made.pos, made.turn, made.before) = (pos, turn, to);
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
            // A flat or degenerate model has no hull; `describe` does not see that yet.
            let Some(shape) = form.rapier() else {
                continue;
            };
            let mut collider = shape
                .sensor(kind == Kind::Sensor)
                .collision_groups(groups)
                .user_data(id.0.into());
            if let Some(body) = w.get::<Body>(id) {
                collider = collider
                    .mass(body.mass)
                    .friction(body.friction)
                    .restitution(body.restitution);
            }
            let (handle, collider) = self
                .rapier
                .insert(rigid.pose(to).gravity_scale(fall), collider);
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
                mass,
                fall,
                groups,
            };
            self.made.insert(id, made);
        }
        for (id, push, point) in std::mem::take(&mut self.early) {
            self.body(id, |b| match point {
                Some(point) => b.apply_impulse_at_point(push, point, true),
                None => b.apply_impulse(push, true),
            });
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

    /// The old way, over every object: nothing that was not marked may differ.
    #[cfg(test)]
    fn matches(&self, w: &World) {
        for &id in w.ids.keys() {
            match (self.made.get(&id), wanted(w, id)) {
                (Some(made), Some(one)) => assert!(made.is(&one), "{id:?} was not marked"),
                (Some(_), None) => panic!("{id:?} should have left"),
                (None, Some(one)) => assert!(one.form.rapier().is_none(), "{id:?} is missing"),
                (None, None) => {}
            }
        }
        assert!(self.made.keys().all(|id| w.ids.contains_key(id)));
    }

    /// Takes the bodies along with what carries them.
    fn ride(&mut self, movers: &[Mover]) {
        if movers.iter().all(|m| !m.carry) {
            return;
        }
        let controller = KinematicCharacterController::default();
        let moved: Vec<_> = self
            .made
            .values()
            .filter(|m| m.kind == Kind::Body)
            .map(|m| (m.handle, self.carry(&controller, m, movers)))
            .collect();
        for (handle, (shift, turn)) in moved {
            let body = &mut self.rapier.bodies[handle];
            if shift != Vector::ZERO || turn != Default::default() {
                let mut at = *body.position();
                at.translation += shift;
                at.rotation = turn * at.rotation;
                body.set_position(at, true);
            }
        }
        let r = &mut self.rapier;
        r.bodies
            .propagate_modified_body_positions_to_colliders(&mut r.colliders);
    }

    /// How far and how much solids that moved take an object: along when it stands
    /// on one with `Carry`, out of the way when a walker is now inside one, as far as
    /// the others allow.
    // shortcut: a walker squeezed against a wall overlaps; add a crush rule when
    // a game needs it.
    fn carry(
        &self,
        controller: &KinematicCharacterController,
        made: &Made,
        movers: &[Mover],
    ) -> (Vector, rapier3d::math::Rotation) {
        let dt = self.rapier.integration_parameters.dt;
        let shape = self.rapier.colliders[made.collider].shape();
        let groups = self.rapier.colliders[made.collider].collision_groups();
        let start = self.rapier.bodies[made.handle].position();
        let mut current = *start;
        let mut turned = rapier3d::math::Rotation::default();
        let up = controller.up;
        for mover in movers {
            let solid = &self.rapier.colliders[mover.collider];
            if !groups.test(solid.collision_groups()) {
                continue;
            }
            let solid = solid.shape();
            let rides = mover.carry
                && cast_shapes(
                    &current,
                    up * (-2.0 * GROUND_PROBE),
                    shape,
                    &mover.from,
                    Vector::ZERO,
                    solid,
                    ShapeCastOptions::with_max_time_of_impact(1.0),
                )
                .is_ok_and(|hit| hit.is_some_and(|h| h.normal2.dot(up) > 0.5));
            // The solver pushes the bodies.
            let pushes = made.kind == Kind::Walker
                && intersection_test(&current, shape, &mover.to, solid)
                    .is_ok_and(|hit| hit.intersecting);
            if !(rides || pushes) {
                continue;
            }
            let others =
                |handle: ColliderHandle, _: &rapier3d::geometry::Collider| handle != mover.collider;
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
                // Where the same point of the solid is now.
                (mover.to * mover.from.inverse()).transform_point(current.translation)
                    - current.translation,
                |_| {},
            );
            current.translation += moved.translation;
            if rides {
                turned = mover.to.rotation * mover.from.rotation.inverse() * turned;
            }
        }
        (current.translation - start.translation, turned)
    }

    /// Where one walker goes: it reads the world and changes nothing.
    #[allow(clippy::too_many_arguments)]
    fn stride(
        &self,
        id: Id,
        mut walker: Walker,
        fall_scale: f32,
        push: Vector,
        light: bool,
        movers: &[Mover],
    ) -> Stride {
        let made = &self.made[&id];
        let dt = self.rapier.integration_parameters.dt;
        let gravity = self.rapier.gravity;
        let strength = gravity.length();
        let up = up_of(gravity);
        let mut controller = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.001),
            snap_to_ground: None,
            autostep: None,
            max_slope_climb_angle: walker.slope.min(90.0).to_radians(),
            up,
            ..Default::default()
        };
        let mut start = *self.rapier.bodies[made.handle].position();
        start.translation += self.carry(&controller, made, movers).0;
        let pull = strength * fall_scale;
        // Split in how fast it goes up, and the rest; with no pull it is all the rest.
        let velocity = vector(walker.velocity);
        let mut along = if pull == 0.0 { 0.0 } else { velocity.dot(up) };
        let side = velocity - up * along;
        let fall = &mut along;
        let resting = walker.grounded && *fall <= 0.0 && pull > 0.0;
        // At rest it is lifted off the ground, goes sideways and comes down: while
        // it touches the floor, Rapier loses part of the way.
        let (mut lift, mut rise) = if resting {
            *fall = 0.0;
            (GROUND_PROBE, 0.0)
        } else {
            *fall = (*fall - pull * dt).max(-MAX_FALL);
            (0.0, *fall * dt)
        };
        let mut lifted = start;
        lifted.translation += up * lift;
        let filter = self.sweep_filter(made, light);
        let shape = self.rapier.colliders[made.collider].shared_shape().clone();
        let mut hits = vec![];
        let queries = self.rapier.query_pipeline_with_filter(filter);
        let mut moved = controller.move_shape(
            dt,
            &queries,
            &*shape,
            &lifted,
            side * dt + up * rise + push,
            |hit| hits.push(hit),
        );
        // Looking for a step costs many sweeps, and in a crowd every
        // neighbor looks like one: only for a wall that is not a walker.
        let steep = walker.slope.min(90.0).to_radians().cos() + 0.01;
        let blocked = hits.iter().any(|hit| {
            let other = Id(self.rapier.colliders[hit.handle].user_data as u64);
            self.made[&other].kind != Kind::Walker && hit.hit.normal1.dot(up).abs() < steep
        });
        if blocked && (walker.step > 0.0 || resting) {
            // Steps and slopes are judged from the ground, going down onto it.
            if resting {
                (lift, rise) = (0.0, -GROUND_PROBE);
                lifted = start;
            }
            if walker.step > 0.0 {
                controller.autostep = Some(CharacterAutostep {
                    max_height: CharacterLength::Absolute(walker.step),
                    min_width: CharacterLength::Absolute(0.1),
                    // Those are pushed instead.
                    include_dynamic_bodies: false,
                });
            }
            hits.clear();
            moved = controller.move_shape(
                dt,
                &queries,
                &*shape,
                &lifted,
                side * dt + up * rise + push,
                |hit| hits.push(hit),
            );
        }
        // Sweeps can miss an almost tangent contact. Rapier resolves residual
        // penetration when called at the candidate pose with zero movement.
        // Coming down from the lift, a short probe keeps contact with the ground.
        let probe = if lift > 0.0 { lift + GROUND_PROBE } else { 0.0 };
        let mut candidate = lifted;
        candidate.translation += moved.translation;
        let probed = controller.move_shape(dt, &queries, &*shape, &candidate, up * -probe, |_| {});
        moved.translation += up * lift + probed.translation;
        if lift > 0.0 {
            moved.grounded = probed.grounded;
        }
        // A step that met no ground goes downhill: follow it, on any slope that
        // can be climbed, instead of hopping.
        if resting && moved.translation.dot(up) < -0.9 * GROUND_PROBE {
            candidate.translation += probed.translation;
            let down = up * -(side.length() * dt);
            let followed = controller.move_shape(dt, &queries, &*shape, &candidate, down, |_| {});
            moved.translation += followed.translation;
            moved.grounded |= followed.grounded;
        }
        // The solver leaves out walkers against solids and each other, and the
        // sweeps above miss some landings.
        let velocity = side + up * *fall;
        let mut end = start;
        end.translation += moved.translation;
        let mut touches = vec![];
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
                    touches.push((id2, self.blow(made, other, closing)));
                }
            }
        }
        let rising = *fall > 0.0;
        // A ceiling ends the rise, and the ground the fall.
        if moved.translation.dot(up).abs() < rise.abs() * 0.5 {
            *fall = 0.0;
        }
        walker.grounded = pull > 0.0 && !rising && moved.grounded;
        if pull != 0.0 {
            walker.velocity = array(side + up * *fall);
        }
        Stride {
            id,
            walker,
            start,
            moved: moved.translation,
            hits,
            touches,
        }
    }

    fn sweep_filter(&self, made: &Made, light: bool) -> QueryFilter<'static> {
        let mut filter = QueryFilter::default()
            .exclude_rigid_body(made.handle)
            .exclude_sensors()
            .groups(self.rapier.colliders[made.collider].collision_groups());
        // Only walkers are kinematic: a moved solid is fixed.
        if light {
            filter.flags |= QueryFilterFlags::EXCLUDE_KINEMATIC;
        }
        filter
    }

    /// Puts a walker where its sweeps took it.
    fn arrive(
        &mut self,
        w: &mut World,
        stride: Stride,
        light: bool,
        pairs: &mut BTreeMap<(Id, Id), Touch>,
    ) {
        let Stride {
            id,
            walker,
            start,
            moved,
            hits,
            touches,
        } = stride;
        for (other, impulse) in touches {
            touch(pairs, id, other, impulse);
        }
        let made = &self.made[&id];
        let at = made.collider;
        let dt = self.rapier.integration_parameters.dt;
        let filter = self.sweep_filter(made, light);
        let shape = self.rapier.colliders[at].shared_shape().clone();
        let mut end = start;
        end.translation += moved;
        let r = &mut self.rapier;
        let mut queries = r.broad_phase.as_query_pipeline_mut(
            r.narrow_phase.query_dispatcher(),
            &mut r.bodies,
            &mut r.colliders,
            filter,
        );
        KinematicCharacterController::default().solve_character_collision_impulses(
            dt,
            &mut queries,
            &*shape,
            walker.mass,
            &hits,
        );
        // The next walkers must see this one where it is now, or two that push each
        // other both take the same place.
        if end.translation.abs().max_element() <= EDGE {
            let collider = &mut r.colliders[at];
            collider.set_position(end);
            r.broad_phase
                .set_aabb(&r.integration_parameters, at, collider.compute_aabb());
        }
        w.update(id, walker);
    }

    /// For a light crowd: how far the others move each walker in this step, taking all
    /// as upright circles. Only where they started is read, so no order matters.
    // shortcut: a box walker is a circle and none stands on another; walkers of very
    // unlike sizes make the search slow.
    fn apart(
        &self,
        walkers: &[(Id, Walker, f32)],
        pairs: &mut BTreeMap<(Id, Id), Touch>,
    ) -> Vec<Vector> {
        const ROUNDS: usize = 16;
        let dt = self.rapier.integration_parameters.dt;
        let up = up_of(self.rapier.gravity);
        let flat = |v: Vector| v - up * v.dot(up);
        let circles: Vec<_> = walkers
            .iter()
            .map(|(id, walker, _)| {
                let made = &self.made[id];
                let collider = &self.rapier.colliders[made.collider];
                let size = collider.shape().compute_local_aabb().half_extents();
                let velocity = vector(walker.velocity);
                let goes = if velocity.is_finite() {
                    velocity
                } else {
                    Vector::ZERO
                };
                let at = collider.position().translation + flat(goes) * dt;
                (
                    at,
                    size.x.max(size.z),
                    size.y,
                    collider.collision_groups(),
                    goes,
                )
            })
            .collect();
        let widest = circles.iter().fold(0.1_f32, |m, c| m.max(c.1).max(c.2));
        let cell = |v: Vector| (v / (2.0 * widest + 0.5)).floor().as_ivec3();
        let mut grid: BTreeMap<[i32; 3], Vec<usize>> = BTreeMap::new();
        for (i, c) in circles.iter().enumerate() {
            grid.entry(cell(c.0).to_array()).or_default().push(i);
        }
        let near: Vec<Vec<usize>> = circles
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let [x, y, z] = cell(a.0).to_array();
                let mut near = vec![];
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let key = [x + dx, y + dy, z + dz];
                            let found = grid.get(&key).into_iter().flatten();
                            near.extend(found.copied().filter(|&j| {
                                let b = &circles[j];
                                j != i
                                    && (a.0 - b.0).dot(up).abs() < a.2 + b.2
                                    && a.3.test(b.3)
                                    && flat(a.0 - b.0).length() < a.1 + b.1 + 0.5
                            }));
                        }
                    }
                }
                near
            })
            .collect();
        // From `b` to `a`, and how far; two at the same spot part along a fixed line.
        let between = |at: &[Vector], a: usize, b: usize| {
            let d = flat(at[a] - at[b]);
            let length = d.length();
            if length > 1.0e-6 {
                (d / length, length)
            } else {
                let side = flat(if up.x.abs() < 0.9 {
                    Vector::X
                } else {
                    Vector::Z
                });
                (side.normalize() * if a < b { -1.0 } else { 1.0 }, 0.0)
            }
        };
        let start: Vec<Vector> = circles.iter().map(|c| c.0).collect();
        let mut at = start.clone();
        for _ in 0..ROUNDS {
            at = (0..at.len())
                .map(|i| {
                    let mut push = Vector::ZERO;
                    let mut count = 0;
                    for &j in &near[i] {
                        let (normal, length) = between(&at, i, j);
                        let gap = circles[i].1 + circles[j].1 + 0.002 - length;
                        if gap > 0.0 {
                            let (mine, theirs) = (walkers[i].1.mass, walkers[j].1.mass);
                            push += normal * gap * (theirs / (mine + theirs));
                            count += 1;
                        }
                    }
                    at[i] + push / (count as f32 / 1.5).max(1.0)
                })
                .collect();
        }
        for (i, (id, ..)) in walkers.iter().enumerate() {
            for &j in &near[i] {
                let (normal, length) = between(&at, i, j);
                if length <= circles[i].1 + circles[j].1 + WALKER_REACH {
                    let other = &self.made[&walkers[j].0];
                    let closing = (circles[i].4 - other.speed).dot(-normal);
                    let impulse = self.blow(&self.made[id], other, closing);
                    touch(pairs, *id, walkers[j].0, impulse);
                }
            }
        }
        at.iter()
            .zip(start)
            .map(|(end, start)| *end - start)
            .collect()
    }

    /// Says what the walkers ran into.
    fn walk(&mut self, w: &mut World, movers: &[Mover]) -> BTreeMap<(Id, Id), Touch> {
        let mut pairs = BTreeMap::new();
        let dt = self.rapier.integration_parameters.dt;
        let walkers: Vec<(Id, Walker, f32)> = self
            .made
            .iter()
            .filter(|(_, made)| made.kind == Kind::Walker)
            .filter_map(|(id, _)| {
                let walker = w.get::<Walker>(*id)?;
                Some((*id, walker, w.get::<Fall>(*id).map_or(1.0, |f| f.0)))
            })
            .collect();
        let finite = |walker: &Walker| walker.velocity.iter().all(|v| v.is_finite());
        if w.light_crowd {
            let pushes = self.apart(&walkers, &mut pairs);
            let work: Vec<_> = walkers.into_iter().zip(pushes).collect();
            let strides = threads::map(w.multithread, &work, |((id, walker, fall), push)| {
                finite(walker).then(|| self.stride(*id, *walker, *fall, *push, true, movers))
            });
            for stride in strides.into_iter().flatten() {
                self.arrive(w, stride, true, &mut pairs);
            }
        } else {
            // One at a time: each sees where the ones before it went.
            for (id, walker, fall) in walkers {
                if finite(&walker) {
                    let stride = self.stride(id, walker, fall, Vector::ZERO, false, movers);
                    self.arrive(w, stride, false, &mut pairs);
                }
            }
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
            Kind::Walker => 1.0 / made.mass,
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
        let sensors: Vec<_> = self
            .made
            .iter()
            .filter(|(_, m)| m.kind == Kind::Sensor)
            .collect();
        if sensors.is_empty() {
            return;
        }
        // Rapier's tree knows where the solids are; these moved after it was made.
        let moved: Vec<_> = self
            .made
            .iter()
            .filter(|(_, m)| matches!(m.kind, Kind::Walker | Kind::Body))
            .map(|(id, m)| {
                let shape = self.rapier.colliders[m.collider].shape();
                let now = self.rapier.bodies[m.handle].position();
                (*id, m, shape.compute_swept_aabb(&m.before, now))
            })
            .collect();
        let tree = self
            .rapier
            .query_pipeline_with_filter(QueryFilter::default().exclude_sensors());
        for (id, sensor) in sensors {
            let area = &self.rapier.colliders[sensor.collider];
            // A little more than it is, so that rounding leaves out nobody at the edge.
            let near = area.compute_aabb().loosened(PLACED_DEPTH);
            let solids = tree.intersect_aabb_conservative(near).filter_map(|(_, c)| {
                let id = Id(c.user_data as u64);
                Some((id, self.made.get(&id)?)).filter(|(_, m)| m.kind == Kind::Solid)
            });
            let mut inside: Vec<Id> = moved
                .iter()
                .filter(|(_, _, reach)| reach.intersects(&near))
                .map(|(id, m, _)| (*id, *m))
                .chain(solids)
                .filter(|(_, m)| !matches!(m.form, Form::Terrain(_)))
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
                .map(|(id, _)| id)
                .collect();
            inside.sort_unstable();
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

    /// Does something to the body of a `Body`; false without one.
    fn body(&mut self, id: Id, act: impl FnOnce(&mut RigidBody)) -> Option<RigidBodyHandle> {
        let made = self.made.get(&id).filter(|m| m.kind == Kind::Body)?;
        act(&mut self.rapier.bodies[made.handle]);
        Some(made.handle)
    }

    fn lasting(&mut self, id: Id, act: impl FnOnce(&mut RigidBody)) -> bool {
        let handle = self.body(id, act);
        self.forced.extend(handle);
        handle.is_some()
    }

    /// What touches a shape placed somewhere, in creation order.
    fn within(&self, form: &Form, at: Pose) -> Vec<Id> {
        let Some(area) = form.rapier() else {
            return vec![];
        };
        let area = area.build();
        self.made
            .iter()
            .filter(|(_, made)| made.kind != Kind::Sensor)
            .filter(|(_, made)| {
                let collider = &self.rapier.colliders[made.collider];
                let now = self.rapier.bodies[made.handle].position();
                intersection_test(now, collider.shape(), &at, area.shape())
                    .is_ok_and(|hit| hit.intersecting)
            })
            .map(|(id, _)| *id)
            .collect()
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
        // All the way fits in this box: what is outside is not cast against.
        let (end, margin) = (origin + delta, Vector::splat(radius.max(0.0) + 0.01));
        let way = Aabb::new(origin.min(end) - margin, origin.max(end) + margin);
        // How far the way meets one object, when it does.
        let meets = |(id, made): (Id, &Made)| {
            if ignore == Some(id) || made.kind == Kind::Sensor {
                return None;
            }
            let collider = &self.rapier.colliders[made.collider];
            if groups.is_some_and(|g| !g.test(collider.collision_groups())) {
                return None;
            }
            let shape = collider.shape();
            let at = self.rapier.bodies[made.handle].position();
            if !way.intersects(&shape.compute_aabb(at)) {
                return None;
            }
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
            Some((id, distance))
        };
        // Rapier's tree skips the solids that are far; the others moved after it
        // was made, so each of them is looked at.
        let tree = self
            .rapier
            .query_pipeline_with_filter(QueryFilter::default().exclude_sensors());
        let solids = tree.intersect_aabb_conservative(way).filter_map(|(_, c)| {
            let id = Id(c.user_data as u64);
            Some((id, self.made.get(&id)?)).filter(|(_, m)| m.kind == Kind::Solid)
        });
        let moving = self
            .made
            .iter()
            .filter(|(_, m)| matches!(m.kind, Kind::Walker | Kind::Body))
            .map(|(id, m)| (*id, m));
        // Of two as near, the older: the tree has no order to rely on.
        let nearer = |a: &(Id, f32), b: &(Id, f32)| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0));
        let hit = moving.chain(solids).filter_map(meets).min_by(nearer);
        // The old way, over every object: it must find the same.
        #[cfg(test)]
        assert_eq!(
            hit,
            self.made
                .iter()
                .filter_map(|(id, m)| meets((*id, m)))
                .min_by(nearer)
        );
        hit.map(|(id, distance)| Hit {
            id,
            distance,
            point: array(ray.point_at(distance)),
        })
    }

    /// Pairs that are inside each other, and how deep. Two solids may cross, and so may
    /// what `Groups` keep from colliding. It reads the components, so it also answers before the first step.
    pub(crate) fn overlaps(w: &World) -> Vec<(Id, Id, f32)> {
        let mut now = Self::default();
        now.sync(w, w.ids.keys().copied().collect());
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
        let through = joint::through(w);
        let mut found = vec![];
        for (i, (a, kind, stepped, one, near)) in blocks.iter().enumerate() {
            for (b, other_kind, other_stepped, other, far) in &blocks[i + 1..] {
                if (*kind, *other_kind) == (Kind::Solid, Kind::Solid) || !near.intersects(far) {
                    continue;
                }
                if !one.collision_groups().test(other.collision_groups())
                    || through.contains(&(*a, *b))
                {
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

    /// Pushes a `Body` through its center, in kilogram metres per second; one just
    /// spawned gets it in its first step. False for anything else.
    pub fn impulse(&mut self, id: Id, push: [f32; 3]) -> bool {
        self.push(id, vector(push), None)
    }

    /// Like `impulse` at a point of the world, which also makes it spin.
    pub fn impulse_at(&mut self, id: Id, push: [f32; 3], point: [f32; 3]) -> bool {
        self.push(id, vector(push), Some(vector(point)))
    }

    fn push(&mut self, id: Id, push: Vector, point: Option<Vector>) -> bool {
        let new = kind(self, id) == Some(Kind::Body);
        let physics = &mut self.parts.physics;
        let made = physics.body(id, |b| match point {
            Some(point) => b.apply_impulse_at_point(push, point, true),
            None => b.apply_impulse(push, true),
        });
        if made.is_none() && new && !physics.made.contains_key(&id) {
            physics.early.push((id, push, point));
            return true;
        }
        made.is_some()
    }

    /// Pushes a `Body` through its center during the next step, in newtons: call it in
    /// every step for as long as it lasts. Forces of one step add up. False for anything
    /// but a `Body`, and before its first step.
    pub fn force(&mut self, id: Id, force: [f32; 3]) -> bool {
        let physics = &mut self.parts.physics;
        physics.lasting(id, |b| b.add_force(vector(force), true))
    }

    /// Like `force` at a point of the world, which also turns it.
    pub fn force_at(&mut self, id: Id, force: [f32; 3], point: [f32; 3]) -> bool {
        let physics = &mut self.parts.physics;
        physics.lasting(id, |b| {
            b.add_force_at_point(vector(force), vector(point), true)
        })
    }

    /// Turns a `Body` about an axis of the world during the next step, in newton metres.
    pub fn torque(&mut self, id: Id, torque: [f32; 3]) -> bool {
        let physics = &mut self.parts.physics;
        physics.lasting(id, |b| b.add_torque(vector(torque), true))
    }

    /// What has a collider that touches this shape at `at`, turned as a `Rotation`, as
    /// of the last step, in creation order: for blasts, reach and room to place
    /// something. Sensors are left out, as are `Mesh` and `Hull` as the shape.
    pub fn within(&self, at: [f32; 3], turn: [f32; 3], shape: Collider) -> Vec<Id> {
        let form = Form::Collider(shape);
        self.parts.physics.within(&form, pose(at, turn))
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
        w.spawn((
            Pos([0.0, -0.5, 0.0]),
            Shape::Box([40.0, 1.0, 40.0]),
            Collider::from(Shape::Box([40.0, 1.0, 40.0])),
            Solid,
        ));
    }

    fn person(w: &mut World, at: [f32; 3], velocity: [f32; 3]) -> Id {
        let shape = Shape::Capsule {
            radius: 0.3,
            height: 1.8,
        };
        let walker = Walker {
            velocity,
            grounded: false,
            step: 0.3,
            slope: 45.0,
            mass: 80.0,
        };
        w.spawn((
            Name("person".into()),
            Pos(at),
            shape,
            Collider::from(shape),
            walker,
        ))
    }

    #[test]
    fn a_force_lasts_one_step_and_a_shape_finds_what_it_touches() {
        let mut g = Game::new().setup(|w| {
            floor(w);
            let ball = Shape::Sphere(0.5);
            w.spawn((
                Pos([0.0, 5.0, 0.0]),
                ball,
                Collider::from(ball),
                Body::new(2.0),
            ));
        });
        run(&mut g, 1);
        let ball = Id(2);
        let steps = (1.0 / g.world.delta()).round() as u32;
        let along = |g: &Game| g.world.get::<Pos>(ball).unwrap().0[0];
        for _ in 0..steps {
            assert!(g.world.force(ball, [2.0, 0.0, 0.0]));
            run(&mut g, 1);
        }
        // 2 newtons on 2 kilograms for a second.
        let first = along(&g);
        assert!((first - 0.5).abs() < 0.05, "{first}");
        run(&mut g, steps);
        let second = along(&g) - first;
        assert!((second - 1.0).abs() < 0.05, "{second}");
        assert!(!g.world.force(Id(1), [1.0; 3]));
        let at = g.world.get::<Pos>(ball).unwrap().0;
        assert_eq!(g.world.within(at, [0.0; 3], Collider::Sphere(0.2)), [ball]);
        assert_eq!(
            g.world.within([0.0; 3], [0.0; 3], Collider::Box([1.0; 3])),
            [Id(1)]
        );
    }

    /// A still world costs the step nothing: what `profile` counts says so.
    #[test]
    fn a_still_world_is_not_read_again() {
        let mut g = Game::new().setup(|w| {
            let floor = Shape::Box([4.0, 1.0, 4.0]);
            w.spawn((Pos::default(), Collider::from(floor), Solid));
        });
        let read = |g: &mut Game| {
            let reply = g.handle(&serde_json::json!({"op": "profile", "n": 5}));
            reply["work"]["physics_read"].clone()
        };
        assert_eq!(read(&mut g), 1);
        assert_eq!(read(&mut g), 0);
    }

    #[test]
    fn a_walker_pushes_a_body_and_a_blow_turns_it() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 2.0]);
                w.spawn((
                    Pos([0.0, 0.5, 2.0]),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                ));
            });
        let id = Id(3);
        run(&mut g, 90);
        let pushed = g.world.get::<Pos>(id).unwrap().0;
        assert!(pushed[2] > 2.5, "{pushed:?}");
        assert!(g.world.impulse(id, [20.0, 60.0, 0.0]));
        assert!(!g.world.impulse(Id(1), [1.0; 3]), "a solid ignores it");
        let new = g
            .world
            .spawn((Pos([0.0, 9.0, 0.0]), Body::new(1.0), Collider::Sphere(0.1)));
        assert!(g.world.impulse(new, [5.0, 0.0, 0.0]));
        g.step();
        assert!(
            g.world.get::<Pos>(new).unwrap().0[0] > 0.05,
            "pushed in its first step"
        );
        run(&mut g, 20);
        let thrown = g.world.get::<Pos>(id).unwrap().0;
        assert!(thrown[1] > 0.8 && thrown[0] > 0.3, "{thrown:?}");
    }

    #[test]
    fn a_jump_leaves_the_ground_ends_at_a_ceiling_and_lands() {
        let top = |ceiling: bool| {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    floor(w);
                    person(w, [0.0, 0.9, 0.0], [0.0; 3]);
                    if ceiling {
                        w.spawn((
                            Pos([0.0, 2.5, 0.0]),
                            Shape::Box([4.0, 1.0, 4.0]),
                            Collider::from(Shape::Box([4.0, 1.0, 4.0])),
                            Solid,
                        ));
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
    fn a_walker_that_climbs_nothing_keeps_its_speed_on_flat_ground_and_off_ramps() {
        // How far up and along it went in 1 s, over a floor or into a ramp.
        let walk = |slope: f32, ramp: bool| {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    floor(w);
                    if ramp {
                        let shape = Shape::Box([4.0, 1.0, 6.0]);
                        w.spawn((
                            Pos([0.0, 0.0, 2.5]),
                            Rotation([-25.0, 0.0, 0.0]),
                            shape,
                            Collider::from(shape),
                            Solid,
                        ));
                    }
                    let id = person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
                    let walker = w.get::<Walker>(id).unwrap();
                    w.set(
                        id,
                        Walker {
                            slope,
                            step: 0.0,
                            ..walker
                        },
                    );
                });
            run(&mut g, 60);
            let id = Id(if ramp { 3 } else { 2 });
            let [_, y, z] = g.world.get::<Pos>(id).unwrap().0;
            (y - 0.9, z)
        };
        for slope in [0.0, 45.0] {
            let (up, along) = walk(slope, false);
            assert!(up.abs() < 0.01 && along > 2.95, "{slope}: {up} {along}");
        }
        let (up, _) = walk(0.0, true);
        assert!(up < 0.05, "climbed {up}");
        let (up, _) = walk(45.0, true);
        assert!(up > 0.3, "did not climb: {up}");
    }

    #[test]
    fn a_walker_climbs_stairs_and_small_edges_but_not_a_tall_one() {
        // Steps of this height, each 0.5 deep, then back down on the other side.
        let walk = |rise: f32, count: usize| {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    floor(w);
                    for i in 1..=count {
                        let (top, half) = (rise * i as f32, 1.0 + (count - i) as f32 * 0.5);
                        let size = [4.0, top, half * 2.0];
                        w.spawn((
                            Pos([0.0, top / 2.0, 5.0]),
                            Shape::Box(size),
                            Collider::from(Shape::Box(size)),
                            Solid,
                        ));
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
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                w.spawn((
                    Pos([0.0, -0.5, 0.0]),
                    Shape::Box([2.0, 1.0, 2.0]),
                    Collider::from(Shape::Box([2.0, 1.0, 2.0])),
                    Solid,
                    Carry,
                ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                w.spawn((
                    Pos([0.0, 0.5, 0.0]),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let bullet = (
                    Pos([0.0, 5.0, 0.0]),
                    Shape::Sphere(0.1),
                    Collider::from(Shape::Sphere(0.1)),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                );
                w.spawn(bullet);
                w.spawn((
                    Pos([0.0, 5.0, 3.0]),
                    Shape::Box([2.0, 2.0, 0.01]),
                    Collider::from(Shape::Box([2.0, 2.0, 0.01])),
                    Sensor,
                ));
                w.spawn((
                    Pos([0.0, 5.0, 50.0]),
                    Shape::Box([4.0, 4.0, 1.0]),
                    Collider::from(Shape::Box([4.0, 4.0, 1.0])),
                    Solid,
                ));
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

    fn block(
        at: [f32; 3],
        size: [f32; 3],
        groups: Groups,
    ) -> (Pos, Shape, Collider, Solid, Groups) {
        (
            Pos(at),
            Shape::Box(size),
            Collider::from(Shape::Box(size)),
            Solid,
            groups,
        )
    }

    /// Everyone except these groups.
    fn except(group: u32, not: u32) -> Groups {
        Groups { group, mask: !not }
    }

    #[test]
    fn a_shot_goes_through_its_team_and_hits_the_others() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let shape = Shape::Sphere(0.1);
                w.spawn((
                    Pos([0.0, 1.0, 0.0]),
                    shape,
                    Collider::from(shape),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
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
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    floor(w);
                    let id = person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
                    w.set(id, except(RED, 0));
                    w.spawn(block([0.0, 1.0, 3.0], [4.0, 2.0, 0.2], except(1, not)));
                    let area = Shape::Box([4.0; 3]);
                    w.spawn((
                        Pos([0.0; 3]),
                        area,
                        Collider::from(area),
                        Sensor,
                        except(1, not),
                    ));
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
        // Solids are seen too: the floor.
        assert_eq!(inside, [Id(1), Id(2)]);
        let (z, y, inside) = play(RED);
        assert!(z > 4.5 && (y - 0.9).abs() < 0.05, "{z} {y}");
        assert_eq!(inside, [Id(1)]);
    }

    #[test]
    fn a_lift_takes_a_walker_through_what_it_does_not_collide_with() {
        let rise = |not: u32| {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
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
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                // Falls 2 m: 6.3 m/s.
                person(w, [0.0, 2.9, 0.0], [0.0; 3]);
                let mass = Body {
                    mass: 2.0,
                    friction: 0.5,
                    ..Body::new(10.0)
                };
                w.spawn((
                    Pos([5.0, 2.5, 0.0]),
                    Shape::Box([1.0; 3]),
                    Collider::Box([1.0; 3]),
                    mass,
                ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 1.0]);
                person(w, [0.0, 0.9, 2.0], [0.0, 0.0, -1.0]);
            });
        let (started, nearest, _) = meet(&mut g, 2, 300);
        assert_eq!(started, [((2, 3), 1)].into());
        assert!(nearest > 0.59, "{nearest}");

        // Three push a wall, whoever was made first.
        for order in [[0.0, 1.0, 2.0], [2.0, 1.0, 0.0]] {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    floor(w);
                    for z in order {
                        person(w, [0.0, 0.9, z], [0.0, 0.0, 2.0]);
                    }
                    w.spawn((
                        Pos([0.0, 1.0, 4.0]),
                        Shape::Box([9.0, 2.0, 0.2]),
                        Collider::from(Shape::Box([9.0, 2.0, 0.2])),
                        Solid,
                    ));
                });
            let (started, nearest, paths) = meet(&mut g, 3, 400);
            assert!(started.values().all(|n| *n == 1), "{started:?}");
            assert!(nearest > 0.59, "{nearest}");
            assert!(paths.iter().all(|p| *p < 0.02), "{paths:?}");
        }
    }

    #[test]
    fn who_walks_away_is_not_held_by_who_follows() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
                person(w, [0.0, 0.9, 1.0], [0.0, 0.0, 1.0]);
                // Too narrow to pass.
                for x in [-0.85, 0.85] {
                    w.spawn((
                        Pos([x, 1.0, 5.0]),
                        Shape::Box([1.0, 2.0, 14.0]),
                        Collider::from(Shape::Box([1.0, 2.0, 14.0])),
                        Solid,
                    ));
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
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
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
    fn a_walker_stands_on_the_flat_end_of_a_cylinder() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let disc = Shape::Cylinder {
                    radius: 2.0,
                    height: 0.5,
                };
                w.spawn((Pos::default(), disc, Collider::from(disc), Solid));
                person(w, [1.0, 2.0, 0.0], [0.0; 3]);
            });
        run(&mut g, 120);
        let Pos([_, y, _]) = g.world.get(Id(2)).unwrap();
        assert!((y - 1.15).abs() < 0.05, "{y}");
    }

    #[test]
    fn a_light_crowd_keeps_apart_stays_inside_walls_and_uses_the_cores_alike() {
        let play = |multithread| {
            let mut g = Game::new()
                .setup(move |w| {
                    (w.light_crowd, w.multithread) = (true, multithread);
                    w.gravity = [0.0, -9.81, 0.0];
                    floor(w);
                    // A wall that the whole crowd is pressed against, at x = 0.
                    w.spawn((Pos([0.5, 1.0, 0.0]), Collider::Box([1.0, 2.0, 20.0]), Solid));
                    for i in 0..30 {
                        let z = (i % 6) as f32 - 2.5;
                        person(w, [-1.0 - (i / 6) as f32, 0.9, z], [0.0; 3]);
                    }
                })
                .tick(|w| {
                    for (id, mut walker) in w.each::<Walker>() {
                        let Pos([_, _, z]) = w.get(id).unwrap();
                        walker.velocity[0] = 2.0;
                        walker.velocity[2] = -z;
                        w.set(id, walker);
                    }
                });
            meet(&mut g, 30, 400)
        };
        let (started, nearest, paths) = play(false);
        assert!(!started.is_empty());
        // Capsules of radius 0.3: pressed, they overlap less than half.
        assert!(nearest > 0.35, "{nearest}");
        assert!(paths.iter().all(|v| v.is_finite()));
        assert_eq!((started, nearest, paths), play(true));
    }

    #[test]
    #[ignore = "a measure, not a check: run with --release --nocapture"]
    fn crowd_time() {
        let modes = [
            ("full", false, false),
            ("light", true, false),
            ("light+cores", true, true),
        ];
        for (count, (mode, light, cores)) in [100, 300, 1000]
            .into_iter()
            .flat_map(|count| modes.map(|mode| (count, mode)))
        {
            let mut g = Game::new()
                .setup(move |w| {
                    (w.light_crowd, w.multithread) = (light, cores);
                    w.gravity = [0.0, -9.81, 0.0];
                })
                .setup(move |w| {
                    floor(w);
                    let side = (count as f32).sqrt().ceil() as usize;
                    for i in 0..count {
                        let at = |n: usize| (n as f32 - side as f32 / 2.0) * 1.2;
                        person(w, [at(i % side), 0.9, at(i / side)], [0.0; 3]);
                    }
                })
                .tick(|w| {
                    for (id, mut walker) in w.each::<Walker>() {
                        let Pos([x, _, z]) = w.get(id).unwrap();
                        let away = x.hypot(z).max(0.1);
                        walker.velocity[0] = -3.0 * x / away;
                        walker.velocity[2] = -3.0 * z / away;
                        w.set(id, walker);
                    }
                });
            for (label, steps) in [("spread", 30), ("clumped", 300)] {
                run(&mut g, steps);
                let start = std::time::Instant::now();
                run(&mut g, 30);
                let each = start.elapsed().as_secs_f64() * 1000.0 / 30.0;
                println!("{count} {mode} {label}: {each:.2} ms");
            }
        }
    }

    /// A floor of tiles, bodies that land on it and sensors around them.
    fn level(tiles: usize, bodies: usize, sensors: usize) -> Game {
        Game::new().setup(move |w| {
            w.gravity = [0.0, -9.81, 0.0];
            let side = (tiles as f32).sqrt().ceil() as usize;
            let at = |i: usize, y| Pos([(i % side) as f32 * 2.0, y, (i / side) as f32 * 2.0]);
            for i in 0..tiles {
                w.spawn((at(i, -0.5), Collider::Box([2.0, 1.0, 2.0]), Solid));
            }
            for i in 0..bodies {
                let at = at(i * (tiles / bodies), 1.0);
                w.spawn((at, Collider::Box([0.5; 3]), Body::new(1.0)));
            }
            for i in 0..sensors {
                let at = at(i * (tiles / sensors), 0.5);
                w.spawn((at, Collider::Box([3.0; 3]), Sensor));
            }
        })
    }

    /// Sensors ask Rapier's tree who is near: nobody that is inside may be left out,
    /// not even a solid that the game moves or an object that changes in the middle.
    #[test]
    fn sensors_find_everyone_inside() {
        let mut g = level(100, 20, 10).tick(|w| {
            let t = w.tick() as f32;
            let solids = w.each::<Solid>();
            w.set(solids[0].0, Pos([t * 0.2, 0.5, 4.0]));
            w.set(solids[1].0, Collider::Sphere(1.0 + t * 0.01));
            let sensors = w.each::<Sensor>();
            w.set(sensors[1].0, Pos([4.0, 0.5, t * 0.2]));
            if w.tick() == 30 {
                w.despawn(solids[2].0);
            }
        });
        for _ in 0..60 {
            run(&mut g, 1);
            let p = &g.world.parts.physics;
            for (id, area) in p.made.iter().filter(|(_, m)| m.kind == Kind::Sensor) {
                let area = &p.rapier.colliders[area.collider];
                let found = g.world.touching(*id);
                assert!(found.is_sorted() && !found.is_empty());
                for (other, m) in p.made.iter().filter(|(_, m)| m.kind != Kind::Sensor) {
                    let at = p.rapier.bodies[m.handle].position();
                    let shape = p.rapier.colliders[m.collider].shape();
                    let inside = intersection_test(at, shape, area.position(), area.shape());
                    let inside = inside.unwrap().intersecting;
                    // What moves may also have only passed by.
                    let passes = m.kind == Kind::Body;
                    let found = found.contains(other);
                    assert!(found == inside || (found && passes), "{id:?} {other:?}");
                }
            }
        }
    }

    #[test]
    #[ignore = "a measure, not a check: run with --release --nocapture"]
    fn level_time() {
        for (tiles, bodies, sensors) in [
            (1000, 20, 0),
            (1000, 20, 50),
            (1000, 1000, 0),
            (16000, 20, 0),
            (16000, 20, 50),
        ] {
            let mut g = level(tiles, bodies, sensors);
            run(&mut g, 60);
            let start = std::time::Instant::now();
            run(&mut g, 60);
            let each = start.elapsed().as_secs_f64() * 1000.0 / 60.0;
            println!("{tiles} tiles, {bodies} bodies, {sensors} sensors: {each:.2} ms");
        }
    }

    #[test]
    fn piled_bodies_repeat_exactly() {
        let play = || {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(|w| {
                    floor(w);
                    for i in 0..125 {
                        let at = [i % 5, i / 25, i / 5 % 5].map(|n| n as f32 * 0.41);
                        let at = [at[0], 0.3 + at[1], at[2]];
                        w.spawn((Pos(at), Collider::Box([0.4; 3]), Body::new(1.0)));
                    }
                });
            run(&mut g, 90);
            let places = g.world.each::<Pos>();
            places.iter().map(|(_, p)| p.0).collect::<Vec<_>>()
        };
        assert_eq!(play(), play());
    }

    #[test]
    fn a_solid_that_the_game_moves_hits_with_its_speed() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                person(w, [0.0, 0.9, 0.0], [0.0; 3]);
                w.spawn((
                    Pos([0.0, 1.0, 2.0]),
                    Shape::Box([1.0, 2.0, 1.0]),
                    Collider::from(Shape::Box([1.0, 2.0, 1.0])),
                    Solid,
                ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                w.spawn((
                    Pos([0.0, 0.6, 0.0]),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                ));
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
                let mut g = Game::new()
                    .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                    .setup(|w| {
                        person(w, [0.0, 1.0, z], [0.0; 3]);
                        let body = Body {
                            mass: 1.0,
                            friction: 0.5,
                            ..Body::new(10.0)
                        };
                        w.spawn((
                            Pos([0.0, 1.0, 0.0]),
                            Shape::Sphere(0.1),
                            Collider::from(Shape::Sphere(0.1)),
                            body,
                        ));
                    });
                run(&mut g, 1);
                g.world.impulse(Id(2), [0.0, 0.0, speed]);
                let mut hits = vec![];
                for _ in 0..20 {
                    run(&mut g, 1);
                    hits.extend(g.world.contacts(Id(2)));
                }
                let hit = hits.first().expect("a hit").impulse;
                let wanted = speed / (1.0 + 1.0 / 80.0);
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
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    let turn = Rotation([tilt, 0.0, 0.0]);
                    w.spawn((
                        Pos([0.0; 3]),
                        turn,
                        Shape::Box([9.0, 1.0, 60.0]),
                        Collider::from(Shape::Box([9.0, 1.0, 60.0])),
                        Solid,
                    ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let turn = Rotation([0.0, 0.0, 20.0]);
                w.spawn((
                    Pos([0.0; 3]),
                    turn,
                    Shape::Box([20.0, 0.2, 9.0]),
                    Collider::from(Shape::Box([20.0, 0.2, 9.0])),
                    Solid,
                ));
                for (z, friction) in [(-1.0, 0.0), (1.0, 0.5)] {
                    let body = Body {
                        friction,
                        ..Body::new(10.0)
                    };
                    w.spawn((
                        Pos([0.0, 0.66, z]),
                        turn,
                        Shape::Box([1.0; 3]),
                        Collider::from(Shape::Box([1.0; 3])),
                        body,
                    ));
                }
            });
        run(&mut g, 60);
        let x = [2, 3].map(|id| g.world.get::<Pos>(Id(id)).unwrap().0[0]);
        assert!(x[0] < -0.4 && x[1] > -0.1, "{x:?}");

        // How high each gets after it first reaches the floor.
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                for (x, restitution) in [(-2.0, 0.9), (2.0, 0.0)] {
                    let body = Body {
                        restitution,
                        friction: 0.5,
                        ..Body::new(10.0)
                    };
                    w.spawn((
                        Pos([x, 2.5, 0.0]),
                        Shape::Sphere(0.5),
                        Collider::from(Shape::Sphere(0.5)),
                        body,
                    ));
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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                floor(w);
                for i in 0..4 {
                    let at = Pos([0.0, 0.5 + 1.2 * i as f32, 0.0]);
                    w.spawn((
                        at,
                        Shape::Box([1.0; 3]),
                        Collider::from(Shape::Box([1.0; 3])),
                        Body {
                            friction: 0.5,
                            ..Body::new(10.0)
                        },
                    ));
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
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(move |w| {
                    let body = (
                        Shape::Box([1.0; 3]),
                        Collider::from(Shape::Box([1.0; 3])),
                        Body {
                            friction: 0.5,
                            ..Body::new(10.0)
                        },
                    );
                    w.spawn((Pos([0.0; 3]), Rotation(turn), body.0, body.1, body.2));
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

    #[test]
    fn a_stretched_model_is_drawn_and_hit_at_the_same_size() {
        let wrap = gltf::texture::WrappingMode::ClampToEdge;
        let mut g = Game::new().setup(move |w| {
            let mut model = w.load_model(&crate::model::sheet(wrap, false, [1.0; 3], None));
            model.stretch = [3.0, 1.0, 1.0];
            let wall = Collider::mesh(&model);
            w.spawn((Pos::default(), model, wall, Solid));
        });
        run(&mut g, 1);
        let [low, high] = g.world.bounds(Id(1)).unwrap();
        assert_eq!([low[0], high[0]], [-3.0, 3.0]);
        let hit = |x: f32| g.world.ray([x, 0.0, -5.0], [x, 0.0, 5.0], None).is_some();
        assert!(hit(2.8) && !hit(3.2));
    }

    /// A 2 m square in XY, from a GLB, `scale` times as large.
    fn panel(w: &mut World, scale: f32) -> Collider {
        let wrap = gltf::texture::WrappingMode::ClampToEdge;
        let mut model = w.load_model(&crate::model::sheet(wrap, false, [1.0; 3], None));
        model.scale = scale;
        Collider::mesh(&model)
    }

    #[test]
    fn glb_scenery_holds_a_walker_and_its_wall_stops_it() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let floor = panel(w, 20.0);
                w.spawn((Pos([0.0; 3]), Rotation([-90.0, 0.0, 0.0]), floor, Solid));
                let wall = panel(w, 3.0);
                w.spawn((Pos([0.0, 0.0, 3.0]), wall, Solid));
                person(w, [0.0, 0.9, 0.0], [0.0, 0.0, 3.0]);
            });
        run(&mut g, 120);
        let [_, y, z] = g.world.get::<Pos>(Id(3)).unwrap().0;
        assert!(
            (y - 0.9).abs() < 0.05 && (2.5..2.75).contains(&z),
            "{y} {z}"
        );
    }

    #[test]
    fn a_walker_flies_without_gravity_and_swims_with_fall_zero() {
        for (gravity, fall) in [(0.0, 1.0), (-9.81, 0.0)] {
            let mut g = Game::new().setup(move |w| {
                w.gravity = [0.0, gravity, 0.0];
                let id = person(w, [0.0, 5.0, 0.0], [1.0, 1.0, 0.0]);
                assert!(w.set(id, Fall(fall)));
            });
            run(&mut g, 60);
            let [x, y, _] = g.world.get::<Pos>(Id(1)).unwrap().0;
            assert!((x - 1.0).abs() < 0.05 && (y - 6.0).abs() < 0.05, "{x} {y}");
        }
    }

    #[test]
    fn a_turning_platform_takes_a_walker_and_a_body_around() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let size = Collider::Box([10.0, 1.0, 10.0]);
                w.spawn((
                    Pos([0.0, -0.5, 0.0]),
                    Rotation::default(),
                    size,
                    Solid,
                    Carry,
                ));
                person(w, [3.0, 0.9, 0.0], [0.0; 3]);
                let body = Body {
                    friction: 0.5,
                    ..Body::new(10.0)
                };
                w.spawn((Pos([-3.0, 0.5, 0.0]), Collider::Box([1.0; 3]), body));
            })
            .tick(|w| {
                if w.tick() > 30 && w.tick() <= 120 {
                    let turned = w.tick() as f32 - 30.0;
                    w.set(Id(1), Rotation([0.0, turned, 0.0]));
                }
            });
        run(&mut g, 150);
        // A quarter turn around Y takes +X to -Z.
        for (id, z) in [(Id(2), -3.0), (Id(3), 3.0)] {
            let at = g.world.get::<Pos>(id).unwrap().0;
            assert!(at[0].abs() < 0.3 && (at[2] - z).abs() < 0.3, "{at:?}");
        }
    }

    #[test]
    fn a_hull_holds_what_falls_on_it_and_fall_floats() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let bear = w.load_model(include_bytes!("../../demo/assets/bear.glb"));
                w.spawn((Pos([0.0; 3]), Collider::hull(&bear), Solid));
                let body = Body {
                    friction: 0.5,
                    ..Body::new(1.0)
                };
                w.spawn((Pos([0.0, 6.0, 0.0]), Collider::Sphere(0.2), body));
                w.spawn((Pos([9.0, 6.0, 0.0]), Collider::Sphere(0.2), body, Fall(0.0)));
            });
        run(&mut g, 45);
        let held = g.world.get::<Pos>(Id(2)).unwrap().0;
        let floating = g.world.get::<Pos>(Id(3)).unwrap().0;
        assert!(held[1] > 0.2, "{held:?}");
        assert_eq!(floating, [9.0, 6.0, 0.0]);
    }

    #[test]
    fn attached_objects_follow_their_owner_in_a_chain() {
        let mut g = Game::new().setup(|w| {
            let held = w.spawn((Pos::default(),));
            let hand = w.spawn((Pos::default(),));
            let owner = w.spawn((Pos([2.0, 0.0, 0.0]), Rotation([0.0, 90.0, 0.0])));
            let mut link = crate::Attach::to(owner);
            link.offset = [0.0, 0.0, 1.0];
            w.set(hand, link);
            link.to = hand;
            w.set(held, link);
        });
        run(&mut g, 1);
        for (id, x) in [(Id(2), 3.0), (Id(1), 4.0)] {
            let at = g.world.get::<Pos>(id).unwrap().0;
            assert!((at[0] - x).abs() < 1e-4 && at[2].abs() < 1e-4, "{at:?}");
        }
    }
}
