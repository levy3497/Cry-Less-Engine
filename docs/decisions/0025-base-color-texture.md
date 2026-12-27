# 0025 — Base color texture in GLB

> **Implementation status:** Integrated in the described PNG and GLB subset; the limit is of the importer's format and budget, not a performance goal.

- **Original status:** Proposal
- **Date:** 2026-12-22

## Context and problem

Art exported from common tools was refused: the importer did not accept images, textures or `doubleSided`.

## Decision

- (The limit of one per model was raised by [0054](0054-several-textures.md).) A GLB may have an embedded PNG, 8 bits per channel and up to 1024×1024, used as `baseColorTexture` with `TEXCOORD_0`. Repeat is the only edge mode (the others came in [0056](0056-texture-wrap.md)); sampling is bilinear, without mipmaps (mipmaps added by [0055](0055-mipmaps.md)).
- Decoding stays in the isolated worker, with the `png` crate. The output becomes JSON, a zero byte and the RGBA8 pixels.
- The sRGB bytes arrive without conversion at the Unorm target. The color factor and the light multiply these values, in the same space as the engine's other colors. The alpha channel is ignored (optional cutout in [0060](0060-alpha-cutout.md)).
- `doubleSided` duplicates the primitive with the flipped face. It counts twice in face budgets; the limit of 32,768 unique faces per model applies to the result.
- Predictable refusals state the reason in `error.cause`, with code `invalid_asset`.
- A scene's textures add up to at most 32 MiB, in a single buffer read by the shader.

## Measured limits

| Limit | Before | After |
| --- | --- | --- |
| Worker output | 4 MiB of JSON | 4 MiB of JSON and 4 MiB of pixels |
| Fuel | 200 million | 700 million |
| Worker memory | 96 MiB | 96 MiB |
| Deadline | 8 s | 8 s |

The interpreter ceiling was raised to accept RGBA8 PNG within the limits. 16 bit PNG is refused. The `dev` profile optimizes `wasmi` to keep decoding within the deadline. Local measurements stay outside the repository.

## Alternatives considered

- **`zune-png`:** also pure Rust and permissive. `png`, from the image-rs project, has broader maintenance. The WASM module went from 154 KB to 275 KB.
- **Decode in the main process:** rejected, the content is not trusted.
- **One GPU texture per material:** would require one bind group per draw. The single buffer keeps the current pipeline.
- **Ignore `doubleSided`:** would accept the file with an invisible back side.

## Consequences

- JPEG, several textures, normal map, metallic-roughness, occlusion, emission, alpha, cameras and extensions stay out.
- Without mipmaps, distant textures may shimmer.
- Fur layers use only the color factor.
- A local palette assigned to the object still replaces the texture.

## Reassessment criterion

Art that needs JPEG, more than one texture per model or a larger image.
