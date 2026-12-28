// features: ui
use cryless::{Camera, Color, Game, Name, Pos, Shape, Sky, Text, World};
use serde::{Deserialize, Serialize};

const COINS: usize = 3;

#[derive(Clone, Serialize, Deserialize)]
struct Player;
#[derive(Clone, Serialize, Deserialize)]
struct Coin;
#[derive(Clone, Serialize, Deserialize)]
struct Counter;

fn setup(w: &mut World) {
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day();
    w.camera.eye = [0.0, 12.0, -12.0];
    let body = Shape::Capsule {
        radius: 0.4,
        height: 1.8,
    };
    w.spawn((Name("player".into()), Player, Pos([0.0, 0.9, 0.0]), body));
    for [x, z] in [[4.0, 0.0], [-4.0, 3.0], [0.0, -5.0]] {
        let gold = Color([0.95, 0.8, 0.2]);
        let coin = Shape::Sphere(0.3);
        w.spawn((Name("coin".into()), Coin, Pos([x, 0.5, z]), coin, gold));
    }
    w.spawn((Counter, Text::new("Moedas: 0/3", [0.5, 0.08])));
}

fn walk(w: &mut World) {
    if w.each::<Coin>().is_empty() {
        return;
    }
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
    let before = w.each::<Coin>().len();
    for (id, (_, Pos(coin))) in w.find::<(Coin, Pos)>() {
        if (coin[0] - at[0]).hypot(coin[2] - at[2]) < 1.0 {
            w.despawn(id);
        }
    }
    let left = w.each::<Coin>().len();
    for (id, (_, text)) in w.find::<(Counter, Text)>() {
        let now = format!("Moedas: {}/{COINS}", COINS - left);
        w.set(id, Text { text: now, ..text });
    }
    if before > 0 && left == 0 {
        w.spawn((Text::new("Vitória", [0.5, 0.4]),));
    }
}

fn game() -> Game {
    Game::new()
        .register::<Player>()
        .register::<Coin>()
        .register::<Counter>()
        .setup(setup)
        .tick(walk)
        .tick(collect)
}

fn main() {
    game().run();
}
