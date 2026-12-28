# ADR 0049 — Per object triggers, conditions and timer

> **Implementation status:** Integrated; sensor exit and cancel come in [0051](0051-exit-and-cancel.md); the trigger, condition and timer rules are in the [scene reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#gatilhos-condições-e-temporizador).

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0016](0016-simulation-events.md) and [ADR 0026](0026-timeline-camera.md).

## Context

Only the actor fired triggers: a box did not press a plate and an enemy did not interact with objects. Counters only had "at least", without else, and nothing happened some time after an event.

## Decision

- The trigger gains `by`, the list of objects that fire it. Omitted, it is the actor, as before.
- The `sensor_enter`/`sensor_exit` record of those objects uses `entity` for who entered. Only pairs named in `by` are checked, at each tick's position and on the straight path from the previous one.
- The action gains `equals`, `below`, `otherwise` (alternative action, without cycles) and `after: [ticks, action]`.
- One timer per scheduled action; asking again restarts it. Counting uses the fixed step and is zeroed on restart.

## Migration

Old scenes do not change. The `timer_action` event and the `timers` report key appear, only for those using `after`. Readers of `sensor_enter` must not assume `entity` is the actor.

## Alternatives considered

- Every object fires every trigger: would change current scenes, and floor or a wall would enter sensors.
- `if`/`else` blocks with action lists: more expressive, but a language. Left for scripting.
- Accumulated timers: the queue would grow without limit with repeated events.

## Consequences

The straight path may miss the curve of a very fast patrol. There is no action on sensor exit (the plate does not "release"), no separate "greater than" condition (`at_least` with value plus one), no "or" between conditions, nor timer cancel.

## Criterion

A pushed box and a patrol fire a sensor the actor does not touch; without `by`, nothing happens. A counter chooses between the action and `otherwise`; the scheduled action does not run one tick early. Tests in `src/simulation/systems.rs`.
