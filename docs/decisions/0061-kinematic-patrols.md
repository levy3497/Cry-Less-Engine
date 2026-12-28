# ADR 0061 — Solid patrol

> **Implementation status:** Proposal together with the code.

- Extends [ADR 0048](0048-patrol.md) and [ADR 0017](0017-entity-colliders.md).

## Context

Only sensors patrolled. There was no platform, elevator or door moving by itself.

## Decision

- An object of `physics.patrols` accepts a `kinematic` collider. Besides the actor, only a patrolled object may be `kinematic`.
- Each tick it moves before the actor. If the actor was on top or ends up inside it, the actor gets the same displacement, as far as other solids allow.
- Dynamic bodies in the way are pushed by the contact solver.
- Position stays a function of the tick only.

## Known limits

- Boxes resting on the platform are not carried.
- There is no crushing: an actor pressed against a wall stays overlapped.

## Migration

Existing scenes do not change: `kinematic` besides the actor was refused. An earlier binary refuses the scene.

## Criterion

The platform carries the actor, the block pushes it, the result is independent of batch size and restart returns to the beginning.
