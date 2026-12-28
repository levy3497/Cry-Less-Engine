# ADR 0041 — Reusable models

> **Implementation status:** Integrated; reusable models are not subscenes with hierarchy and arbitrary overrides.

- **Original status** Proposed on 2026-12-22
- Step 2 of [ADR 0040](0040-ready-shapes.md). Extends [ADR 0039](0039-dynamic-bodies.md).

## Context

Three equal boxes repeated collider and finish in three places of the scene. An agent wrote and checked each copy.

## Decision

A `state.models` map defines `mesh`, `finish` and `collider`, all optional. The object uses `"model":"name"`. On read, the engine fills in the mesh, the finish assignment and the physical body of each instance. On write (save, `scene.state`, `scene.page`), it removes what it filled. Adding or removing an object rebuilds the derived parts.

`physics.colliders` becomes optional and lists only what the models do not give. An object with a model and its own collider at once was refused for a repeated collider; [ADR 0053](0053-instance-overrides.md) changed that.

## Alternatives considered

- Resolve the model in each consumer: renderer, physics, description and actions would have to know models.
- Allow per instance overrides: postponed here; the collider became adjustable in [ADR 0053](0053-instance-overrides.md).

## Consequences

Scenes without `models` do not change. An old binary refuses scenes with models. The actor keeps an explicit collider, since the model does not accept `kinematic` through MCP and the engine requires a single actor.

## Criterion

Three objects of one definition have three bodies. A nonexistent model, mesh or finish is refused with the field. Saving keeps the short form.
