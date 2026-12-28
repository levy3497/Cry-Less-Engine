# `cle`: guide for the AI that programs the game

The game is a Rust program that uses the engine as a library. `cle` builds it, runs it and checks it through text. Without arguments it is an MCP server.

## The loop

1. `new` creates the game and `start` opens it from the beginning, without a window.
2. Change `src/main.rs` and call `reload`: it rebuilds and returns to the same point, with the same input.
3. Values are found live, without compiling: see "Tuning live". Look with `describe` or `query`. Use `shot` only when the question is about looks.
4. Write what must happen in `src/tests.rs` and run `test`.
5. `pack` produces what goes to the player.

## Tools

| Tool | What it does |
| --- | --- |
| `new` | creates a minimal game in a new or empty folder |
| `start` | builds and runs the game from the first step; `build_s` tells how many seconds the build took |
| `reload` | rebuilds and replays the input up to the same point, and tells in `build_s` how long the build took; if it does not compile, the previous game goes on |
| `input` | sets the held keys and buttons, moves the mouse and types text |
| `click` | clicks a button or menu item by its label, waiting for it to appear |
| `step` | advances fixed steps, 60 per second, and tells in `events` what happened: hits (`hit`, with the impulse), who entered (`enter`) and left (`leave`) a `Sensor` and what the game says with `World::tell`. Keeps the 64 newest. With `until` it stops early, when that happens (`door.Door.open=true`, `hero.Pos.1<0`, `hit` or the text of a `tell`), and answers `reached`; with `watch` (`["hero.Pos"]`) it lists every change in `watched` |
| `profile` | runs `n` steps and tells in ms the time of the step, of each stage and of one frame |
| `describe` | tells in text what the camera sees, what changed, the menus, which sounds play and the current values of `camera`, `sky`, `shadows` and `passes` |
| `query` | reads the objects and their registered components |
| `set` | changes one piece while the game runs: `name` or `id`, `field` (`"Pos"`, `"Pos.1"`) and `value`. The code does not change: `reload` repeats it and says so (`live_changes`), `start` forgets it. Tests do not see it. Without `name` or `id` it changes the world: see "Tuning live" |
| `spawn`, `despawn` | creates (from nothing or as a `copy` of another) and deletes objects while the game runs. Like `set`: `reload` repeats it, the code does not change |
| `keep`, `back` | `keep` stores this point under a name (in `states/` of the game); `back` returns to it, or to an earlier `tick`, replaying the same input. To compare two paths: `keep`, try one, `keep`, `back` |
| `files` | reads again the files of `resources/` that changed, while the game runs, and the engine's shaders |
| `shot` | returns the current image. `lines` draws colliders, paths and the lines of `World::line`; `name` or `id` shows only that object, up close; `eye` and `target` move the camera for this image only |
| `compare` | one image of each variation (up to 8) in a single request; each is a list of `set` that holds only in its own image |
| `test` | runs the game's tests (`cargo test`) and tells what failed |
| `pack` | builds for release and writes `dist/NAME/` and `dist/NAME.zip` |

On the command line: `cle guide [PAGE]`, `cle new FOLDER`, `cle test [FOLDER]` and `cle pack [FOLDER]`, in the current folder by default. `cle profile FOLDER n=120` measures in release. A frame is 960×540; `width=1600 height=900`, in `shot` and `profile`, measures the one the player sees. A screen scaled to 125% has more pixels than its window suggests. `cle describe FOLDER` and `cle shot FOLDER a.png` open the game, do in order `step=60`, `click=Play`, `set=hero.Pos=[1,0,2]`, `set=sky.bloom=1` and `held=w,d` and look, with `visible=true`, `map=true`, `lines=true`, `name=x`, `eye=0,9,-9`, `target=0,0,0`.

## Tuning live

Compiling is the slow part. Gather what needs it and do the rest with the game open:

| Without compiling | Needs `reload` |
| --- | --- |
| creating, copying and deleting objects (`spawn`, `despawn`) | a new rule, system or component |
| the value of a registered component, sky, camera, shadow and effect (`set`, `compare`) | a new feature in `Cargo.toml` |
| files of `resources/` asked for with `model_file` or `sound_file` (`files`) | a file put in with `include_bytes!` |

Whoever works on the engine also tunes its shaders (`crates/engine/src/*.wgsl`) this way: save, call `files` and look. A shader error comes in `failed` and the previous one stays. Changing what the shader receives (`@binding`, a `struct` filled by Rust) needs `reload`.

What is done live does not go into the code. To keep it:

1. Give a `Name` to every object you create: the `id` may change when the code changes.
2. Call `reload`: `live_changes` brings, in order, every `set`, `spawn` and `despawn` made.
3. Write the result into `main.rs`: the last value of each field wins; what was created and then deleted stays out; a `copy` becomes the whole object (read it with `query`).
4. Call `start`, not `reload`, which would replay everything over the new code. Compare `describe` and `query` with what you had before.

### The world

`set` without `name` or `id` changes the world while the game runs, and the next `shot` already shows it:

- `field`: `sky`, `camera`, `shadows`, `passes` or a part of one, with the Rust names: `sky.bloom`, `sky.fog.end`, `sky.sun.1`, `camera.eye`. A whole field (`sky.fog`) asks for all of its parts.
- `describe` shows the current values under these same names: read, change and check without an image.
- The reply brings `was` and `now`; to undo, send `was`.
- A wrong name or value: you get the error and nothing changes. What was turned on without changing anything comes in `warnings` (`effects_off`, `no_effect`), with what is missing.
- `passes` takes the list of screen passes (see the `visual` page): `[{"code": "fn effect(uv: vec2f) -> vec3f { ... }"}]`. If one does not compile, the reply brings the error with its line, and the previous list stays. `[]` removes all; `passes.0.values` changes only the numbers.
- If the game's code writes the same field in a `tick`, the code wins: `step` says once in `overwritten` what was put (`set`) and what stayed (`now`). Change the code then.
- To choose between values, `compare`: `variations` is a list of lists of `set`, `[[{"field":FIELD,"value":A}], [{"field":FIELD,"value":B}]]`, and one variation may change several fields. It takes the `eye`, `target`, `name` and `lines` of `shot`. The game stays as it was, and `reload` repeats none of it. The text of each image tells `changed` (% of pixels that changed) and `mean` (average color, before and after): 0 in `changed` is a change that does not show.
- `keep`, `back` and `reload` repeat the change. `World::save` stores the value of the moment, except `passes`; loading a save brings its own, and `step` says so.

## Logging and helper lines

`w.log(Level::Warn, "no key")` records with its origin (file and line): it goes to stderr and into `events` of `step`. `w.line(from, to, color)` draws a ray for one step, only in a `shot` with `lines`.

## Pause, quitting and options

- `World::pause(true)` stops physics, paths, animation and sounds. The game's functions keep running, so menus work; the ones that move things or read the game's input go in with `tick_unpaused` or in a state (`tick_in`), and clocks add `w.delta()`.
- Esc is an ordinary key, which also frees a captured cursor. What closes the game is `World::quit()` (takes effect at the end of the step) or the window's button: always give the player a way out.
- `set_master_volume` and `set_fullscreen` serve the options screen; `master_volume` and `fullscreen` read.
- A saved game keeps none of this. When loading from the pause menu, also call `pause(false)`.

## Tests

In Rust, in the game's project: `#[cfg(test)] mod tests;` in `src/main.rs`, a `fn game() -> Game` that `main` also uses, and `src/tests.rs`:

```rust,ignore
use cryless::{Play, Pos, play};

/// A common start is a function.
fn level_two(p: &mut Play) {
    p.click("Play"); // menu item by its label
    p.world().set_global(Level(2)); // change whatever you want
    p.step(1);
}

#[test]
fn the_door_opens() {
    play(crate::game, |p| {
        level_two(p);
        p.hold(&["w"]); // held keys and buttons; `&[]` releases
        p.until("the door to open", 600, |p| p.get::<Door>("door").open);
        p.press("e");
        assert_eq!(p.played("latch"), 1);
        let save = p.save();
        p.hold(&[]);
        p.step(60);
        p.load(&save);
        assert!(p.get::<Pos>("player").0[2] > 3.0);
    });
}
```

- `play` runs the script twice, without a window and without touching the player's files. If the state differs after any step, it fails: take the clock and `HashMap` order out of the game, and draw numbers with `World::random`. The comparison reads the whole world each step; when that makes a big game's test slow, `p.compare_every(30)` does it each 30 steps.
- `world()` reads and changes the world (`go` takes effect in the next step); `id(name)` and `get::<T>(name)` find by `Name`; `query()` brings `paused`, `quit` and `window`.
- `step(n)`, `hold`, `press` (2 steps), `cursor`, `moved`, `wheel`, `text`, `click(label)`, `shows(menu text)` and `events()`. `cursor` goes from 0 to 1 (also in `input` and `World`), not pixels. `shows` sees only widgets, not the `Painter`.
- `until(what, limit, |p| ...)` advances until it is true and fails telling what was missing. The function may press keys: "walk to" and "aim at" belong to the game.
- Sound: `w.name_sound(&sound, "latch")` gives the name (the one from `sound_file` is already the file's); `played` counts the times, `playing` gives the volume.
- `save()` and `load(&bytes)` need `Game::saves`; `saved("slot-1")` are the bytes the game wrote. `include_bytes!` of a save starts from there.

## Package

- The package carries the executable, `THIRD-PARTY.txt` and the project's `LICENSE*` files. The `resources/` folder goes along, if there is one; the rest must be inside the executable, with `include_bytes!`.
- `pack` refuses an executable that contains a path of this computer.
- `Cargo.toml` points to the engine folder on this computer. Change the path if you move the engine.
