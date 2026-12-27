//! Pausing and leaving, for a menu that the game itself makes.

use crate::{Game, Stage, World};

impl World {
    /// Stops physics, navigation, animation and sound from this step on, until
    /// `pause(false)`. The game's own functions and `tick` go on, so that a menu
    /// can run: the ones that move things should first ask `paused`. A sound
    /// started meanwhile waits too, unless it has `Sound::through_pause`.
    pub fn pause(&mut self, on: bool) {
        self.paused = on;
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Closes the window after this step, and after a `save` asked for in it.
    /// Without a window only `query` shows it, and the steps go on.
    pub fn quit(&mut self) {
        self.quit = true;
    }
}

impl Game {
    /// A `tick` that does not run while paused: what moves, counts time or reads
    /// the input of play. A plain `tick` goes on, such as for the pause menu.
    pub fn tick_unpaused(self, f: impl FnMut(&mut World) + 'static) -> Self {
        self.system_if(Stage::Game, |w| !w.paused(), f)
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    /// A falling ball, a walker on its way and a clip. "p" pauses and "o" goes on,
    /// "escape" leaves, "v" changes the options, "s" saves and "l" loads.
    fn game() -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .setup(|w| {
                let floor = Shape::Box([20.0, 1.0, 20.0]);
                w.spawn((Pos([0.0, -0.5, 0.0]), floor, Collider::from(floor), Solid));
                let ball = (
                    Pos([5.0, 90.0, 0.0]),
                    Shape::Sphere(0.5),
                    Collider::from(Shape::Sphere(0.5)),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                );
                w.spawn(ball);
                let shape = Shape::Capsule {
                    radius: 0.4,
                    height: 1.8,
                };
                let follow = Follow::new([0.0, 0.9, 8.0], 1.0);
                w.spawn((
                    Pos([0.0, 0.9, 0.0]),
                    shape,
                    Collider::from(shape),
                    Walker {
                        step: 0.3,
                        slope: 45.0,
                        ..Walker::new(80.0)
                    },
                    follow,
                ));
                let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
                w.spawn((Pos::default(), model.play("reach")));
            })
            .tick(|w| {
                if w.just_pressed("p") || w.just_pressed("o") {
                    w.pause(w.just_pressed("p"));
                }
                if w.just_pressed("escape") {
                    w.quit();
                }
                if w.just_pressed("v") {
                    w.set_master_volume(w.master_volume() / 4.0);
                    w.set_fullscreen(!w.fullscreen());
                }
                if w.just_pressed("s") {
                    w.save("a");
                }
                if w.just_pressed("l") {
                    w.load("a");
                }
            })
    }

    /// Presses a key, runs some steps and tells everything.
    fn after(g: &mut Game, key: &str, n: u64) -> Value {
        g.handle(&json!({"op": "input", "held": [key]}));
        g.handle(&json!({"op": "step", "n": n}));
        g.handle(&json!({"op": "query"}))
    }

    #[test]
    fn a_pause_holds_everything_and_then_it_goes_on_the_same() {
        let mut g = game();
        let before = after(&mut g, "", 10);
        assert_eq!(before["paused"], false);
        let held = after(&mut g, "p", 40);
        assert_eq!((&held["paused"], &held["tick"]), (&json!(true), &json!(50)));
        assert_eq!(held["objects"], before["objects"]);

        // As if the pause had never been, speed of the fall included.
        let resumed = after(&mut g, "o", 10);
        let straight = after(&mut game(), "", 20);
        assert_eq!(resumed["paused"], false);
        assert_eq!(resumed["objects"], straight["objects"]);
        for (object, key) in [(1, "Pos"), (2, "Pos"), (3, "Model")] {
            let [old, new] = [&before, &resumed].map(|r| &r["objects"][object][key]);
            assert_ne!(old, new, "{object} moves when not paused");
        }
    }

    #[test]
    fn quit_and_options_show_in_query_and_repeat_exactly() {
        let play = || {
            let mut g = game();
            ["", "v", "p", "escape", "o"].map(|key| after(&mut g, key, 5))
        };
        let seen = play();
        let told = |r: &Value| {
            let fullscreen = &r["window"]["fullscreen"];
            json!([r["paused"], r["quit"], r["volume"], fullscreen])
        };
        assert_eq!(
            seen.each_ref().map(told),
            [
                json!([false, false, 1.0, false]),
                json!([false, false, 0.25, true]),
                json!([true, false, 0.25, true]),
                json!([true, true, 0.25, true]),
                json!([false, true, 0.25, true]),
            ]
        );
        assert_eq!(seen, play());
    }

    #[test]
    fn a_tick_unpaused_waits_for_the_pause_to_end() {
        #[derive(Clone, Default)]
        struct Steps(u32, u32);
        let mut g = Game::empty()
            .setup(|w| w.set_global(Steps::default()))
            .tick(|w| {
                let Steps(all, played) = w.global().unwrap_or_default();
                w.set_global(Steps(all + 1, played));
                w.pause((2..5).contains(&all));
            })
            .tick_unpaused(|w| {
                let Steps(all, played) = w.global().unwrap_or_default();
                w.set_global(Steps(all, played + 1));
            });
        g.handle(&json!({"op": "step", "n": 10}));
        let Steps(all, played) = g.world.global().unwrap_or_default();
        assert_eq!((all, played), (10, 7));
    }

    #[test]
    fn a_load_keeps_the_pause_and_the_options_of_the_player() {
        let mut g = game();
        after(&mut g, "s", 1);
        after(&mut g, "v", 1);
        after(&mut g, "p", 1);
        let loaded = after(&mut g, "l", 1);
        assert_eq!((g.world.save_error(), &loaded["tick"]), (None, &json!(1)));
        assert_eq!(
            (&loaded["paused"], &loaded["volume"]),
            (&json!(true), &json!(0.25))
        );
        assert_eq!(loaded["window"]["fullscreen"], true);
    }
}
