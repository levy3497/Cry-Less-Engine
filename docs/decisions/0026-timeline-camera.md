# 0026 — Timeline marks and interpolated camera

> **Implementation status:** Integrated. Scene and trigger logic was extended in [0046](0046-scene-change.md) and [0049](0049-game-logic.md).

Original status: Proposal, 2026-12-22. Format approved by the maintainer. Complements 0018 and 0022.

## Context

The program only changed when someone sent an action or pressed a key, and the camera always cut. A directed scene needs to change shot by itself, the same with and without a window.

## Decision

`program.timeline` is a list of `{tick, action}` fired by the 60 Hz clock. `actions.<id>.camera_blend` takes the camera to `camera` in 1 to 3600 ticks.

- Strictly increasing ticks, from 1, at most 256, never after `duration`. There is one mark, therefore one camera, per tick.
- The mark uses a declared action, with all its effects. An unmet `requires` skips the mark.
- In the same tick, user input comes first and the mark after.
- The history publishes `timeline_action`, without fabricating `input_action`.
- Interpolation of position, target and field of view is linear and starts from the shown pose, even in the middle of another. On the mark's tick the pose is still the previous one; at tick + `camera_blend`, the destination. An intermediate pose invalid for the renderer is not shown: the previous one stays.
- Without `camera_blend` the cut is hard, as before. Reset returns to the initial camera.

## Compatibility

Both fields are optional and omitted when empty: existing scenes do not change. Earlier versions refuse a scene that uses them. Readers of `game.events` may now receive the `timeline_action` type.

## Alternatives considered

A separate camera keyframe track would separate the camera from actions and would not fire material, cue or outcome. Curves and smoothing wait until a scene needs them.

## Limits

There are no curves, orbit, actor movement by the schedule or repetition of the list.
