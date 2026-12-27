## Physics

`Shape` only draws. What collides has a `Collider` (and `Pos`) plus one of these components, which says how:

| Component | What it is |
| --- | --- |
| `Solid` | still or moved by the game; pushes characters out of the way |
| `Body` | falls, spins and is pushed |
| `Walker` | a character: the game gives `velocity`; the engine takes care of walls, and of gravity if the world has it |
| `Sensor` | does not block; `touching` tells who is inside, walls and doors included (except terrain) |

- `Collider::Box(sizes)`, `Collider::Sphere(radius)`, `Collider::capsule(radius, height)` or `Collider::from(shape)`. From a model: `Collider::mesh(&model)` (scenery; only `Solid` and `Sensor`) or `Collider::hull(&model)` (a tight shell; serves all).
- Everything is born off: `Body::new(mass)` has no friction nor bounce; `Walker::new(mass)` climbs no step (`step`) nor slope (`slope`, in degrees).
- A `Walker` without gravity walks on all three axes of `velocity`: flying and swimming.
- `Carry`, along with `Solid`, takes characters and bodies on top, moving or turning.
- `Fall(x)` multiplies gravity on one object: 0 floats, negative rises.
- `Attach { offset, turn, ..Attach::to(owner) }` fixes one object to another; it cannot be a `Body` or `Walker`.
- Pushing a `Body`: `impulse` and `impulse_at(point)` once; `force`, `force_at(point)` and `torque` for one step each, so call them in every step while they last (thrust, wind, a spring, buoyancy, a magnet).
- `w.within(at, turn, collider)` lists what touches a shape there: a blast, reach, room to place something.

```rust
use cryless::{Body, Collider, Groups, Id, Pos, Sensor, Shape, Walker, World};
use serde::{Deserialize, Serialize};

const HERO: u32 = 1 << 1;
const SHOT: u32 = 1 << 2;

#[derive(Clone, Serialize, Deserialize)]
struct Life(f32);

fn setup(w: &mut World) {
    let shape = Shape::Capsule { radius: 0.4, height: 1.8 }; // `Pos` at the center; there is `Shape::Cylinder`, a disc if low
    let hero = Groups { group: HERO, ..Groups::default() };
    let walker = Walker { step: 0.3, slope: 45.0, ..Walker::new(80.0) };
    w.spawn((Pos([0.0, 0.9, 0.0]), shape, Collider::from(shape), walker, hero, Life(100.0)));
    w.spawn((Pos([0.0, 1.0, 9.0]), Collider::Box([2.0; 3]), Sensor));
}

/// The shot goes through the hero. An impulse only counts after the body's first step.
fn shoot(w: &mut World, at: [f32; 3]) -> Id {
    let body = Body { restitution: 0.3, ..Body::new(0.5) };
    let groups = Groups { group: SHOT, mask: !HERO };
    w.spawn((Pos(at), Shape::Sphere(0.1), Collider::Sphere(0.1), body, groups))
}

fn push(w: &mut World, shot: Id) {
    w.impulse(shot, [0.0, 0.0, 10.0]); // kilograms times meters per second
}

fn hurt(w: &mut World) {
    for (id, Life(life)) in w.each::<Life>() {
        // Only what began touching in the last step; `c.id` is the other object.
        let blow: f32 = w.contacts(id).iter().map(|c| c.impulse).sum();
        if blow > 400.0 {
            w.set(id, Life(life - blow * 0.05));
        }
    }
}

fn sees(w: &World, from: Id, to: Id) -> bool {
    let (Some(Pos(a)), Some(Pos(b))) = (w.get(from), w.get(to)) else { return false };
    w.ray(a, b, Some(from)).is_some_and(|hit| hit.id == to) // also `distance` and `point`
}

fn inside(w: &World, area: Id) -> bool {
    w.touching(area).into_iter().any(|id| w.get::<Life>(id).is_some())
}
```

- Two objects see each other only if the `mask` of each has a bit of the other's `group`. Without `Groups`, it is group 1 and collides with all.
- Invisible wall: `Solid` and `Collider` without `Shape`.
- `sweep` is a ray with thickness. `Sensor` does not stop rays.
- Bodies and characters stop at 1000 m from the origin, on each axis.

## Joints

`Joint` fixes a `Body` to another object with physics, at a point. Put both in place and call `join`:

```rust
use cryless::{Body, Collider, Hold, Id, Joint, Pos, Shape, World};

fn door(w: &mut World, post: Id) -> Id {
    let shape = Shape::Box([1.0, 2.0, 0.1]);
    let door = w.spawn((Pos([0.5, 1.0, 0.0]), shape, Collider::from(shape), Body::new(20.0)));
    let hold = Hold::Hinge { axis: [0.0, 1.0, 0.0], limits: Some([0.0, 100.0]) }; // degrees
    w.join(door, post, [0.0, 1.0, 0.0], hold); // the point is in the world
    door
}

fn chain(w: &mut World, from: Id, at: [f32; 3]) {
    let mut last = from;
    for i in 0..8 {
        let y = at[1] - 0.2 * i as f32;
        let link = Shape::Capsule { radius: 0.05, height: 0.2 };
        let id = w.spawn((Pos([at[0], y - 0.1, at[2]]), link, Collider::from(link), Body::new(1.0)));
        let hold = Hold::Ball { axis: [0.0, 1.0, 0.0], swing: 60.0, twist: 20.0 };
        w.join(id, last, [at[0], y, at[2]], hold);
        last = id;
    }
}

/// Motor: `speed` is the target and `strength` the maximum force. `speed` 0 with force is a brake.
fn spin(w: &mut World, wheel: Id, speed: f32) {
    if let Some(joint) = w.get::<Joint>(wheel) {
        w.set(wheel, Joint { speed, strength: 200.0, ..joint });
    }
}

fn let_go(w: &mut World, id: Id) {
    w.remove::<Joint>(id);
}
```

- `Hold`: `Fixed` (a single piece), `Hinge` (door, wheel, elbow), `Ball` (chain, shoulder), `Slide` (drawer, piston; limits in meters) and `Rope(meters)` (only keeps it from going farther). The axis is in the object's own directions.
- The two do not collide with each other; `collide: true` turns it on. Each object has one `Joint`: on a bridge, the far end is a `Solid` with its `Joint` to the last plank.
- Very different masses stretch the joint: avoid 1 kg holding 100 kg.

## Ragdoll

`w.ragdoll(id, mass)` lets the body of a model go in the pose it is in: one `Body` per large bone, held by `Joint`s. It serves a model with a skeleton or with separate parts per bone.

```rust
use cryless::{Hold, Id, Joint, Model, Name, Pos, World};

/// Falls with the push. An impulse counts after the first step: keep `limbs` and call `push` in the next one.
fn fall(w: &mut World, hero: Id) -> Vec<Id> {
    let limbs = w.ragdoll(hero, 80.0); // the root first; removes the hero's `Walker` and `Collider`
    for &id in &limbs {
        // Each part has the name of its bone. Elbow and knee bend on one axis only.
        let elbow = w.get::<Name>(id).is_some_and(|n| n.0.contains("forearm"));
        if let (true, Some(joint)) = (elbow, w.get::<Joint>(id)) {
            let hold = Hold::Hinge { axis: [1.0, 0.0, 0.0], limits: Some([0.0, 130.0]) };
            w.set(id, Joint { hold, ..joint });
        }
    }
    limbs
}

fn push(w: &mut World, limbs: &[Id], speed: [f32; 3]) {
    for &id in limbs {
        let mass = w.get::<cryless::Body>(id).map_or(0.0, |b| b.mass);
        w.impulse(id, speed.map(|v| v * mass));
    }
}

/// Gets up: without the parts, the clip moves the model again.
fn get_up(w: &mut World, hero: Id, limbs: &[Id]) {
    if let Some(Pos([x, _, z])) = limbs.first().and_then(|id| w.get(*id)) {
        w.set(hero, Pos([x, 0.9, z]));
    }
    for &id in limbs {
        w.despawn(id);
    }
    if let Some(model) = w.get::<Model>(hero) {
        w.set(hero, Model { speed: 1.0, ..model.play("idle") });
    }
}
```

- The hero's `Pos` stays where it was: the camera follows `limbs[0]`.
- The parts use the last group (`1 << 31`) and do not collide with it, so legs may cross and two ragdolls pass through each other. For a shot to hit them, include that bit in its `mask`.
- Removing the hero from the world removes the parts.

## Paths

```rust
use cryless::{Collider, Follow, Id, Pos, Walker, World};

fn enemy(w: &mut World) -> Id {
    let shape = Collider::capsule(0.4, 1.6);
    let at = [6.0, 0.8, 6.0];
    let walker = Walker { step: 0.3, slope: 45.0, ..Walker::new(80.0) };
    w.spawn((Pos(at), shape, walker, Follow::new(at, 2.0)))
}

fn chase(w: &mut World, enemy: Id, player: Id) {
    if let (Some(mut follow), Some(Pos(to))) = (w.get::<Follow>(enemy), w.get(player)) {
        follow.to = to; // may change every step, and `speed` too; 0 waits
        w.set(enemy, follow);
    }
}

/// The path without walking it: radius and height of whoever would pass.
fn reachable(w: &mut World, from: [f32; 3], to: [f32; 3]) -> bool {
    w.path(from, to, 0.4, 1.6).is_some()
}
```

`Follow` goes around only `Solid` and `Terrain`, not bodies or characters. For walkers not to run into each other, set `follow.avoid` to the room to keep between centers, a little over two radii: they steer aside as they come near. It is local steering, not a new path, so a crowd at one narrow gap still queues. Empty `path` and `arrived` false: there is no path.

## Terrain

```rust
use cryless::{Collider, Pos, Shape, Solid, Terrain, World};

fn land(w: &mut World) {
    let hills = Terrain { seed: 7, size: 200.0, cells: 128, height: 12.0, ..Terrain::default() };
    w.spawn((Pos::default(), hills)); // already solid
    let y = w.ground(10.0, 5.0).unwrap_or_default(); // ground height there
    w.spawn((Pos([10.0, y + 1.0, 5.0]), Shape::Box([2.0; 3]), Collider::Box([2.0; 3]), Solid));
}
```

Land larger than one square: several of the same recipe, each with `origin` equal to its `Pos` in X and Z, meet without a step (`Terrain { origin: [200.0, 0.0], ..hills }` at `Pos([200.0, 0.0, 0.0])`). With your own `map`, repeat the shared row of corners in both.

Ground with your own map: give `map`, one height per cell corner, `cells + 1` on each side, first along +Z and then +X, from 0 to 500 m. Drawing, physics, paths and `ground` use these heights.

```rust
use cryless::{Map, Pos, Terrain, World};

fn waves(w: &mut World, color: [f32; 3]) {
    let side = 65; // cells + 1
    let at = |i: usize| ((i % side) as f32 * 0.3).sin() + 1.0;
    let map = Map { heights: (0..side * side).map(at).collect(), colors: vec![color; side * side] };
    let land = Terrain { size: 64.0, cells: 64, map: Some(map.into()), ..Terrain::default() };
    w.spawn((Pos::default(), land));
}
```

`Map::new(heights)` uses the usual colors.
