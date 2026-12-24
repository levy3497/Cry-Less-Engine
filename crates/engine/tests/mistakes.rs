//! Mistakes that a game can make. Each one is told by `describe`, and none stops
//! the game. A new part brings its own cases here.

use cryless_engine::*;
use serde_json::{Value, json};

fn told(setup: impl FnOnce(&mut World) + 'static) -> Vec<Value> {
    let mut g = Game::new().setup(setup);
    g.handle(&json!({"op": "step", "n": 5}));
    let seen = g.handle(&json!({"op": "describe"}));
    assert_eq!(seen["error"], Value::Null, "{seen}");
    seen["warnings"].as_array().unwrap().clone()
}

const BALL: Shape = Shape::Sphere(0.5);
const WHITE: Color = Color([1.0; 3]);
const UP: Pos = Pos([0.0, 1.0, 0.0]);

struct Forgotten;

#[test]
fn every_mistake_is_told_and_none_stops_the_game() {
    type Case = (&'static str, fn(&mut World));
    let cases: &[Case] = &[
        ("no_shape", |w| {
            w.spawn((UP, Body::default()));
        }),
        ("no_position", |w| {
            w.spawn((BALL, WHITE, Body::default()));
        }),
        ("no_position", |w| {
            w.spawn((BALL, WHITE));
        }),
        ("bad_value", |w| {
            let mass = 0.0;
            w.spawn((
                UP,
                BALL,
                WHITE,
                Body {
                    mass,
                    ..Body::default()
                },
            ));
        }),
        ("bad_value", |w| {
            let mass = f32::NAN;
            w.spawn((
                UP,
                BALL,
                WHITE,
                Body {
                    mass,
                    ..Body::default()
                },
            ));
        }),
        ("bad_value", |w| {
            w.spawn((UP, Shape::Sphere(0.0), WHITE, Body::default()));
        }),
        ("bad_value", |w| {
            w.spawn((UP, Shape::Box([1.0, -1.0, 1.0]), WHITE, Solid));
        }),
        ("bad_value", |w| {
            w.spawn((Pos([f32::NAN; 3]), BALL, WHITE, Body::default()));
        }),
        ("bad_value", |w| {
            let walker = Walker {
                velocity: [f32::NAN, 0.0, 0.0],
                ..Walker::default()
            };
            w.spawn((UP, BALL, WHITE, walker));
        }),
        ("conflict", |w| {
            w.spawn((UP, BALL, WHITE, Body::default(), Solid));
        }),
        ("conflict", |w| {
            w.spawn((UP, BALL, WHITE, Body::default(), Walker::default()));
        }),
        ("conflict", |w| {
            w.spawn((UP, BALL, WHITE, Solid, Sensor));
        }),
        ("tilted_walker", |w| {
            let lying = Rotation([90.0, 0.0, 0.0]);
            w.spawn((UP, BALL, WHITE, lying, Walker::default()));
        }),
        ("no_walker", |w| {
            w.spawn((UP, BALL, WHITE, Follow::new([3.0, 0.0, 0.0], 1.0)));
        }),
        ("no_path", |w| {
            // No ground to walk on.
            let follow = Follow::new([3.0, 0.0, 0.0], 1.0);
            w.spawn((UP, BALL, WHITE, Walker::default(), follow));
        }),
        ("no_light", |w| {
            w.sky.sun_color = [0.0; 3];
            w.sky.ambient = [0.0; 3];
            w.spawn((UP, BALL, WHITE));
        }),
        ("light_off", |w| {
            let light = Light {
                color: [1.0; 3],
                range: 0.0,
            };
            w.spawn((UP, light));
        }),
        ("no_position", |w| {
            let light = Light {
                color: [1.0; 3],
                range: 5.0,
            };
            w.spawn((light,));
        }),
        ("bad_camera", |w| {
            w.camera.fov_degrees = 0.0;
            w.spawn((UP, BALL, WHITE));
        }),
        ("text_off_screen", |w| {
            w.spawn((Text::new("lost", [1.5, 0.5]),));
        }),
        ("not_registered", |w| {
            w.spawn((UP, BALL, WHITE, Forgotten));
        }),
        ("no_clip", |w| {
            let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
            w.spawn((UP, model.play("missing")));
        }),
        ("no_model", |w| {
            let mut model = w.load_model(include_bytes!("../fixtures/clips.glb"));
            model.asset = 9;
            w.spawn((UP, model));
        }),
        ("color_ignored", |w| {
            let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
            w.spawn((UP, model, WHITE));
        }),
    ];
    for (i, (code, setup)) in cases.iter().enumerate() {
        let told = told(*setup);
        assert!(
            told.iter().any(|w| w["code"] == *code),
            "case {i}, {code}: {told:?}"
        );
    }
}

#[test]
fn a_good_scene_has_no_warnings_and_says_what_hides() {
    let mut g = Game::new().setup(|w| {
        w.camera.eye = [0.0, 0.0, -10.0];
        w.spawn((Pos::default(), Shape::Box([4.0; 3]), WHITE, Solid));
        w.spawn((Pos([0.0, 0.0, 5.0]), BALL, WHITE, Solid));
    });
    g.handle(&json!({"op": "step", "n": 1}));
    let seen = g.handle(&json!({"op": "describe"}));
    assert_eq!(seen["warnings"], json!([]));
    assert_eq!(seen["objects"][1]["hidden_by"], 1);
    assert_eq!(seen["objects"][0]["hidden_by"], Value::Null);
}
