# 0039 — Dynamic bodies

> **Implementation status:** First slice integrated. Optional gravity and jump of the actor are handled in [0050](0050-actor-movement.md).

Original status: Proposal, 2026-12-22. First slice implemented.

## Context

`physics` accepts a single kinematic actor and the rest is static or sensor. Pushing a box asks for dynamic bodies.

## Spike

The initial study used four boxes, a floor and a pushing actor, in a fixed tick sequence with Rapier. The versioned Crates and physics proofs are the current reproducible reference.

- Same result, bit for bit, in two processes, in batches of 1 and 60 ticks and in debug and release builds.
- Inserting bodies in another order changes the result.
- A box leaving the floor falls forever.

Not covered: Linux, another architecture, tall stacks, repetition after reset.

## Proposed decision

First slice: dynamic bodies pushed by the current actor. Several controlled actors are another slice.

- `kind: "dynamic"` in `physics.colliders`, with optional `mass_kg` from 0.1 to 1000.
- At most 16 dynamic bodies, within the 32 colliders.
- Fixed gravity of 9.81 m/s² on dynamics only. The actor stays kinematic.
- Bodies enter the world in entity ID order, never in file order.
- Tick order: move the actor, apply contact impulses, one Rapier step, sensors, history, presentation.
- A body whose origin passes ±1000 m is turned off on the tick, stays where it was and publishes `world_boundary`.
- Reset recreates the world from the scene, so as not to inherit solver caches.
- `move_to` stays forbidden on an entity with a collider.

## Replay

The report gains `bodies`, with position and rotation per entity, only when there is a dynamic body. Projects without `dynamic` do not change. Repetition holds for the same binary and platform; across platforms only after verified in CI.

## Acceptance

- Pushing a box and repeating in another process gives the same report.
- Changing the order of colliders in the file does not change the result.
- Reset and repeat gives the same result.
- Refusals: 17 dynamic bodies, invalid shape, mass out of limit, initial penetration.
- A body leaving the world is turned off and recorded.

## Alternatives

Pushing boxes with own rules, without the solver, avoids the determinism dependency, but does no falling or stacking. Making the actor a dynamic body changes the control that already works.

## How it turned out

- Default mass of 10 kg. The actor pushes with a fixed 80 kg.
- Bodies do not sleep and use continuous detection.
- A dynamic body must be enabled and may not start inside another solid.
- Sensors still react only to the actor.
- `bodies` carries `entity`, `position_m`, `rotation_degrees` and `active`, in ID order.
- With dynamic bodies, the world does not run the collision only pass after the step: in the pinned Rapier it consumes changes without telling the solver.

Example: [crates](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/examples/projects/crates/README.md). `tools/verify-physics.py` repeats the push across processes, with different batches and collider order.
