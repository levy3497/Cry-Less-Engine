//! Original synthetic query fixtures shared by two isolated candidate builds.
use crate::backend::{
    math::{Pose, Vector},
    query::{self, ShapeCastOptions, ShapeCastStatus},
    shape::{Ball, Capsule, Cuboid, Shape, Triangle},
};

const EPS: f32 = 2.0e-4;

fn near(a: f32, b: f32) {
    assert!((a - b).abs() <= EPS, "{a} != {b}");
}

#[test]
fn capsule_thin_wall_toi_witness_normal_and_high_speed() {
    let capsule = Capsule::new_y(0.6, 0.35);
    let wall = Cuboid::new(Vector::new(0.005, 2., 5.));
    for distance in [1., 10., 100.] {
        let start = Pose::translation(0., 0.95, 0.);
        let hit = query::cast_shapes(
            &start,
            Vector::X * distance,
            &capsule,
            &Pose::translation(1.005, 1., 0.),
            Vector::ZERO,
            &wall,
            ShapeCastOptions::with_max_time_of_impact(1.),
        )
        .unwrap()
        .unwrap();
        near(hit.time_of_impact * distance, 0.65);
        near(hit.normal1.x, 1.);
        near(hit.normal1.length(), 1.);
        near((start * hit.witness1).x + hit.time_of_impact * distance, 1.);
    }
}

#[test]
fn initial_touch_penetration_and_separating_motion_are_explicit() {
    let ball = Ball::new(0.5);
    let other = Ball::new(0.5);
    for (x, status) in [
        (1., ShapeCastStatus::Converged),
        (0.875, ShapeCastStatus::PenetratingOrWithinTargetDist),
    ] {
        let p = Pose::translation(x, 0., 0.);
        let hit = query::cast_shapes(
            &p,
            -Vector::X,
            &ball,
            &Pose::IDENTITY,
            Vector::ZERO,
            &other,
            ShapeCastOptions::default(),
        )
        .unwrap()
        .unwrap();
        near(hit.time_of_impact, 0.);
        assert_eq!(hit.status, status);
        assert!(hit.normal1.is_finite() && hit.witness1.is_finite());
        let contact = query::contact(&p, &ball, &Pose::IDENTITY, &other, EPS)
            .unwrap()
            .unwrap();
        near(contact.dist, x - 1.);
    }
    assert!(
        query::cast_shapes(
            &Pose::translation(1., 0., 0.),
            Vector::X,
            &ball,
            &Pose::IDENTITY,
            Vector::ZERO,
            &other,
            ShapeCastOptions {
                stop_at_penetration: false,
                ..Default::default()
            }
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn floor_ramp_and_edge_use_world_space_contact_geometry() {
    let capsule = Capsule::new_y(0.6, 0.35);
    let floor = Cuboid::new(Vector::new(10., 0.1, 10.));
    let c = query::contact(
        &Pose::translation(0., 0.95, 0.),
        &capsule,
        &Pose::translation(0., -0.1, 0.),
        &floor,
        EPS,
    )
    .unwrap()
    .unwrap();
    near(c.dist, 0.);
    near(c.normal2.y, 1.);
    near(c.point2.y, 0.);
    let ramp = Triangle::new(
        Vector::new(1., 0., -5.),
        Vector::new(3., 1., 0.),
        Vector::new(1., 0., 5.),
    );
    let c = query::contact(
        &Pose::translation(2., 0.75, 0.),
        &Ball::new(0.5),
        &Pose::IDENTITY,
        &ramp,
        1.,
    )
    .unwrap()
    .unwrap();
    near(c.normal2.y.abs(), 2. / 5.0_f32.sqrt());
    assert!(c.dist.is_finite() && c.point2.is_finite());
    let far = query::contact(
        &Pose::translation(3., 2., 6.),
        &capsule,
        &Pose::IDENTITY,
        &ramp,
        0.,
    )
    .unwrap();
    assert!(far.is_none(), "past the ramp edge must not contact");
}

#[test]
fn shared_visual_mesh_does_not_determine_collision() {
    // Neither camera, material nor visual mesh is an argument to a query.
    let mesh = "shared-box";
    let entities: [(&str, &str, Box<dyn Shape>); 2] = [
        ("small", mesh, Box::new(Ball::new(0.1))),
        ("large", mesh, Box::new(Cuboid::new(Vector::splat(1.)))),
    ];
    let p = Pose::translation(0., 0., 0.);
    let probe = Pose::translation(0.8, 0., 0.);
    assert_eq!(entities[0].1, entities[1].1);
    assert!(
        !query::intersection_test(&p, &*entities[0].2, &probe, &Ball::new(0.1))
            .unwrap()
            .intersecting
    );
    assert!(
        query::intersection_test(&p, &*entities[1].2, &probe, &Ball::new(0.1))
            .unwrap()
            .intersecting
    );
    // A visual-only entity has no entry in the collider map.
}
