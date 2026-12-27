//! WASD moves the player over the floor. Esc leaves.
//! A placeholder that proves the game runs: its look, camera, keys and rules are
//! not a starting point. Replace them with what this game asks for.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cryless::{Camera, Color, Game, Name, Pos, Shape, Sky, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player {
    speed: f32,
}

fn setup(w: &mut World) {
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day(); // without light the screen is black
    w.shadows = 60.0; // alcance em metros; 0 desliga
    w.camera.eye = [0.0, 8.0, -10.0];
    w.spawn((
        Name("floor".into()),
        Pos([0.0, -0.1, 0.0]),
        Shape::Box([20.0, 0.2, 20.0]),
        Color([0.35, 0.4, 0.45]),
    ));
    w.spawn((
        Name("player".into()),
        Player { speed: 3.0 },
        Pos([0.0, 0.9, 0.0]),
        Shape::Capsule {
            radius: 0.4,
            height: 1.8,
        },
        Color([0.95, 0.8, 0.2]),
    ));
}

fn walk(w: &mut World) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    // The camera looks along +Z, so screen right is -X.
    let (x, z) = (axis("a", "d"), axis("w", "s"));
    for (id, player) in w.each::<Player>() {
        if let Some(Pos([px, py, pz])) = w.get(id) {
            w.set(id, Pos([px + x * player.speed / 60.0, py, pz + z * player.speed / 60.0]));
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
