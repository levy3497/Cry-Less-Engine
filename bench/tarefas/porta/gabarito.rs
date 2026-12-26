// features: ui, physics
use cryless::{Camera, Collider, Game, Id, Name, Pos, Shape, Sky, Solid, Text, Walker, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player;
#[derive(Clone, Serialize, Deserialize)]
struct Key;
#[derive(Clone, Serialize, Deserialize)]
struct Door;
#[derive(Clone, Default, Serialize, Deserialize)]
struct Bag {
    key: bool,
}

fn block(w: &mut World, name: &str, x: f32, width: f32) -> Id {
    let shape = Shape::Box([width, 2.0, 0.3]);
    let form = Collider::from(shape);
    w.spawn((Name(name.into()), Pos([x, 1.0, 5.0]), shape, form, Solid))
}

fn setup(w: &mut World) {
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day();
    w.camera.eye = [0.0, 12.0, -12.0];
    let body = Shape::Capsule {
        radius: 0.4,
        height: 1.8,
    };
    let walker = Walker::new(80.0);
    let place = Pos([0.0, 0.9, 0.0]);
    let form = Collider::from(body);
    w.spawn((Name("player".into()), Player, place, body, form, walker));
    let key = Shape::Sphere(0.2);
    w.spawn((Name("key".into()), Key, Pos([5.0, 0.5, 0.0]), key));
    block(w, "wall", -5.5, 9.0);
    block(w, "wall", 5.5, 9.0);
    let door = block(w, "door", 0.0, 2.0);
    w.set(door, Door);
}

fn walk(w: &mut World) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let velocity = [axis("a", "d") * 3.0, 0.0, axis("w", "s") * 3.0];
    for (id, (_, walker)) in w.find::<(Player, Walker)>() {
        w.set(id, Walker { velocity, ..walker });
    }
}

fn apart(a: &Pos, b: &Pos) -> f32 {
    (a.0[0] - b.0[0]).hypot(a.0[2] - b.0[2])
}

fn interact(w: &mut World) {
    if !w.just_pressed("e") {
        return;
    }
    let Some((_, (_, at))) = w.find::<(Player, Pos)>().into_iter().next() else {
        return;
    };
    let has_key = w.global::<Bag>().unwrap_or_default().key;
    for (id, (_, key)) in w.find::<(Key, Pos)>() {
        if apart(&at, &key) < 1.5 {
            w.despawn(id);
            w.set_global(Bag { key: true });
        }
    }
    for (id, (_, door)) in w.find::<(Door, Pos)>() {
        if apart(&at, &door) > 2.0 {
            continue;
        }
        if has_key {
            w.despawn(id);
        } else if w.each::<Text>().is_empty() {
            w.spawn((Text::new("Trancada", [0.5, 0.1]),));
        }
    }
}

fn game() -> Game {
    Game::new()
        .register::<Player>()
        .register::<Key>()
        .register::<Door>()
        .register::<Bag>()
        .setup(setup)
        .tick(walk)
        .tick(interact)
}

fn main() {
    game().run();
}
