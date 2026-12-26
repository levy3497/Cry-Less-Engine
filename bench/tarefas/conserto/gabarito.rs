// features: ui
use cryless::{Camera, Color, Game, Name, Pos, Shape, Sky, Text, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player;
#[derive(Clone, Serialize, Deserialize)]
struct Crystal;
#[derive(Clone, Serialize, Deserialize)]
struct Lamp {
    on: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Board;
#[derive(Clone, Default, Serialize, Deserialize)]
struct Score {
    points: u32,
}

fn setup(w: &mut World) {
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day();
    w.camera.eye = [0.0, 12.0, -12.0];
    let body = Shape::Capsule {
        radius: 0.4,
        height: 1.8,
    };
    w.spawn((Name("player".into()), Player, Pos([0.0, 0.9, 0.0]), body));
    for [x, z] in [[3.0, 0.0], [-3.0, 2.0], [0.0, 4.0]] {
        let blue = Color([0.3, 0.7, 0.95]);
        let crystal = Shape::Box([0.4; 3]);
        w.spawn((
            Name("crystal".into()),
            Crystal,
            Pos([x, 0.5, z]),
            crystal,
            blue,
        ));
    }
    w.spawn((Board, Text::new("Pontos: 0", [0.5, 0.08])));
    w.spawn((
        Lamp { on: false },
        Text::new("Lâmpada: apagada", [0.5, 0.16]),
    ));
    w.set_global(Score::default());
}

fn walk(w: &mut World) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let (x, z) = (axis("a", "d"), axis("w", "s"));
    for (id, (_, Pos([px, py, pz]))) in w.find::<(Player, Pos)>() {
        w.set(id, Pos([px + x * 0.05, py, pz + z * 0.05]));
    }
}

fn collect(w: &mut World) {
    let Some((_, (_, Pos(at)))) = w.find::<(Player, Pos)>().into_iter().next() else {
        return;
    };
    for (id, (_, Pos(crystal))) in w.find::<(Crystal, Pos)>() {
        if (crystal[0] - at[0]).hypot(crystal[2] - at[2]) < 1.0 {
            w.despawn(id);
            let points = w.global::<Score>().unwrap_or_default().points + 10;
            w.set_global(Score { points });
        }
    }
    let points = w.global::<Score>().unwrap_or_default().points;
    for (id, (_, text)) in w.find::<(Board, Text)>() {
        let now = format!("Pontos: {points}");
        w.set(id, Text { text: now, ..text });
    }
}

fn lamp(w: &mut World) {
    for (id, (lamp, text)) in w.find::<(Lamp, Text)>() {
        let on = lamp.on != w.just_pressed("e");
        let now = if on {
            "Lâmpada: acesa"
        } else {
            "Lâmpada: apagada"
        };
        w.set(id, Lamp { on });
        w.set(
            id,
            Text {
                text: now.into(),
                ..text
            },
        );
    }
}

fn keys(w: &mut World) {
    if w.just_pressed("k") {
        w.save("vaga");
    }
    if w.just_pressed("l") {
        w.load("vaga");
    }
}

fn game() -> Game {
    Game::new()
        .saves("cristais")
        .register::<Player>()
        .register::<Crystal>()
        .register::<Board>()
        .register::<Lamp>()
        .register::<Score>()
        .setup(setup)
        .tick(walk)
        .tick(collect)
        .tick(lamp)
        .tick(keys)
}

fn main() {
    game().run();
}
