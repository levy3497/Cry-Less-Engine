# Dissection and optimization plan

Proposal, on `next` at `206379a`. It came from reading the code: **nothing here was measured or reproduced**. A "spike" is a frame much more expensive than its neighbors. What [the card plan](gpu-plan.md) already did and measured still holds.

**Snapshot warning:** this is a picture of that commit. Several findings have been addressed since (for example the failure log, `opt-level` for dependencies, sound streaming, compressed textures, render scale and physics saved in games). Check the code before acting on any line.

## Diagnosis

The problem belongs to the whole engine, from the double click to the last frame. Four causes repeat in almost every part:

1. **No ceiling.** Lamps, probes, textures, sounds, rays and threads grow with content, with no limit or warning.
2. **All in one queue.** Loading, uploading to the card, baking light, redoing paths and saving wait on the game thread.
3. **All over again.** Scene, lists, copies and buffers are redone even without change.
4. **Silent failure.** What goes wrong closes the game without saying what.

## 1. The game dies without a word

| # | Finding | Where |
| --- | --- | --- |
| F1 | **The finished game has no console.** Errors and panics go to an output the player does not see: the window closes, or never opens. No file log | `crates/tool/template/main.rs`, `lib.rs`, `run` |
| F2 | The card is requested with the default `wgpu` limits, with no plan B with fewer. Only Vulkan and DX12 | `render/mod.rs`, `Renderer::new`; `Cargo.toml` |
| F3 | Running out of video memory or an invalid resource brings the game down: no handling of card errors, only of a lost card | `window.rs` |
| F4 | A GLB texture's size is not checked. One larger than the card accepts brings the game down (a loose PNG is checked) | `model.rs`, `load`; `render/mod.rs`, `upload` |
| F5 | A missing or broken file in `resources/` is a panic | `files.rs`, `finish_loading` |
| F6 | The card is requested without preferring the high performance one | `window.rs` |

## 2. Starting the game

| # | Finding | Where |
| --- | --- | --- |
| I1 | **`setup` runs before the window exists.** All loading asked there happens with nothing on screen, and there is no way to show a loading screen | `lib.rs`, `setup`; `window.rs` |
| I2 | One thread per file, without limit; `finish_loading` stops the game until the last one | `files.rs` |
| I3 | Models and images only go to the card on first appearance, and smaller levels are made on the processor, with a power per channel | `render/mod.rs`, `textures`; `textures.rs` |
| I4 | Shaders are assembled and compiled at opening or first use, with no cache between runs | `render/mod.rs` |

## 3. Memory

| # | Finding | Where |
| --- | --- | --- |
| M1 | Textures go uncompressed, and the decoded copy of each model and image also stays in main memory | `model.rs`; `render/mod.rs`, `upload` |
| M2 | Sounds and music are decoded whole; no streaming. Minutes of music are tens of MB each | `audio.rs`, `load` |
| M3 | Effect images only have full size when the effect that uses them is on; with `antialias` at maximum they are still large | `render/post.rs` |
| M4 | No visible memory total nor automatic disposal of what is unused | |

## 4. Game logic: the interface itself costs

| # | Finding | Where |
| --- | --- | --- |
| L1 | `get` and `each` return copies; `each` allocates and sorts on every call. Normal use is copy, change and write | `lib.rs` |
| L2 | `find` walks **all** objects and copies component by component | `lib.rs`, `find` |
| L3 | `ray` and `sweep` tested every collider; now far solids drop out through the physics tree. Walkers and bodies are still tested one by one | `physics.rs`, `ray` |
| L4 | Each walker is moved in sequence and switches body type twice per step; `light_crowd`, which avoids it, comes off | `physics.rs`, `walk` |
| L5 | With followers, when a solid or terrain is written, all are copied and the floor is redone in the same step. Without a write, nothing is read; physics follows the same mark | `navigation.rs`, `step`, `solids` |

## 5. Saving

| # | Finding | Where |
| --- | --- | --- |
| G1 | In the window, the step writes the file and goes on; disk confirmation and rename run in the background. A failure there shows in `save_error` some steps later | `save.rs`, `put` |
| G2 | Each value is written and read back to check, twice the work | `save.rs`, `Codec` |
| G3 | Options are serialized every step to compare. Dragging a volume control writes to disk every step | `save.rs`, `keep_options` |

## 6. Frame

### Pacing and building

| # | Finding | Where |
| --- | --- | --- |
| R1 | **No interpolation between steps.** Logic runs at 60 Hz and the screen shows the last step: it stutters even at high FPS | `window.rs` |
| R2 | A slow frame runs up to 8 steps and gets slower | `window.rs`, `MAX_CATCH_UP` |
| R3 | Step, preparation and drawing in a queue by default (`multithread` off) | `window.rs` |
| D1 | **In development, `wgpu`, `naga`, `egui`, `winit` and `kira` are unoptimized**, and `cle start` uses that build unless `release` is asked | `crates/tool/src/project.rs` |
| D2 | In that build `wgpu` turns validation on by default | `window.rs` |
| D3 | The player's version ships with light LTO and `codegen-units = 1`; the `pack` build takes longer | `crates/tool/src/pack.rs` |

### Processor

| # | Finding | Where |
| --- | --- | --- |
| C1 | The draw list is built whole every frame and compared afterwards | `render/scene.rs` |
| C2 | Each character animated on its own time gets, every step, a skeleton, a bind group and a dispatch; the card buffer now comes from a pose that left | `render/mod.rs`, `meshes` |
| C3 | New buffers and groups every frame (lights, shadows, decals, particles, bones, culling) | `render/mod.rs`, `paint` |
| C4 | Each pass walks the instances and allocates lists | `render/mod.rs`, `objects` |
| C5 | Models only join in one draw in the same pose: an animated crowd is one draw per part, per character, in each pass | `render/scene.rs` |
| C6 | Menus are triangulated every frame | `ui.rs` |

### Card

| # | Finding | Where |
| --- | --- | --- |
| P1 | **Each shadowed lamp draws the scene 6 times**, without per face culling. With 16 lamps that is 96 passes | `render/mod.rs`, `paint` |
| P2 | The 16 with shadows are the first created, even if far or off screen | `render/shadow.rs` |
| P3 | Shadows are redone every frame, with everything still | same |
| P4 | No depth pass nor occlusion: what is hidden is drawn and lit | `render/mod.rs` |
| P5 | A single shader for everything; the lamp list ignores depth | `render.wgsl`, `render/tiles.rs` |
| P6 | Shafts: 32 samples per pixel, each with up to 2 shadow reads (at the cascade seam) | `render.wgsl`, `aired` |
| P7 | Up to about 16 full screen passes in effects | `render/post.rs` |
| P8 | No scale below 100%. No LOD unless the game turns on `detail` | `render/mod.rs` |

### Spikes

| # | Finding | Where |
| --- | --- | --- |
| S1 | With `Probes`, a second scene is built to know whether something changed; in the window, once every 15 frames | `render/probes.rs` |
| S2 | **If it changed, probes are redone in that same frame:** up to 256, 6 faces, 3 bounces | same |
| S3 | The `atmosphere` sky is computed on the processor when the sun moves | `render/air.rs` |
| S4 | A decal with a new image redoes the whole set | `render/decals.rs` |

## 7. The game maker's work

| # | Finding | Where |
| --- | --- | --- |
| T1 | `cle profile` measures the step by stage and one frame only: it does not separate card passes, allocations or spikes, nor memory or loading | `lib.rs`, `profile` |
| T2 | Building through the tool shows no progress and has no time limit | `crates/tool/src/lib.rs`, `build` |
| T3 | `back` and `reload` replay the game from the start: the longer the session, the longer it takes | `crates/tool/src/lib.rs`, `replay` |

## The new shape

The game interface and physics stay. Four rules change, for the whole engine:

1. **Nothing fails silently.** File log, on screen warning, and a smaller alternative when the card cannot cope.
2. **Everything has a budget.** Frame, step, memory, load, lamps, rays. When it overflows, the engine lowers quality or warns, and measurement shows it.
3. **Nothing slow on the game thread.** Load, upload, light, paths and saving go in the background or in slices, landing on set steps so the game stays the same.
4. **Only redo what changed.** Scene kept on the card, shadows and lists reused, queries by what changed and what is near.

It is not rewriting the engine: each line below becomes one or more PRs that leave the game working.

## What Bevy and old games teach

Old games decided the ceiling before writing the code and made content fit in it. Bevy avoids redoing and avoids waiting. CLE needs both.

### Engineering rules

| Rule | From | In CLE | Findings |
| --- | --- | --- | --- |
| **Compute before, not while playing** | Crash computed visibility and order off the console; Quake kept what each region sees (PVS); Doom sorted the map at build time. Bevy processes assets before publishing | `cle pack` delivers textures already compressed with smaller levels, converted models, and light and paths of what is still already done | I1–I4, M1, S1–S3 |
| **Fixed ceiling, soft fall** | Crash had a polygon count per view. Doom's fixed limits teach the rest: overflowing cannot crash | Past the ceiling, the engine reduces or defers and warns. Never stops | S2, P1–P3 |
| **Slice the expensive** | The old practice of spreading work over frames | Probes, still shadows and paths: a fixed number per frame or step | S2, P1, L5 |
| **Mark instead of clearing** | Quake writes the frame number on what is visible, zeroing nothing | Buffers and lists reused with the frame mark | C3, C4 |
| **Only what changed** | Bevy's retained render world and change detection | **CLE already has change detection** (`changes.rs`), used only by the game: the engine starts following it in drawing, paths, probes and options | C1, L5, S1, G3 |
| **Ask only those nearby** | Grid and space partition | Physics already has the spatial structure, and the light crowd already uses a grid: rays and searches go through them | L3, L5 |
| **Ask and move on** | In Bevy, loading returns a handle at once and reading runs in the background | Load and upload in the background, with a loading screen. Rules never see "not arrived yet": what collides or measures is waited for at a fixed point, so the same input gives the same game | I1–I3, F5 |
| **Errors have a type and a destination** | Bevy 0.19 reports render errors with a policy per error, including recreating the renderer | Each card failure decides: recreate, reduce or exit with a recorded message | F1–F6 |
| **Optimize all dependencies in development** | Official Bevy guide | In the game template, `[profile.dev.package."*"]` with `opt-level = 3`, instead of listing one by one | D1 |
| **Measure the card and see over time** | Card timings and Tracy in Bevy | `wgpu` timestamps per pass in `cle profile`, with average and worst frame | T1 |

### Starting budget

Values to start with, to be calibrated in phase 0.3. They were not measured.

| What | Ceiling | When exceeded |
| --- | --- | --- |
| Frame at 60 Hz | 16.6 ms | `profile` points at the pass that overflowed |
| Lamp shadows redone | 4 per frame | The others use the previous image |
| Probes redone | 4 per frame | The rest waits for the next ones |
| Loading threads | cores minus 1 | Queue |
| Texture side in the package | 2048, adjustable by the game | Reduces on packaging and warns |
| Video memory | total always visible | Warning; disposal of the unused on scene change |

### What not to copy

- **GPU driven rendering and bindless resources.** By the Bevy 0.16 table, DX12 lacks the full path, and our card plan showed culling weighs little.
- **Two phase occlusion culling.** Bevy itself marks it experimental and warns it may be slower in a small scene.
- **Parallel systems without fixed order and a render graph.** They complicate and put at risk the same game for the same input.
- **PVS.** Serves a still, closed map; CLE must serve a changing scene.

Sources: [Bevy 0.16](https://bevy.org/news/bevy-0-16/), [Bevy 0.19](https://bevy.org/news/bevy-0-19/), [Bevy setup](https://bevy.org/learn/quick-start/getting-started/setup/), [Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php), [Quake renderer](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php), [Crash Bandicoot](https://all-things-andy-gavin.com/2011/02/04/making-crash-bandicoot-part-3/). Of Bevy 0.19 only the summary of the notes was read. The slicing line comes from known practice, with no checked source.

## Order

| Phase | Change | Findings | Acceptance |
| --- | --- | --- | --- |
| 0.1 | Error log and warning window; card errors handled; texture size checked; high performance card and lower limits as fallback | F1–F6 | Every failure leaves its cause; a weak card opens or explains |
| 0.2 | `opt-level = 3` on all dependencies in the game template and validation only on request | D1, D2 | The same scene draws faster in development |
| 0.3 | `cle profile` with load, memory, processor parts, card passes, allocations and spikes; three scenes | T1, all | Each finding becomes a number or is dropped |
| 1.1 | Window first, background loading with progress, fixed number of threads | I1–I4 | Something on screen right after the double click |
| 1.2 | Interpolation | R1 | Even motion at 60 and 144 Hz |
| 1.3 | Probes in slices; sky and saving off the game thread | S1–S3, G1–G3 | No spike on saving or with the sun moving |
| 1.4 | `cle pack` prepares assets: compressed, reduced textures; streamed music, effect images on demand, memory budget | M1–M4 | Memory with a known ceiling |
| 2.1 | Rays through the physics spatial structure; queries without copies; light crowd by default where it fits | L1–L5 | Cost per enemy does not grow with object count |
| 2.2 | Shadows: choose by screen, cull per face, keep the still | P1–P3 | Still scene: zero lamp shadow passes |
| 2.3 | Retained scene, following `changes.rs`, and instanced animation, reused buffers | C1–C5 | Cost follows what changed |
| 2.4 | Depth first, lights by volume, shaders by use, resolution scale and quality profiles | P4–P8 | Ready profile, without code in the game |
| 3 | Tool: build progress and return from a recorded state | T2, T3 | Going back does not depend on session length |

R2 and R3 are revisited after 1.2 and 0.3. C6 and S4 go in if measurement shows weight.

## Limits of this reading

- The weight of each finding only phase 0.3 gives. F1 explains a game that "closes by itself"; the cause of a reported closing is not known.
- The measurement of the [card plan](gpu-plan.md) showed that choosing what is seen was a tiny fraction of the frame: moving culling to the card is not a priority here.
- Changing `get` and `each` changes the game interface: 2.1 adds copy free paths and keeps the current ones.
- D1 makes the first build heavier, and already created games need the same line in `Cargo.toml`.
- Not read in depth: the inside of physics, path finding, `describe`, `modules`, parts of the shaders and CI.
