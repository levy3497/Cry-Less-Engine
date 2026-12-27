# ADR 0045 — Creating and removing objects in the game

> **Implementation status:** Integrated; creation and removal refer to entities predeclared in the scene.

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0044](0044-counters-and-conditions.md).

## Context

A picked up key needs to disappear and come back on restart. A door needs to get out of the way.

## Decision

- Action `remove: ["id"]` takes objects out of the game: not drawn, no collision, no sensing. `create: ["id"]` returns them. A dynamic body returns at the declared place, still.
- `program.absent` lists the objects that start outside.
- Only objects declared in `objects`. The actor never leaves. Up to 64 per list.
- Restarting returns to the declared state. `run.describe` does not list what is outside; the report carries `absent`.
- Physics applies the change on the step after the action.

## Alternatives considered

- Instantiate models at run time: no known limit for drawing, physics and replay. Declaring the object and creating it later covers keys, doors and enemies.
- Move far away with `move_to`: does not apply to objects with a collider.

## Consequences

- Objects outside still count in the budget and the 32 colliders.
- An object created on top of the actor or a box is pushed by physics, without refusal.
- Old projects do not change.

## Criterion

The key disappears when picked up and returns on restart; the removed wall lets through and the created one blocks again.
