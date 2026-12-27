# ADR 0043 — Read and edit a part

> **Implementation status:** Integrated; the interface of that engine is in the [MCP guide](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md).

- **Original status** Proposed on 2026-12-22
- Step 4 of [ADR 0040](0040-ready-shapes.md). Extends [ADR 0009](0009-scene-revision.md).

## Context

`scene.page` already read objects without geometry, but only by list position. `scene.edit` returned the whole scene: moving an object in `reach` cost about 4.7 KB in the reply.

## Decision

- `scene.page` accepts `ids` (1 to 128) instead of `offset` and `limit`. It returns only `revision`, `scene_id` and the objects, in the requested order. A nonexistent ID returns `not_found` with `object_id`.
- `scene.edit` returns `project_id`, `scene_id`, `revision`, `changed` (added or transformed objects, in the short form), `removed` (IDs) and `camera` when the camera changes. It returns neither `state`, `assets`, `status` nor the `paged` fields.
- Object numbers come out as written (`0.1`, not the 64 bit conversion).

## Migration

Whoever read `data.state` of `scene.edit` uses `changed` and `removed`, or calls `scene.state`. `scene.state`, `scene.create` and the CLI `scene --stdin` do not change. Consumers in the repository (session and MCP tests) were adjusted.

## Alternatives considered

- A field to ask for the short reply: keeps the contract, but the agent spends more by default. The engine is alpha.
- A new `object.get` operation: one more tool in the agent's context.

## Measurement

In `reach`, through the JSON session: reading an object returns 204 bytes and moving it returns 237. Before, `scene.edit` returned the scene, like `scene.state` (4,697 bytes).

## Criterion

Move an object with `scene.page` by ID and `scene.edit`, without `scene.state`, with a reply that does not grow with the scene.
