# ADR 0042 — Omitted default values

> **Implementation status:** Integrated; preserve omitted values when reading replies and editing fields.

- **Original status** Proposed on 2026-12-22
- Step 3 of [ADR 0040](0040-ready-shapes.md).

## Context

Almost every object repeated zero rotation and unit scale, and almost every finish repeated `cast` and `receive`.

## Decision

`transform` and its three parts, `cast` and `receive` get defaults. On write, the engine omits every default value, including those of the collider. In the `transform` operation of `scene.edit`, an omitted field keeps the current value, not the default.

## Consequences

Old scenes keep opening. The reply contract changes: `scene.state`, `scene.page` and `run.state` may not bring these fields, and readers must assume the default. Saving an old scene shortens it. Camera and lights stay explicit.

## Criterion

Open, save and reopen gives the same state. Moving an object stating only `position` preserves scale and rotation.
