# ADR 0056 — Texture edge modes

> **Implementation status:** Proposal together with the code.

- Extends [ADR 0025](0025-base-color-texture.md).

## Context

Art exported with clamped or mirrored edges was refused.

## Decision

- The GLB `sampler` may ask to repeat, clamp to edge or mirror, per axis.
- The mode applies per texture. `sampler` filters stay ignored.
- Another edge value, or a nonexistent `sampler`, refuses the model.

## Migration

Models accepted before do not change. An earlier binary refuses the new modes.

## Criterion

With the UV shifted by one tile, each mode shows the expected colors in the GPU proof.
