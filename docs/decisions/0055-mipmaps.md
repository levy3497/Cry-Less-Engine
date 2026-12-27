# ADR 0055 — Mipmaps on base color textures

> **Implementation status:** Proposal together with the code.

- Extends [ADR 0025](0025-base-color-texture.md).

## Context

Without mipmaps, a fine texture seen from far shimmers.

## Decision

- The engine generates levels down to 1×1 on load, by 2×2 average, in the same texture buffer.
- The shader picks the level by UV derivatives and interpolates between two levels.
- The average is done on the bytes as they are, in the same color space as the rest of the engine. sRGB to linear conversion stays out.
- The 32 MiB per scene limit still counts only the original image; levels add about a third on the GPU, checked against the device limit.

## Consequences

- Up close, the image does not change. From far, it does: it stays stable instead of shimmering.
- At odd dimensions, the average drops the last row or column of the level.
- A scene at the texture limit may now be refused by a device with a buffer limit smaller than about 43 MiB.

## Criterion

A one texel checkerboard seen from far shows uniform gray; the exact color proof up close does not change.
