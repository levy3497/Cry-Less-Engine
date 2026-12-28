// features: ui
use cryless::{Camera, Game, Name, Pos, Shape, Sky, World, egui};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Screen {
    Title,
    Play,
    Paused,
}

#[derive(Clone, Serialize, Deserialize)]
struct Player;
#[derive(Clone, Serialize, Deserialize)]
struct Ball {
    speed: f32,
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
    let (ball, round) = (Ball { speed: 2.0 }, Shape::Sphere(0.5));
    w.spawn((Name("ball".into()), ball, Pos([0.0, 0.5, 6.0]), round));
}

fn title(w: &mut World) {
    egui::Area::new(egui::Id::unique("titulo"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(&w.ui(), |ui| {
            ui.label("Ilha");
            if ui.button("Jogar").clicked() {
                w.go(Screen::Play);
            }
        });
}

fn walk(w: &mut World) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let (x, z) = (axis("a", "d"), axis("w", "s"));
    for (id, (_, Pos([px, py, pz]))) in w.find::<(Player, Pos)>() {
        w.set(id, Pos([px + x * 0.05, py, pz + z * 0.05]));
    }
}

fn roll(w: &mut World) {
    for (id, (ball, Pos([x, y, z]))) in w.find::<(Ball, Pos)>() {
        let x = x + ball.speed / 60.0;
        w.set(id, Pos([x, y, z]));
        if x.abs() >= 3.0 {
            let speed = -2.0 * x.signum();
            w.set(id, Ball { speed });
        }
    }
}

fn open_pause(w: &mut World) {
    if w.just_pressed("escape") {
        w.go(Screen::Paused);
    }
}

fn close_pause(w: &mut World) {
    if w.just_pressed("escape") {
        w.go(Screen::Play);
    }
}

fn pause_menu(w: &mut World) {
    egui::Area::new(egui::Id::unique("pausa"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(&w.ui(), |ui| {
            let go_on = ui.button("Continuar").clicked();
            if go_on {
                w.go(Screen::Play);
            }
            if ui.button("Sair").clicked() {
                w.quit();
            }
        });
}

fn game() -> Game {
    Game::new()
        .register::<Player>()
        .register::<Ball>()
        .setup(setup)
        .state(Screen::Title)
        .tick_in(Screen::Title, title)
        .tick_in(Screen::Play, walk)
        .tick_in(Screen::Play, roll)
        .tick_in(Screen::Play, open_pause)
        .tick_in(Screen::Paused, close_pause)
        .tick_in(Screen::Paused, pause_menu)
}

fn main() {
    game().run();
}
