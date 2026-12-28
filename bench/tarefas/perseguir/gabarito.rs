// features: ui, physics, paths
use cryless::{Camera, Collider, Follow, Game, Name, Pos, Shape, Sky, Solid, Text, Walker, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player;
#[derive(Clone, Serialize, Deserialize)]
struct Enemy;
#[derive(Clone, Serialize, Deserialize)]
struct Board;
#[derive(Clone, Serialize, Deserialize)]
struct End;
#[derive(Clone, Serialize, Deserialize)]
struct Life {
    left: u32,
    safe: f32,
}

const BODY: Shape = Shape::Capsule {
    radius: 0.4,
    height: 1.8,
};

fn setup(w: &mut World) {
    w.gravity = [0.0, -9.81, 0.0];
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day();
    w.camera.eye = [0.0, 14.0, -12.0];
    let floor = Shape::Box([30.0, 0.2, 30.0]);
    let form = Collider::from(floor);
    w.spawn((
        Name("floor".into()),
        Pos([0.0, -0.1, 0.0]),
        floor,
        form,
        Solid,
    ));
    let wall = Shape::Box([6.0, 2.0, 0.5]);
    let form = Collider::from(wall);
    let wall = w.spawn((Name("wall".into()), Pos([0.0, 1.0, 4.0]), wall, form));
    w.set(wall, Solid);
    w.spawn((Board, Text::new("Vida: 3", [0.5, 0.08])));
    place(w);
}

/// Os dois nos lugares do começo, com a vida cheia.
fn place(w: &mut World) {
    for (id, _) in w.each::<Player>() {
        w.despawn(id);
    }
    for (id, _) in w.each::<Enemy>() {
        w.despawn(id);
    }
    for (id, _) in w.each::<End>() {
        w.despawn(id);
    }
    let form = Collider::from(BODY);
    let walker = Walker::new(80.0);
    let at = Pos([0.0, 0.9, 0.0]);
    w.spawn((
        Name("player".into()),
        Player,
        at,
        BODY,
        form.clone(),
        walker,
    ));
    let at = [0.0, 0.9, 8.0];
    let follow = Follow::new(at, 2.0);
    w.spawn((
        Name("enemy".into()),
        Enemy,
        Pos(at),
        BODY,
        form,
        walker,
        follow,
    ));
    let life = Life { left: 3, safe: 0.0 };
    w.set_global(life);
}

fn walk(w: &mut World) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let (x, z) = (axis("a", "d") * 3.0, axis("w", "s") * 3.0);
    for (id, (_, walker)) in w.find::<(Player, Walker)>() {
        let velocity = [x, walker.velocity[1], z];
        w.set(id, Walker { velocity, ..walker });
    }
}

fn chase(w: &mut World) {
    let Some((_, (_, Pos(to)))) = w.find::<(Player, Pos)>().into_iter().next() else {
        return;
    };
    let Some(mut life) = w.global::<Life>() else {
        return;
    };
    life.safe -= w.delta();
    for (id, (_, mut follow, Pos(at))) in w.find::<(Enemy, Follow, Pos)>() {
        follow.to = to;
        w.set(id, follow);
        if (at[0] - to[0]).hypot(at[2] - to[2]) < 1.2 && life.safe <= 0.0 {
            life.left = life.left.saturating_sub(1);
            life.safe = 1.0;
        }
    }
    if life.left == 0 {
        w.spawn((End, Text::new("Fim de jogo", [0.5, 0.4])));
        w.pause(true);
    }
    w.set_global(life);
}

fn board(w: &mut World) {
    let left = w.global::<Life>().map_or(0, |life| life.left);
    for (id, (_, text)) in w.find::<(Board, Text)>() {
        let now = format!("Vida: {left}");
        w.set(id, Text { text: now, ..text });
    }
}

fn restart(w: &mut World) {
    if w.paused() && w.just_pressed("r") {
        w.pause(false);
        place(w);
    }
}

fn game() -> Game {
    Game::new()
        .register::<Player>()
        .register::<Enemy>()
        .register::<Board>()
        .register::<End>()
        .register::<Life>()
        .setup(setup)
        .tick(restart)
        .tick_unpaused(walk)
        .tick_unpaused(chase)
        .tick(board)
}

fn main() {
    game().run();
}
