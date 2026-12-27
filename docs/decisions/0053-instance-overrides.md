# ADR 0053 — Per model instance override

> **Implementation status:** Proposal together with the code; rules in the [scene reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#modelos-reusáveis).

- Extends [ADR 0041](0041-reusable-models.md), which postponed per instance overrides.

## Context

A fixed or heavier box among several equal ones required another model. The finish could already be swapped by `environment.assignments`; the collider could not.

## Decision

A collider in `physics.colliders` with the ID of an object with `model` replaces the model's collider, entirely. Before, the scene was refused for a repeated collider. The mesh still comes only from the model.

## Migration

No new field; scenes accepted before do not change. An earlier binary refuses the scene with the override.

## Alternatives considered

- Merge field by field: would require a second collider format, all optional.
- Allow `mesh` on the object: another shape is another model.

## Criterion

Overriding one instance does not change the others, and the override persists on save and reopen.
