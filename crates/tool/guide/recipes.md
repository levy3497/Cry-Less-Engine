## Recipes

Pieces that serve many genres. They show how the calls fit together: numbers, keys, colors and rules come in as parameters, and your game decides them. None is the right way; if yours asks for something else, change it.

| Recipe | Serves |
| --- | --- |
| Camera and walking | first or third person, view from above |
| Cursor in the world | strategy, point and click, shooting, building |
| Grid without physics | turns, board, puzzle |
| Area that changes the rule | water, ladder, low gravity, mud |
| Short effect | impact, explosion, pickup, magic |
| Gradual text | dialogue, narration, terminal |
| Quality levels | any game |

## Camera and walking

A single camera: with `distance` 0 it is the eyes'; far, from behind; with `pitch` near 1.5, from above. A still or side view needs none of this: write `eye` and `target` once (`Camera::orthographic` for a straight view).

```rust
use cryless::{Id, Pos, Rotation, Walker, World};
use serde::{Deserialize, Serialize};

/// Turn and height in radians (positive looks down), distance in meters.
/// It is a global: register it, or saving fails.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct View {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

/// `turn`: how much to rotate in this step, in radians, from mouse, controller or keys.
/// `head`: height of the eyes above `Pos`.
fn follow_camera(w: &mut World, who: Id, turn: [f32; 2], head: f32) {
    let mut v: View = w.global().unwrap_or_default();
    v.yaw -= turn[0];
    v.pitch = (v.pitch + turn[1]).clamp(-1.5, 1.5);
    w.set_global(v);
    let Some(Pos([x, y, z])) = w.get(who) else { return };
    let at = [x, y + head, z];
    let ((s, c), (down, flat)) = (v.yaw.sin_cos(), v.pitch.sin_cos());
    let ahead = [s * flat, -down, c * flat];
    let along = |d: f32| std::array::from_fn(|i| at[i] + ahead[i] * d);
    if v.distance <= 0.0 {
        (w.camera.eye, w.camera.target) = (at, along(1.0));
        return;
    }
    // A ball, not a ray: the lens does not enter the corner. It only stops at what has collision.
    let hit = w.sweep(at, along(-v.distance), 0.2, Some(who));
    let free = hit.map_or(v.distance, |hit| hit.distance);
    (w.camera.eye, w.camera.target) = (along(-free), at);
}

/// Walks where the camera looks. `keys`: forward, back, left and right.
fn walk(w: &mut World, who: Id, keys: [&str; 4], speed: f32) {
    let v: View = w.global().unwrap_or_default();
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let [x, y] = w.left_stick();
    let (side, ahead) = (axis(keys[3], keys[2]) + x, axis(keys[0], keys[1]) + y);
    let scale = speed / side.hypot(ahead).max(1.0); // no faster on the diagonal
    let (s, c) = v.yaw.sin_cos();
    let (x, z) = ((s * ahead - c * side) * scale, (c * ahead + s * side) * scale);
    let Some(mut walker) = w.get::<Walker>(who) else { return };
    walker.velocity = [x, walker.velocity[1], z];
    w.set(who, walker);
    if x != 0.0 || z != 0.0 {
        w.set(who, Rotation([0.0, x.atan2(z).to_degrees(), 0.0])); // the front is +Z
    }
}
```

Use with `tick_unpaused`. To turn with the mouse, `w.capture_cursor(true)` and `turn` from `w.mouse_moved()` times the sensitivity. `sweep` is of the `physics` feature.

## Cursor in the world

```rust
use cryless::{Follow, Hit, Id, World};

/// What is under the cursor, or under the middle of the screen with `[0.5, 0.5]` (crosshair).
/// `skip`: who is shooting, so the ray does not stop on them.
fn under(w: &World, at: [f32; 2], skip: Option<Id>) -> Option<Hit> {
    let (from, to) = w.camera_ray(at);
    w.ray(from, to, skip)
}

/// Sends a unit with `Follow` to where the player clicked.
fn order(w: &mut World, unit: Id, button: &str) {
    if !w.just_pressed(button) {
        return;
    }
    let (Some(hit), Some(mut follow)) = (under(w, w.cursor(), Some(unit)), w.get::<Follow>(unit))
    else {
        return;
    };
    follow.to = hit.point;
    w.set(unit, follow);
}
```

The ray only hits what has collision. For a label above an object, the inverse way is `screen_point`.

## Grid without physics

Turns and boards need no physics: the rule lives in components, and the cell under the cursor is a calculation.

```rust
use cryless::World;

/// The cell of side `size` under the cursor, on a floor at `height`. None if the camera does not see it.
fn cell(w: &World, size: f32, height: f32) -> Option<[i32; 2]> {
    let (from, to) = w.camera_ray(w.cursor());
    let t = (height - from[1]) / (to[1] - from[1]);
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let at = |i: usize| ((from[i] + (to[i] - from[i]) * t) / size).floor() as i32;
    Some([at(0), at(2)])
}
```

## Area that changes the rule

A `Sensor` says who is inside; what changes belongs to the game. In water or on a ladder: no falling, and vertical speed comes from the keys.

```rust
use cryless::{Fall, Id, Walker, World};

/// `fall`: how much of gravity counts inside (0 floats). `rise`: upward speed, if any.
fn zone(w: &mut World, area: Id, who: Id, fall: f32, rise: Option<f32>) {
    if !w.touching(area).contains(&who) {
        w.remove::<Fall>(who);
        return;
    }
    w.set(who, Fall(fall));
    if let (Some(rise), Some(mut walker)) = (rise, w.get::<Walker>(who)) {
        walker.velocity[1] = rise;
        w.set(who, walker);
    }
}
```

The look is separate: water is a `Shape` with `Opacity` and `load_surface` with `as_water` (page `visual`).

## Short effect

Particles are computed from the clock and come out of where the object is **now**:

- A new emitter already appears with particles of all ages, unless `start: w.tick()`, and removing it erases them all at once. A short effect is a short lived object; with `burst`, all leave at once.
- Moving the emitter drags the ones already out. A mark left behind is one object at a time, not an emitter on whoever walks.
- What is continuous and still (rain, smoke, flame) is an emitter that stays.

```rust
use cryless::{Particles, Pos, World};
use serde::{Deserialize, Serialize};

/// The step in which it goes away. Register the component, for saving.
#[derive(Clone, Serialize, Deserialize)]
struct Until(u64);

/// Shape, color and strength belong to the caller.
fn burst(w: &mut World, at: [f32; 3], particles: Particles, steps: u64) {
    let until = Until(w.tick() + steps);
    let particles = Particles {
        start: w.tick(),
        ..particles
    };
    w.spawn((Pos(at), particles, until));
}

fn expire(w: &mut World) {
    for (id, Until(tick)) in w.each::<Until>() {
        if w.tick() >= tick {
            w.despawn(id);
        }
    }
}
```

## Gradual text

```rust
use cryless::{Sound, World, egui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Typing {
    text: String,
    shown: f32,
}

/// `next` completes the text and then closes it. `beep`: a sound per letter, if the game wants one.
fn typing(w: &mut World, next: &str, per_second: f32, beep: Option<Sound>) {
    let Some(mut t) = w.global::<Typing>() else { return };
    let (total, before) = (t.text.chars().count(), t.shown as usize);
    t.shown += w.delta() * per_second;
    if w.just_pressed(next) {
        if before >= total {
            w.remove_global::<Typing>();
            return;
        }
        t.shown = total as f32;
    } else if let Some(beep) = beep {
        let new = before < total && t.shown as usize > before;
        if new && t.text.chars().nth(before).is_some_and(char::is_alphanumeric) {
            w.play(beep);
        }
    }
    let line: String = t.text.chars().take(t.shown as usize).collect();
    // Where it sits and what it looks like belong to your game: see `menus`.
    egui::Area::new(egui::Id::unique("typing")).show(&w.ui(), |ui| ui.label(line));
    w.set_global(t);
}
```

## Quality levels

Effects are fields of `w.sky` and `w.shadows`: the level is a global of yours, and `Game::options` remembers it.

```rust
use cryless::{Game, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Quality(usize);

/// Each level is a function of the game that writes the sky and the shadow.
fn apply(w: &mut World, levels: &[fn(&mut World)]) {
    let Quality(level) = w.global().unwrap_or_default();
    if let Some(write) = levels.get(level) {
        write(w);
    }
}

fn game(levels: &'static [fn(&mut World)]) -> Game {
    Game::new()
        .saves("my-game")
        .register::<Quality>()
        .options::<Quality>()
        .tick(move |w| apply(w, levels))
}
```

Whoever writes the sky in a `tick` wins over a live `set`: find the values before locking them into a function like this.
