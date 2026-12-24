//! WASD walks the player over the floor. Esc leaves.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cryless::{Camera, Collider, Color, Game, Name, Pos, Shape, Sky, Solid, Walker, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player {
    speed: f32,
}

fn setup(w: &mut World) {
    w.gravity = [0.0, -9.81, 0.0];
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day(); // sem luz a tela é preta
    w.shadows = 60.0; // alcance em metros; 0 desliga
    w.camera.eye = [0.0, 8.0, -10.0];
    w.spawn((
        Name("floor".into()),
        Pos([0.0, -0.1, 0.0]),
        Shape::Box([20.0, 0.2, 20.0]), Collider::from(Shape::Box([20.0, 0.2, 20.0])),
        Color([0.35, 0.4, 0.45]),
        Solid,
    ));
    w.spawn((
        Name("player".into()),
        Player { speed: 3.0 },
        Pos([0.0, 0.9, 0.0]),
        Shape::Capsule {
            radius: 0.4,
            height: 1.8,
        }, Collider::from(Shape::Capsule {
            radius: 0.4,
            height: 1.8,
        }),
        Color([0.95, 0.8, 0.2]),
        Walker {
    step: 0.3,
    slope: 45.0,
    ..Walker::new(80.0)
},
    ));
}

fn walk(w: &mut World) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    // The camera looks along +Z, so screen right is -X.
    let (x, z) = (axis("a", "d"), axis("w", "s"));
    for (id, player) in w.each::<Player>() {
        if let Some(mut walker) = w.get::<Walker>(id) {
            walker.velocity[0] = x * player.speed;
            walker.velocity[2] = z * player.speed;
            w.set(id, walker);
        }
    }
}

/// Separate from `main`, so that the tests play the same game.
fn game() -> Game {
    Game::new()
        .register::<Player>()
        .setup(setup)
        .tick(walk)
        .tick(|w| {
            if w.just_pressed("escape") {
                w.quit();
            }
        })
}

fn main() {
    game().run();
}

#[cfg(test)]
mod tests;
