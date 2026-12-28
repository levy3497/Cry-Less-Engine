# ADR 0059 — Impulse action

> **Implementation status:** Proposal together with the code; rules in the [scene reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#gatilhos-condições-e-temporizador).

- Extends [ADR 0039](0039-dynamic-bodies.md).

## Context

A dynamic body only moved if the actor pushed it. There was no kick, throw or explosion.

## Decision

- The action gains `impulse: [object, [x, y, z]]`, in newton seconds, applied once at the center of mass.
- The object needs a `dynamic` collider; each axis ranges from −10000 to 10000.
- It applies on the physics step after the action's tick. An absent object ignores the impulse.
- Key, trigger, timer and `timeline` may ask for it.

## Migration

Optional field; current scenes do not change. An earlier binary refuses scenes with the field.

## Alternatives considered

- Set velocity: ignores mass, which the scene already declares.
- Impulse with application point or torque: no consumer.

## Criterion

The box moves only after the action, the same in batches of 1 and 60 ticks, and returns to place on restart. A target that is not dynamic is refused.
