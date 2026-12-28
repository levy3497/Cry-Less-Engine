## Models

```rust
use cryless::{Collider, Id, Layer, Model, Playback, Pos, Walker, World};

/// Your own model: Blender (`blender -b -P create.py` exports the `.glb` to `resources/`).
fn hero(w: &mut World) -> Id {
    let model = w.model_file("hero.glb"); // see Files
    w.finish_loading();
    let model = Model { offset: [0.0, -0.9, 0.0], scale: 1.0, ..model.play("idle") };
    // The model is what shows; the `Collider` is what collides.
    let shape = Collider::capsule(0.4, 1.8);
    w.spawn((Pos([0.0, 0.9, 0.0]), shape, Walker::new(80.0), model))
}

fn animate(w: &mut World, hero: Id) {
    let (Some(walker), Some(model)) = (w.get::<Walker>(hero), w.get::<Model>(hero)) else { return };
    let moving = walker.velocity[0] != 0.0 || walker.velocity[2] != 0.0;
    // May be called every step: it only switches when the clip changes.
    w.set(hero, model.fade_to(if moving { "walk" } else { "idle" }, 0.2));
}

fn once(model: Model) -> Model {
    Model { playback: Playback::Once, speed: 1.5, ..model.play("jump") }
}

/// Shoots from the spine up while the legs walk; leaves by itself at the end of the clip.
fn shoot(model: Model) -> Model {
    model.over(Layer::new("spine", "shoot"))
}

/// Aims while the button is held. May be called every step.
fn aim(model: Model, held: bool) -> Model {
    if !held {
        return model.lift("spine");
    }
    model.over(Layer { playback: Playback::Loop, ..Layer::new("spine", "aim") })
}
```

Layers (`Layer`): the clip moves the bone you give and those below it; the rest of the body follows the model's clip. The bone name is the file's; one that does not exist gives `no_bone`, with the list of the ones there are. Another layer on the same bone takes its place gradually, in `seconds`; on different bones they add up (waving with one arm and aiming with the other).

Mixing two clips by a measure (walk and run by speed, calm and angry by mood): a looped `Layer` on the first bone, with `weight` from 0 to 1 set in every step.

Bones by code: `model.bend(Bend { turn: [0.0, 30.0, 0.0], ..Bend::new("head") })`, then `w.set(id, model)`, turns, moves (`shift`) or sizes (`scale`) a bone on top of the clips: looking at something, a foot on a slope, a dial, a lid. `w.bone(id, "hand")` tells where a bone is in the world and how it is turned, to hold, aim or emit from it.

`stretch: [1.0, 2.0, 1.0]` stretches the model per axis, and the `Collider::mesh` or `hull` made from it.

`query` lists the clips of each model in `models`; asking for one that does not exist leaves the model still, and `describe` warns `no_clip` with the list of the ones there are. A clip without a name is its number: `"0"`.

`Color` on the object tints the model.

Blender rig: export the `.glb` with the defaults. Bones and weights count up to 4 per vertex, and curves play as in the file. Each clip begins at its first key, so the loop does not stop on the first frame. *Shape key* expressions do not play (`morph_targets`).

## Meshes from code

Terrain of its own shape, a generated house, a crystal: `w.add_mesh(&Mesh { .. })` returns a `Model` like that of `load_model` (feature `models`).

```rust
use cryless::{Collider, Color, Id, Mesh, Pos, Solid, World};

/// A pyramid with base 2 and height 1, with a hard edge on each face.
fn pyramid(w: &mut World) -> Result<Id, String> {
    let corners = [[-1.0, 0.0, -1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0]];
    let top = [0.0, 1.0, 0.0];
    let positions: Vec<[f32; 3]> =
        (0..4).flat_map(|i| [corners[i], corners[(i + 1) % 4], top]).collect();
    let indices = (0..positions.len() as u32).collect();
    let model = w.add_mesh(&Mesh { positions, indices, ..Mesh::default() })?;
    let solid = Collider::hull(&model);
    Ok(w.spawn((Pos::default(), model, Color([0.7, 0.3, 0.2]), Solid, solid)))
}
```

- Three indices per triangle, counterclockwise seen from the front; the back is not drawn.
- Empty `normals` are computed: smooth where triangles share the position, hard where each has its own. `uvs` and `colors` are optional; texture comes from the `Material` (`Pattern::Image`), and `Surfaced` works.
- An index out of range, a list of the wrong size or a non-finite number give `Err` with the reason.
- A mesh that changes: `w.set_mesh(&model, &mesh)?` gives the same model other triangles, shown and collided with from the next step (waves, cloth, digging, a trail). Keep in components what it is made from, so that it can be made again after a load.
- The save keeps the identifier, not the triangles: create the same meshes, in the same order, in `setup`. Those created during the game are gone on reopening. `unload_model` releases.

## Files

Put models and sounds in the game's `resources/` folder: they are read on another thread and **reload with the game open**. Embedded ones (`load_model(include_bytes!(..))`, `load_sound`) only change by compiling.

```rust
use cryless::{Model, Pos, Sound, World};

/// Enters a level. Asking for the same name again returns the same model: nothing piles up.
fn enter(w: &mut World) -> (Model, Sound) {
    let tree = w.model_file("forest/tree.glb");
    let birds = w.sound_file("forest/birds.ogg");
    w.finish_loading(); // waits for what is missing; only then it shows and plays
    w.spawn((Pos::default(), tree.clone()));
    w.play(Sound { looped: true, ..birds });
    (tree, birds)
}

fn leave(w: &mut World, tree: &Model, birds: &Sound) {
    w.unload_model(tree); // releases from memory
    w.unload_sound(birds); // and stops playing
}
```

- A file only enters the game at `finish_loading`: the step is the game's choice, not the disk's. For a loading screen, ask for the files, leave the screen for a few steps and then call it.
- A missing or broken file makes `finish_loading` fail with its name.
- To reload: the development window does it by itself; in `cle`, call `files`.
- Any other file there (levels, tables, dialogue): `w.read_file("levels/first.json")` gives its bytes at once, in the game and in the packed one.

## Cooking textures

`cle cook game_folder originals/hero.glb resources/hero.glb` writes the same model with its textures already compressed: a quarter of the graphics memory and no decoding on load. The paths start from the game folder, and the game loads the finished file like any model. Color loses a little, so keep the original outside `resources/`; the finished file is larger on disk. A card that cannot read the compression uses the original images, which stay inside it.
