# 0037 — Ambient light and point lights

> **Implementation status:** Integrated: ambient and up to four point lights without shadow.

Original status: Proposal, 2026-12-22.

## Context

A scene had only a sun and ambient light fixed at 0.18.

## Decision

- `state.ambient` is RGB from 0 to 1 in place of 0.18.
- `state.lights` has up to 4 point lights with `position`, `color`, `intensity` from 0 to 100 and `range` up to 1000. Strength falls to zero at `range`.
- Shadow stays only on the sun.
- The floor scales with ambient relative to 0.18 and receives the lights.
- Scenes without these fields use the same values as before. A scene without a sun that declares one of them swaps studio shading for the declared lighting.

## Cost

The scene buffer gains 144 bytes and the fragment walks at most 4 lights. The instance stride now comes from the object count, not from the buffer size.

## Alternatives

Extra directional lights do not make a lamp post or a lamp. A free number of lights asks for per region cutting and has no case to justify it now.
