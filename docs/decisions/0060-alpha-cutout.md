# ADR 0060 — Alpha cutout in GLB materials

> **Implementation status:** Proposal together with the code.

- Extends [ADR 0025](0025-base-color-texture.md).

## Context

Leaves, grilles and fur or hair cards are made with texture alpha cutout. Any `alphaMode` other than `OPAQUE` was refused.

## Decision

- A GLB material accepts `alphaMode: "MASK"`. A texel with alpha below `alphaCutoff` (default 0.5, between 0 and 1) is not drawn, neither in color nor in shadow. Alpha is filtered like color.
- `MASK` requires `baseColorTexture`, alpha 1 in `baseColorFactor` and in vertex colors. Without texture the cutout would be all or nothing.
- `BLEND` stays refused: it asks for sorting and another shadow rule, with no proof case.
- Normal, metallic-roughness, occlusion and emission stay refused: lighting does not use them yet.
- Fur layers (`fur_shell`, `fur_cards`) over the same mesh do not inherit the cutout.

## Migration

Existing scenes do not change: opaque materials ignore alpha and `MASK` was refused. An earlier binary refuses the model.

## Known limit

Mipmaps average alpha, and a thin cutout shrinks with distance. Fix with coverage preservation if a scene shows the problem.

## Criterion

On GPU: a texel just below the limit leaves no pixel nor shadow; at the limit, the frame equals the opaque one; an opaque material with zero alpha is still drawn. Out of range values and materials without texture are refused.
