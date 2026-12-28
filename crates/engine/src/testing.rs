//! Tests of a game, written in Rust inside the game: `play` runs a script twice,
//! with no window and no other process, and `Play` is what the script sees and
//! does. Nothing here reaches the player's files.

#[cfg(feature = "physics")]
use crate::Collider;
use crate::{Component, FRAME, Game, Id, Name, Pos, World};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hasher};

/// Steps that `click` waits for its button.
const CLICK_WAIT: u64 = 30;
const MAX_EVENTS: usize = 256;

/// A game being played by a test. See `play`.
pub struct Play {
    game: Game,
    events: Vec<Value>,
    /// The last voice counted, the loads that replaced what plays, and how many
    /// times each sound started.
    voices: (u64, u64, BTreeMap<usize, usize>),
    /// Of each step compared, its number and state, to compare the two runs.
    trace: Vec<(u64, u64)>,
    /// Steps played, and how many of them from one compared to the next.
    stepped: u64,
    every: u64,
    /// The step whose whole state is wanted, and that state.
    watch: Option<usize>,
    seen: Value,
}

/// Plays `script` on a new game, twice: a different state after any step fails
/// the test, as the game could not be replayed.
///
/// ```ignore
/// #[test]
/// fn wins() {
///     cryless::play(game, |p| {
///         p.click("Jogar");
///         p.until("the player wins", 600, |p| p.shows("Vitória"));
///     });
/// }
/// ```
#[track_caller]
pub fn play(game: impl Fn() -> Game, script: impl Fn(&mut Play)) {
    let run = |watch| {
        let mut play = Play {
            game: game(),
            events: vec![],
            voices: Default::default(),
            trace: vec![],
            stepped: 0,
            every: 1,
            watch,
            seen: Value::Null,
        };
        script(&mut play);
        play
    };
    let (first, second) = (run(None), run(None));
    if first.trace == second.trace {
        return;
    }
    let steps = first.trace.iter().zip(&second.trace);
    let at = steps.take_while(|(a, b)| a == b).count();
    let (first, second) = (run(Some(at)), run(Some(at)));
    let what = difference(&first.seen, &second.seen, "").unwrap_or_else(|| {
        "something differs; take the clock and `HashMap` order out of the game".into()
    });
    let step = first.trace.get(at).or(first.trace.last());
    panic!(
        "not repeatable: in step {}, {what}",
        step.map_or(0, |s| s.0)
    );
}

/// The first place where two states differ.
fn difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().find_map(|(i, (x, y))| {
                let label = x["Name"].as_str().map_or(i.to_string(), str::to_owned);
                difference(x, y, &format!("{at}.{label}"))
            })
        }
        (Value::Object(x), Value::Object(y)) if x.keys().eq(y.keys()) => x
            .iter()
            .find_map(|(key, x)| difference(x, &y[key], &format!("{at}.{key}"))),
        _ => (a != b).then(|| format!("{} was {a}, then {b}", at.trim_start_matches('.'))),
    }
}

impl Play {
    /// The world, to read and to change. `go`, to change the state, is applied
    /// at the end of the next step.
    pub fn world(&mut self) -> &mut World {
        &mut self.game.world
    }

    /// What `query` of the tool answers: also `paused`, `quit` and `window`.
    pub fn query(&mut self) -> Value {
        self.game.handle(&json!({"op": "query"}))
    }

    /// The first object with this `Name`.
    #[track_caller]
    pub fn id(&mut self, name: &str) -> Id {
        let found = self.game.world.each::<Name>();
        let found = found.iter().find(|(_, n)| n.0 == name);
        found
            .unwrap_or_else(|| panic!("there is no object named `{name}`"))
            .0
    }

    /// A component of the first object with this `Name`.
    #[track_caller]
    pub fn get<T: Component + Clone>(&mut self, name: &str) -> T {
        let id = self.id(name);
        let kind = std::any::type_name::<T>();
        let found = self.game.world.get::<T>(id);
        found.unwrap_or_else(|| panic!("`{name}` has no `{kind}`"))
    }

    pub fn step(&mut self, n: u64) {
        for _ in 0..n {
            self.one();
        }
    }

    fn one(&mut self) {
        self.game.step();
        let w = &mut self.game.world;
        self.events.extend(w.events.take().0);
        let extra = self.events.len().saturating_sub(MAX_EVENTS);
        self.events.drain(..extra);
        #[cfg(feature = "sound")]
        {
            let (last, loads, count) = &mut self.voices;
            let audio = &w.parts.audio;
            // A load brings back the loops that played, with their old numbers.
            if audio.loads() == *loads {
                for (voice, asset) in audio.voices() {
                    if voice > *last {
                        *count.entry(asset).or_default() += 1;
                    }
                }
            }
            (*last, *loads) = (audio.last(), audio.loads());
        }
        self.stepped += 1;
        if !self.stepped.is_multiple_of(self.every) {
            return;
        }
        let mut state = self.query();
        state["ui"] = json!(self.ui());
        #[cfg(feature = "sound")]
        {
            state["sounds"] = json!(self.game.world.sounds().0);
        }
        let mut hash = DefaultHasher::new();
        // The text of the whole world, taken in as it is written and not kept.
        serde_json::to_writer(Taken(&mut hash), &state).expect("JSON has only text keys");
        if self.watch == Some(self.trace.len()) {
            self.seen = state;
        }
        self.trace.push((self.stepped, hash.finish()));
    }

    /// Compares the two runs of `play` only each `steps` steps, from here on:
    /// faster for a big world, and it misses a difference that goes away between
    /// two of them. The failure then names the step where it was seen.
    pub fn compare_every(&mut self, steps: u64) {
        self.every = steps.max(1);
    }

    /// Steps until `done` says so, asked before each step; it may press keys and
    /// move the mouse. Fails after `limit` steps, telling `what` was missing.
    #[track_caller]
    pub fn until(&mut self, what: &str, limit: u64, mut done: impl FnMut(&mut Play) -> bool) {
        for _ in 0..limit {
            if done(self) {
                return;
            }
            self.one();
        }
        if done(self) {
            return;
        }
        let tick = self.game.world.tick;
        let events = &self.events[self.events.len().saturating_sub(5)..];
        let labels = self.labels();
        panic!(
            "still waiting for \"{what}\" after {limit} steps (tick {tick}); menus: {labels:?}; last events: {}",
            json!(events)
        );
    }

    /// Holds exactly these keys and mouse buttons from now on; `&[]` releases all.
    #[track_caller]
    pub fn hold(&mut self, keys: &[&str]) {
        self.input(json!({"held": keys}));
    }

    /// Presses and lets go of one key, over what is held. Takes 2 steps.
    pub fn press(&mut self, key: &str) {
        self.game.world.input.release(key);
        self.game.world.input.press(key.into());
        self.one();
        self.game.world.input.release(key);
        self.one();
    }

    /// Puts the cursor at fractions of the screen from the top left.
    #[track_caller]
    pub fn cursor(&mut self, at: [f32; 2]) {
        self.input(json!({"cursor": at}));
    }

    /// Moves the mouse, in pixels, for the next step.
    pub fn moved(&mut self, by: [f32; 2]) {
        self.game.world.input.move_by(by);
    }

    /// Tilts the left stick of the controller, right and up, until told again.
    #[track_caller]
    pub fn left_stick(&mut self, at: [f32; 2]) {
        self.input(json!({"left_stick": at}));
    }

    #[track_caller]
    pub fn right_stick(&mut self, at: [f32; 2]) {
        self.input(json!({"right_stick": at}));
    }

    /// Turns the wheel, for the next step.
    pub fn wheel(&mut self, notches: f32) {
        self.game.world.input.scroll(notches);
    }

    /// Types into the menu field that has the keyboard.
    #[track_caller]
    pub fn text(&mut self, text: &str) {
        self.input(json!({"text": text}));
    }

    #[track_caller]
    fn input(&mut self, request: Value) {
        if let Err(error) = self.game.world.input.request(&request) {
            panic!("{error}");
        }
    }

    fn ui(&self) -> Vec<Value> {
        items(&self.game.world)
    }

    fn labels(&self) -> Vec<String> {
        labels(&self.ui())
    }

    /// Whether a menu item or a text of a menu says exactly this.
    pub fn shows(&self, label: &str) -> bool {
        self.labels().iter().any(|found| found == label)
    }

    /// Clicks the only menu item with this label, waiting for it to appear and
    /// to stay in place. Takes 4 steps more, so that a window it opens is there.
    #[track_caller]
    pub fn click(&mut self, label: &str) {
        if let Err(error) = click(self, |p| &mut p.game, Play::one, label) {
            panic!("{error}");
        }
    }

    /// What happened since the last call, as `step` of the tool tells it.
    pub fn events(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.events)
    }

    /// How many times the sound with this name started. See `World::name_sound`.
    #[cfg(feature = "sound")]
    #[track_caller]
    pub fn played(&self, name: &str) -> usize {
        let asset = self.game.world.parts.audio.named(name);
        self.voices.2.get(&asset).copied().unwrap_or_default()
    }

    /// The volume of the sound with this name where the camera is, if it plays now.
    #[cfg(feature = "sound")]
    #[track_caller]
    pub fn playing(&self, name: &str) -> Option<f64> {
        let asset = self.game.world.parts.audio.named(name);
        let (sounds, _) = self.game.world.sounds();
        let mut now = sounds.iter().filter(|s| s["sound"] == asset);
        now.find_map(|s| s["volume"].as_f64())
    }

    /// The whole game as the bytes of a save, to `load` later or keep in a file.
    #[track_caller]
    pub fn save(&mut self) -> Vec<u8> {
        self.game.snapshot().unwrap_or_else(|e| panic!("save: {e}"))
    }

    /// Starts from the bytes of a save, from `save`, `saved` or a player's file.
    #[track_caller]
    pub fn load(&mut self, save: &[u8]) {
        if let Err(error) = self.game.restore(save) {
            panic!("load: {error}");
        }
        #[cfg(feature = "sound")]
        {
            let audio = &self.game.world.parts.audio;
            (self.voices.0, self.voices.1) = (audio.last(), audio.loads());
        }
    }

    /// The bytes that the game itself saved under this name, if it did.
    #[track_caller]
    pub fn saved(&self, name: &str) -> Option<Vec<u8>> {
        self.game
            .saved(name)
            .unwrap_or_else(|e| panic!("saved: {e}"))
    }
}

/// The menu items on screen; none without the `ui` part.
fn items(_world: &World) -> Vec<Value> {
    #[cfg(feature = "ui")]
    return _world.parts.ui.describe(FRAME.1);
    #[cfg(not(feature = "ui"))]
    Vec::new()
}

/// The labels of the menu items and the texts.
fn labels(ui: &[Value]) -> Vec<String> {
    let words = ui.iter().filter_map(|i| {
        let text = i["value"].as_str().filter(|_| i["role"] == "Label");
        i["label"].as_str().or(text)
    });
    words.map(str::to_owned).collect()
}

/// Waits for the only enabled item with this label to stay in place, then
/// presses and lets go of the left button on it. `step` advances one step.
pub(crate) fn click<T>(
    target: &mut T,
    game: fn(&mut T) -> &mut Game,
    step: fn(&mut T),
    label: &str,
) -> Result<(), String> {
    let ui = items;
    let mut last = None;
    let mut why = String::new();
    for _ in 0..CLICK_WAIT {
        let items = ui(&game(target).world);
        // The menus come first; without one, an object of the scene by its name.
        let at = match middle(&items, label) {
            Err(error) => object(&game(target).world, label).unwrap_or(Err(error)),
            found => found,
        };
        match at {
            Ok(at) if last == Some(at) => {
                let input = &mut game(target).world.input;
                input.move_to(at);
                input.release("mouse1");
                input.press("mouse1".into());
                step(target);
                game(target).world.input.release("mouse1");
                // A window opened by the click only measures itself in its first
                // step, and may open a step after the click.
                for _ in 0..3 {
                    step(target);
                }
                return Ok(());
            }
            Ok(at) => last = Some(at),
            Err(error) => (last, why) = (None, error),
        }
        step(target);
    }
    let labels = labels(&ui(&game(target).world));
    Err(format!("click `{label}`: {why}; the labels are {labels:?}"))
}

/// Where the only object with this name is on the screen; none without one.
// shortcut: aims at its `Pos`; aim at a visible part when a game needs it.
fn object(world: &World, name: &str) -> Option<Result<[f32; 2], String>> {
    let mut named = world.each::<Name>().into_iter();
    let (id, _) = named.find(|(_, n)| n.0 == name)?;
    if named.any(|(_, n)| n.0 == name) {
        return Some(Err("several objects have this name".into()));
    }
    let Pos(pos) = world.get(id)?;
    let Some(at) = world.screen_point(pos) else {
        return Some(Err("the object is off the screen".into()));
    };
    #[cfg(feature = "physics")]
    {
        let (from, to) = world.camera_ray(at);
        if let Some(hit) = world.ray(from, to, None).filter(|hit| hit.id != id)
            && world.get::<Collider>(id).is_some()
        {
            return Some(Err(format!("object {} is in front of it", hit.id.0)));
        }
    }
    Some(Ok(at))
}

/// The middle of a menu item, as fractions of the screen.
fn middle(ui: &[Value], label: &str) -> Result<[f32; 2], String> {
    let mut items: Vec<&Value> = ui.iter().filter(|i| i["label"] == label).collect();
    if items.is_empty() {
        let texts = ui.iter().filter(|i| i["role"] == "Label");
        items = texts.filter(|i| i["value"] == label).collect();
    }
    // Its title may repeat the text of a button.
    items.retain(|i| i["role"] != "Window");
    let [item] = items[..] else {
        return Err(format!("{} items have this label", items.len()));
    };
    if item["disabled"] == true {
        return Err("it is disabled".into());
    }
    let at = [0, 1].map(|axis| {
        let number = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let rect = &item["rect"];
        let size = [FRAME.0, FRAME.1][axis];
        ((number(&rect[axis]) + number(&rect[axis + 2]) / 2.0) / f64::from(size)) as f32
    });
    if !at.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Err("it is outside the screen".into());
    }
    Ok(at)
}

struct Taken<'a>(&'a mut DefaultHasher);

impl std::io::Write for Taken<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn ball() -> Game {
        Game::new()
            .register::<crate::Pos>()
            .setup(|w| {
                w.spawn((Name("ball".into()), crate::Pos::default()));
            })
            .tick(|w| {
                for (id, p) in w.each::<crate::Pos>() {
                    w.set(id, crate::Pos([p.0[0] + 1.0, 0.0, 0.0]));
                }
            })
    }

    #[test]
    #[should_panic(expected = "still waiting for \"ball at 9\" after 3 steps (tick 3)")]
    fn a_wait_that_ends_says_what_was_missing() {
        play(ball, |p| {
            p.until("ball at 9", 3, |p| p.get::<crate::Pos>("ball").0[0] >= 9.0);
        });
    }

    #[test]
    #[should_panic(expected = "not repeatable: in step 1, objects.ball.Pos.0 was")]
    fn two_runs_that_differ_are_told() {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        let game = || {
            let from = RUNS.fetch_add(1, Ordering::Relaxed) as f32;
            ball().setup(move |w| {
                for (id, _) in w.each::<crate::Pos>() {
                    w.set(id, crate::Pos([from, 0.0, 0.0]));
                }
            })
        };
        play(game, |p| p.step(2));
    }

    #[test]
    #[cfg(feature = "ui")]
    fn a_click_needs_exactly_one_enabled_item_on_the_screen() {
        let item =
            |label: &str, y: i32| json!({"role": "Button", "label": label, "rect": [0, y, 96, 54]});
        let ui = vec![
            item("a", 0),
            item("b", 0),
            item("b", 60),
            item("far", 900),
            json!({"role": "Window", "label": "a", "rect": [0, 0, 960, 540]}),
        ];
        assert_eq!(middle(&ui, "a"), Ok([0.05, 0.05]));
        for (label, why) in [("b", "2 items"), ("c", "0 items"), ("far", "outside")] {
            assert!(middle(&ui, label).unwrap_err().contains(why), "{label}");
        }
    }

    #[test]
    #[cfg(all(feature = "ui", feature = "sound"))]
    fn a_click_a_key_a_sound_and_a_save_of_a_game() {
        #[derive(Clone, serde::Serialize, serde::Deserialize)]
        struct Count(u32, crate::Sound);
        let game = || {
            Game::new()
                .saves("test")
                .register::<Count>()
                .setup(|w| {
                    let gate = w.load_sound(include_bytes!("../../demo/assets/gate.wav"));
                    w.name_sound(&gate, "gate");
                    w.set_global(Count(0, gate));
                })
                .tick(|w| {
                    let Some(Count(mut n, gate)) = w.global() else {
                        return;
                    };
                    crate::egui::Window::new("Menu").show(&w.ui(), |ui| {
                        if ui.button("Add").clicked() {
                            n += 1;
                            w.play(gate);
                        }
                        if ui.button("Keep").clicked() {
                            w.save("slot");
                        }
                    });
                    if w.just_pressed("x") {
                        n += 10;
                    }
                    w.set_global(Count(n, gate));
                })
        };
        play(game, |p| {
            let count = |p: &mut Play| p.world().global::<Count>().map_or(0, |c| c.0);
            p.click("Add");
            assert_eq!((count(p), p.played("gate")), (1, 1));
            assert_eq!(p.saved("slot"), None);
            p.click("Keep");
            p.step(1);
            let kept = p.saved("slot").expect("the game saved");
            let here = p.save();
            p.press("x");
            assert_eq!(count(p), 11);
            for save in [&kept, &here] {
                p.load(save);
                assert_eq!(count(p), 1);
            }
            // The same click, as the tool asks for it.
            let click = |label| json!({"op": "click", "label": label});
            let reply = p.game.handle(&click("Add"));
            assert!(reply["tick"].is_u64(), "{reply}");
            assert_eq!(count(p), 2);
            let reply = p.game.handle(&click("No"));
            assert!(reply["error"].as_str().unwrap().contains("0 items"));
            p.load(&here);
            // A load is not a new play of the sound.
            p.step(2);
            assert_eq!(p.played("gate"), 1);
        });
    }

    #[test]
    fn an_object_is_clicked_by_its_name() {
        let mut g = Game::new().setup(|w| {
            w.camera.eye = [0.0, 0.0, 5.0];
            w.camera.fov_degrees = 60.0;
            w.spawn((Name("tile".into()), Pos([1.0, 0.0, 0.0])));
        });
        g.handle(&serde_json::json!({"op": "step", "n": 1}));
        let aimed = g.world.screen_point([1.0, 0.0, 0.0]).unwrap();
        click(&mut g, |g| g, Game::step, "tile").unwrap();
        assert_eq!(g.world.cursor(), aimed);
        let error = click(&mut g, |g| g, Game::step, "door").unwrap_err();
        assert!(error.contains("click `door`"), "{error}");
    }

    /// The window opens in the tick after the click, and measures itself in one more.
    #[cfg(feature = "ui")]
    #[test]
    fn a_window_that_a_click_opens_is_there_after_it() {
        #[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
        struct Open(bool);
        let game = || {
            Game::new()
                .setup(|w| w.set_global(Open::default()))
                .tick(|w| {
                    let ui = w.ui();
                    if w.global::<Open>().is_some_and(|open| open.0) {
                        egui::Window::new("Nova").show(&ui, |ui| ui.label("dentro"));
                    }
                    egui::Area::new(egui::Id::unique("menu")).show(&ui, |ui| {
                        if ui.button("abrir").clicked() {
                            w.set_global(Open(true));
                        }
                    });
                })
        };
        play(game, |p| {
            p.click("abrir");
            assert!(p.shows("dentro"));
        });
    }
}
