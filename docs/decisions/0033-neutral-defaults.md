# 0033 — Neutral default look

> **Implementation status:** Integrated; the defaults of that engine also include the compact serialization of [0042](0042-default-values.md).

Status: Accepted, 2026-12-22.

## Context

An object without material showed as an orange panel, floor and background were blue and the window title carried a game's text.

## Decision

- An object without `material` or asset color is plain gray.
- `"material": "panel"` keeps the textured panel.
- Floor and background are gray.
- The title carries the project name and the result.

## Compatibility

Scenes stay valid and change look. For the previous look of an object, declare `"material": "panel"`. The built in `orbit` scene and the `pair` and `pyramids` examples now declare it.

## Coverage

The pixel test checks the gray of an object without material, the orange of the panel and the background with equal channels.
