# 0017 — Per entity colliders and kinematic control

> **Implementation status:** First kinematic slice integrated. ADRs [0039](0039-dynamic-bodies.md), [0048](0048-patrol.md), [0049](0049-game-logic.md) and [0050](0050-actor-movement.md) added dynamic bodies, patrol, per object triggers, falling and jumping.

Kinematic control integrated in #37. Complements ADRs 0015 and 0016.

## Decision and library

The isolated study in `tools/physics-spike` compared Parry and Rapier with the same synthetic geometry, on Windows and Linux. Parry solved queries, but does not provide character control alone. Using the existing Rapier controller avoids writing a solver for sliding and ramps. The direct dependency is Rapier only, with commit and features pinned; Parry is transitive, pinned at the same revision as the study. Avian was a reference for schedule and events, without importing Bevy. No FFI, viewer, rigid bodies, change of wgpu/winit or of CLE's math library.

Rapier Apache-2.0 `475caa3ff4646fd9a796b67d14116256f4962bc7`; Parry Apache-2.0 `b3c3584ce9be9bf6edb821fd7548b817087131ff`. The features are dim3/f32/std/enhanced-determinism, without parallel/serialization/debug render. The previous lockfile was kept when resolving the new dependencies. The minimum toolchain declared by transitives is at least Rust 1.90, without claiming an executed MSRV. There is no dependency with native links in this cut; personal performance and memory stay in private evidence. Admission quotas are estimates, not RSS/VRAM.

## Data and ownership contract

`state.physics` is optional: actor (entity ID), speed_m_s between 0.001 and 600, and colliders (1..32). Each collider declares entity, kind static/kinematic/sensor and shape box/sphere/capsule. Shapes use half_extents_m, radius_m and half_height_m (capsule: half height of the segment, without hemispheres). Local `offset_m` defaults to zero; enabled defaults to true, group to 1 and mask to u32::MAX. Each pair must satisfy both filters. The entity must exist and be unique in the list. There is a single enabled kinematic actor. A shared mesh does not share a collider, and an entity without a collider can be walked through.

Common unit: meters, Y up, fixed tick 1/60 s. The pose uses the authored Transform. Rotation applies X, then Y, then Z, like the shader; the adapter converts arrays to the backend's math type. Positive uniform scale is converted into shapes and offset; non uniform scale is rejected. Converted dimensions are up to 100 m and converted offset up to 100 m per axis. The authored origin stays within +/-1000 m. A collider may extend beyond that range through offset or radius: the boundary controls the entity origin.

The controller receives the direction held by game.step, displacement speed/60 and a fixed vertical probe of 0.003 m per tick for contact with floor or ramp. This probe is not gravity or rigid dynamics. There is no acceleration, mass, jump or rotation during simulation. Contact has a 0.001 m offset; test tolerance 0.002 m. Initial penetration into a solid beyond the tolerance is rejected before the run starts; sensors may overlap initially.

Rapier's penetration recovery is applied to the candidate pose before publication. It fixes residual overlaps, such as the nearly tangent contact with the floor. Contact records keep describing sweep impacts, which include point and distance.

The requested displacement respects the origin boundary. If reprojection on a ramp produces an origin beyond the limit, discard that tick's whole movement, keep the previous pose and publish world_boundary. Do not clamp the pose through a solid. Obstacles are static in this cut. Only the physics phase writes the transient actor's pose; the authored scene stays still. Optional composition with program is defined in ADR 0018, preserving visual move_to as an explicit teleport and exclusive ownership of poses with a collider. Rules and the old walking controller stay separate.

## Events, reset and safety

Text IDs are mapped to internal handles; no Rapier index or handle enters the protocol. Scene revision and run_id keep invalidating old operations. Reset restores pose, tick, sensors and increments the history generation. Physics data is persisted in the authoring snapshot, but not the world or internal handles.

Per tick: validate progress and input -> compute control -> apply pose -> contacts ordered by ID -> sensors -> history -> presentation. Contact publishes entity/other, the obstacle's world normal, world point_m and distance_m to the impact on the matching cast segment; the last is not time since the start of the tick. The witness1/normal1 of Rapier's QueryPipeline are already in world space. Sensors use segments of the controller's effective path, including before and after sliding; crossing a sensor entirely produces enter and exit in the same tick, without blocking. Physical events are distinct from declarative signal.

The last batch envelope keeps up to 128 records, with explicit events_dropped. The cursor history keeps the 1024 quota and the loss policy of ADR 0016, with kinds physics and physics_move. Physical contacts have a typed payload with kind contact/sensor_enter/sensor_exit/world_boundary. No event query advances the world or plays audio. No IO, GPU, window or audio device in headless execution.

Admission charges a fixed reserve and an estimate per collider in the existing budget, besides the limit of 32. JSON and IDs are validated before creation. An invalid change publishes no scene; invalid steps and a stale run_id do not change the pose. No native asset import: shapes are primitive data and the catalog's WASM boundary remains.

## Verification and migration

The synthetic kinematic project, the unit tests and `tools/verify-physics.py` prove a collider independent of material, camera and mesh, high speed, swept sensors, reset, invalid input, roles and the same history with held inputs in batches of 1/2/60. The script copies binary and content outside the checkout and offers a Vulkan option with capture, visible movement and pixels restored on reset. Existing jobs run the proofs; that does not prove a physical GPU or real audio.

Optional field in the then current contract: earlier projects stay valid; old binaries explicitly reject a project that uses physics. Do not convert terrain automatically: 60000 old units correspond to 1 m, but the old point and a body with volume behave differently. Replays and the Switches/Inspection projects remain gates. This delivery is kinematic control with 3D collision, not full rigid physics or a production engine.
