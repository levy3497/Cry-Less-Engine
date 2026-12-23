//! Entity-owned collision: one kinematic actor and optional dynamic bodies. Rendering and mesh data are not inputs.
use crate::{
    runtime::{State, Transform},
    scene::{Result, error},
};
use rapier3d::{
    control::{CharacterLength, KinematicCharacterController},
    prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const MAX_COLLIDERS: usize = 32;
pub const MAX_DYNAMIC: usize = 16;
pub const MAX_PATROLS: usize = 16;
pub const MAX_WAYPOINTS: usize = 16;
/// Mass the actor pushes with. The actor itself stays kinematic.
const ACTOR_MASS_KG: f32 = 80.;
const DEFAULT_MASS_KG: f32 = 10.;
pub const DT: f32 = 1. / 60.;
const GROUND_PROBE_M: f32 = 0.003;
const MAX_FALL_M_S: f32 = 100.;
const EPS: f32 = 0.002;
fn centered(v: &[f32; 3]) -> bool {
    v.iter().all(|x| x.to_bits() == 0)
}
fn is_one(v: &u32) -> bool {
    *v == 1
}
fn is_all(v: &u32) -> bool {
    *v == u32::MAX
}
fn one() -> u32 {
    1
}
fn all() -> u32 {
    u32::MAX
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub actor: String,
    pub speed_m_s: f32,
    /// The actor falls with this acceleration. Without it, it keeps to the
    /// ground probe of older scenes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravity_m_s2: Option<f32>,
    /// Upward speed of a jump from the ground. Needs `gravity_m_s2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump_m_s: Option<f32>,
    /// Two held directions move the actor diagonally, at the same speed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub diagonal: bool,
    /// The camera moves with the actor, keeping the framing it was given.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub camera_follow: bool,
    /// Bodies that models do not already give.
    #[serde(default, deserialize_with = "crate::runtime::records")]
    pub colliders: Vec<Body>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::runtime::records"
    )]
    pub triggers: Vec<Trigger>,
    /// Objects that walk a loop by themselves.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::runtime::records"
    )]
    pub patrols: Vec<Patrol>,
}
/// From where the object is declared, through `to`, and back again.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patrol {
    pub entity: String,
    pub to: Vec<[f32; 3]>,
    pub speed_m_s: f32,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub sensor: String,
    /// Objects whose entry fires it. Without any, the actor's does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<String>,
    /// Raised on entry. A trigger names a signal or an action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
    /// Run on entry, if its conditions hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Run when one of those objects leaves, if its conditions hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<String>,
}
impl Trigger {
    pub(crate) fn fired_by(&self, entity: &str, actor: &str) -> bool {
        if self.by.is_empty() {
            entity == actor
        } else {
            self.by.iter().any(|id| id == entity)
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    #[serde(skip)]
    pub from_model: bool,
    pub entity: String,
    pub kind: Kind,
    #[serde(deserialize_with = "crate::runtime::named")]
    pub shape: Shape,
    #[serde(default, skip_serializing_if = "centered")]
    pub offset_m: [f32; 3],
    #[serde(
        default = "crate::runtime::yes",
        skip_serializing_if = "crate::runtime::is_true"
    )]
    pub enabled: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub group: u32,
    #[serde(default = "all", skip_serializing_if = "is_all")]
    pub mask: u32,
    /// Only for dynamic bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f32>,
    /// Surface values of static and dynamic bodies. A contact averages both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friction: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restitution: Option<f32>,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Static,
    Kinematic,
    Sensor,
    Dynamic,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    Box { half_extents_m: [f32; 3] },
    Sphere { radius_m: f32 },
    Capsule { radius_m: f32, half_height_m: f32 },
}
fn bad() -> serde_json::Value {
    error(
        "invalid_physics",
        "Invalid collider configuration",
        "Use unique scene entity IDs, one enabled kinematic actor, finite shapes, uniform scale, at most 32 colliders and 16 dynamic bodies (enabled, 0.1..1000 kg, no initial overlap)",
    )
}
fn groups(body: &Body) -> InteractionGroups {
    InteractionGroups::new(
        Group::from_bits_retain(body.group),
        Group::from_bits_retain(body.mask),
        InteractionTestMode::And,
    )
}
fn vector(v: [f32; 3]) -> Vector {
    Vector::new(v[0], v[1], v[2])
}
fn array(v: Vector) -> [f32; 3] {
    [v.x, v.y, v.z]
}
fn shape(shape: &Shape, scale: f32) -> Option<SharedShape> {
    let positive = |x: f32| x.is_finite() && x > 0. && x * scale <= 100.;
    Some(match *shape {
        Shape::Box { half_extents_m: h } if h.into_iter().all(positive) => {
            SharedShape::cuboid(h[0] * scale, h[1] * scale, h[2] * scale)
        }
        Shape::Sphere { radius_m: r } if positive(r) => SharedShape::ball(r * scale),
        Shape::Capsule {
            radius_m: r,
            half_height_m: h,
        } if positive(r) && h.is_finite() && h >= 0. && (r + h) * scale <= 100. => {
            SharedShape::capsule_y(h * scale, r * scale)
        }
        _ => return None,
    })
}
fn pose(t: &Transform, offset: [f32; 3]) -> Pose {
    // Explicit array conversion keeps CLE's math crate independent of Rapier's.
    // WGSL rotate applies X, then Y, then Z to column vectors.
    let [x, y, z] = t.rotation_degrees.map(f32::to_radians);
    let [x, y, z, w] = (glam::Quat::from_rotation_z(z)
        * glam::Quat::from_rotation_y(y)
        * glam::Quat::from_rotation_x(x))
    .to_array();
    let rotation = Rotation::from_xyzw(x, y, z, w);
    Pose::from_parts(
        vector(t.position) + rotation * vector(offset) * t.scale[0],
        rotation,
    )
}

/// The first actor and every body that an action hands the input to.
fn controllable<'a>(state: &'a State, config: &'a Config) -> BTreeSet<&'a str> {
    state
        .program
        .iter()
        .flat_map(|p| p.actions.values().filter_map(|a| a.control.as_deref()))
        .chain([config.actor.as_str()])
        .collect()
}

pub fn validate(state: &State, config: &Config) -> Result<()> {
    if !crate::runtime::valid_id(&config.actor)
        || !(0.001..=600.).contains(&config.speed_m_s)
        || config
            .gravity_m_s2
            .is_some_and(|g| !(0.1..=100.).contains(&g))
        || config
            .jump_m_s
            .is_some_and(|v| config.gravity_m_s2.is_none() || !(0.1..=MAX_FALL_M_S).contains(&v))
        || config.colliders.is_empty()
        || config.colliders.len() > MAX_COLLIDERS
    {
        return Err(bad());
    }
    let mut ids = BTreeSet::new();
    let controls = controllable(state, config);
    let mut actors = 0;
    for body in &config.colliders {
        let object = state
            .objects
            .iter()
            .find(|o| o.id == body.entity)
            .ok_or_else(bad)?;
        let t = &object.transform;
        if !ids.insert(&body.entity)
            || !crate::runtime::valid_id(&body.entity)
            || !body
                .offset_m
                .into_iter()
                .all(|v| v.is_finite() && v.abs() <= 100.)
            || !t.scale[0].is_finite()
            || !(0.001..=100.).contains(&t.scale[0])
            || t.position.iter().any(|v| !v.is_finite() || v.abs() > 1000.)
            || t.rotation_degrees
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 360.)
            || body.offset_m.iter().any(|v| (*v * t.scale[0]).abs() > 100.)
            || t.scale
                .iter()
                .any(|v| !v.is_finite() || (*v - t.scale[0]).abs() > 1.0e-6)
            || shape(&body.shape, t.scale[0]).is_none()
            || !pose(t, body.offset_m).translation.is_finite()
            // A kinematic body is an actor or walks a patrol.
            || body.kind == Kind::Kinematic
                && (!body.enabled
                    || !controls.contains(body.entity.as_str())
                        && !config.patrols.iter().any(|p| p.entity == body.entity))
            || body.kind == Kind::Dynamic && !body.enabled
            || body
                .mass_kg
                .is_some_and(|m| body.kind != Kind::Dynamic || !(0.1..=1000.).contains(&m))
            // The actor's controller and sensors ignore surface values.
            || [(body.friction, 2.), (body.restitution, 1.)].into_iter().any(|(v, most)| {
                v.is_some_and(|v| {
                    !matches!(body.kind, Kind::Static | Kind::Dynamic) || !(0.0..=most).contains(&v)
                })
            })
        {
            return Err(bad());
        }
        actors +=
            usize::from(controls.contains(body.entity.as_str()) && body.kind == Kind::Kinematic);
    }
    let dynamic = config.colliders.iter().filter(|b| b.kind == Kind::Dynamic);
    let takes_actor = state.program.as_ref().is_some_and(|p| {
        controls.iter().any(|id| {
            p.absent.contains(*id) || p.actions.values().any(|a| a.remove.iter().any(|r| r == id))
        })
    });
    if actors != controls.len() || takes_actor || dynamic.count() > MAX_DYNAMIC {
        return Err(bad());
    }
    if state.program.as_ref().is_some_and(|p| {
        !p.valid(state)
            || p.actions
                .values()
                .any(|a| a.move_to.as_ref().is_some_and(|(id, _)| ids.contains(id)))
    }) {
        return Err(bad());
    }
    let mut walkers = BTreeSet::new();
    if config.patrols.len() > MAX_PATROLS
        || config.patrols.iter().any(|p| {
            !walkers.insert(&p.entity)
                || controls.contains(p.entity.as_str())
                || !state.objects.iter().any(|o| o.id == p.entity)
                // A sensor only reports; a kinematic body carries and pushes.
                || config.colliders.iter().any(|b| {
                    b.entity == p.entity && !matches!(b.kind, Kind::Sensor | Kind::Kinematic)
                })
                || !(1..=MAX_WAYPOINTS).contains(&p.to.len())
                || p.to.iter().flatten().any(|v| !(-1000.0..=1000.0).contains(v))
                || !(0.001..=600.).contains(&p.speed_m_s)
                || state.program.as_ref().is_some_and(|program| {
                    program
                        .actions
                        .values()
                        .any(|a| a.move_to.as_ref().is_some_and(|(id, _)| *id == p.entity))
                })
        })
    {
        return Err(bad());
    }
    // One trigger per sensor and object that enters it.
    let mut pairs = BTreeSet::new();
    if config.triggers.len() > MAX_COLLIDERS
        || config.triggers.iter().any(|t| {
            let firers: Vec<&String> = if t.by.is_empty() {
                vec![&config.actor]
            } else {
                t.by.iter().collect()
            };
            firers.len() > MAX_COLLIDERS
                || firers.into_iter().any(|id| {
                    !pairs.insert((&t.sensor, id)) || *id == t.sensor || !ids.contains(id)
                })
                || !config
                    .colliders
                    .iter()
                    .any(|b| b.entity == t.sensor && b.kind == Kind::Sensor)
                || state.program.as_ref().is_none_or(|p| {
                    t.signal.is_some() && t.action.is_some()
                        || t.signal.is_none() && t.action.is_none() && t.exit.is_none()
                        || t.signal.as_ref().is_some_and(|s| !p.sensors.contains(s))
                        || [&t.action, &t.exit]
                            .into_iter()
                            .flatten()
                            .any(|a| !p.actions.contains_key(a))
                })
        })
    {
        return Err(bad());
    }
    Ok(())
}

struct Route {
    patrol: Patrol,
    body: Option<Body>,
    authored: Transform,
}
impl Route {
    /// Where the object is on a tick. It depends on nothing else, so replays
    /// and resets agree.
    fn at(&self, tick: u64) -> [f32; 3] {
        let start = self.authored.position;
        let points: Vec<_> = std::iter::once(start)
            .chain(self.patrol.to.iter().copied())
            .chain(std::iter::once(start))
            .map(vector)
            .collect();
        let total: f64 = points
            .windows(2)
            .map(|p| f64::from(p[0].distance(p[1])))
            .sum();
        if total <= 0. {
            return start;
        }
        let mut left = (tick as f64 * f64::from(self.patrol.speed_m_s) / 60. % total) as f32;
        for pair in points.windows(2) {
            let length = pair[0].distance(pair[1]);
            if left < length {
                return array(pair[0].lerp(pair[1], left / length));
            }
            left -= length;
        }
        start
    }
}

/// What changes with the actor. The controlled one lives in the fields of
/// `World`; the others wait here, where they stopped, as solid obstacles.
// shortcut: a waiting actor neither falls nor rides a moving platform; step
// every actor when a game needs them to keep living.
struct Actor {
    handle: ColliderHandle,
    shape: SharedShape,
    groups: InteractionGroups,
    offset: Vector,
    start: Pose,
    current: Pose,
    fall: Fall,
    sensors: BTreeSet<String>,
}
fn waiting(
    source: &[(Body, Transform)],
    built: &PhysicsWorld,
    handle: ColliderHandle,
    id: &str,
) -> Result<Actor> {
    let (body, transform) = source
        .iter()
        .find(|(b, _)| b.entity == id)
        .ok_or_else(bad)?;
    let collider = &built.colliders[handle];
    let start = *collider.position();
    Ok(Actor {
        handle,
        shape: collider.shared_shape().clone(),
        groups: groups(body),
        offset: start.rotation * vector(body.offset_m) * transform.scale[0],
        start,
        current: start,
        fall: Fall::default(),
        sensors: BTreeSet::new(),
    })
}

pub struct World {
    /// The actor a reset gives the input back to.
    first: String,
    parked: BTreeMap<String, Actor>,
    pub history: crate::events::History,
    world: PhysicsWorld,
    ids: HashMap<ColliderHandle, String>,
    handles: BTreeMap<String, ColliderHandle>,
    actor: String,
    actor_handle: ColliderHandle,
    actor_shape: SharedShape,
    actor_groups: InteractionGroups,
    offset: Vector,
    start: Pose,
    current: Pose,
    speed: f32,
    tick: u64,
    pub round: u64,
    sensors: BTreeSet<String>,
    /// Sensor and object pairs, besides the actor's, that triggers ask about.
    watched: BTreeSet<(String, String)>,
    /// Watched pairs overlapping on the last tick.
    inside: BTreeSet<(String, String)>,
    /// Where each watched object was on the last tick it took part.
    previous: BTreeMap<String, Pose>,
    pub contacts: Vec<Record>,
    dropped: usize,
    /// Scene colliders in insertion order, kept to rebuild the world on reset.
    source: Vec<(Body, Transform)>,
    dynamic: BTreeMap<String, Dynamic>,
    absent: BTreeSet<String>,
    routes: Vec<Route>,
    gravity: Option<f32>,
    jump: Option<f32>,
    diagonal: bool,
    /// Vertical state, only used with gravity.
    fall: Fall,
}
#[derive(Clone, Copy, Default)]
struct Fall {
    speed: f32,
    grounded: bool,
    /// A jump asked for and not yet taken by a tick.
    requested: bool,
}
struct Dynamic {
    handle: RigidBodyHandle,
    authored: Transform,
    start: Pose,
    active: bool,
}
struct Built {
    world: PhysicsWorld,
    ids: HashMap<ColliderHandle, String>,
    handles: BTreeMap<String, ColliderHandle>,
    dynamic: BTreeMap<String, Dynamic>,
}
fn build(source: &[(Body, Transform)]) -> Result<Built> {
    let mut world = PhysicsWorld::new();
    world.integration_parameters.dt = DT;
    let mut ids = HashMap::new();
    let mut handles = BTreeMap::new();
    let mut dynamic = BTreeMap::new();
    for (body, transform) in source {
        let scale = transform.scale[0];
        let mut collider = ColliderBuilder::new(shape(&body.shape, scale).ok_or_else(bad)?)
            .sensor(body.kind == Kind::Sensor)
            .enabled(body.enabled)
            .collision_groups(groups(body));
        if let Some(v) = body.friction {
            collider = collider.friction(v);
        }
        if let Some(v) = body.restitution {
            collider = collider.restitution(v);
        }
        let handle = if body.kind == Kind::Dynamic {
            // The body origin is the entity origin, so its pose is the entity pose.
            let start = pose(transform, [0.; 3]);
            let [x, y, z] = body.offset_m.map(|v| v * scale);
            let (rigid, handle) = world.insert(
                RigidBodyBuilder::dynamic()
                    .pose(start)
                    .can_sleep(false)
                    .ccd_enabled(true),
                collider
                    .translation(Vector::new(x, y, z))
                    .mass(body.mass_kg.unwrap_or(DEFAULT_MASS_KG)),
            );
            dynamic.insert(
                body.entity.clone(),
                Dynamic {
                    handle: rigid,
                    authored: transform.clone(),
                    start,
                    active: true,
                },
            );
            handle
        } else {
            world.insert_collider(collider.position(pose(transform, body.offset_m)), None)
        };
        ids.insert(handle, body.entity.clone());
        handles.insert(body.entity.clone(), handle);
    }
    world.detect_collisions(&(), &());
    // The collision-only pass consumes the change flags that would register the
    // bodies with the solver; without this a box never falls until pushed.
    for body in dynamic.values() {
        world.bodies[body.handle].wake_up(true);
    }
    Ok(Built {
        world,
        ids,
        handles,
        dynamic,
    })
}
/// Scene rotations apply X, then Y, then Z.
fn degrees(rotation: Rotation) -> [f32; 3] {
    let (z, y, x) = glam::Quat::from_xyzw(rotation.x, rotation.y, rotation.z, rotation.w)
        .to_euler(glam::EulerRot::ZYX);
    [x, y, z].map(f32::to_degrees)
}
/// Initial solid penetration is rejected rather than silently moving author content.
fn overlapping(source: &[(Body, Transform)], actors: &BTreeSet<&str>) -> Result<bool> {
    let solid = |b: &Body| b.enabled && b.kind != Kind::Sensor;
    let moves = |b: &Body| actors.contains(b.entity.as_str()) || b.kind == Kind::Dynamic;
    for (i, (a, at)) in source.iter().enumerate() {
        for (b, bt) in &source[i + 1..] {
            if !(moves(a) || moves(b)) || !solid(a) || !solid(b) || !groups(a).test(groups(b)) {
                continue;
            }
            let found = rapier3d::parry::query::contact(
                &pose(at, a.offset_m),
                &*shape(&a.shape, at.scale[0]).ok_or_else(bad)?,
                &pose(bt, b.offset_m),
                &*shape(&b.shape, bt.scale[0]).ok_or_else(bad)?,
                EPS,
            )
            .map_err(|_| bad())?;
            if found.is_some_and(|c| c.dist < -EPS) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[derive(Serialize)]
pub struct RayHit {
    pub entity: String,
    pub distance_m: f32,
    pub point_m: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Record {
    WorldBoundary {
        entity: String,
        tick: u64,
    },
    Contact {
        entity: String,
        other: String,
        tick: u64,
        normal: [f32; 3],
        point_m: [f32; 3],
        distance_m: f32,
    },
    SensorEnter {
        entity: String,
        other: String,
        tick: u64,
    },
    SensorExit {
        entity: String,
        other: String,
        tick: u64,
    },
}
impl World {
    pub fn new(state: &State, config: &Config) -> Result<Self> {
        validate(state, config)?;
        let object = |id: &str| state.objects.iter().find(|o| o.id == id).ok_or_else(bad);
        let mut source = vec![];
        for body in &config.colliders {
            source.push((body.clone(), object(&body.entity)?.transform.clone()));
        }
        // With dynamic bodies the solver depends on insertion order, so the file
        // order must not matter. Scenes without them keep their previous order.
        if source.iter().any(|(b, _)| b.kind == Kind::Dynamic) {
            source.sort_by(|a, b| a.0.entity.cmp(&b.0.entity));
        }
        let absent = |id: &str| {
            state
                .program
                .as_ref()
                .is_some_and(|p| p.absent.contains(id))
        };
        let present: Vec<_> = source
            .iter()
            .filter(|(b, _)| !absent(&b.entity))
            .cloned()
            .collect();
        let controls = controllable(state, config);
        if overlapping(&present, &controls)? {
            return Err(bad());
        }
        let Built {
            world,
            ids,
            handles,
            dynamic,
        } = build(&source)?;
        let routes = config
            .patrols
            .iter()
            .map(|patrol| {
                Ok(Route {
                    patrol: patrol.clone(),
                    body: config
                        .colliders
                        .iter()
                        .find(|b| b.entity == patrol.entity)
                        .cloned(),
                    authored: object(&patrol.entity)?.transform.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let actor = waiting(&source, &world, handles[&config.actor], &config.actor)?;
        let parked = controls
            .iter()
            .filter(|id| **id != config.actor)
            .map(|id| Ok((id.to_string(), waiting(&source, &world, handles[*id], id)?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let watched: BTreeSet<(String, String)> = config
            .triggers
            .iter()
            .flat_map(|t| t.by.iter().map(|id| (t.sensor.clone(), id.clone())))
            .filter(|(_, id)| !controls.contains(id.as_str()))
            .collect();
        let previous = watched
            .iter()
            .filter(|(_, id)| !absent(id))
            .map(|(_, id)| (id.clone(), *world.colliders[handles[id]].position()))
            .collect();
        Ok(Self {
            history: crate::events::History::default(),
            watched,
            inside: BTreeSet::new(),
            previous,
            world,
            ids,
            handles,
            actor: config.actor.clone(),
            first: config.actor.clone(),
            parked,
            actor_handle: actor.handle,
            actor_shape: actor.shape,
            actor_groups: actor.groups,
            offset: actor.offset,
            start: actor.start,
            current: actor.current,
            speed: config.speed_m_s,
            tick: 0,
            round: 1,
            sensors: BTreeSet::new(),
            contacts: vec![],
            dropped: 0,
            source,
            dynamic,
            absent: BTreeSet::new(),
            routes,
            gravity: config.gravity_m_s2,
            jump: config.jump_m_s,
            diagonal: config.diagonal,
            fall: Fall::default(),
        })
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn position(&self) -> [f32; 3] {
        array(self.current.translation - self.offset)
    }
    /// Hands the input to another actor from the next tick on.
    pub fn control(&mut self, id: &str) {
        let Some(mut next) = self.parked.remove(id) else {
            return;
        };
        use std::mem::swap;
        swap(&mut self.actor_handle, &mut next.handle);
        swap(&mut self.actor_shape, &mut next.shape);
        swap(&mut self.actor_groups, &mut next.groups);
        swap(&mut self.offset, &mut next.offset);
        swap(&mut self.start, &mut next.start);
        swap(&mut self.current, &mut next.current);
        swap(&mut self.fall, &mut next.fall);
        swap(&mut self.sensors, &mut next.sensors);
        next.fall.requested = false;
        self.parked
            .insert(std::mem::replace(&mut self.actor, id.to_string()), next);
    }
    pub fn reset(&mut self) {
        let first = self.first.clone();
        self.control(&first);
        self.history.reset();
        self.round += 1;
        self.current = self.start;
        self.tick = 0;
        self.sensors.clear();
        self.contacts.clear();
        self.dropped = 0;
        self.absent.clear();
        self.fall = Fall::default();
        // A new world carries no solver caches into the next round. The source was
        // accepted when the world was first built.
        let built = build(&self.source).expect("validated colliders");
        self.world = built.world;
        self.ids = built.ids;
        self.handles = built.handles;
        self.dynamic = built.dynamic;
        self.actor_handle = self.handles[&self.actor];
        for (id, actor) in &mut self.parked {
            actor.handle = self.handles[id];
            actor.current = actor.start;
            actor.fall = Fall::default();
            actor.sensors.clear();
        }
        self.inside.clear();
        self.previous = self
            .watched
            .iter()
            .map(|(_, id)| {
                (
                    id.clone(),
                    *self.world.colliders[self.handles[id]].position(),
                )
            })
            .collect();
    }
    pub fn can_jump(&self) -> bool {
        self.jump.is_some()
    }
    /// The next tick jumps if the actor is standing then; otherwise the
    /// request is dropped.
    pub fn request_jump(&mut self) {
        self.fall.requested = self.can_jump();
    }
    /// Switches off the bodies of absent objects and restores the others.
    pub fn set_absent(&mut self, absent: &BTreeSet<String>) {
        if self.absent == *absent {
            return;
        }
        for (body, _) in &self.source {
            let id = &body.entity;
            let gone = absent.contains(id);
            if gone == self.absent.contains(id) {
                continue;
            }
            if let Some(dynamic) = self.dynamic.get_mut(id) {
                let rigid = &mut self.world.bodies[dynamic.handle];
                if !gone {
                    // It comes back where the scene declares it, at rest.
                    rigid.set_position(dynamic.start, true);
                    rigid.set_linvel(Vector::ZERO, true);
                    rigid.set_angvel(Vector::ZERO, true);
                }
                rigid.set_enabled(!gone);
                dynamic.active = !gone;
            } else {
                self.world.colliders[self.handles[id]].set_enabled(!gone && body.enabled);
            }
        }
        self.absent.clone_from(absent);
        if self.dynamic.is_empty() {
            self.world.detect_collisions(&(), &());
        }
    }
    pub fn advance(&mut self, direction: crate::game::Direction, n: u32) -> Result<()> {
        if !(1..=crate::game::MAX_BATCH).contains(&n) {
            return Err(error(
                "invalid_steps",
                "Invalid physics batch",
                "Use 1..120 ticks",
            ));
        }
        self.contacts.clear();
        self.dropped = 0;
        let direction = if self.diagonal {
            direction
        } else {
            direction.straight()
        };
        let [dx, dz] = direction.axes();
        let length = if dx != 0 && dz != 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.
        };
        let speed = self.speed * length;
        for _ in 0..n {
            let mut tick_events = vec![];
            let controller = KinematicCharacterController {
                offset: CharacterLength::Absolute(0.001),
                snap_to_ground: None,
                ..Default::default()
            };
            self.move_solids(&controller);
            let before = self.current;
            let rise = match self.gravity {
                None => -GROUND_PROBE_M,
                Some(gravity) => {
                    let jump = std::mem::take(&mut self.fall.requested)
                        && self.fall.speed <= 0.
                        && self.standing(&controller);
                    if jump {
                        self.fall.speed = self.jump.unwrap_or_default();
                        self.fall.grounded = false;
                    }
                    if self.fall.grounded {
                        // At rest the probe keeps contact, as without gravity.
                        self.fall.speed = 0.;
                        -GROUND_PROBE_M
                    } else {
                        self.fall.speed = (self.fall.speed - gravity * DT).max(-MAX_FALL_M_S);
                        self.fall.speed * DT
                    }
                }
            };
            let mut displacement =
                Vector::new(dx as f32 * speed * DT, rise, dz as f32 * speed * DT);
            let origin = before.translation - self.offset;
            let target = (origin + displacement).clamp(Vector::splat(-1000.), Vector::splat(1000.));
            displacement = target - origin;
            let mut hits = vec![];
            let queries = self.world.query_pipeline_with_filter(
                QueryFilter::default()
                    .exclude_collider(self.actor_handle)
                    .exclude_sensors()
                    .groups(self.actor_groups),
            );
            let mut movement = controller.move_shape(
                DT,
                &queries,
                &*self.actor_shape,
                &before,
                displacement,
                |hit| hits.push(hit),
            );
            // Sweeps can miss an almost tangent contact. Rapier resolves residual
            // penetration when called at the candidate pose with zero movement.
            let mut candidate = before;
            candidate.translation += movement.translation;
            let correction = controller.move_shape(
                DT,
                &queries,
                &*self.actor_shape,
                &candidate,
                Vector::ZERO,
                |_| {},
            );
            movement.translation += correction.translation;
            let proposed_origin = before.translation + movement.translation - self.offset;
            if proposed_origin.abs().max_element() > 1000. {
                // Static obstacles cannot invalidate the previous pose. Reject
                // the whole tick's move rather than clamp through a solid slope.
                movement.translation = Vector::ZERO;
                hits.clear();
                tick_events.push(Record::WorldBoundary {
                    entity: self.actor.clone(),
                    tick: self.tick + 1,
                });
            }
            self.current.translation += movement.translation;
            if self.gravity.is_some() {
                let rising = self.fall.speed > 0.;
                // A ceiling or the world edge ends the rise or the fall.
                if movement.translation.y.abs() < rise.abs() * 0.5 {
                    self.fall.speed = 0.;
                }
                self.fall.grounded = !rising && movement.grounded;
            }
            self.tick += 1;
            for route in &self.routes {
                if let Some(body) = &route.body
                    && body.kind == Kind::Sensor
                {
                    let mut transform = route.authored.clone();
                    transform.position = route.at(self.tick);
                    self.world.colliders[self.handles[&body.entity]]
                        .set_position(pose(&transform, body.offset_m));
                }
            }
            // Callback poses preserve the piecewise path when sliding around a corner.
            let mut path = vec![before];
            for hit in &hits {
                path.push(hit.character_pos);
            }
            path.push(self.current);
            if !self.dynamic.is_empty() {
                let filter = QueryFilter::default()
                    .exclude_collider(self.actor_handle)
                    .exclude_sensors()
                    .groups(self.actor_groups);
                let world = &mut self.world;
                let mut queries = world.broad_phase.as_query_pipeline_mut(
                    world.narrow_phase.query_dispatcher(),
                    &mut world.bodies,
                    &mut world.colliders,
                    filter,
                );
                controller.solve_character_collision_impulses(
                    DT,
                    &mut queries,
                    &*self.actor_shape,
                    ACTOR_MASS_KG,
                    &hits,
                );
                self.step_bodies(&mut tick_events);
            }
            hits.sort_by(|a, b| self.ids[&a.handle].cmp(&self.ids[&b.handle]));
            hits.dedup_by_key(|h| h.handle);
            for h in hits {
                tick_events.push(Record::Contact {
                    entity: self.actor.clone(),
                    other: self.ids[&h.handle].clone(),
                    tick: self.tick,
                    // Rapier QueryPipeline uses world-space obstacle1 fields;
                    // only the cast shape2 fields are shape-local.
                    normal: array(h.hit.normal1),
                    point_m: array(h.hit.witness1),
                    distance_m: h.hit.time_of_impact,
                });
            }
            let mut present = BTreeSet::new();
            for (id, handle) in &self.handles {
                let sensor = &self.world.colliders[*handle];
                if !sensor.is_sensor()
                    || !sensor.is_enabled()
                    || !self.actor_groups.test(sensor.collision_groups())
                {
                    continue;
                }
                let overlap = |p: &Pose| {
                    rapier3d::parry::query::intersection_test(
                        p,
                        &*self.actor_shape,
                        sensor.position(),
                        sensor.shape(),
                    )
                    .is_ok_and(|v| v.intersecting)
                };
                let end = overlap(&self.current);
                let crossed = path.windows(2).any(|pair| {
                    rapier3d::parry::query::cast_shapes(
                        &pair[0],
                        pair[1].translation - pair[0].translation,
                        &*self.actor_shape,
                        sensor.position(),
                        Vector::ZERO,
                        sensor.shape(),
                        rapier3d::parry::query::ShapeCastOptions::with_max_time_of_impact(1.),
                    )
                    .is_ok_and(|v| v.is_some())
                });
                let was = self.sensors.contains(id);
                if !was && (end || crossed) {
                    tick_events.push(Record::SensorEnter {
                        entity: self.actor.clone(),
                        other: id.clone(),
                        tick: self.tick,
                    });
                }
                if was && !end || !was && crossed && !end {
                    tick_events.push(Record::SensorExit {
                        entity: self.actor.clone(),
                        other: id.clone(),
                        tick: self.tick,
                    });
                }
                if end {
                    present.insert(id.clone());
                }
            }
            self.sensors = present;
            self.watch(&mut tick_events);
            if self.current.translation != before.translation {
                self.history.push(
                    self.tick,
                    crate::events::Event::PhysicsMove {
                        entity: self.actor.clone(),
                        position_m: self.position(),
                    },
                );
            }
            for event in tick_events {
                self.history
                    .push(self.tick, crate::events::Event::Physics(event.clone()));
                if self.contacts.len() < 128 {
                    self.contacts.push(event);
                } else {
                    self.dropped += 1;
                }
            }
            // The solver step already refreshed a world with bodies, and a
            // collision-only pass here would hide a switched-off body from it.
            if self.dynamic.is_empty() {
                self.world.colliders[self.actor_handle].set_position(self.current);
                self.world.detect_collisions(&(), &());
            }
        }
        Ok(())
    }
    /// Moves the kinematic patrols to the next tick before the actor does. The
    /// actor goes along when it stood on one, or is now inside it, as far as
    /// the other solids allow.
    // shortcut: boxes are pushed by the contact solver but not carried, and an
    // actor squeezed against a wall overlaps; give movers a velocity or a crush
    // rule when a game needs either.
    fn move_solids(&mut self, controller: &KinematicCharacterController) {
        use rapier3d::parry::query::{ShapeCastOptions, cast_shapes, intersection_test};
        for route in &self.routes {
            let Some(body) = route.body.as_ref().filter(|b| b.kind == Kind::Kinematic) else {
                continue;
            };
            let handle = self.handles[&body.entity];
            let mut transform = route.authored.clone();
            transform.position = route.at(self.tick + 1);
            let next = pose(&transform, body.offset_m);
            let collider = &self.world.colliders[handle];
            let solid =
                collider.is_enabled() && self.actor_groups.test(collider.collision_groups());
            let previous = *collider.position();
            let rides = solid
                && cast_shapes(
                    &self.current,
                    Vector::new(0., -2. * GROUND_PROBE_M, 0.),
                    &*self.actor_shape,
                    &previous,
                    Vector::ZERO,
                    collider.shape(),
                    ShapeCastOptions::with_max_time_of_impact(1.),
                )
                .is_ok_and(|hit| hit.is_some_and(|h| h.normal2.y > 0.5));
            let pushes = solid
                && intersection_test(&self.current, &*self.actor_shape, &next, collider.shape())
                    .is_ok_and(|hit| hit.intersecting);
            let collider = &mut self.world.colliders[handle];
            collider.set_position(next);
            let aabb = collider.compute_aabb();
            self.world
                .broad_phase
                .set_aabb(&self.world.integration_parameters, handle, aabb);
            if !(rides || pushes) {
                continue;
            }
            let skip = |other: ColliderHandle, _: &Collider| other != handle;
            let queries = self.world.query_pipeline_with_filter(
                QueryFilter::default()
                    .exclude_collider(self.actor_handle)
                    .exclude_sensors()
                    .groups(self.actor_groups)
                    .predicate(&skip),
            );
            let movement = controller.move_shape(
                DT,
                &queries,
                &*self.actor_shape,
                &self.current,
                next.translation - previous.translation,
                |_| {},
            );
            let origin = self.current.translation + movement.translation - self.offset;
            if origin.abs().max_element() <= 1000. {
                self.current.translation += movement.translation;
            }
        }
    }
    fn standing(&self, controller: &KinematicCharacterController) -> bool {
        let queries = self.world.query_pipeline_with_filter(
            QueryFilter::default()
                .exclude_collider(self.actor_handle)
                .exclude_sensors()
                .groups(self.actor_groups),
        );
        controller
            .move_shape(
                DT,
                &queries,
                &*self.actor_shape,
                &self.current,
                Vector::new(0., -GROUND_PROBE_M, 0.),
                |_| {},
            )
            .grounded
    }
    /// Entries and exits of the other objects that triggers ask about.
    fn watch(&mut self, events: &mut Vec<Record>) {
        use rapier3d::parry::query::{ShapeCastOptions, cast_shapes, intersection_test};
        let mut inside = BTreeSet::new();
        for pair in &self.watched {
            let (sensor, mover) = (
                &self.world.colliders[self.handles[&pair.0]],
                &self.world.colliders[self.handles[&pair.1]],
            );
            if !sensor.is_enabled()
                || !mover.is_enabled()
                || !mover.collision_groups().test(sensor.collision_groups())
            {
                continue;
            }
            let now = mover.position();
            let end = intersection_test(now, mover.shape(), sensor.position(), sensor.shape())
                .is_ok_and(|hit| hit.intersecting);
            // Fast objects must not jump over a thin sensor.
            let crossed = self.previous.get(&pair.1).is_some_and(|from| {
                cast_shapes(
                    from,
                    now.translation - from.translation,
                    mover.shape(),
                    sensor.position(),
                    Vector::ZERO,
                    sensor.shape(),
                    ShapeCastOptions::with_max_time_of_impact(1.),
                )
                .is_ok_and(|hit| hit.is_some())
            });
            let was = self.inside.contains(pair);
            let (entity, other, tick) = (pair.1.clone(), pair.0.clone(), self.tick);
            if !was && (end || crossed) {
                events.push(Record::SensorEnter {
                    entity: entity.clone(),
                    other: other.clone(),
                    tick,
                });
            }
            if was && !end || !was && crossed && !end {
                events.push(Record::SensorExit {
                    entity,
                    other,
                    tick,
                });
            }
            if end {
                inside.insert(pair.clone());
            }
        }
        self.inside = inside;
        self.previous = self
            .watched
            .iter()
            .filter_map(|(_, id)| {
                let collider = &self.world.colliders[self.handles[id]];
                collider
                    .is_enabled()
                    .then(|| (id.clone(), *collider.position()))
            })
            .collect();
    }
    /// One solver step. A body leaving the world stays where it was, switched off.
    fn step_bodies(&mut self, events: &mut Vec<Record>) {
        self.world.colliders[self.actor_handle].set_position(self.current);
        let before: Vec<Pose> = self
            .dynamic
            .values()
            .map(|d| *self.world.bodies[d.handle].position())
            .collect();
        self.world.step();
        for ((id, dynamic), previous) in self.dynamic.iter_mut().zip(before) {
            if !dynamic.active {
                continue;
            }
            let body = &mut self.world.bodies[dynamic.handle];
            let position = body.position().translation;
            if !position.is_finite() || position.abs().max_element() > 1000. {
                body.set_position(previous, false);
                body.set_enabled(false);
                dynamic.active = false;
                events.push(Record::WorldBoundary {
                    entity: id.clone(),
                    tick: self.tick,
                });
            }
        }
    }
    /// Pushes a dynamic body through its centre of mass. Absent ones ignore it.
    pub fn impulse(&mut self, id: &str, [x, y, z]: [f32; 3]) {
        if let Some(dynamic) = self.dynamic.get(id)
            && dynamic.active
        {
            self.world.bodies[dynamic.handle].apply_impulse(Vector::new(x, y, z), true);
        }
    }
    /// The first solid body on the segment, as it stands now. Sensors and absent
    /// objects do not block; a segment that starts inside a body hits it at 0.
    /// With a radius a ball is swept instead, and the hit is where its centre stops.
    pub fn ray(
        &self,
        from: [f32; 3],
        to: [f32; 3],
        radius_m: Option<f32>,
        ignore: Option<&str>,
    ) -> Option<RayHit> {
        let origin = Vector::new(from[0], from[1], from[2]);
        let delta = Vector::new(to[0], to[1], to[2]) - origin;
        let length = delta.length();
        let ray = Ray::new(origin, delta / length);
        let ball = radius_m.map(SharedShape::ball);
        let start = Pose::from_translation(origin);
        self.handles
            .iter()
            .filter(|(id, _)| ignore != Some(id.as_str()) && !self.absent.contains(*id))
            .filter_map(|(id, handle)| {
                let collider = &self.world.colliders[*handle];
                if collider.is_sensor() || !collider.is_enabled() {
                    return None;
                }
                // The actor's collider only follows it when the solver runs.
                let pose = if *handle == self.actor_handle {
                    &self.current
                } else {
                    collider.position()
                };
                let distance = match &ball {
                    None => collider.shape().cast_ray(pose, &ray, length, true)?,
                    Some(ball) => {
                        let hit = rapier3d::parry::query::cast_shapes(
                            &start,
                            delta,
                            &**ball,
                            pose,
                            Vector::ZERO,
                            collider.shape(),
                            rapier3d::parry::query::ShapeCastOptions::with_max_time_of_impact(1.),
                        )
                        .ok()??;
                        hit.time_of_impact * length
                    }
                };
                Some((id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, distance_m)| RayHit {
                entity: id.clone(),
                distance_m,
                point_m: array(ray.point_at(distance_m)),
            })
    }
    pub fn actor(&self) -> &str {
        &self.actor
    }
    pub fn present(&self, state: &mut State) {
        if let Some(object) = state.objects.iter_mut().find(|o| o.id == self.actor) {
            object.transform.position = self.position();
        }
        for (id, actor) in &self.parked {
            if let Some(object) = state.objects.iter_mut().find(|o| o.id == *id) {
                object.transform.position = array(actor.current.translation - actor.offset);
            }
        }
        for route in &self.routes {
            if let Some(object) = state
                .objects
                .iter_mut()
                .find(|o| o.id == route.patrol.entity)
            {
                object.transform.position = route.at(self.tick);
            }
        }
        for (id, dynamic) in &self.dynamic {
            let Some(object) = state.objects.iter_mut().find(|o| o.id == *id) else {
                continue;
            };
            let pose = self.world.bodies[dynamic.handle].position();
            // An untouched body keeps the authored numbers, bit for bit.
            if *pose == dynamic.start {
                object.transform = dynamic.authored.clone();
            } else {
                object.transform.position = array(pose.translation);
                object.transform.rotation_degrees = degrees(pose.rotation);
            }
        }
    }
    pub fn report(&self, control: &str) -> serde_json::Value {
        let mut report = serde_json::json!({"object":self.actor,"round_id":self.round,"step":self.tick,"position_m":self.position(),"status":"playing","control":control,"events":self.contacts,"events_dropped":self.dropped});
        if !self.routes.is_empty() {
            report["patrols"] = self
                .routes
                .iter()
                .map(|r| serde_json::json!({"entity":r.patrol.entity,"position_m":r.at(self.tick)}))
                .collect();
        }
        if self.gravity.is_some() {
            report["grounded"] = serde_json::json!(self.fall.grounded);
            report["vertical_speed_m_s"] = serde_json::json!(self.fall.speed);
        }
        // Absent without dynamic bodies, so older reports do not change.
        if !self.dynamic.is_empty() {
            report["bodies"] = self
                .dynamic
                .iter()
                .map(|(id, dynamic)| {
                    let pose = self.world.bodies[dynamic.handle].position();
                    serde_json::json!({"entity":id,"position_m":array(pose.translation),"rotation_degrees":degrees(pose.rotation),"active":dynamic.active})
                })
                .collect();
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_and_filters_and_shape_changes_are_explicit() {
        use serde_json::json;
        assert!(
            serde_json::from_value::<Body>(
                json!({"entity":"actor","kind":0,"shape":{"type":"sphere","radius_m":0.35}})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Body>(
                json!({"entity":"actor","kind":"kinematic","shape":{"type":0,"radius_m":0.35}})
            )
            .is_err()
        );
        let mut state = fixture();
        state.physics.as_mut().unwrap().colliders[2].mask = 0;
        let mut w = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::D, 60).unwrap();
        assert!(w.position()[0] > 1.5, "{:?}", w.position());
        let mut disabled = state.clone();
        disabled.physics.as_mut().unwrap().colliders[2].enabled = false;
        let mut reference = World::new(&disabled, disabled.physics.as_ref().unwrap()).unwrap();
        reference.advance(crate::game::Direction::D, 60).unwrap();
        for (a, b) in w.position().into_iter().zip(reference.position()) {
            assert!((a - b).abs() < EPS);
        }
        assert!(
            !w.contacts
                .iter()
                .any(|e| matches!(e,Record::Contact {other,..} if other=="wall"))
        );
        state.physics.as_mut().unwrap().colliders[2].mask = u32::MAX;
        state.physics.as_mut().unwrap().colliders[2].shape = Shape::Sphere { radius_m: 0.1 };
        let mut w = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::D, 60).unwrap();
        assert!(w.position()[0] < 0.6, "{:?}", w.position());
    }
    #[test]
    fn collider_pose_matches_shader_xyz_rotation_and_offsets_preserve_origin_bounds() {
        let t = Transform {
            position: [2., 3., 4.],
            rotation_degrees: [30., 40., 50.],
            scale: [2.; 3],
        };
        let offset = [0.2, 0.3, 0.4];
        let shader_rotate = |mut p: [f32; 3]| {
            let [x, y, z] = t.rotation_degrees.map(f32::to_radians);
            p = [
                p[0],
                x.cos() * p[1] - x.sin() * p[2],
                x.sin() * p[1] + x.cos() * p[2],
            ];
            p = [
                y.cos() * p[0] + y.sin() * p[2],
                p[1],
                -y.sin() * p[0] + y.cos() * p[2],
            ];
            [
                z.cos() * p[0] - z.sin() * p[1],
                z.sin() * p[0] + z.cos() * p[1],
                p[2],
            ]
        };
        let expected = shader_rotate(offset);
        let actual = pose(&t, offset);
        for i in 0..3 {
            assert!((actual.translation[i] - t.position[i] - expected[i] * 2.).abs() < 1.0e-5);
        }
        let mut state = fixture();
        state.physics.as_mut().unwrap().colliders[0].offset_m[0] = -100.;
        // No wall/floor interference at this translated collider center.
        state.objects[0].transform.position = [999., 2., 0.];
        let mut w = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        w.speed = 600.;
        w.advance(crate::game::Direction::D, 2).unwrap();
        assert!(w.position()[0] <= 1000. && w.position()[0] >= 999.);
        let mut invalid = state.clone();
        invalid.physics.as_mut().unwrap().colliders[0].offset_m[0] = 100.;
        invalid.objects[0].transform.scale = [100.; 3];
        assert!(validate(&invalid, invalid.physics.as_ref().unwrap()).is_err());
    }
    fn fixture() -> State {
        let mut state = crate::runtime::Runtime::orbit().state;
        state.objects[0].id = "actor".into();
        state.objects[0].transform.position = [0.; 3];
        let template = state.objects[0].clone();
        for (id, pos) in [
            ("floor", [0., -0.1, 0.]),
            ("wall", [1.005, 1., 0.]),
            ("sensor", [0.5, 0.95, 0.]),
            ("visual-only", [0.5, 0.95, 0.]),
        ] {
            let mut object = template.clone();
            object.id = id.into();
            object.transform.position = pos;
            state.objects.push(object);
        }
        state.physics=Some(Box::new(serde_json::from_value(serde_json::json!({"actor":"actor","speed_m_s":3.,"colliders":[
            {"entity":"actor","kind":"kinematic","shape":{"type":"capsule","radius_m":0.35,"half_height_m":0.6},"offset_m":[0.,0.95,0.]},
            {"entity":"floor","kind":"static","shape":{"type":"box","half_extents_m":[10.,0.1,10.]}},
            {"entity":"wall","kind":"static","shape":{"type":"box","half_extents_m":[0.005,2.,5.]}},
            {"entity":"sensor","kind":"sensor","shape":{"type":"sphere","radius_m":0.01}}
        ]})).unwrap()));
        state
    }
    #[test]
    fn a_kinematic_patrol_carries_and_pushes_the_actor() {
        let with = |from: [f32; 3], half: [f32; 3], to: [f32; 3]| {
            let mut state = fixture();
            let mut mover = state.objects[0].clone();
            mover.id = "mover".into();
            mover.transform.position = from;
            state.objects.push(mover);
            let config = state.physics.as_mut().unwrap();
            config.colliders.push(
                serde_json::from_value(serde_json::json!({"entity":"mover","kind":"kinematic",
                    "shape":{"type":"box","half_extents_m":half}}))
                .unwrap(),
            );
            config.patrols = vec![Patrol {
                entity: "mover".into(),
                to: vec![to],
                speed_m_s: 1.,
            }];
            state
        };
        let run = |state: &State, ticks: u32| {
            let mut w = World::new(state, state.physics.as_ref().unwrap()).unwrap();
            for _ in 0..ticks {
                w.advance(crate::game::Direction::Neutral, 1).unwrap();
            }
            w.position()
        };
        // A platform under the actor, which starts just above its top face.
        let mut platform = with([-3., 0.4, 0.], [0.5, 0.1, 0.5], [-4., 0.4, 0.]);
        platform.objects[0].transform.position = [-3., 0.501, 0.];
        let ridden = run(&platform, 60);
        assert!(
            (ridden[0] + 4.).abs() < 0.05 && ridden[1] > 0.45,
            "{ridden:?}"
        );
        // A block sweeping from the side into a resting actor.
        let block = with([-1.5, 0.6, 0.], [0.2, 0.5, 0.5], [0.5, 0.6, 0.]);
        let pushed = run(&block, 90);
        assert!(pushed[0] > 0.45, "{pushed:?}");
        let mut w = World::new(&block, block.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::Neutral, 90).unwrap();
        assert_eq!(w.position(), pushed, "batch size changed the path");
        w.reset();
        assert_eq!(w.position(), [0.; 3]);
        // A dynamic box in the way is shoved ahead of the block.
        let mut shoved = with([-1.5, 0.6, 4.], [0.2, 0.5, 0.5], [0.5, 0.6, 4.]);
        let mut crate_box = shoved.objects[0].clone();
        crate_box.id = "box".into();
        crate_box.transform.position = [-0.5, 0.21, 4.];
        shoved.objects.push(crate_box);
        shoved.physics.as_mut().unwrap().colliders.push(
            serde_json::from_value(serde_json::json!({"entity":"box","kind":"dynamic",
                "shape":{"type":"box","half_extents_m":[0.2,0.2,0.2]}}))
            .unwrap(),
        );
        let mut w = World::new(&shoved, shoved.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::Neutral, 60).unwrap();
        w.present(&mut shoved);
        let x = shoved.objects.last().unwrap().transform.position[0];
        assert!(x > -0.2, "{x}");
        // Only a patrol may move a second kinematic body.
        let mut idle = block.clone();
        idle.physics.as_mut().unwrap().patrols.clear();
        assert!(validate(&idle, idle.physics.as_ref().unwrap()).is_err());
    }
    #[test]
    fn collision_uses_entity_ids_and_reset_and_chunking_are_stable() {
        let state = fixture();
        let config = state.physics.as_ref().unwrap();
        let mut expected = World::new(&state, config).unwrap();
        expected.advance(crate::game::Direction::D, 60).unwrap();
        assert!(
            (expected.position()[0] - 0.649).abs() < EPS,
            "{:?}",
            expected.position()
        );
        for batch in [1, 2, 60] {
            let mut w = World::new(&state, config).unwrap();
            for _ in 0..60 / batch {
                w.advance(crate::game::Direction::D, batch).unwrap();
            }
            for (a, b) in w.position().into_iter().zip(expected.position()) {
                assert!((a - b).abs() < EPS);
            }
            assert_eq!(w.tick(), 60);
            w.reset();
            assert_eq!(w.round, 2);
            assert_eq!(w.tick(), 0);
            assert_eq!(w.position(), [0.; 3]);
        }
        let mut changed = state.clone();
        changed.camera.position[0] += 1.;
        changed.objects[0].material = Some(crate::runtime::Material::Panel);
        let mut w = World::new(&changed, config).unwrap();
        w.advance(crate::game::Direction::D, 60).unwrap();
        assert_eq!(w.position(), expected.position());
    }
    #[test]
    fn tangent_capsule_stays_above_the_solid_floor() {
        use crate::game::Direction;
        let state = fixture();
        let mut world = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        world.advance(Direction::Neutral, 120).unwrap();
        let [x, y, z] = world.position();
        assert!(
            x.abs() < EPS && y.abs() < EPS && z.abs() < EPS,
            "idle actor drifted: {x}, {y}, {z}"
        );
        for direction in [Direction::D, Direction::Neutral] {
            world.advance(direction, 120).unwrap();
            assert!(
                world.position()[1].abs() < EPS,
                "actor sank against floor and wall: {:?}",
                world.position()
            );
        }
        assert!((world.position()[0] - 0.649).abs() < EPS);
    }

    #[test]
    fn swept_sensor_and_disable_are_effective_at_high_speed() {
        let mut state = fixture();
        let config = state.physics.as_mut().unwrap();
        config.speed_m_s = 600.;
        config.colliders[2].enabled = false;
        let mut w = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::D, 1).unwrap();
        assert!(w.position()[0] > 9.9);
        assert!(
            w.contacts
                .iter()
                .any(|c| matches!(c,Record::SensorEnter {other,..} if other=="sensor"))
        );
        assert!(
            w.contacts
                .iter()
                .any(|c| matches!(c,Record::SensorExit {other,..} if other=="sensor"))
        );
        assert!(!w.contacts.iter().any(
            |c| matches!(c,Record::Contact {other,..} if other=="wall" || other=="visual-only")
        ));
    }
    #[test]
    fn controller_reports_world_witness_and_stops_slope_projection_at_world_boundary() {
        let state = fixture();
        let mut w = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::D, 60).unwrap();
        let mut saw_wall = false;
        for event in &w.contacts {
            if let Record::Contact {
                other,
                normal,
                point_m,
                ..
            } = event
            {
                if other == "wall" {
                    assert!((normal[0] + 1.).abs() < EPS);
                    assert!((point_m[0] - 1.).abs() < EPS);
                    saw_wall = true;
                }
                if other == "floor" {
                    assert!((normal[1] - 1.).abs() < EPS);
                    assert!(point_m[1].abs() < EPS);
                }
            }
        }
        assert!(saw_wall);
        let mut state = fixture();
        state.objects[0].transform.position = [1000., 0.6, 0.];
        state.objects[1].transform.position = [1000., 0., 0.];
        state.objects[1].transform.rotation_degrees = [0., 0., -30.];
        let config = state.physics.as_mut().unwrap();
        config.colliders.truncate(2);
        config.colliders[0].shape = Shape::Sphere { radius_m: 0.35 };
        config.colliders[0].offset_m = [0.; 3];
        let mut w = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        w.advance(crate::game::Direction::Neutral, 120).unwrap();
        assert!(
            w.position()
                .into_iter()
                .all(|v| v.is_finite() && v.abs() <= 1000.)
        );
        assert!(
            w.contacts
                .iter()
                .any(|r| matches!(r, Record::WorldBoundary { .. }))
        );
    }
    /// The floor is a ledge ending at x = 1; the actor has nothing below it.
    fn ledge(extra: serde_json::Value) -> State {
        let mut state = fixture();
        let physics = state.physics.as_mut().unwrap();
        physics.colliders.truncate(2);
        physics.colliders[1].shape = Shape::Box {
            half_extents_m: [1., 0.1, 10.],
        };
        let mut json = serde_json::to_value(&**physics).unwrap();
        for (key, value) in extra.as_object().unwrap() {
            json[key] = value.clone();
        }
        *physics = serde_json::from_value(json).unwrap();
        state
    }
    fn open(state: &State) -> World {
        World::new(state, state.physics.as_ref().unwrap()).unwrap()
    }
    #[test]
    fn gravity_drops_the_actor_off_a_ledge_only_when_declared() {
        use crate::game::Direction;
        let mut world = open(&ledge(serde_json::json!({"gravity_m_s2":9.8})));
        world.advance(Direction::Neutral, 60).unwrap();
        assert!(world.position()[1].abs() < EPS, "{:?}", world.position());
        assert_eq!(world.report("x")["grounded"], true);
        world.advance(Direction::D, 90).unwrap();
        assert!(world.position()[1] < -1., "{:?}", world.position());
        assert_eq!(world.report("x")["grounded"], false);

        // Negative: the same scene without gravity only sinks by the probe.
        let mut world = open(&ledge(serde_json::json!({})));
        world.advance(Direction::D, 90).unwrap();
        assert!(world.position()[1] > -0.3, "{:?}", world.position());
        assert!(world.report("x").get("grounded").is_none());
        world.request_jump();
        let before = world.position()[1];
        world.advance(Direction::Neutral, 1).unwrap();
        assert!(world.position()[1] <= before);
    }
    #[test]
    fn a_jump_starts_from_the_ground_lands_and_replays() {
        use crate::game::Direction;
        let state = ledge(serde_json::json!({"gravity_m_s2":9.8,"jump_m_s":4.}));
        let run = |world: &mut World, batch: u32| {
            world.request_jump();
            (0..120 / batch)
                .map(|_| {
                    world.advance(Direction::Neutral, batch).unwrap();
                    world.position()[1]
                })
                .collect::<Vec<_>>()
        };
        let mut world = open(&state);
        let heights = run(&mut world, 1);
        let top = heights.iter().copied().fold(0., f32::max);
        // v²/2g = 0.82 m, less half a tick of discrete gravity.
        assert!((0.75..0.83).contains(&top), "{top}");
        assert!(heights[119].abs() < EPS * 2., "{}", heights[119]);
        world.reset();
        assert_eq!(run(&mut world, 1), heights);
        assert_eq!(run(&mut open(&state), 1), heights);
        assert_eq!(run(&mut open(&state), 120), [heights[119]]);

        // Negative: asking again in the air does nothing, then or on landing.
        let mut world = open(&state);
        world.request_jump();
        world.advance(Direction::Neutral, 10).unwrap();
        world.request_jump();
        world.advance(Direction::Neutral, 110).unwrap();
        assert_eq!(world.position()[1], heights[119]);
    }
    #[test]
    fn a_ceiling_ends_the_rise() {
        let mut state = ledge(serde_json::json!({"gravity_m_s2":9.8,"jump_m_s":10.}));
        let mut ceiling = state.objects[1].clone();
        ceiling.id = "ceiling".into();
        ceiling.transform.position = [0., 2.3, 0.];
        state.objects.push(ceiling);
        let physics = state.physics.as_mut().unwrap();
        let mut body = physics.colliders[1].clone();
        body.entity = "ceiling".into();
        physics.colliders.push(body);
        let mut world = open(&state);
        world.request_jump();
        world.advance(crate::game::Direction::Neutral, 30).unwrap();
        // Without the ceiling it would still be above 3 m.
        assert!(world.position()[1] < 0.1, "{:?}", world.position());
    }
    #[test]
    fn diagonal_movement_is_declared_and_no_faster() {
        use crate::game::Direction;
        let walk = |extra, direction| {
            let mut state = ledge(extra);
            state.physics.as_mut().unwrap().colliders.truncate(2);
            state.objects[0].transform.position = [-0.9, 0., 0.];
            let mut world = open(&state);
            world.advance(direction, 30).unwrap();
            world.position()
        };
        let on = serde_json::json!({"diagonal":true});
        let [x, y, z] = walk(on.clone(), Direction::WD);
        let straight = walk(on.clone(), Direction::D)[0] + 0.9;
        let diagonal = (x + 0.9).hypot(z);
        assert!((x + 0.9 + z).abs() < EPS && z < -0.9, "{x} {z}");
        // Contact with the floor costs a little, the same in any direction.
        assert!((diagonal - straight).abs() < 0.06, "{diagonal} {straight}");
        assert_eq!(walk(on, Direction::WD), [x, y, z]);
        // Negative: without the option the horizontal axis wins, as before.
        let off = serde_json::json!({});
        assert_eq!(
            walk(off.clone(), Direction::WD),
            walk(off.clone(), Direction::D)
        );
        assert_eq!(walk(off.clone(), Direction::SA), walk(off, Direction::A));
    }
    #[test]
    fn jump_and_gravity_values_are_validated_and_defaults_are_not_saved() {
        for bad in [
            serde_json::json!({"jump_m_s":4}),
            serde_json::json!({"gravity_m_s2":0}),
            serde_json::json!({"gravity_m_s2":101}),
            serde_json::json!({"gravity_m_s2":9.8,"jump_m_s":0}),
        ] {
            let state = ledge(bad.clone());
            assert!(
                World::new(&state, state.physics.as_ref().unwrap()).is_err(),
                "{bad}"
            );
        }
        let saved = serde_json::to_value(ledge(serde_json::json!({}))).unwrap();
        for key in ["gravity_m_s2", "jump_m_s", "diagonal"] {
            assert!(saved["physics"].get(key).is_none());
        }
    }

    #[test]
    fn invalid_geometry_rejects_and_invalid_steps_leave_state_intact() {
        let state = fixture();
        let config = state.physics.as_ref().unwrap();
        let mut w = World::new(&state, config).unwrap();
        assert!(w.advance(crate::game::Direction::D, 0).is_err());
        assert_eq!(w.tick(), 0);
        assert_eq!(w.position(), [0.; 3]);
        let mut invalid = state.clone();
        invalid.objects[0].transform.scale = [1., 2., 1.];
        assert!(World::new(&invalid, config).is_err());
        let mut invalid = state.clone();
        invalid.objects[0].transform.position[0] = 1.005;
        assert!(World::new(&invalid, config).is_err());
        let mut invalid = (**config).clone();
        invalid.speed_m_s = f32::NAN;
        assert!(World::new(&state, &invalid).is_err());
        let mut invalid = (**config).clone();
        invalid.colliders.push(invalid.colliders[0].clone());
        assert!(World::new(&state, &invalid).is_err());
        let mut invalid = (**config).clone();
        invalid.colliders = (0..33).map(|_| invalid.colliders[0].clone()).collect();
        assert!(World::new(&state, &invalid).is_err());
    }

    fn crates() -> State {
        let mut state = fixture();
        let mut object = state.objects[0].clone();
        object.id = "crate".into();
        object.transform.position = [-1.5, 0.4, 0.];
        state.objects.push(object);
        state.physics.as_mut().unwrap().colliders.push(
            serde_json::from_value(
                serde_json::json!({"entity":"crate","kind":"dynamic","mass_kg":5.,
                "shape":{"type":"box","half_extents_m":[0.4,0.4,0.4]}}),
            )
            .unwrap(),
        );
        state
    }
    fn play(world: &mut World, batch: u32) -> serde_json::Value {
        for _ in 0..90 / batch {
            world.advance(crate::game::Direction::A, batch).unwrap();
        }
        let mut report = world.report("commanded");
        report["events"] = serde_json::Value::Null;
        report["round_id"] = serde_json::Value::Null;
        report
    }
    #[test]
    fn the_actor_pushes_a_box_the_same_way_in_any_file_order_and_after_reset() {
        let state = crates();
        let config = state.physics.as_ref().unwrap();
        let mut world = World::new(&state, config).unwrap();
        let mut untouched = state.clone();
        world.present(&mut untouched);
        assert!(untouched == state);
        let expected = play(&mut world, 1);
        let x = expected["bodies"][0]["position_m"][0].as_f64().unwrap();
        assert!(x < -2., "the box did not move: {expected}");
        let y = expected["bodies"][0]["position_m"][1].as_f64().unwrap();
        assert!((y - 0.4).abs() < 0.05, "the box left the floor: {expected}");
        world.reset();
        assert_eq!(play(&mut world, 30), expected);
        let mut reversed = state.clone();
        reversed.physics.as_mut().unwrap().colliders.reverse();
        let mut world = World::new(&reversed, reversed.physics.as_ref().unwrap()).unwrap();
        assert_eq!(play(&mut world, 1), expected);
        let mut presented = state.clone();
        world.present(&mut presented);
        assert!(presented.objects.last().unwrap().transform.position[0] < -2.);
    }
    #[test]
    fn presented_rotation_matches_the_body_pose() {
        let t = Transform {
            position: [1., 2., 3.],
            rotation_degrees: [30., 40., 50.],
            scale: [1.; 3],
        };
        for (a, b) in degrees(pose(&t, [0.; 3]).rotation)
            .into_iter()
            .zip(t.rotation_degrees)
        {
            assert!((a - b).abs() < 1.0e-3, "{a} {b}");
        }
    }
    /// The fixture floor with one more static box, and an actor that falls.
    fn obstacle(position: [f32; 3], tilt: f32, half: [f32; 3]) -> State {
        let mut state = ledge(serde_json::json!({"gravity_m_s2":9.8}));
        let mut object = state.objects[0].clone();
        object.id = "block".into();
        object.transform.position = position;
        object.transform.rotation_degrees = [0., 0., tilt];
        state.objects.push(object);
        let physics = state.physics.as_mut().unwrap();
        physics.colliders[1].shape = Shape::Box {
            half_extents_m: [10., 0.1, 10.],
        };
        physics.colliders.push(
            serde_json::from_value(serde_json::json!({"entity":"block","kind":"static",
                "shape":{"type":"box","half_extents_m":half}}))
            .unwrap(),
        );
        state
    }
    #[test]
    fn a_gentle_ramp_is_climbed_and_a_tall_step_blocks() {
        use crate::game::Direction;
        let highest = |state: &State| {
            let mut world = open(state);
            let mut top = 0f32;
            for _ in 0..60 {
                world.advance(Direction::D, 1).unwrap();
                top = top.max(world.position()[1]);
            }
            (top, world.position())
        };
        // A 15 degree ramp whose low end meets the floor near x = 1.
        let (top, _) = highest(&obstacle([2.9, 0.42, 0.], 15., [2., 0.1, 2.]));
        assert!(top > 0.5, "the ramp was not climbed: {top}");
        // Negative: a one metre wall in the same place stops the actor.
        let (top, end) = highest(&obstacle([2., 0.5, 0.], 0., [0.2, 0.5, 2.]));
        assert!(top < 0.05, "{top}");
        assert!(end[0] < 1.8, "{end:?}");
    }
    #[test]
    fn a_dropped_box_stacks_the_same_way_in_any_order_and_batch() {
        use crate::game::Direction;
        let mut state = crates();
        let mut upper = state.objects.last().unwrap().clone();
        upper.id = "upper".into();
        upper.transform.position = [-1.5, 2., 0.];
        state.objects.push(upper);
        let physics = state.physics.as_mut().unwrap();
        let mut body = physics.colliders.last().unwrap().clone();
        body.entity = "upper".into();
        physics.colliders.push(body);

        let settle = |state: &State, batch: u32| {
            let mut world = open(state);
            for _ in 0..120 / batch {
                world.advance(Direction::Neutral, batch).unwrap();
            }
            world.report("x")["bodies"].clone()
        };
        let expected = settle(&state, 1);
        for (index, height) in [(0, 0.4), (1, 1.2)] {
            let y = expected[index]["position_m"][1].as_f64().unwrap();
            assert!((y - height).abs() < 0.05, "{expected}");
        }
        assert_eq!(settle(&state, 60), expected);
        let mut reversed = state.clone();
        reversed.physics.as_mut().unwrap().colliders.reverse();
        assert_eq!(settle(&reversed, 2), expected);
    }
    #[test]
    fn friction_and_restitution_change_only_what_declares_them() {
        use crate::game::Direction;
        // Two boxes in the same world; only "crate" declares a surface value.
        let pair = |mut state: State, at: [f32; 3], tilt: f32, friction, restitution| {
            let physics = state.physics.as_mut().unwrap();
            physics.colliders.retain(|b| b.entity != "crate");
            state.objects.retain(|o| o.id != "crate");
            for (id, z) in [("crate", -1.), ("other", 1.)] {
                let mut object = state.objects[0].clone();
                object.id = id.into();
                object.transform.position = [at[0], at[1], z];
                object.transform.rotation_degrees = [0., 0., tilt];
                state.objects.push(object);
                let mut body: Body = serde_json::from_value(serde_json::json!({"entity":id,
                    "kind":"dynamic","shape":{"type":"box","half_extents_m":[0.3,0.3,0.3]}}))
                .unwrap();
                if id == "crate" {
                    (body.friction, body.restitution) = (friction, restitution);
                }
                state.physics.as_mut().unwrap().colliders.push(body);
            }
            open(&state)
        };
        let coordinate = |world: &World, body: usize, axis: usize| {
            world.report("x")["bodies"][body]["position_m"][axis]
                .as_f64()
                .unwrap()
        };

        // Highest each dropped box gets after it first reaches the floor.
        let mut world = pair(crates(), [-1.5, 2., 0.], 0., None, Some(0.9));
        let (mut landed, mut top) = ([false; 2], [0f64; 2]);
        for _ in 0..180 {
            world.advance(Direction::Neutral, 1).unwrap();
            for body in 0..2 {
                let y = coordinate(&world, body, 1);
                landed[body] |= y < 0.35;
                if landed[body] {
                    top[body] = top[body].max(y);
                }
            }
        }
        assert!(top[0] > 0.6 && top[1] < 0.4, "{top:?}");

        // On a 20 degree slope only the box without friction slides.
        let slope = obstacle([5., 1.5, 0.], 20., [3., 0.1, 2.]);
        let mut world = pair(slope, [5., 2.1, 0.], 20., Some(0.), None);
        world.advance(Direction::Neutral, 60).unwrap();
        let x = [0, 1].map(|body| coordinate(&world, body, 0));
        assert!(x[0] < 4.5 && x[1] > 4.8, "{x:?}");
    }
    #[test]
    fn invalid_dynamic_bodies_are_rejected() {
        let state = crates();
        let rejected = |change: &dyn Fn(&mut State)| {
            let mut state = state.clone();
            change(&mut state);
            World::new(&state, state.physics.as_ref().unwrap()).is_err()
        };
        assert!(!rejected(&|_| {}));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[4].mass_kg = Some(0.01)
        ));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[4].friction = Some(2.5)
        ));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[1].restitution = Some(f32::NAN)
        ));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[0].friction = Some(1.)
        ));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[4].mass_kg = Some(f32::NAN)
        ));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[1].mass_kg = Some(1.)
        ));
        assert!(rejected(
            &|s| s.physics.as_mut().unwrap().colliders[4].enabled = false
        ));
        // Sunk into the floor.
        assert!(rejected(&|s| s
            .objects
            .last_mut()
            .unwrap()
            .transform
            .position[1] = 0.2));
        assert!(rejected(&|s| {
            for i in 0..MAX_DYNAMIC {
                let mut object = s.objects.last().unwrap().clone();
                object.id = format!("crate{i}");
                object.transform.position = [-3. - i as f32, 0.4, 3.];
                s.objects.push(object);
                let mut body = s.physics.as_ref().unwrap().colliders[4].clone();
                body.entity = format!("crate{i}");
                s.physics.as_mut().unwrap().colliders.push(body);
            }
        }));
    }
    #[test]
    fn a_body_leaving_the_world_is_switched_off_once() {
        let mut state = crates();
        state.objects.last_mut().unwrap().transform.position = [-50., -999., 0.];
        let mut world = World::new(&state, state.physics.as_ref().unwrap()).unwrap();
        let mut events = vec![];
        for _ in 0..3 {
            world.advance(crate::game::Direction::Neutral, 120).unwrap();
            events.extend(
                world
                    .contacts
                    .iter()
                    .filter(
                        |e| matches!(e, Record::WorldBoundary { entity, .. } if entity == "crate"),
                    )
                    .cloned(),
            );
        }
        assert_eq!(events.len(), 1);
        let report = world.report("commanded");
        assert_eq!(report["bodies"][0]["active"], false);
        assert!(report["bodies"][0]["position_m"][1].as_f64().unwrap() >= -1000.);
    }
}
