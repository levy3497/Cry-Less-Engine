# ADR 0064 — Game surface shader

> **Implementation status:** Integrated.

## Context

A single shader drew everything: the agent could not create the look it wanted.

## Decision

- The game writes WGSL with `fn surface(at: Point, base: Surface) -> Surface` and, if wanted, `fn displace(at: Point) -> vec3f`. `Point` and `Surface` are the contract; the rest of the engine's shader is not.
- `World::load_surface` keeps the code by load order, like images; the `Surfaced` component carries the index and four numbers.
- The functions take the place of two equal ones in `render.wgsl`; light, shadow and fog remain the engine's. The shadow pass calls both.
- The code is checked without a card (naga); what does not compile is ignored and `describe` warns `bad_surface`.

## Consequences

Each surface is a separate draw, and a scene with any stops choosing the visible on the card. It does not apply to `Terrain`, particles or `Beam`, and light probes do not see it.
