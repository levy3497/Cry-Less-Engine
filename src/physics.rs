//! Entity-owned kinematic collision. Rendering and mesh data are not inputs.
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
pub const DT: f32 = 1. / 60.;
const GROUND_PROBE_M: f32 = 0.003;
const EPS: f32 = 0.002;
fn yes() -> bool {
    true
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
    #[serde(deserialize_with = "crate::runtime::records")]
    pub colliders: Vec<Body>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::runtime::records"
    )]
    pub triggers: Vec<Trigger>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub sensor: String,
    pub signal: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub entity: String,
    pub kind: Kind,
    #[serde(deserialize_with = "crate::runtime::named")]
    pub shape: Shape,
    #[serde(default)]
    pub offset_m: [f32; 3],
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "one")]
    pub group: u32,
    #[serde(default = "all")]
    pub mask: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Static,
    Kinematic,
    Sensor,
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
        "Use unique scene entity IDs, one enabled kinematic actor, finite shapes, uniform scale and at most 32 colliders",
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

pub fn validate(state: &State, config: &Config) -> Result<()> {
    if state.rules.is_some()
        || !crate::runtime::valid_id(&config.actor)
        || !(0.001..=600.).contains(&config.speed_m_s)
        || config.colliders.is_empty()
        || config.colliders.len() > MAX_COLLIDERS
    {
        return Err(bad());
    }
    let mut ids = BTreeSet::new();
    let mut actor = false;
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
            || body.kind == Kind::Kinematic && (body.entity != config.actor || !body.enabled)
        {
            return Err(bad());
        }
        actor |= body.entity == config.actor && body.kind == Kind::Kinematic;
    }
    if !actor {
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
    let mut sensors = BTreeSet::new();
    if config.triggers.len() > MAX_COLLIDERS
        || config.triggers.iter().any(|t| {
            !sensors.insert(&t.sensor)
                || !config
                    .colliders
                    .iter()
                    .any(|b| b.entity == t.sensor && b.kind == Kind::Sensor)
                || state
                    .program
                    .as_ref()
                    .is_none_or(|p| !p.sensors.contains(&t.signal))
        })
    {
        return Err(bad());
    }
    Ok(())
}

pub struct World {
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
    pub contacts: Vec<Record>,
    dropped: usize,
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
        let mut world = PhysicsWorld::new();
        world.integration_parameters.dt = DT;
        let mut ids = HashMap::new();
        let mut handles = BTreeMap::new();
        for body in &config.colliders {
            let object = state
                .objects
                .iter()
                .find(|o| o.id == body.entity)
                .ok_or_else(bad)?;
            let collider = ColliderBuilder::new(
                shape(&body.shape, object.transform.scale[0]).ok_or_else(bad)?,
            )
            .position(pose(&object.transform, body.offset_m))
            .sensor(body.kind == Kind::Sensor)
            .enabled(body.enabled)
            .collision_groups(groups(body));
            let handle = world.insert_collider(collider, None);
            ids.insert(handle, body.entity.clone());
            handles.insert(body.entity.clone(), handle);
        }
        world.detect_collisions(&(), &());
        let actor_handle = handles[&config.actor];
        let actor = &world.colliders[actor_handle];
        let start = *actor.position();
        let actor_shape = actor.shared_shape().clone();
        let actor_body = config
            .colliders
            .iter()
            .find(|b| b.entity == config.actor)
            .ok_or_else(bad)?;
        let object = state
            .objects
            .iter()
            .find(|o| o.id == config.actor)
            .ok_or_else(bad)?;
        // Initial solid penetration is rejected rather than silently moving author content.
        for (handle, other) in world.colliders.iter() {
            if handle == actor_handle
                || other.is_sensor()
                || !other.is_enabled()
                || !groups(actor_body).test(other.collision_groups())
            {
                continue;
            }
            if rapier3d::parry::query::contact(
                &start,
                &*actor_shape,
                other.position(),
                other.shape(),
                EPS,
            )
            .map_err(|_| bad())?
            .is_some_and(|c| c.dist < -EPS)
            {
                return Err(bad());
            }
        }
        Ok(Self {
            history: crate::events::History::default(),
            world,
            ids,
            handles,
            actor: config.actor.clone(),
            actor_handle,
            actor_shape,
            actor_groups: groups(actor_body),
            offset: start.rotation * vector(actor_body.offset_m) * object.transform.scale[0],
            start,
            current: start,
            speed: config.speed_m_s,
            tick: 0,
            round: 1,
            sensors: BTreeSet::new(),
            contacts: vec![],
            dropped: 0,
        })
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn position(&self) -> [f32; 3] {
        array(self.current.translation - self.offset)
    }
    pub fn reset(&mut self) {
        self.history.reset();
        self.round += 1;
        self.current = self.start;
        self.tick = 0;
        self.sensors.clear();
        self.contacts.clear();
        self.dropped = 0;
        self.world.colliders[self.actor_handle].set_position(self.start);
        self.world.detect_collisions(&(), &());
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
        let [dx, dz] = direction.axes();
        for _ in 0..n {
            let mut tick_events = vec![];
            let before = self.current;
            let mut displacement = Vector::new(
                dx as f32 * self.speed * DT,
                -GROUND_PROBE_M,
                dz as f32 * self.speed * DT,
            );
            let origin = before.translation - self.offset;
            let target = (origin + displacement).clamp(Vector::splat(-1000.), Vector::splat(1000.));
            displacement = target - origin;
            let mut hits = vec![];
            let controller = KinematicCharacterController {
                offset: CharacterLength::Absolute(0.001),
                snap_to_ground: None,
                ..Default::default()
            };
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
            self.tick += 1;
            // Callback poses preserve the piecewise path when sliding around a corner.
            let mut path = vec![before];
            for hit in &hits {
                path.push(hit.character_pos);
            }
            path.push(self.current);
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
            self.world.colliders[self.actor_handle].set_position(self.current);
            self.world.detect_collisions(&(), &());
        }
        Ok(())
    }
    pub fn actor(&self) -> &str {
        &self.actor
    }
    pub fn present(&self, state: &mut State) {
        if let Some(object) = state.objects.iter_mut().find(|o| o.id == self.actor) {
            object.transform.position = self.position();
        }
    }
    pub fn report(&self, control: &str) -> serde_json::Value {
        serde_json::json!({"game_id":"kinematic","object":self.actor,"round_id":self.round,"step":self.tick,"position_m":self.position(),"status":"em_jogo","control":control,"events":self.contacts,"events_dropped":self.dropped})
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
        changed.objects[0].material = Some(crate::runtime::Material::Barrier);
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
}
