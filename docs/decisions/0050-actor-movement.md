# ADR 0050 — Actor falling, jumping and diagonal

> **Implementation status:** Integrated; movement options are explicit and do not change existing scene defaults.

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0017](0017-entity-colliders.md).

## Context

The actor only walked on one axis at a time, held to a 3 mm per step floor probe. It did not fall or jump.

## Decision

Three options in `physics`, all absent by default:

- `gravity_m_s2` (0.1 to 100): the actor accumulates vertical speed, limited to 100 m/s. On the ground the same probe as before applies; a ceiling zeroes the rise.
- `jump_m_s` (0.1 to 100, requires gravity): initial jump speed. The request applies only to the next step and only with the actor supported; in the air it is discarded.
- `diagonal`: two directions together, with magnitude `speed_m_s`. Without the option, the horizontal axis applies, as before.

`game.step` accepts directions `WA`, `WD`, `SA`, `SD` and `jump`. On the keyboard, Space jumps, unless the project binds `Space` to an action. With gravity, the report carries `grounded` and `vertical_speed_m_s`.

## Alternatives considered

- Actor as dynamic body: would lose kinematic control of ramps and obstacles.
- Gravity always on: would change existing scenes.
- Jump as a program action: would mix movement with game rule.

## Consequences

- Scenes without the options do not change.
- No double jump, ledge tolerance or variable jump height.
- The follow camera also goes up and down.
- Without ground, the actor stops at the world limit (y = -1000).
- The scene without physics (`walk`) stays without diagonal.

## Criterion

The actor falls from a ledge, jumps from the ground and not in the air, and the same sequence repeats the same positions. Without the options, nothing changes.
