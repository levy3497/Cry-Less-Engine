//! Fatia 0 game: walking onto the plate removes the gate.

use cryless::{Game, Id, Name, Pos, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player;

#[derive(Clone, Serialize, Deserialize)]
struct Plate {
    opens: Id,
}

fn setup(w: &mut World) {
    let gate = w.spawn((Name("gate".into()), Pos([0.0, 1.0, 5.0])));
    w.spawn((
        Name("plate".into()),
        Plate { opens: gate },
        Pos([0.0, 0.0, 2.0]),
    ));
    w.spawn((Name("player".into()), Player, Pos::default()));
}

fn walk(w: &mut World) {
    if !w.pressed("w") {
        return;
    }
    for (id, _) in w.each::<Player>() {
        if let Some(Pos([x, y, z])) = w.get(id) {
            w.set(id, Pos([x, y, z + 0.05]));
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
