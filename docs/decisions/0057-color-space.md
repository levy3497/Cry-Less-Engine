# ADR 0057 — Linear space lighting, optional per scene

> **Implementation status:** Proposal together with the code; per scene option chosen by the maintainer.

- Extends [ADR 0025](0025-base-color-texture.md), [ADR 0037](0037-ambient-and-point-lights.md) and [ADR 0055](0055-mipmaps.md).

## Context

The sRGB bytes of textures and colors arrive unconverted at the Unorm target. Filtering, mipmaps and light compute on encoded values. Added lights saturate early, diffuse midtones are dark and high contrast textures darken with distance. The scene reference already calls `sun.color` linear RGB, but the computation is not linear. glTF defines `baseColorFactor` and vertex colors as linear; today they are read as sRGB.

## Proposal

The scene gains the optional field `color_space`, with `"srgb"` (default, current behaviour) or `"linear"`.

In `"linear"`:

- Textures, palette, finishes, built in panel and the default gray and floor are decoded from sRGB before the computation. Alpha does not change.
- The GLB color factor and vertex color, `sun.color`, `ambient` and light colors are already linear and enter as they are.
- Bilinear filtering and mipmap blending use linear values. Levels are computed in linear and stored as 8 bit sRGB.
- The final color is encoded to sRGB in the shader. The target stays `Unorm`; on screen text does not change.

There is no tone mapping: values above 1 are still clipped (subject of M24).

## Impact and migration

Existing scenes change no pixel. Whoever turns on `"linear"` will see lighter midtones and needs to review `ambient`, `intensity` and light colors; the default ambient and sun values were tuned to the old computation. An earlier binary refuses the field. The JSON schema and the scene reference gain the field.

## Alternatives considered

- **Linear for all scenes:** a single path, but changes the look of every project and requires recalibrating the examples.
- **Linear only in mipmaps:** fixes darkening with distance and leaves light as is; also changes existing scenes.
- **`UnormSrgb` target:** the conversion would come free, but the window surface does not always offer it, and text and capture would have to change.
- **Keep sRGB:** no cost, and blocks M16 and M24.

## Criterion

On GPU: without the field, current captures are identical byte for byte; with `"linear"`, a plane under half light shows the expected converted value, and a distant black and white checkerboard converges to the 50% light gray (188), not 128 as in `srgb`. An unknown value is refused.
