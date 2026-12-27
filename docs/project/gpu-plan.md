# Plan: moving work to the graphics card

Proposal. Nothing here is a current contract. It details the crowd item of the [roadmap](roadmap.md). Stages 0 to 4 are done, and so is the culling part of stage 5.

## Starting point

| Work, every frame | Where | Grows with |
| --- | --- | --- |
| Bone matrices of each new pose (`model.rs`) | processor | poses × bones |
| Vertices of each new pose (`skin.wgsl`) | card | poses × vertices |
| Instance list built whole, with what camera and shadows see | processor | objects |
| Upload of the instances that changed | processor | changes |
| Particle emitters; each particle belongs to the card | processor | emitters |
| `Beam` | processor | how many there are |
| Lamps reaching each part of the screen (`render/tiles.rs`) | processor | lamps |
| `atmosphere` sky, when the sun changes (`render/air.rs`) | processor | image size |
| Light probes, drawing, shadows, image effects | card | pixels and triangles |

`skin.wgsl` and `cull.wgsl` are the compute shaders. Compute is part of what Vulkan and DX12 have on any card the engine accepts, so there is no old fallback path.

## Rules for every stage

- The card only draws. Physics, paths, game rules, `describe`, queries and saved files stay on the processor, and **nothing returns from the card to the game state**.
- The same scene gives the same image on the same machine. Across cards, comparison has a tolerance.
- The new work replaces the old in drawing; it does not become a game option. The pose on the processor remains for whoever reads triangles.
- Each stage only starts if measurement shows it matters, and only goes in if it is faster on a weak PC. If not, the result is recorded and it stays out.
- Measurements from someone's machine are not published. The repository keeps counts (equal on any machine) and the test that measures.

## Stage 0: measure (done)

`a_heavy_scene_is_counted_and_timed`, in `render/mod.rs`: 50 models in different poses, 2000 boxes, 100 lamps and a particle emitter. It counts three frames (the first, one where every model moves and a still one) and shows the times of scene building and of the whole frame. The counts show in the CI log; to also see the times:

```text
cargo test -p cryless-engine --release --locked a_heavy_scene -- --ignored --nocapture
```

Before stages 1 to 4, in CI:

| Frame | Poses | Vertices computed on processor | Pose bytes uploaded | Instances uploaded | Draw calls |
| --- | --- | --- | --- | --- | --- |
| First | 50 | 63000 | 4377600 | 4050 | 158 |
| All models move | 50 | 63000 | 4377600 | 4050 | 158 |
| Still | 0 | 0 | 0 | 4050 | 158 |

After them:

| Frame | Poses | Vertices computed on card | Pose bytes uploaded | Instances uploaded | Draw calls |
| --- | --- | --- | --- | --- | --- |
| First | 50 | 63000 | 11200 | 2050 | 157 |
| All models move | 50 | 63000 | 11200 | 0 | 157 |
| Still | 0 | 0 | 0 | 0 | 157 |
| One box moves | 0 | 0 | 0 | 1 | 157 |

The times on a weak PC were not measured.

The original request:

- An ignored test that builds a heavy scene (many animated models in different poses, many objects, particles) and measures scene building and the whole frame separately. `skin_time` already measures the pose.
- Counts in text: poses computed, vertices computed, instances uploaded and draw calls.
- **Acceptance:** the same scene gives the same counts in two runs, and there is a "before" number for each stage below.

## Stage 1: indices in models (done)

The indices of all parts and levels are sent once per model, followed by the same ones with flipped triangles.

Draw models with an index buffer instead of expanded triangles. Mirrored parts use a second list, with flipped triangles. No new shader, it already reduces processor work and is what stage 2 needs.

- **Changes:** `render/scene.rs` (`Mesh`, `Posed`), drawing in `render/mod.rs` and shadows.
- **Acceptance:** same image; fewer bytes uploaded per pose.

## Stage 2: vertex pose on the card (done)

The sphere of each pose comes from one box per bone and may be a little larger than the exact one. Near a limit, a model may count as visible, or change level of detail, a little before or after what it used to. `describe` and drawing use the same sphere.

A compute shader moves the vertices **once per pose and per frame** and writes a buffer that every pass uses, in the current format. The processor only computes the bone matrices.

Chosen over moving vertices in the vertex shader because the camera, each cascade and each lamp face would repeat the calculation, which weighs on a weak card, and because the drawing shaders do not change.

- **Goes in:** rest vertices, joints and weights, sent once per part; bone matrices and normal matrices (non uniform scale), per pose.
- **Care:**
  - The radius and center of each pose, used in culling and shadows, came from the finished vertices. They now come from a radius per bone, computed on load. The radius may be larger than real, never smaller.
  - The normal of bones that cancel out uses the strongest bone, as before.
  - `pose_rate` and sharing a pose between models remain.
  - An adapter without compute shaders must give a clear error or keep the old path; check which are supported first.
- **Acceptance:** on each model in `fixtures`, card positions equal to processor ones within a small tolerance (read back **only in the test**); image and shadows with no visible difference; identical `describe`.

## Stage 3: stop redoing what did not change (upload done)

The instance buffer is kept, and only what differs from the previous frame goes to the card. The list is still built whole on the processor and compared: avoiding that with `changes.rs` waits until measurement shows that building weighs.

Before moving to the card, do not repeat: instances of still objects stay in a kept buffer, and only what changed is rewritten (`changes.rs` already marks changes).

- **Acceptance:** in a still scene, no instance is resent; moving one object resends only its own; identical image.

## Stage 4: particles on the card (done)

Each emitter is one draw call. Creation order and the limit of 2000 per emitter remain.

The position of each particle is already a calculation from emitter, step and number alone. The vertex shader can do it from the instance number. The draw of randomness becomes a 32 bit integer hash: particle drawings change once, with no compatibility to keep.

- **Acceptance:** processor work does not grow with the number of particles; two runs give the same image. `Beam` stays on the processor until some measurement asks.

## Stage 5: culling and lamps by compute (culling done by maintainer decision)

The measurement below showed no gain in the culling calculation, and the maintainer decided to bring culling over anyway. **The time with it has not been measured yet, nor on a weak PC.** Lamps stay on the processor.

With 1000 shapes or more, `cull.wgsl` picks the instances the camera and the three cascades see, in the same order as before, and drawing is indirect: one call per mesh and texture in each pass. The list no longer changes order when the camera moves, so nothing is resent because of that. With fewer shapes, in lamp shadows, in probes or on a card without `INDIRECT_FIRST_INSTANCE`, the processor does the picking. `describe` always counts by the processor's calculation. There is no culling of what is hidden behind something else.

What measurement said:

`choosing_time`, in `render/mod.rs`, measures with up to 16000 objects and up to 1600 lamps. Choosing what is seen and which lamps reach each part of the screen is a tiny fraction of the frame: moving that to the card would not make it faster. What weighed was building the instance list, which looked up each object by id several times per frame. Now components are read in blocks, without lookup by id, also in `World::each`; the list's memory carries from one frame to the next, since asking for new memory cost more than filling it; and with `World::multithread` shapes are split across cores when there are many. If the list weighs again, the next step is not to rebuild it whole (stage 3).

```text
cargo test -p cryless-engine --release --locked --lib choosing_time -- --ignored --nocapture
```

The proposal was:

Only with thousands of objects or hundreds of lamps in the stage 0 measurement: a compute shader picks what the camera sees (indirect drawing) and which lamps reach each part of the screen.

- **Acceptance:** same image; `describe` keeps counting drawn and culled by the processor's calculation.

## Outside this plan

- Physics, navigation and game rules on the card: would break replay.
- Sky on the card: only if a game animates the sun and measurement shows the cost.
- Ray tracing.

## Prompt to execute

Paste to an agent, at the repository root:

```text
Read AGENTS.md, CONTRIBUTING.md and docs/project/gpu-plan.md.

Execute the FIRST stage of the plan not yet in origin/next, and only that one.

- Own branch and worktree, from origin/next. PR against next.
- Before changing code, measure what the stage wants to improve. Without a gain
  on a weak PC, do not change drawing: report and stop.
- The card only draws. Nothing returns from it to the game state. describe,
  physics, queries and save stay on the processor.
- Same scene, same image. Compare the image before and after.
- Reuse what exists. No new game option, no duplicate path beyond what tests
  and queries need.
- Heavy tests stay in CI; here, format, build with clippy -D warnings (with and
  without cryless-engine/effects) and run only what the stage demands.
- Do not publish paths, personal data, raw logs or machine measurements.
- In the PR: what changed, counts before and after, what was not verified.
  Update docs/project/gpu-plan.md marking the stage.
```
