# ADR 0063 — Game in Rust, programmed by agents

> **Implementation status:** Integrated; direction chosen by the maintainer on 2026-12-23. The previous engine left the repository and remains in the [last commit that had it](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab).

- Replaces [ADR 0024](0024-project-package.md), [ADR 0049](0049-game-logic.md) and the other JSON scene contracts.

## Context

Who programs the game is an agent; there is no human developer. The JSON rules grew into a language without a compiler and without useful errors.

## Decision

- The game is a Rust program that uses the engine as a library. There is no scene JSON, script nor editor.
- The `cle` tool stands as an MCP server. It builds the game, runs it as a child process and, after a change, rebuilds and replays the recorded input. A build error keeps the previous game.
- A game's test is Rust, in the game itself: `cryless::play` runs the script twice, in the same process, to prove repetition, and `cle test` calls `cargo test`. It replaces the TOML cases, which only repeated keys at fixed times; there is no compatibility. "Walk to" and "aim at" belong to each game.
- `cle new` creates a minimal game, and `cle pack` produces the player's folder and .zip with the licenses and without paths of the computer that built it.
- The Rust code of the previous engine was ported when it served, without the JSON scene modules.
- Ready made libraries before own code; none that requires Bevy.
- The code lives in `crates/`. Still to do: rename `cle` to `cryless`, a name the previous binary left free.

## New dependencies

| Crate | Role | License | Cost of replacing |
| --- | --- | --- | --- |
| `hecs` | entities and components, without schedule or framework | MIT or Apache-2.0 | low: stays behind `World` |
| `rmcp` | MCP protocol; replaces the Node bridge | Apache-2.0 | low: only in `crates/tool` |
| `gltf` | reads GLB models and their textures (via `image`) | MIT or Apache-2.0 | low: only in `model.rs` |
| `meshopt` | makes the versions of models with fewer triangles, with meshoptimizer | MIT or Apache-2.0; the embedded C++ code is MIT | low: only in `lod.rs` |
| `rerecast` | generates the walkable ground from solids, with the Recast method | MIT or Apache-2.0 | low: only in `navigation.rs` |
| `ciborium` | writes the saved state in CBOR, with field names, so an old file loads in a new game | MIT or Apache-2.0 | low: only in `save.rs`; changing invalidates saved files |
| `crc32fast` | flags a damaged saved file; already came with `png` | MIT or Apache-2.0 | low: only in `save.rs` |
| `rand_chacha` | random generator, with state that can be saved | MIT or Apache-2.0 | low: only in `random.rs`; changing alters sequences |
| `rand` | ranges, chance and choice over the generator, without default features | MIT or Apache-2.0 | along with `rand_chacha` |
| `kira` | mixes and plays sounds, reads WAV and OGG (via `cpal` and `symphonia`) | MIT or Apache-2.0; `symphonia` and `triple_buffer` are MPL-2.0 | low: only in `audio.rs` |
| `noise-functions` | noise of the generated terrain | MIT or Apache-2.0 | low: only in one function of `terrain.rs`; changing alters terrains |
| `egui` | menus: buttons, fields, bars and windows, with the default font and the AccessKit tree | MIT or Apache-2.0; fonts are OFL-1.1, UFL-1.0 and MIT | medium: games use its widgets directly, with no layer of ours |
| `egui-wgpu` | draws menus over the scene, with the same `wgpu`, without default features | MIT or Apache-2.0 | low: only in `render/menus.rs`; pins the `wgpu` version |
| `tokio` | required by `rmcp` | MIT | along with `rmcp` |
| `toml` | reads the manifest | MIT or Apache-2.0 | low: only in `crates/tool` |
| `zip` | writes the package; uses `flate2`, already in the lockfile | MIT | low: only in `pack.rs` |

All are maintained and run on Windows and Linux. Only `rmcp`, `tokio`, `toml` and `zip` stay out of the game executable.

The table records the dependencies of this decision; the current list is in the manifests.

## Alternatives considered

- Build on Bevy: refused by the maintainer.
- `polyanya` for path finding: refused after testing on hundreds of random maps. Some routes left the mesh and the way there and back had different lengths; it brings about 20 packages and the ready integration only accepts an old version of `rerecast`. The exact search through visible corners, written in `navigation.rs`, passed the same maps.
- A* between polygons with funnel: refused; the path is not always the shortest, and whoever redid the route every step sometimes went back and forth.
- WASM or per game script: one more boundary and less compiler checking.
- Keep JSON only as map: refused; the agent writes Rust.

## Known limits

The list below was revised on 2026-12-27 where the code had moved past it. The [`cle` guide](../../crates/tool/README.md) describes each feature.

- The renderer draws shapes and GLB models embedded in the executable, with a sun, ambient light and background in `World::sky` and lamps (`Light`). Sun shadows reach 160 m from the eye, or a quarter beyond the camera target if farther, in three maps of 2048 by 2048 (one more with `Sky::fine_shadows`); lamps may cast shadows too. `describe` states in `shadow_casters` how many objects each map draws. There is on screen text, drawn by `egui` with its font, in a pass separate from the menus'. The camera may be orthographic (`Camera::orthographic`). `egui` menus stay on top of everything, in the window and in `shot`.
- By default colors are added as written. `Sky::linear` adds light as light, which lightens midtones; it is optional because it changes the look of every game.
- `Material` gives shine, emissive color, metal and patterns; images may have a normal map. Emissive color does not light neighbors.
- What is outside the camera is not drawn, but still casts shadow if within 1000 m of what the camera sees, in the sun's direction. A model is measured at its current pose.
- A model under 200, 80 and 30 pixels on screen, measured by the sphere around it, uses versions with fewer and fewer triangles, made on load and limited to about one pixel of error. The version is the same in image and shadow. `describe` counts in `model_triangles` the triangles drawn per version; rectangles and `bounds` always use the whole model. Error is measured at the file's pose: an animation that stretches the model a lot may show it.
- `meshopt` compiles C++: on Linux the game needs `g++` to build and `libstdc++` to run; on Windows the Visual Studio tools Rust already asks for suffice. From `meshopt` only `VertexDataAdapter::new` and the `simplify*` functions are used, because others have open memory bugs.
- The game only registers sounds in the `World`; the window plays them. Without a window, `describe` lists what is playing and the last ones that ended. Distance to the camera halves the volume at 10 m, a fixed value. Long sounds are streamed; short ones are decoded whole on load. Beyond 128 sounds at once, the newest are not heard.
- Models may be half transparent. There are no morph targets. Gradual change blends two clips.
- Cores and crowds are choices of the game, off by default: `World::multithread`; the `physics-multicore` feature, which turns on Rapier's `parallel` (the result does not change with the number of cores, and ADR 0017 is superseded on this point); and `World::light_crowd`, in which `Walker`s push apart as standing circles, without climbing on each other, and sweeps see only the rest.
- Physics uses the `rapier3d` pinned in [ADR 0017](0017-entity-colliders.md). Colliders come from `Shape` and `Pos` with `Solid`, `Body`, `Walker` or `Sensor`; `Terrain` is already solid. A `Walker` climbs steps up to 0.3 m, and `Follow` routes count on that. There are joints and ragdolls.
- The terrain is a square of up to 256 cells a side, without rotation or caves. Heights are drawn at random or given by the game in `Terrain::map`, with colors; the map goes whole into the saved game and the query. It is drawn in blocks of 32 by 32 cells, and the camera leaves out those it does not see. A block more than two blocks away loses detail, in steps of 2, 4 and 8 cells, without smooth transition; there a resting object may seem to float or sink a little; physics stays with a single collider. Two neighboring terrains do not fit together. Paths go over it and avoid slopes above 40°; on a terrain of hundreds of meters the path grid gets coarse, and a point high on a hill may not be found.
- `Groups` says who collides with whom, in up to 32 groups, and also applies to rays; `Follow` routes ignore it and go around every `Solid`. `World::contacts` gives who started touching an object in the last step and with what impulse. It does not show in the query, and the hit of a `Solid` moved by the game counts its speed. Characters block each other without pushing. A `Solid` with `Carry` takes along the walkers and bodies on it. On loading a saved game, what already touched counts as new.
- Repetition is the same between runs of the same binary; across different systems it has not been compared yet.
- The walkable ground is made in tiles of 64 cells, and only those around a changed `Solid` or `Terrain` are remade. `rerecast` cuts each tile; `navigation.rs` links edges where they overlap at the same height. In a world more than about 340 radii a side, a solid that grows or shrinks the world still remakes everything, and a tile with terrain regenerates all of that terrain's triangles. The root `dev` profile optimizes `rerecast`; a game in its own workspace needs to repeat that line, or the mesh takes much longer. In a world more than about 340 agent radii a side, cells grow and narrow passages close.
- `rerecast` is new and maintained almost by one person. It panics on a world smaller than a cell, a case barred before calling it; any other panic or error leaves only that tile without ground, with a warning on the terminal. No type of it shows in the API, so it can be replaced without touching games.
- `Follow` goes around `Solid` only; it does not avoid bodies or other characters. It keeps the route, which is part of the saved game, and only looks for another when the goal moves more than a tenth of the remaining distance, the ground changes or the character leaves it; as a safeguard, also every 30 steps. A shortcut opening far from the route, or a character carried only up or down, may take that half second to be noticed.
- Only registered components and globals show in the query. Changes are only tracked for types requested with `Game::watch` and last one step; `set` counts even with an equal value. There is no immediate notice nor observers, and a global has no change.
- The package is made for the system `cle pack` runs on; there is no cross compilation nor signing.
- `describe` says in text what the camera sees. It marks in `hidden_by` an object whose center is behind a collider; otherwise an object behind another counts as visible. It also states the lights and how many objects and terrain blocks were drawn and culled, with blocks and triangles per level of detail. It measures terrain by block boxes, so its rectangle may be a bit larger than the drawing.
- `step` reports hits, `Sensor` entries and exits and what the game says with `World::tell`, only from that request's steps and at most the 64 newest. An object that disappears inside a sensor also counts as an exit.
- The tool's replay redoes input from the start; it does not start from a saved game.
- The saved game keeps objects with their registered components, globals, pending changes, next id, step, camera, sky, randomness and physics (velocity, spin, contacts). Models and sounds are kept by load order.
- On load, keys and cursor stay as the player has them. Playing sounds stop; looping music of the saved game restarts from the beginning, with the same `Voice`. A non looping sound does not return.
- Pause, master volume and full screen belong to the player, not to the match: the saved game does not keep them and loading does not change them.
- `World::pause` stops physics, routes, animation and sounds, and the step keeps counting. A sound started during pause only plays after it, so a pause menu is silent.
- Esc no longer closes the game: it is a common key, which also releases the cursor. A game made before this must call `World::quit` to exit by keyboard. Closing itself only exists with a window; CI proves it on Linux with `examples/window.rs`, but the Esc key and full screen in the window have no automatic test.
- A damaged, too large, other game or other version saved file is refused with an error and never overwritten. There is no migration: changing a component invalidates saved files, and swapping two fields of the same type is not noticed.
- With the tool and in tests, saved games stay in memory only.
- Window and `input` tool feed the same key and mouse code. Movement, wheel and `just_pressed` last one step. Grabbing the cursor and real full screen only exist with a window; without it, the query shows only what was asked.
- `egui` runs one pass per fixed step, also in a game without menus. Its screen is always 540 points tall. Its state is not saved: focus and scroll stay as they are on load. There is no clipboard nor IME.
- The menu is measured in the window's aspect, or 960x540 without it. A `shot` of another aspect shows the same menu at the height's scale, without redoing the layout.
- `cle pack` gathers the license texts beside each dependency's sources. The notice a dependency leaves out of its package goes in the `MISSING` table of `pack.rs`.
- Every change compiles. The cycle time with the complete engine is not proven.

## Reassess

If, with physics and rendering, a one line change takes too long for the agent's cycle.
