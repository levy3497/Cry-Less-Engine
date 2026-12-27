# ADR 0052 — Friction and restitution

> **Implementation status:** Proposal together with the code; rules in the [scene reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md).

- Extends [ADR 0039](0039-dynamic-bodies.md).

## Context

Every body had the same friction and none bounced. Ice, rubber or a ball could not be made.

## Decision

Optional `friction` (0 to 2) and `restitution` (0 to 1) on `static` and `dynamic` colliders, also in models. Omitted, the Rapier defaults already in use apply (0.5 and 0), with the average of both sides on contact. The kinematic actor and sensors do not accept them.

## Migration

Current scenes do not change. An earlier binary refuses the new fields.

## Alternatives considered

- Named physical materials: one more indirection with no case asking.
- Configurable combine rule: waits until the average is not enough.

## Criterion

A box with restitution bounces; without it, not. On a 20 degree ramp, the box stays with the default and slides without friction. Out of range values are refused.
