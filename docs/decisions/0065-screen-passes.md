# ADR 0065 — Chained screen passes

> **Implementation status:** Integrated.

## Context

`World::effect` was a single effect, read only the final color and only changed by swapping the code.

## Decision

- `World::effect` goes, without compatibility. In its place, `World::passes: Vec<ScreenPass>`, in list order.
- Each pass defines `fn effect(uv) -> vec3f` and reads `color`, `depth`, `place`, `normal`, `motion`, `time`, `size` and `value`.
- `before_tone` runs after TAA and motion blur and before exposure, bloom and the film curve. The others, after SMAA.
- `values` carries four numbers per pass, without rebuilding. `set` and `describe` use `passes`; the warning is still `bad_effect`, now with `pass`.

## Consequences

Each pass is one more full screen, and chains ask for up to four more images. The normal comes from depth. Motion is one more image, made only when a pass calls `motion`: the camera from depth and, on top, the opaque objects that changed place. Animation poses, `displace`, particles and what is half transparent have no motion of their own.
