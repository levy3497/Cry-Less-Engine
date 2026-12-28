# ADR 0040 — Short format: ready shapes

> **Implementation status:** Integrated; followed by model reuse and defaults in ADRs [0041](0041-reusable-models.md) and [0042](0042-default-values.md).

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0006](0006-scene-meshes.md).

## Context

An agent pays tokens for every byte it writes or reads. In `reach`, the scene had 33,227 bytes, almost all box triangles. `crates` had 3,561 bytes and uses the default cube. `scene.page` already reads objects without geometry and `scene.edit` already moves an object, but `scene.state` returns the whole scene.

## Decision

The short format arrives in three steps, each in one PR:

1. **Ready shapes.** A `meshes` entry may swap `triangles` for `box`, `plane` or `sphere`.
2. **Reusable models.** Drawing and collider in one definition, several instances.
3. **Omitted default values.**

This ADR fixes step 1:

```jsonl
{"id":"wall","box":[8.4,0.4,0.2]}
{"id":"ground","plane":[8,6],"center":[0,0.1,0]}
{"id":"ball","sphere":0.5,"segments":16}
```

- `box`: width, height and depth. `plane`: width and depth, facing +Y, one face only. `sphere`: radius.
- `center` is optional and defaults to the origin. `segments` only applies to `sphere`: 3 to 64, default 16.
- Sizes are above 0 up to 2000. Vertices stay within ±1000.
- The engine generates the triangles on read. Renderer, physics, budget and `scene.page` do not change.
- Saving and `scene.state` return the short form. `scene.batch` with `extend` over a shape converts it into explicit triangles.
- Scenes with `triangles` keep opening. There is no `schema` change. An old binary refuses a scene with shapes.

## Alternatives considered

- Shape directly on the object: avoids an ID, but duplicates the definition in each instance and anticipates step 2.
- Generate triangles in an external tool: the file would stay long.

## Consequences

Smaller, readable scenes. The list of shapes is closed: another shape requires changing the engine. The sphere has a simple per face texture, like any explicit mesh.

## Measurement

After step 1, `reach` has 10,511 bytes (33,227 before). In compact JSON, the state went from about 7.5 KB to 4 KB, and meshes from 3,855 to 359 bytes. To move an object, `scene.page` returns the objects (about 900 bytes in `reach`) and `scene.edit` takes the complete `transform`. Reading the whole scene with `scene.state` still costs the whole state; step 4 of the plan handles that.

## Criterion

`reach` rewritten has the same image and less than a third of the bytes. Unknown shape, zero or negative size and excess triangles are refused.
