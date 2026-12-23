//! Demo: WASD walks a bear; stepping on the plate removes the gate.

use cryless::{Color, Game, Id, Model, Name, Pos, Sensor, Shape, Solid, Walker, World, Yaw};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player;

#[derive(Clone, Serialize, Deserialize)]
struct Plate {
    opens: Id,
}

fn setup(w: &mut World) {
    w.camera.eye = [0.0, 9.0, -7.0];
    w.camera.target = [0.0, 0.0, 3.0];
    w.spawn((
        Name("floor".into()),
        Pos([0.0, -0.1, 3.0]),
        Shape::Box([8.0, 0.2, 10.0]),
        Color([0.35, 0.4, 0.45]),
        Solid,
    ));
    let gate = w.spawn((
        Name("gate".into()),
        Pos([0.0, 1.0, 5.0]),
        Shape::Box([8.0, 2.0, 0.3]),
        Color([0.85, 0.35, 0.25]),
        Solid,
    ));
    w.spawn((
        Name("plate".into()),
        Plate { opens: gate },
        Pos([0.0, 0.0, 2.0]),
        Shape::Box([1.0, 0.1, 1.0]),
        Color([0.95, 0.8, 0.2]),
        Sensor,
    ));
    let bear = w.load_model(include_bytes!("../assets/bear.glb"));
    w.spawn((
        Name("player".into()),
        Player,
        Pos([0.0, 0.4, 0.0]),
        Shape::Sphere(0.4),
        Color([0.3, 0.7, 1.0]),
        Walker::default(),
        Model {
            offset: [0.0, -0.4, 0.0],
            ..bear.play("0")
        },
        Yaw(0.0),
    ));
}

fn walk(w: &mut World) {
    let axis =
        |plus, minus| f32::from(u8::from(w.pressed(plus))) - f32::from(u8::from(w.pressed(minus)));
    // The camera looks along +Z, so screen right is -X.
    let (x, z) = (axis("a", "d") * 3.0, axis("w", "s") * 3.0);
    for (id, _) in w.each::<Player>() {
        if let Some(mut walker) = w.get::<Walker>(id) {
            walker.velocity = [x, walker.velocity[1], z];
            w.set(id, walker);
        }
        let moving = x != 0.0 || z != 0.0;
        if moving {
            w.set(id, Yaw(x.atan2(z).to_degrees()));
        }
        if let Some(mut model) = w.get::<Model>(id) {
            model.speed = f32::from(u8::from(moving));
            w.set(id, model);
        }
    }
}

fn plates(w: &mut World) {
    for (id, plate) in w.each::<Plate>() {
        let pressed = w
            .touching(id)
            .into_iter()
            .any(|o| w.get::<Player>(o).is_some());
        if pressed {
            w.despawn(plate.opens);
        }
    }
}

fn main() {
    Game::new()
        .register::<Player>()
        .register::<Plate>()
        .setup(setup)
        .tick(walk)
        .tick(plates)
        .run();
}
