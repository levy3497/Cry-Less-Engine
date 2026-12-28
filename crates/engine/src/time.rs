//! Game time and phases: slow motion, timers and states such as menu, play and
//! pause. All of it counts fixed steps, so a replay is exact.

use crate::{Component, Game, Id, Stage, World};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::any::TypeId;

/// What a value of a state has to be: an `enum` of yours that derives these.
pub trait State: Component + Clone + PartialEq + Serialize + DeserializeOwned {}
impl<S: Component + Clone + PartialEq + Serialize + DeserializeOwned> State for S {}

/// How the last frame of the window went, for choices of picture only, such as
/// fewer particles on a slow computer. It is real time, which no replay repeats:
/// never use it in a rule. All zero in tests and without a window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    /// Real seconds from the frame before to this one, waiting for the display
    /// included.
    pub seconds: f32,
    /// Draw commands sent to the GPU.
    pub draws: usize,
    /// Objects drawn.
    pub objects: usize,
    /// Objects left out because the camera cannot see them.
    pub culled: usize,
}

/// How a value goes from one key of `curve` to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    #[default]
    Linear,
    /// Starts slowly.
    In,
    /// Arrives slowly.
    Out,
    /// Both.
    InOut,
    /// Holds, then jumps at the next key.
    Step,
}

impl Ease {
    /// The part of the way done at the part `x` of the time, both from 0 to 1.
    pub fn of(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::In => x * x,
            Self::Out => x * (2.0 - x),
            Self::InOut => x * x * (3.0 - 2.0 * x),
            Self::Step => (x >= 1.0) as u8 as f32,
        }
    }
}

/// The value at `seconds` of numbers that change along keys of `(seconds, value)`, in
/// order of time; before the first and after the last, theirs. The value may be any
/// numbers together: a place, a color, a turn, a width. All zero without keys.
pub fn curve<const N: usize>(keys: &[(f32, [f32; N])], seconds: f32, ease: Ease) -> [f32; N] {
    let next = keys.partition_point(|key| key.0 <= seconds);
    let Some(&(start, from)) = keys.get(next.saturating_sub(1)) else {
        return [0.0; N];
    };
    let Some(&(end, to)) = keys.get(next).filter(|_| next > 0) else {
        return from;
    };
    let part = ease.of((seconds - start) / (end - start));
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part)
}

/// No object has it: `changes` keeps under it that a state was just entered.
const NOBODY: Id = Id(0);

impl World {
    /// Seconds of game time in this step: a 60th, less in slow motion and zero
    /// while paused.
    pub fn delta(&self) -> f32 {
        if self.paused {
            0.0
        } else {
            self.time_scale() / 60.0
        }
    }

    /// The last frame of the window. See `FrameStats`: not for rules.
    pub fn frame_stats(&self) -> FrameStats {
        self.stats
    }

    /// Slow motion: 0.25 moves physics, navigation, animation and `delta` at a
    /// quarter of the speed; 1 is normal. Kept within 0.01 to 1; to stop use
    /// `pause`. Sounds, menus and the step count are not slowed.
    pub fn set_time_scale(&mut self, scale: f32) {
        self.slow = (scale < 1.0).then(|| scale.max(0.01));
    }

    pub fn time_scale(&self) -> f32 {
        self.slow.unwrap_or(1.0)
    }

    /// Changes a state declared with `Game::state` when this step ends, so every
    /// system of the step sees the same one and a key is not handled twice. The
    /// current one is `global`.
    #[track_caller]
    pub fn go<S: State>(&mut self, state: S) {
        let kind = TypeId::of::<S>();
        if !self.changes.watched.contains(&kind) {
            let name = std::any::type_name::<S>();
            panic!("`{name}` is not a state; call `Game::state`");
        }
        self.going.push(Box::new(move |w| {
            if !w.is(&state) {
                w.set_global(state);
                w.changes.wrote(kind, NOBODY, true);
            }
        }));
    }

    /// Whether this is the current state.
    pub fn is<S: State>(&self, state: &S) -> bool {
        self.global::<S>().as_ref() == Some(state)
    }

    /// Whether this is the first step of this state.
    pub fn entered<S: State>(&self, state: &S) -> bool {
        self.changes.entered(TypeId::of::<S>(), NOBODY) && self.is(state)
    }
}

impl Game {
    /// Declares a state and the value it starts with. It is saved and shows in
    /// the `globals` of `query`.
    #[track_caller]
    pub fn state<S: State>(self, initial: S) -> Self {
        let mut game = self.register::<S>();
        let kind = TypeId::of::<S>();
        game.world.set_global(initial);
        game.world.changes.watched.insert(kind);
        game.world.changes.wrote(kind, NOBODY, true);
        game
    }

    /// A `tick` that runs only in this state.
    pub fn tick_in<S: State>(self, state: S, f: impl FnMut(&mut World) + 'static) -> Self {
        self.system_if(Stage::Game, move |w| w.is(&state), f)
    }

    /// Runs in the first step of this state, such as to build a level. It takes
    /// its turn among the ticks in the order added.
    pub fn on_enter<S: State>(self, state: S, f: impl FnMut(&mut World) + 'static) -> Self {
        self.system_if(Stage::Game, move |w| w.entered(&state), f)
    }
}

/// Counts game time, such as a cooldown. Keep it in a component or a global of
/// yours and give it `World::delta` in each step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub seconds: f64,
    pub elapsed: f64,
    pub repeat: bool,
}

/// Sixty steps of a 60th of a second do not add up to exactly one.
const SLACK: f64 = 1e-4;

impl Timer {
    /// Ends one time.
    pub fn once(seconds: f64) -> Self {
        Self {
            seconds,
            ..Self::default()
        }
    }

    /// Ends again and again.
    pub fn every(seconds: f64) -> Self {
        Self {
            seconds,
            repeat: true,
            elapsed: 0.0,
        }
    }

    /// True in the step it ends.
    pub fn tick(&mut self, delta: f32) -> bool {
        if delta <= 0.0 || self.finished() {
            return false;
        }
        self.elapsed += f64::from(delta);
        let ended = self.elapsed + SLACK >= self.seconds;
        if ended && self.repeat {
            self.elapsed = (self.elapsed - self.seconds).min(self.seconds);
        }
        ended
    }

    /// Whether a timer of `once` has ended.
    pub fn finished(&self) -> bool {
        !self.repeat && self.elapsed > 0.0 && self.elapsed + SLACK >= self.seconds
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};

    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    enum Screen {
        Menu,
        Play,
        Paused,
    }

    #[derive(Clone, Serialize, Deserialize)]
    struct Clock(Timer);

    /// Enter starts, "p" pauses and goes back. No system asks where it is.
    fn game() -> Game {
        Game::new()
            .saves("test")
            .register::<Clock>()
            .state(Screen::Menu)
            .on_enter(Screen::Play, |w| w.tell("play"))
            .tick_in(Screen::Menu, |w| {
                if w.just_pressed("enter") {
                    w.go(Screen::Play);
                }
            })
            .tick_in(Screen::Play, |w| {
                let mut clock = w.global::<Clock>().unwrap_or(Clock(Timer::every(0.5)));
                if clock.0.tick(w.delta()) {
                    w.tell("half a second");
                }
                w.set_global(clock);
                if w.just_pressed("p") {
                    w.pause(true);
                    w.go(Screen::Paused);
                }
                if w.just_pressed("s") {
                    w.save("a");
                }
                if w.just_pressed("l") {
                    w.load("a");
                }
            })
            .tick_in(Screen::Paused, |w| {
                if w.just_pressed("p") {
                    w.pause(false);
                    w.go(Screen::Play);
                }
            })
    }

    /// Presses a key and tells what happened in the steps.
    fn after(g: &mut Game, key: &str, n: u64) -> Vec<String> {
        g.handle(&json!({"op": "input", "held": [key]}));
        let reply = g.handle(&json!({"op": "step", "n": n}));
        let events = reply["events"].as_array().into_iter().flatten();
        events
            .filter_map(|e| e["tell"].as_str().map(str::to_owned))
            .collect()
    }

    fn screen(g: &mut Game) -> Value {
        g.handle(&json!({"op": "query"}))["globals"]["Screen"].take()
    }

    #[test]
    fn states_run_only_their_ticks_and_enter_once() {
        let mut g = game();
        assert!(after(&mut g, "", 40).is_empty());
        // The same press does not reach the game it starts.
        assert!(after(&mut g, "enter", 1).is_empty());
        assert_eq!(screen(&mut g), "Play");
        assert_eq!(after(&mut g, "", 28), ["play"]);
        // "p" pauses in this step, so the thirtieth step of game time is not run.
        assert!(after(&mut g, "p", 60).is_empty());
        assert_eq!(screen(&mut g), "Paused");
        assert_eq!(after(&mut g, "", 1), [""; 0]);
        after(&mut g, "p", 1);
        assert_eq!(after(&mut g, "", 1), ["play", "half a second"]);
    }

    #[test]
    fn a_save_keeps_the_state_that_was_just_entered_and_the_slow_motion() {
        let mut g = game().setup(|w| w.set_time_scale(0.5));
        after(&mut g, "enter", 1);
        after(&mut g, "s", 1);
        g.world.set_time_scale(1.0);
        for key in ["p", "", "p", "l"] {
            after(&mut g, key, 1);
        }
        assert_eq!(g.world.save_error(), None);
        assert_eq!(g.world.time_scale(), 0.5);
        assert_eq!(screen(&mut g), "Play");
    }

    #[test]
    fn slow_motion_slows_physics_navigation_and_clips() {
        let run = |scale: f32, n: u64| {
            let mut g = Game::new().setup(move |w| {
                w.gravity = [0.0, -9.81, 0.0];
                w.set_time_scale(scale);
                let floor = Shape::Box([40.0, 1.0, 40.0]);
                w.spawn((Pos([0.0, -0.5, 0.0]), floor, Collider::from(floor), Solid));
                let ball = Shape::Sphere(0.4);
                w.spawn((
                    Pos([0.0, 0.4, 0.0]),
                    ball,
                    Collider::from(ball),
                    Walker::new(80.0),
                    Follow::new([0.0, 0.4, 8.0], 2.0),
                ));
                let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
                w.spawn((Pos([9.0, 0.0, 0.0]), model.play("reach")));
            });
            g.handle(&json!({"op": "step", "n": n}));
            let objects = g.handle(&json!({"op": "query"}))["objects"].take();
            let z = objects[1]["Pos"][2].as_f64().unwrap();
            (z, objects[2]["Model"]["time"].as_f64().unwrap())
        };
        // Half the speed: twice the steps go as far, once the walk has begun.
        let [(z, time), (later, _)] = [30, 60].map(|n| run(1.0, n));
        let [(slow_z, slow_time), (slow_later, _)] = [60, 120].map(|n| run(0.5, n));
        let (went, slow_went) = (later - z, slow_later - slow_z);
        assert!(
            went > 0.5 && (went - slow_went).abs() < 0.05,
            "{went} {slow_went}"
        );
        assert!((time - slow_time).abs() < 1e-6, "{time} {slow_time}");
    }

    #[test]
    fn a_timer_ends_once_or_every_time_and_not_without_time() {
        let steps = |mut t: Timer| (1..=180).filter(|_| t.tick(1.0 / 60.0)).count();
        assert_eq!(steps(Timer::once(1.0)), 1);
        assert_eq!(steps(Timer::every(1.0)), 3);
        assert_eq!(steps(Timer::once(0.0)), 1);
        let mut t = Timer::once(1.0);
        assert!(!t.tick(0.0) && !t.finished());
    }
}

#[cfg(test)]
mod stats_tests {
    use crate::{FrameStats, Game};
    use serde_json::json;

    #[test]
    fn without_a_window_the_frame_stats_are_zero() {
        let mut g = Game::new();
        g.handle(&json!({"op": "step", "n": 5}));
        assert_eq!(g.world.frame_stats(), FrameStats::default());
    }
}

#[cfg(test)]
mod curve_tests {
    use super::{Ease, curve};

    #[test]
    fn a_curve_goes_through_its_keys_and_holds_at_the_ends() {
        let keys = [(1.0, [0.0, 10.0]), (3.0, [4.0, 10.0]), (4.0, [0.0, 0.0])];
        let at = |s| curve(&keys, s, Ease::Linear);
        assert_eq!(
            [at(0.0), at(1.0), at(2.0)],
            [[0.0, 10.0], [0.0, 10.0], [2.0, 10.0]]
        );
        assert_eq!(
            [at(3.0), at(3.5), at(9.0)],
            [[4.0, 10.0], [2.0, 5.0], [0.0, 0.0]]
        );
        assert_eq!(curve(&keys, 2.0, Ease::In), [1.0, 10.0]);
        assert_eq!(curve(&keys, 2.9, Ease::Step), [0.0, 10.0]);
        assert_eq!(curve::<1>(&[], 1.0, Ease::Out), [0.0]);
    }
}
