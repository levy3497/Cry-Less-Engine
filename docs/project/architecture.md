# Architecture

A game is a Rust program that uses the engine as a library. It is written by an AI agent, which checks it through text with the `cle` tool. [ADR 0063](../decisions/0063-rewrite-for-agents.md) records this decision, the dependencies and the known limits.

## Code map

| Boundary | Where (`crates/engine/src` unless said) | Responsibility |
| --- | --- | --- |
| World and game | `lib.rs`, `modules.rs`, `events.rs`, `changes.rs`, `between.rs`, `save.rs`, `random.rs`, `time.rs`, `pause.rs`, `task.rs`, `threads.rs`, `region.rs` | entities and components, fixed step, modules, saved games, randomness, parallel tasks, regions |
| Simulation | `physics.rs`, `physics/joint.rs`, `ragdoll.rs`, `attach.rs`, `navigation.rs`, `terrain.rs` | collision, characters, contacts, joints, paths and terrain |
| Appearance | `render/`, `*.wgsl`, `model.rs`, `textures.rs`, `cooked.rs`, `lod.rs`, `files.rs`, `surface.rs`, `effect.rs`, `beam.rs`, `light.rs`, `lines.rs`, `text.rs` | scene, shadows, models, animation, files, own shaders, light and text |
| Observation | `describe.rs`, `live.rs`, `watch.rs`, `testing.rs` | what the camera sees and hears, live changes and tests |
| Player | `input.rs`, `gamepad.rs`, `ui.rs`, `window.rs`, `audio.rs`, `crash.rs` | keys, mouse, controller, menus, window, sound and failure log |
| Tool | `crates/tool` | MCP server and command line: create, run, look, test and package |
| Demo | `crates/demo` | small game, also used by the tool's tests |
| Verification | `ci/`, `.github/` | real window on Linux and the choice of what CI runs |
| AI benchmark | `bench/` | game requests with automatic grading, to measure an agent |

## Flows

1. `Game` receives the game's components, the initial setup and the functions of each step. `run` opens the window or, when the tool starts it, answers requests in JSON, one per line.
2. Each step runs the stages in this order: input, game functions, paths, physics, after, animation and sound. There are 60 per second, without reading the clock, so the same input gives the same result.
3. The window and the tool feed the same input code. What the tool tests through text is what the player does.
4. Drawing only reads the world. Without a window it writes an image when asked, and the rest works with no GPU nor sound device.
5. After a code change, the tool rebuilds and replays the recorded input up to the same point.

## Evolution

A rule specific to one game does not go into the engine. A missing capability is handled as a general change, with an acceptance criterion. The next steps are in the [roadmap](roadmap.md).
