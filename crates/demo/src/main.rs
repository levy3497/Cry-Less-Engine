//! Demo: WASD walks; stepping on the plate removes the gate.

use cryless::{Color, Game, Id, Name, Pos, Shape, World};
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
    ));
    let gate = w.spawn((
        Name("gate".into()),
        Pos([0.0, 1.0, 5.0]),
        Shape::Box([8.0, 2.0, 0.3]),
        Color([0.85, 0.35, 0.25]),
    ));
    w.spawn((
        Name("plate".into()),
        Plate { opens: gate },
        Pos([0.0, 0.0, 2.0]),
        Shape::Box([1.0, 0.1, 1.0]),
        Color([0.95, 0.8, 0.2]),
    ));
    w.spawn((
        Name("player".into()),
        Player,
        Pos([0.0, 0.4, 0.0]),
        Shape::Sphere(0.4),
        Color([0.3, 0.7, 1.0]),
    ));
}

fn walk(w: &mut World) {
    let axis =
        |plus, minus| f32::from(u8::from(w.pressed(plus))) - f32::from(u8::from(w.pressed(minus)));
    // The camera looks along +Z, so screen right is -X.
    let (dx, dz) = (axis("a", "d") * 0.05, axis("w", "s") * 0.05);
    for (id, _) in w.each::<Player>() {
        if let Some(Pos([x, y, z])) = w.get(id) {
            w.set(id, Pos([x + dx, y, z + dz]));
        }
    }
}

fn plates(w: &mut World) {
    for (id, plate) in w.each::<Plate>() {
        let Some(Pos(at)) = w.get(id) else { continue };
        let pressed = w.each::<Player>().iter().any(|(player, _)| {
            w.get::<Pos>(*player)
                .is_some_and(|Pos(p)| (p[0] - at[0]).abs() < 0.5 && (p[2] - at[2]).abs() < 0.5)
        });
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
