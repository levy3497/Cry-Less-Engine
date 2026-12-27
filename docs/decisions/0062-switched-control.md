# ADR 0062 — Control switched between actors

> **Implementation status:** Proposal together with the code; switched control chosen by the maintainer.

- Extends [ADR 0017](0017-entity-colliders.md), [ADR 0049](0049-game-logic.md) and [ADR 0050](0050-actor-movement.md).

## Context

There was a single actor. Character switching games and single player cooperative puzzles need more.

## Decision

- The action gains `control: "object"`. The target needs an enabled `kinematic` collider, without patrol, and cannot be removed from the scene.
- `physics.actor` remains who starts and who returns on restart.
- The switch applies from the next tick. Input, jump, triggers without `by`, the report's `object` and the follow camera pass to the new actor, with the same framing.
- Whoever waits stays where it stopped, as a solid obstacle. Each keeps the sensors it is in, without repeating entry or exit on return.

## Known limits

- A waiting actor does not fall, is not carried by platforms and fires no triggers.

## Migration

Optional field; existing scenes do not change. An earlier binary refuses the scene.

## Alternatives considered

- Simultaneous actors with their own inputs: changes the `game.step` contract, with no consumer.

## Criterion

After the switch only the new actor moves and fires triggers, the previous one stays in place, and restart returns input to the first. A non kinematic target is refused.
