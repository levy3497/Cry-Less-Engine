# ADR 0058 — Ray query

> **Implementation status:** Proposal together with the code.

- Extends [ADR 0017](0017-entity-colliders.md).

## Context

An agent does not know whether there is a wall between two points without walking there. The `run.describe` projection ignores occlusion and is not physics.

## Decision

- `game.ray` takes `run_id`, `from`, `to` and optional `ignore` and returns the first solid collider of the segment (`entity`, `distance_m`, `point_m`) or `null`, with the queried `step`.
- Sensors, disabled bodies and absent objects do not block. A segment starting inside a body hits it at 0.
- Optional `radius_m`, from 0.01 to 10, sweeps a sphere: serves to know whether a body fits through. `distance_m` and `point_m` become those of the sphere center at contact.
- Read only: does not advance time or generate events. The `group` and `mask` filters do not apply.
- Points up to 1000 m from the origin and different from each other; a scene without `physics` answers `no_physics`.

## Migration

New operation. No existing contract changes. An earlier binary refuses it as an invalid request.

## Alternatives considered

- Ray inside a program (line of sight condition): one more declarative rule, with no case asking yet.
- Return all hit bodies or face normal: no consumer.
- Box or capsule sweep: the sphere covers the passage question.

## Criterion

Goes through the sensor, stops at the wall, hits the body behind when the wall disappears, without changing the step.
