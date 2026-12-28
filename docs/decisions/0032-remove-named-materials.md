# 0032 — Remove material names of a game

> **Implementation status:** Integrated; the material reference of that engine is in [scenes](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#materiais-de-objeto).

Status: Accepted, 2026-12-22. Replaces the preset compatibility described in 0019.

## Context

`barrier`, `goal`, `asphalt`, `sidewalk` and `facade` were looks of two games fixed in the runtime.

## Decision

They leave the format. `material` accepts `panel`, `fur_shell` and `fur_cards`. A game's color and pattern go in `environment.palette` and `assignments`.

## Compatibility

Scenes with the old names are rejected. To migrate, create a definition in the palette and associate the object:

| Old | Definition |
| --- | --- |
| `barrier` | `{"rgb":[56,74,102],"cast":true,"receive":true}` |
| `goal` | `{"rgb":[5,125,26],"cast":false,"receive":false,"unlit":true}` |

The old `goal` also had a light frame. It can be made with the `edges` layer. For the street, the [Street](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/examples/projects/street) project already declares the three patterns in the palette.

## Coverage

The pixel tests now declare these finishes in the palette, with the same color limits.
