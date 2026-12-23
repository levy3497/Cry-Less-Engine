//! Keys and mouse. The window and the `input` request feed the same functions,
//! so a test through `Game::handle` covers what a player does.

use crate::{FRAME, World, describe};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Input {
    held: BTreeSet<String>,
    /// Pressed since the last step, even if already released.
    just: BTreeSet<String>,
    moved: [f32; 2],
    wheel: f32,
    cursor: Option<[f32; 2]>,
    /// The game wants the cursor captured.
    capture: bool,
    /// The player took it back, until the next click.
    freed: bool,
    pub fullscreen: bool,
    /// Window size in pixels; none without a window.
    pub frame: Option<(u32, u32)>,
}

#[derive(Deserialize)]
struct Request {
    held: Option<BTreeSet<String>>,
    moved: Option<[f32; 2]>,
    cursor: Option<[f32; 2]>,
    wheel: Option<f32>,
}

impl Input {
    pub fn press(&mut self, name: String) {
        match name.as_str() {
            "escape" => self.freed = self.capture,
            "f11" => self.fullscreen = !self.fullscreen,
            _ if name.starts_with("mouse") => self.freed = false,
            _ => {}
        }
        self.just.insert(name.clone());
        self.held.insert(name);
    }

    /// Held without counting as pressed now.
    pub fn hold(&mut self, name: String) {
        self.held.insert(name);
    }

    pub fn release(&mut self, name: &str) {
        self.held.remove(name);
    }

    /// Releases would go to another window, so nothing stays held.
    pub fn lose_focus(&mut self) {
        self.held.clear();
        self.freed = self.capture;
    }

    pub fn move_by(&mut self, [x, y]: [f32; 2]) {
        // A freed cursor is on its way elsewhere and must not turn the camera.
        if !self.freed {
            self.moved = [self.moved[0] + x, self.moved[1] + y];
        }
    }

    pub fn move_to(&mut self, at: [f32; 2]) {
        self.cursor = Some(at.map(|v| v.clamp(0.0, 1.0)));
    }

    pub fn scroll(&mut self, notches: f32) {
        self.wheel += notches;
    }

    pub fn captured(&self) -> bool {
        self.capture && !self.freed
    }

    /// Forgets what belongs to a single step.
    pub fn end_step(&mut self) {
        self.just.clear();
        self.moved = [0.0; 2];
        self.wheel = 0.0;
    }

    /// Applies an `input` request; what it leaves out stays as it was.
    pub fn request(&mut self, request: &Value) -> Result<(), String> {
        let r = Request::deserialize(request).map_err(|_| {
            "`held` must be a list of names, `moved` and `cursor` two numbers, `wheel` a number"
        })?;
        let numbers = r.moved.into_iter().flatten().chain(r.wheel);
        if numbers.into_iter().any(|v| !v.is_finite()) {
            return Err("`moved` and `wheel` are too large".into());
        }
        if r.cursor
            .is_some_and(|c| c.iter().any(|v| !(0.0..=1.0).contains(v)))
        {
            return Err("`cursor` must be fractions of the screen, 0 to 1".into());
        }
        if let Some(held) = r.held {
            self.held.retain(|name| held.contains(name));
            for name in held {
                if !self.held.contains(&name) {
                    self.press(name);
                }
            }
        }
        if let Some(at) = r.cursor {
            self.move_to(at);
        }
        self.move_by(r.moved.unwrap_or_default());
        self.scroll(r.wheel.unwrap_or_default());
        Ok(())
    }
}

impl World {
    /// Whether a key ("w", "space", "up", "escape") or a mouse button is down:
    /// "mouse1" is left, "mouse2" right, "mouse3" middle. A press shorter than a
    /// step counts for one step.
    pub fn pressed(&self, name: &str) -> bool {
        self.input.held.contains(name) || self.just_pressed(name)
    }

    /// Whether it went down since the previous step.
    pub fn just_pressed(&self, name: &str) -> bool {
        self.input.just.contains(name)
    }

    /// How far the mouse moved in this step, about in pixels: right and down.
    pub fn mouse_moved(&self) -> [f32; 2] {
        self.input.moved
    }

    /// Notches of the wheel in this step, positive away from the player.
    pub fn wheel(&self) -> f32 {
        self.input.wheel
    }

    /// The cursor as fractions of the screen from the top left. The center while
    /// captured or before the mouse is first seen.
    pub fn cursor(&self) -> [f32; 2] {
        let free = self.input.cursor.filter(|_| !self.cursor_captured());
        free.unwrap_or([0.5; 2])
    }

    /// Hides and holds the cursor, for a first person camera. Esc or losing focus
    /// frees it until the next click; pass false to give it back.
    pub fn capture_cursor(&mut self, on: bool) {
        self.input.capture = on;
        self.input.freed &= on;
    }

    /// False also while the player has freed it, a good moment to pause.
    pub fn cursor_captured(&self) -> bool {
        self.input.captured()
    }

    /// Fills the screen or goes back to a window. F11 does the same, so call it
    /// when the player chooses and not in every step.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.input.fullscreen = on;
    }

    pub fn fullscreen(&self) -> bool {
        self.input.fullscreen
    }

    /// The ends of a line from the camera through a point of the screen, for
    /// `ray`: `let (from, to) = w.camera_ray(w.cursor());`.
    pub fn camera_ray(&self, at: [f32; 2]) -> ([f32; 3], [f32; 3]) {
        describe::View::new(self, self.input.frame.unwrap_or(FRAME)).ray(at)
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    /// Writes what the game sees in each step into its own component.
    #[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
    struct Log(Vec<Value>);

    fn game() -> Game {
        Game::new()
            .register::<Log>()
            .setup(|w| {
                w.spawn((Name("log".into()), Log::default()));
            })
            .tick(|w| {
                let seen = json!({
                    "down": w.pressed("mouse1"),
                    "just": w.just_pressed("mouse1"),
                    "moved": w.mouse_moved(),
                    "wheel": w.wheel(),
                    "cursor": w.cursor(),
                });
                let (id, mut log) = w.each::<Log>().remove(0);
                log.0.push(seen);
                w.set(id, log);
            })
    }

    fn play(g: &mut Game, script: &[Value]) -> Value {
        for request in script {
            let reply = g.handle(request);
            assert!(reply["error"].is_null(), "{request}: {reply}");
        }
        g.handle(&json!({"op":"query","name":"log"}))["objects"][0]["Log"].take()
    }

    fn step(n: u64) -> Value {
        json!({"op":"step","n":n})
    }

    #[test]
    fn mouse_input_lasts_one_step_and_repeats_exactly() {
        let script = [
            json!({"op":"input","held":["mouse1"],"moved":[3.0,-2.0],"cursor":[0.25,0.75],"wheel":1.0}),
            json!({"op":"input","moved":[1.0,0.0],"wheel":1.0}),
            step(2),
        ];
        let log = play(&mut game(), &script);
        let at = json!([0.25, 0.75]);
        assert_eq!(
            log,
            json!([
                {"down":true,"just":true,"moved":[4.0,-2.0],"wheel":2.0,"cursor":at},
                {"down":true,"just":false,"moved":[0.0,0.0],"wheel":0.0,"cursor":at},
            ])
        );
        assert_eq!(log, play(&mut game(), &script));
    }

    #[test]
    fn a_click_shorter_than_a_step_is_seen_once() {
        let log = play(
            &mut game(),
            &[
                json!({"op":"input","held":["mouse1"]}),
                json!({"op":"input","held":[]}),
                step(2),
            ],
        );
        assert_eq!(
            (&log[0]["down"], &log[0]["just"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(
            (&log[1]["down"], &log[1]["just"]),
            (&json!(false), &json!(false))
        );
    }

    #[test]
    fn escape_and_focus_free_the_cursor_until_a_click() {
        let window = |g: &mut Game| g.handle(&json!({"op":"query"}))["window"].take();
        let held = |g: &mut Game, name: &str| {
            g.handle(&json!({"op":"input","held":[name]}));
        };
        // Asking again in every step must not undo Esc.
        let mut g = game().tick(|w| w.capture_cursor(!w.pressed("m")));
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], true);
        g.handle(&json!({"op":"input","cursor":[0.0,0.0]}));
        assert_eq!(g.world.cursor(), [0.5; 2]);

        held(&mut g, "escape");
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], false);
        assert_eq!(g.world.cursor(), [0.0; 2]);
        g.handle(&json!({"op":"input","moved":[9.0,9.0]}));
        assert_eq!(g.world.mouse_moved(), [0.0; 2]);
        held(&mut g, "mouse1");
        assert_eq!(window(&mut g)["captured"], true);

        g.world.input.lose_focus();
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], false);
        assert!(!g.world.pressed("mouse1"));
        held(&mut g, "mouse1");
        assert_eq!(window(&mut g)["captured"], true);

        held(&mut g, "m");
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], false);
    }

    #[test]
    fn f11_toggles_fullscreen_once_per_press() {
        let mut g = game();
        for (held, expected) in [("f11", true), ("f11", true), ("w", true), ("f11", false)] {
            g.handle(&json!({"op":"input","held":[held]}));
            let reply = g.handle(&json!({"op":"query"}));
            assert_eq!(reply["window"]["fullscreen"], expected);
        }
    }

    #[test]
    fn a_click_finds_the_object_that_describe_places_there() {
        let mut g = Game::new()
            .setup(|w| {
                for (name, x) in [("left", 3.0), ("right", -3.0)] {
                    let shape = Shape::Box([1.0; 3]);
                    w.spawn((Name(name.into()), Pos([x, 1.0, 2.0]), shape, Solid));
                }
            })
            .tick(|w| {
                let (from, to) = w.camera_ray(w.cursor());
                if w.just_pressed("mouse1")
                    && let Some(hit) = w.ray(from, to, None)
                {
                    w.despawn(hit.id);
                }
            });
        // Colliders exist after the first step.
        g.handle(&step(1));
        let seen = g.handle(&json!({"op":"describe"}));
        let right = &seen["objects"][1];
        assert_eq!(right["name"], "right");
        let rect: [f32; 4] = serde_json::from_value(right["rect"].clone()).unwrap();
        let at = [
            (rect[0] + rect[2] / 2.0) / FRAME.0 as f32,
            (rect[1] + rect[3] / 2.0) / FRAME.1 as f32,
        ];
        let names = |g: &mut Game| {
            let reply = g.handle(&json!({"op":"query"}));
            let objects = reply["objects"].as_array().unwrap().clone();
            objects
                .into_iter()
                .map(|mut o| o["Name"].take())
                .collect::<Vec<_>>()
        };
        g.handle(&json!({"op":"input","held":["mouse1"],"cursor":[0.5,0.01]}));
        g.handle(&step(1));
        assert_eq!(names(&mut g), ["left", "right"]);
        g.handle(&json!({"op":"input","held":[]}));
        g.handle(&json!({"op":"input","held":["mouse1"],"cursor":at}));
        g.handle(&step(1));
        assert_eq!(names(&mut g), ["left"]);
    }

    #[test]
    fn bad_mouse_input_changes_nothing() {
        let mut g = game();
        for bad in [
            json!({"op":"input","held":["mouse1"],"moved":[1.0]}),
            json!({"op":"input","held":["mouse1"],"moved":[1e300, 0.0]}),
            json!({"op":"input","held":["mouse1"],"cursor":[1.5, 0.0]}),
            json!({"op":"input","held":["mouse1"],"wheel":"up"}),
        ] {
            assert!(g.handle(&bad)["error"].is_string(), "{bad}");
        }
        assert!(!g.world.pressed("mouse1"));
    }
}
