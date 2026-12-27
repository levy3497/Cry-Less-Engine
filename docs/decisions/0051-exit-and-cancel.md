# ADR 0051 — Sensor exit and timer cancel

> **Implementation status:** Proposal together with the code; rules in the [scene reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#gatilhos-condições-e-temporizador).

- Extends [ADR 0049](0049-game-logic.md).

## Context

A plate did not "release": the trigger only acted on entry. And a scheduled timer could not be disarmed.

## Decision

- The trigger gains `exit`, an action run when one of the `by` objects (or the actor) leaves the sensor. A trigger may have only `exit`.
- The action gains `cancel`, the name of the action whose timer is discarded, before its own `after`.
- Entries and exits follow physics order in the tick, before timers.
- `exit` is per object, like entry. Removing the object or the sensor is not an exit.

## Migration

Optional fields; current scenes do not change. The exit action records the same `trigger_action` event. An earlier binary refuses scenes with the new fields.

## Alternatives considered

- A separate trigger with `on: "exit"`: would repeat the sensor and object pair, unique today.
- Fire `exit` only when the sensor empties: asymmetric with entry; a counter solves it.

## Criterion

Crossing the plate arms and disarms the timer, in batches of 1, 2 and 60 ticks. Without `exit`, the timer fires. A nonexistent name is refused.
