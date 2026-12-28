# ADR 0054 — Several base color textures per GLB

> **Implementation status:** Proposal together with the code.

- Extends [ADR 0025](0025-base-color-texture.md).

## Context

A model with two textured materials was refused, although the renderer already accepted several textures per scene.

## Decision

- A GLB accepts up to 8 embedded PNG textures. Each material uses its own in `baseColorTexture`.
- A model's pixels add up to at most 4 MiB, the same as the single 1024×1024 image. Worker fuel, memory and output do not change.
- Every `textures` entry is decoded, even unused, and counts toward the limit.
- In the import summary, `texture` still carries the size of the first.

## Migration

Models accepted before do not change. An earlier binary refuses models with more than one texture.

## Alternatives considered

- A larger pixel ceiling: would require reviewing worker memory and fuel without a proof case.

## Criterion

Each primitive gets its material's texture. Excess count or pixels and a reference outside the list are refused.
