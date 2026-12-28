## Components, globals and changes

```rust
use cryless::{Game, Pos, Solid, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Door;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Score {
    opened: u32,
}

fn open(w: &mut World) {
    // All that have both components (2 to 4), in creation order.
    for (id, _) in w.find::<(Door, Solid)>() {
        if w.just_pressed("e") {
            w.remove::<Solid>(id); // stops blocking in this very step
        }
    }
}

fn count(w: &mut World) {
    // Who lost `Solid` in the previous step.
    for id in w.removed::<Solid>() {
        if w.has::<Door>(id) {
            let mut score: Score = w.global().unwrap_or_default();
            score.opened += 1;
            w.set_global(score); // one value per type, for the whole game
        }
    }
}

fn game() -> Game {
    Game::new()
        .register::<Door>()
        .register::<Score>() // globals too: shows in `query` and is saved
        .watch::<Solid>() // without this, `removed::<Solid>` stops the game
        .setup(|w| {
            w.spawn((Door, Pos([0.0; 3]), Solid));
        })
        .tick(open)
        .tick(count)
}
```

- `query` answers `{"tick":1,"objects":[{"id":1,"Name":"a","Pos":[0,0,0]}],"globals":{}}`, with the globals by type name; a test reads them with `w.global()`.
- `set` also creates the component the object did not have.
- `added`, `changed` and `removed` need `Game::watch`, and last one step: each system sees each change once, in the step after it. `despawned` needs nothing.
- `changed` counts every `set`, even with the same value, and includes the new ones. The engine only counts what really changed; the `Follow` of something walking changes every step.

## Time and phases

```rust
use cryless::{Game, Timer, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Screen {
    Menu,
    Play,
    Paused,
}

#[derive(Clone, Serialize, Deserialize)]
struct Spawner(Timer);

fn menu(w: &mut World) {
    if w.just_pressed("enter") {
        w.go(Screen::Play); // takes effect from the next step
    }
}

fn level(w: &mut World) {
    w.set_global(Spawner(Timer::every(2.0)));
}

fn play(w: &mut World) {
    if let Some(mut spawner) = w.global::<Spawner>() {
        if spawner.0.tick(w.delta()) {
            w.tell("time is up"); // shows in `events` of `step`
        }
        w.set_global(spawner);
    }
    if w.just_pressed("e") {
        w.set_time_scale(0.25); // slow motion; 1.0 goes back to normal
    }
    if w.just_pressed("escape") {
        w.pause(true);
        w.go(Screen::Paused);
    }
}

fn paused(w: &mut World) {
    if w.just_pressed("escape") {
        w.pause(false);
        w.go(Screen::Play);
    }
}

fn game() -> Game {
    Game::new()
        .register::<Spawner>()
        .state(Screen::Menu)
        .tick_in(Screen::Menu, menu)
        // Coming back from pause enters `Play` again: build the level when leaving
        // the menu, or check whether it is already built.
        .on_enter(Screen::Play, |w| {
            if w.global::<Spawner>().is_none() {
                level(w);
            }
        })
        .tick_in(Screen::Play, play)
        .tick_in(Screen::Paused, paused)
}
```

- The state is an `enum` of yours. `global` reads, `is` compares, `go` switches when the step ends: the same key does not count twice. It is saved and shows in `query`, in `globals.Screen`.
- `tick_in(state, f)` runs only in that state, and `on_enter(state, f)` in its first step. For another stage, use `system_if(stage, move |w| w.is(&state), f)`.
- `delta` is the game seconds of the step: 1/60, less in slow motion and zero in pause. Use it in everything that moves by itself.
- `set_time_scale` slows physics, paths and animation, from 0.01 to 1. Sounds, menus and the step count do not change.
- A value that changes along time (a door, a fade, a camera move, a flicker, a cutscene): `curve(&[(0.0, [0.0]), (2.0, [90.0])], seconds, Ease::InOut)` gives it at `seconds`, which you count, as with `Timer`. The value is any count of numbers. A sequence of events is game code that looks at the same count.
- `Timer::once` ends once (`finished`), `Timer::every` repeats. Keep it in a component or global.

## Frame rate

`w.frame_stats()` tells about the last frame of the window: `seconds` (real time, with the wait for the screen), `draws`, `objects`, `culled`. It only serves to choose visual quality:

```rust
use cryless::World;

/// Half the sparks when the frame takes more than 1/50 of a second.
fn sparks(w: &World) -> usize {
    if w.frame_stats().seconds > 0.02 { 20 } else { 40 }
}
```

Never use it in a rule, saved state or randomness: real time changes from one run to another. In tests and without a window everything is zero; to measure there, use `draw_time`.

## Large world: regions

So that what is in memory does not grow with the map, declare pieces of the world. The engine builds a piece when `camera.target` gets within `radius` meters of its center and erases it when it goes beyond 1.25 times that, releasing the models only it asked for.

```rust
use cryless::{Game, Pos, World};

fn game() -> Game {
    Game::new().region("village", [200.0, 0.0, 0.0], 80.0, village)
}

fn village(w: &mut World) {
    let house = w.model_file("house.glb");
    w.spawn((Pos([200.0, 0.0, 0.0]), house));
}
```

- Erased or saved, the piece comes back as `village` builds it: keep in a global what the player changed and read it there.
- `w.remove::<Region>(id)` takes an object out of the piece, so it stays. If it uses a model, ask for the file in `setup`.
- A model whose `Model` is only in a global or a variable does not count as in use: ask for it again with `model_file` when using it.
