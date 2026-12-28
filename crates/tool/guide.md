# Engine API

The game uses only the `cryless` crate. For details of a type, read the comments in `crates/engine/src`, in the folder the game's `Cargo.toml` points to.

Units: meters, seconds, kilograms and degrees. Y is up. Positions, colors and velocities are `[f32; 3]`; colors go from 0 to 1. One step is 1/60 of a second, always.

## Cycle time

`start` and `reload` answer `build_s`: the seconds the build took. Compiling is the slow part; if it weighs, gather the code changes into a single `reload` and find the values with the game open (`set`, `compare`), without compiling. The time of a step and of a frame comes from `profile`.

## An example is not a template

The examples of this guide only show API names and calls. Theme, color, light, camera, keys, rules and names belong to your game. That is why many examples take those values as parameters: the caller decides.

1. **Decide before writing.** Read what the owner asked and answer in a comment in `main.rs`: what place is this, and at what time? From where is it seen, and why from there? What must the player see first? Every value comes from an answer; what the owner did not say, you choose and tell them.
2. **Try distant options.** Compare live paths that differ from each other, not neighbors of the first one that came to mind.
3. **Distrust what came ready.** The game of `new`, `Sky::day()` and the camera of `Camera::perspective` exist so the screen is not born black. If one of them stayed, it has to be by choice.
4. **Do the swap test.** If the same screen would serve a game of another theme, a decision is missing: go back to step 1.

## From request to API

Before programming something by hand, look here. The engine already does:

| You need | Use | Page |
| --- | --- | --- |
| to see: first or third person, from above, from the side, isometric | `Camera`, `sweep`, `orthographic` | `input`, `recipes` |
| to aim, click in the world, pick a cell | `camera_ray`, `ray`, `screen_point` | `input`, `recipes` |
| to move a character or unit, jump, fly, swim | `Walker`, `Fall` | `physics`, `recipes` |
| something to go somewhere by itself, chase, flee | `Follow`, `path` | `physics` |
| to push, fall, collide, hit hard | `Body`, `contacts`, `impulse`, `ragdoll` | `physics` |
| to know who entered a place | `Sensor` | `physics` |
| joined parts: door, wheel, rope, chain | `Joint` | `physics` |
| large ground, relief | `Terrain` | `physics` |
| a map that does not fit in memory | `Game::region` | `components` |
| phases, turns, time, slow motion | `Game::state`, `Timer`, `set_time_scale` | `components` |
| a value that changes smoothly along time | `curve`, `Ease` | `components` |
| a model, animation, a mesh made in code | `Model`, `add_mesh` | `models` |
| a lamp, spotlight, bounced light | `Light`, `Spot`, `Probes` | `visual` |
| sky, weather, shadow, post processing | fields of `w.sky`, `passes` | `visual` |
| an effect in the air: fire, smoke, rain, sparks | `Particles`, `ParticleBody` | `visual`, `recipes` |
| a glowing line: laser, lightning, tracer | `Beam` | `visual` |
| a mark painted on a surface | `Decal` | `visual` |
| a surface that behaves: liquid, cloth, leaf, skin | `load_surface`, `as_water`, `as_cloth`, `as_leaf`, `as_skin` | `visual` |
| text, score, menu, dialogue, options | `Text`, `egui`, `Game::options` | `menus`, `recipes` |
| keyboard, mouse, controller | `pressed`, `left_stick`, `rumble` | `input` |
| music and effects, sound that comes from a point | `Sound`, `set_volume`, `move_sound` | `sound` |
| to keep progress and records | `Game::saves` | `saving` |

If what you need is neither here nor in the pages, search `crates/engine/src` before saying it is missing.

## Before saying you are done

1. Reread the owner's request sentence by sentence and write one line for each thing asked: the resource used and the proof.
2. Proof is something that ran: a test, a `query` that shows the component (`Particles`, `Surfaced`, `Joint`), a `describe` with the value (`sky.mist`, `sounds`), a `shot` for looks.
3. What was done halfway, swapped for something simpler or left out is written to the owner, with the reason. Do not call it an engine gap without having opened the page.

## Game and world

```rust
use cryless::{Camera, Collider, Color, Game, Id, Name, Pos, Rotation, Shape, Sky, Solid, World};
use serde::{Deserialize, Serialize};

/// A game component: any type with these four `derive`s.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Item {
    amount: u32,
}

/// Without a camera and a light the screen is black.
fn view(w: &mut World, eye: [f32; 3], target: [f32; 3], fov: f32, sky: Sky, shadows: f32) {
    w.camera = Camera { eye, target, ..Camera::perspective(fov) };
    w.sky = sky; // see the `visual` page
    w.shadows = shadows; // reach in meters; 0 turns it off
}

fn block(w: &mut World, name: &str, at: [f32; 3], size: [f32; 3], color: [f32; 3]) -> Id {
    let shape = Shape::Box(size); // full sizes, around `Pos`
    w.spawn((Name(name.into()), Pos(at), shape, Collider::from(shape), Color(color), Solid))
}

fn spin(w: &mut World) {
    // `each` returns copies, in creation order; `set` writes back.
    for (id, _) in w.each::<Item>() {
        let Rotation([x, y, z]) = w.get(id).unwrap_or_default();
        w.set(id, Rotation([x, y + 1.0, z]));
    }
}

fn take(w: &mut World, item: Id) -> u32 {
    let Some(Item { amount }) = w.get(item) else { return 0 };
    w.despawn(item); // from here on `get` returns None and `set`, false
    amount
}

/// `setup` builds the start of the game with functions like the ones above.
fn game(title: &str, setup: fn(&mut World)) -> Game {
    Game::new()
        .title(title)
        .window_size(1280, 720)
        .register::<Item>() // to show in `query` and be saved
        .setup(setup)
        .tick(spin) // once per step, in the order they were added
}
```

`main` calls `game(..).run()`.

The world is born with everything off. Turn on only what the game asks for:

- `w.gravity = [0.0, -9.8, 0.0];`: without gravity nothing falls.
- `w.detail`: below this size on screen, in pixels, a model loses triangles; 0 never.
- `w.multithread = true;`: uses all cores.
- Crowds: `w.light_crowd = true;` makes `Walker`s only move away from each other, much lighter; `w.pose_rate` is the animation poses per second, and those in the same pose use a single mesh.

- In each step the `tick` functions run, then paths, physics and animation. What the game reads from physics is from the previous step.
- A heavy rule that only touches components: `.task(Uses::new().reads::<Life>().writes::<Pos>(), |t| ...)`. With `multithread`, consecutive tasks that do not write what another uses run at the same time, and the game repeats the same. Inside it there are `t.each`, `t.get`, `t.has`, `t.set`, `t.tick()` and `t.delta()`; what `set` writes only shows when it ends. It does not run while paused.
- Keep the game's state in components; what is unique, like the score, in a global. A variable captured by a `tick` is not saved and does not show in `query`.
- Randomness: `w.random(1..=6)`, `w.random(-1.0..1.0)`, `w.chance(0.2)`, `w.pick(&list)` and `w.seed(n)`. It repeats the same numbers on every run.

### Modules and stages

A module is a function that takes the `Game` and returns it: `Game::new().with(combat)`. The engine's are features of `cryless` in `Cargo.toml`; `Game::new()` adds the enabled ones and `Game::empty()`, none. **A new game comes only with `drawing`**: turn on what you use, because the rest costs build time.

Features: `drawing` (`describe`, `shot`, `Model`, `Light`, `Spot`, `Material`, `Terrain`), `ui` (`Text` and menus), `models` (`.glb`), `physics` (`Solid`, `Body`, `Walker`, `Collider`, `Sensor`), `physics-multicore` (many `Body` on all cores), `paths` (`Follow`, turns on `physics`), `sound`, `animation`, `attach`, `effects` (realistic look, glow, focus, screen effects), `gamepad`.

- `.system(cryless::Stage::After, f)` runs in a stage: `Input`, `Game` (that of the `tick`s), `Paths`, `Physics`, `After`, `Animation`, `Sound`. Inside a stage the order of addition holds.
- `.system_if(stage, condition, f)` only runs when `condition(&World)` says yes, asked at that moment.
- `.op(name, f)` creates a `cle` request, `.on_query(f)` adds to the reply of `query`, `.on_load(f)` runs after a saved game is loaded and `.on_warn(f)` adds warnings (objects with `code`) to `describe`.

## Pages

The rest is in pages. **Before programming one of these subjects, open its page** (tool `guide` with `page`, or `cle guide NAME`): the API names are there, do not guess them.

| Page | Open it for |
| --- | --- |
| `components` | keeping state, game phases or time |
| `input` | reading keyboard, mouse or controller, or moving the camera |
| `physics` | collision, falls, characters, paths or terrain |
| `models` | `.glb` models, animation or files in `resources/` |
| `visual` | light, shadow, material, sky or text on screen |
| `menus` | any menu or screen with buttons |
| `sound` | playing music or effects |
| `saving` | saving the game or remembering options |
| `recipes` | joining pieces: camera, cursor in the world, grid, areas, short effects, gradual text |
| `warnings` | understanding the `warnings` of `describe` |
