use rapier3d::{
    control::{CharacterLength, KinematicCharacterController},
    prelude::*,
};
use std::collections::HashMap;

const DT: f32 = 1. / 60.;
const EPS: f32 = 0.002;

// A study adapter, not a CLE persistence or public API contract.
struct Fixture {
    physics: PhysicsWorld,
    ids: HashMap<ColliderHandle, &'static str>,
    position: Pose,
    tick: u64,
    contacts: Vec<(u64, &'static str)>,
    max_colliders: usize,
}

impl Fixture {
    fn new() -> Self {
        let mut physics = PhysicsWorld::new();
        physics.integration_parameters.dt = DT;
        let descriptors = [
            (
                "floor",
                ColliderBuilder::cuboid(20., 0.1, 20.).translation(Vector::new(0., -0.1, 0.)),
            ),
            (
                "wall",
                ColliderBuilder::cuboid(0.005, 2., 5.).translation(Vector::new(1.005, 1., 0.)),
            ),
            (
                "ramp",
                ColliderBuilder::cuboid(5.0_f32.sqrt() / 2., 0.1, 2.)
                    .rotation(Vector::new(0., 0., 0.5_f32.atan()))
                    .translation(Vector::new(2., 0.4, 10.)),
            ),
            (
                "box",
                ColliderBuilder::cuboid(0.5, 0.5, 0.5).translation(Vector::new(0., 0.5, -10.)),
            ),
            (
                "sensor",
                ColliderBuilder::ball(0.2)
                    .translation(Vector::new(0.3, 0.95, 0.))
                    .sensor(true)
                    .active_events(ActiveEvents::COLLISION_EVENTS)
                    .active_collision_types(ActiveCollisionTypes::all()),
            ),
        ];
        let mut fixture = Self {
            physics,
            ids: HashMap::new(),
            position: Pose::translation(0., 0.951, 0.),
            tick: 0,
            contacts: vec![],
            max_colliders: 32,
        };
        for (id, collider) in descriptors {
            fixture.insert_collider(id, collider).unwrap();
        }
        fixture.physics.detect_collisions(&(), &());
        fixture
    }

    fn insert_collider(
        &mut self,
        id: &'static str,
        collider: ColliderBuilder,
    ) -> Result<ColliderHandle, &'static str> {
        if self.ids.len() >= self.max_colliders {
            return Err("body_limit");
        }
        if self.ids.values().any(|existing| *existing == id) {
            return Err("duplicate_id");
        }
        let handle = self.physics.insert_collider(collider, None);
        self.ids.insert(handle, id);
        Ok(handle)
    }

    fn advance(&mut self, velocity: Vector, ticks: u32) -> Result<(), &'static str> {
        // Validate before touching tick, pose or event output.
        if !velocity.is_finite()
            || velocity.abs().max_element() > 600.
            || !(1..=60).contains(&ticks)
        {
            return Err("invalid_motion");
        }
        let controller = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.001),
            snap_to_ground: None,
            ..Default::default()
        };
        for _ in 0..ticks {
            let mut hits = vec![];
            let movement = controller.move_shape(
                DT,
                &self
                    .physics
                    .query_pipeline_with_filter(QueryFilter::default().exclude_sensors()),
                &Capsule::new_y(0.6, 0.35),
                &self.position,
                velocity * DT,
                |hit| hits.push(self.ids[&hit.handle]),
            );
            self.position.translation += movement.translation;
            self.tick += 1;
            hits.sort_unstable();
            hits.dedup();
            self.contacts
                .extend(hits.into_iter().map(|id| (self.tick, id)));
        }
        Ok(())
    }
}

#[test]
fn capsule_slides_on_thin_wall_and_sensor_does_not_block() {
    let mut f = Fixture::new();
    f.advance(Vector::new(120., 0., 60.), 1).unwrap();
    assert!(f.position.translation.x < 0.651);
    assert!(f.position.translation.z > 0.99);
    assert!(f.contacts.contains(&(1, "wall")));
    assert!(!f.contacts.iter().any(|(_, id)| *id == "sensor"));
}

#[test]
fn ramp_climb_and_stationary_initial_penetration() {
    let mut f = Fixture::new();
    f.position = Pose::translation(0., 0.951, 10.);
    f.advance(Vector::new(2., -1., 0.), 60).unwrap();
    assert!(f.position.translation.x > 1.5, "{:?}", f.position);
    assert!(f.position.translation.y > 1.1, "{:?}", f.position);
    let mut f = Fixture::new();
    f.position = Pose::translation(0., 0.9, -15.);
    let before = f.position.translation;
    f.advance(Vector::ZERO, 1).unwrap();
    assert!((f.position.translation - before).length() > 0.01);
    assert!(f.position.translation.is_finite());
    let floor = *f.ids.iter().find(|(_, id)| **id == "floor").unwrap().0;
    let collider = &f.physics.colliders[floor];
    let contact = rapier3d::parry::query::contact(
        &f.position,
        &Capsule::new_y(0.6, 0.35),
        collider.position(),
        collider.shape(),
        EPS,
    )
    .unwrap()
    .unwrap();
    assert!(
        contact.dist >= -EPS,
        "remaining penetration: {}",
        contact.dist
    );
}

#[test]
fn sixty_ticks_have_same_pose_and_contact_order_in_all_chunks_and_reset() {
    let mut expected = Fixture::new();
    expected.advance(Vector::new(2., 0., 0.5), 60).unwrap();
    for batch in [1, 2, 60] {
        let mut f = Fixture::new();
        for _ in 0..60 / batch {
            f.advance(Vector::new(2., 0., 0.5), batch).unwrap();
        }
        assert!((f.position.translation - expected.position.translation).length() < EPS);
        assert_eq!(f.contacts, expected.contacts);
        f = Fixture::new();
        assert_eq!(f.tick, 0);
        assert_eq!(f.position.translation, Vector::new(0., 0.951, 0.));
        assert!(f.contacts.is_empty());
    }
}

#[test]
fn invalid_input_and_limits_reject_before_mutation() {
    let mut f = Fixture::new();
    let start = f.position;
    for (v, n) in [
        (Vector::splat(f32::NAN), 1),
        (Vector::splat(f32::INFINITY), 1),
        (Vector::ZERO, 0),
        (Vector::ZERO, 61),
        (Vector::splat(601.), 1),
    ] {
        assert!(f.advance(v, n).is_err());
        assert_eq!(f.position, start);
        assert_eq!(f.tick, 0);
        assert!(f.contacts.is_empty());
    }
    let before = f.physics.colliders.len();
    f.max_colliders = before;
    assert_eq!(
        f.insert_collider("extra", ColliderBuilder::ball(0.2)),
        Err("body_limit")
    );
    assert_eq!(f.physics.colliders.len(), before);
    assert_eq!(f.ids.len(), before);
    f.max_colliders += 1;
    assert_eq!(
        f.insert_collider("floor", ColliderBuilder::ball(0.2)),
        Err("duplicate_id")
    );
    assert_eq!(f.physics.colliders.len(), before);
    assert!(
        f.insert_collider("extra", ColliderBuilder::ball(0.2))
            .is_ok()
    );
}

#[test]
fn removed_handle_does_not_alias_new_collider_and_disable_changes_contact() {
    let mut f = Fixture::new();
    let old = *f.ids.iter().find(|(_, id)| **id == "wall").unwrap().0;
    f.physics.colliders.get_mut(old).unwrap().set_enabled(false);
    f.physics.detect_collisions(&(), &());
    f.advance(Vector::new(120., 0., 0.), 1).unwrap();
    assert!(f.position.translation.x > 1.9);
    f.physics.remove_collider(old).unwrap();
    f.ids.remove(&old);
    let replacement = f.physics.insert_collider(ColliderBuilder::ball(0.2), None);
    assert_ne!(old, replacement);
    assert!(f.physics.colliders.get(old).is_none());
    assert!(f.physics.colliders.get(replacement).is_some());
}

#[test]
fn sensor_start_stop_is_associated_with_entity_handles() {
    use std::sync::mpsc::channel;
    let mut f = Fixture::new();
    let sensor = *f.ids.iter().find(|(_, id)| **id == "sensor").unwrap().0;
    let (body, actor) = f.physics.insert(
        RigidBodyBuilder::kinematic_position_based().translation(Vector::new(0.3, 0.95, 0.)),
        ColliderBuilder::capsule_y(0.6, 0.35),
    );
    f.ids.insert(actor, "actor");
    let (send, recv) = channel();
    let (force, _) = channel();
    let (tear, _) = channel();
    let events = ChannelEventCollector::new(send, force, tear);
    f.physics.detect_collisions(&(), &events);
    let matching = |event: &CollisionEvent| {
        let pair = [event.collider1(), event.collider2()];
        pair.contains(&sensor) && pair.contains(&actor)
    };
    let entered: Vec<_> = recv.try_iter().filter(matching).collect();
    assert_eq!(entered.len(), 1);
    assert!(entered[0].started());
    assert_eq!(f.ids[&sensor], "sensor");
    assert_eq!(f.ids[&actor], "actor");
    // Re-reading without another detection does not manufacture a new contact.
    assert!(recv.try_recv().is_err());
    f.physics.bodies[body].set_translation(Vector::new(-5., 0.95, 0.), true);
    f.physics.detect_collisions(&(), &events);
    let left: Vec<_> = recv.try_iter().filter(matching).collect();
    assert_eq!(left.len(), 1);
    assert!(!left[0].started());
}
