//! Demo: WASD walks a bear, space jumps; stepping on the plate removes the gate
//! with a sound, and the enemy behind it comes for the bear. Esc pauses
//! and opens a menu.

use cryless::{
    Body, Camera, Collider, Color, Follow, Game, Id, Model, Name, Pos, Rotation, Sensor, Shape,
    Sky, Solid, Sound, Text, Walker, World, egui,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player;

#[derive(Clone, Serialize, Deserialize)]
struct Enemy;

#[derive(Clone, Serialize, Deserialize)]
struct Plate {
    opens: Id,
    hint: Id,
    sound: Sound,
}

fn setup(w: &mut World) {
    w.gravity = [0.0, -9.81, 0.0];
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day(); // sem luz a tela é preta
    w.shadows = 160.0; // alcance em metros; 0 desliga
    w.detail = 200.0;
    w.camera.eye = [0.0, 9.0, -7.0];
    w.camera.target = [0.0, 0.0, 3.0];
    w.spawn((
        Name("floor".into()),
        Pos([0.0, -0.1, 3.0]),
        Shape::Box([8.0, 0.2, 10.0]),
        Collider::from(Shape::Box([8.0, 0.2, 10.0])),
        Color([0.35, 0.4, 0.45]),
        Solid,
    ));
    let gate = w.spawn((
        Name("gate".into()),
        Pos([0.0, 1.0, 5.0]),
        Shape::Box([8.0, 2.0, 0.3]),
        Collider::from(Shape::Box([8.0, 2.0, 0.3])),
        Color([0.85, 0.35, 0.25]),
        Solid,
    ));
    let sound = Sound {
        at: Some([0.0, 1.0, 5.0]),
        ..w.load_sound(include_bytes!("../assets/gate.wav"))
    };
    let hint = w.spawn((Text::new("Pise na placa amarela", [0.5, 0.08]),));
    w.spawn((
        Name("plate".into()),
        Plate {
            opens: gate,
            hint,
            sound,
        },
        Pos([0.0, 0.0, 2.0]),
        Shape::Box([1.0, 0.1, 1.0]),
        Collider::from(Shape::Box([1.0, 0.1, 1.0])),
        Color([0.95, 0.8, 0.2]),
        Sensor,
    ));
    w.spawn((
        Name("crate".into()),
        Pos([2.0, 0.5, 2.0]),
        Shape::Box([1.0; 3]),
        Collider::from(Shape::Box([1.0; 3])),
        Color([0.6, 0.45, 0.3]),
        Body {
            friction: 0.5,
            ..Body::new(10.0)
        },
    ));
    let bear = w.load_model(include_bytes!("../assets/bear.glb"));
    w.spawn((
        Name("player".into()),
        Player,
        Pos([0.0, 0.9, 0.0]),
        Shape::Capsule {
            radius: 0.4,
            height: 1.8,
        },
        Collider::from(Shape::Capsule {
            radius: 0.4,
            height: 1.8,
        }),
        Walker {
            step: 0.3,
            slope: 45.0,
            ..Walker::new(80.0)
        },
        Model {
            offset: [0.0, -0.9, 0.0],
            ..bear.play("0")
        },
        Rotation::default(),
    ));
    let start = [2.0, 0.8, 6.5];
    w.spawn((
        Name("enemy".into()),
        Enemy,
        Pos(start),
        Shape::Capsule {
            radius: 0.4,
            height: 1.6,
        },
        Collider::from(Shape::Capsule {
            radius: 0.4,
            height: 1.6,
        }),
        Color([0.6, 0.2, 0.7]),
        Walker {
            step: 0.3,
            slope: 45.0,
            ..Walker::new(80.0)
        },
        Follow::new(start, 2.0),
    ));
}

fn walk(w: &mut World) {
    let axis =
        |plus, minus| f32::from(u8::from(w.pressed(plus))) - f32::from(u8::from(w.pressed(minus)));
    // The camera looks along +Z, so screen right is -X.
    let (x, z) = (axis("a", "d") * 3.0, axis("w", "s") * 3.0);
    for (id, _) in w.each::<Player>() {
        if let Some(mut walker) = w.get::<Walker>(id) {
            let jump = w.pressed("space") && walker.grounded;
            let y = if jump { 5.0 } else { walker.velocity[1] };
            walker.velocity = [x, y, z];
            w.set(id, walker);
        }
        let moving = x != 0.0 || z != 0.0;
        if moving {
            w.set(id, Rotation([0.0, x.atan2(z).to_degrees(), 0.0]));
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
        // Gone already on the steps after the first.
        if pressed && w.despawn(plate.opens) {
            w.despawn(plate.hint);
            w.play(plate.sound);
        }
    }
}

fn chase(w: &mut World) {
    let Some(&(player, _)) = w.each::<Player>().first() else {
        return;
    };
    let Some(Pos(to)) = w.get(player) else { return };
    for (id, _) in w.each::<Enemy>() {
        if let Some(mut follow) = w.get::<Follow>(id) {
            follow.to = to;
            w.set(id, follow);
        }
    }
}

/// Made with egui's own widgets, again in every step while it is open.
fn menu(w: &mut World) {
    if w.just_pressed("escape") {
        w.pause(!w.paused());
    }
    if !w.paused() {
        return;
    }
    egui::Window::new("Pausa")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(&w.ui(), |ui| {
            if ui.button("Continuar").clicked() {
                w.pause(false);
            }
            let mut volume = w.master_volume();
            if ui
                .add(egui::Slider::new(&mut volume, 0.0..=1.0).text("Volume"))
                .changed()
            {
                w.set_master_volume(volume);
            }
            if ui.button("Sair").clicked() {
                w.quit();
            }
        });
}

fn main() {
    Game::new()
        .title("Cry Less: demo")
        .window_size(1280, 720)
        .register::<Player>()
        .register::<Plate>()
        .register::<Enemy>()
        .setup(setup)
        .tick(walk)
        .tick(plates)
        .tick(chase)
        .tick(menu)
        .run();
}
