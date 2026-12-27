# ADR 0006 — Scene local meshes

> **Implementation status:** The original fixed limits of objects and meshes were replaced by the budget of [0014](0014-scene-budget.md); ready shapes and models are in [0040](0040-ready-shapes.md) and [0041](0041-reusable-models.md).

- **Status** Accepted for the initial T5 on 2026-12-18
- Complements ADRs [0004](0004-scene-state.md) and [0005](0005-local-session.md) under the authority of [0002](0002-mvp-platform.md).

## Context

FR-03 asks for import and query by agents. The first case is loading a pyramid, drawing it twice with different transforms, querying the references, stopping, rebuilding and unloading. The operator keeps controlling the filesystem.

## Decision

Use an optional list of meshes per scene in schema 1. Each entry has an ID and triangles of XYZ positions. Omitting the reference preserves the cube. The JSON uses the existing transport and validator, without resolving paths or adding another parser. The flat face list repeats adjacent vertices, but needs no indices, optional attributes, axis conversion or external dependencies. OBJ would require choosing a subset and handling external references. glTF deserves assessment when materials or interchange justify the cost. This format serves only the [limited contract](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md).

Validation is atomic. The runtime retains geometry on the CPU to restart without disk. References are counted by scene ID on demand. Different IDs are not compared by content. Definitions without consumers stay editable in batch and take no geometry space in the buffer. The session releases the whole scene outside a run. The same ID may designate another mesh after release. There are no global identifiers nor cache between projects.

The renderer packs the referenced positions once per run and keeps object order. Draws share ranges of one buffer and the panel texture. The queue orders writes before drawing. The bind group keeps resources alive. On stopping, dropping the handles hands in flight work to wgpu. There is no manual memory recycling nor explicit per frame wait. Preparation means the renderer sent the data for use, with no certification of physical residency.

## Reassessment

Reassess when the project requires its own materials, file import or individual mesh replacement in a session. Automatic device recovery is not part of this contract.
