# 0038 — Clip change with transition

> **Implementation status:** Integrated. See [animation](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/animacao.md).

Original status: Proposal, 2026-12-22.

## Context

`playback` fixes one clip per entity and no action changes it. Walking, stopping and turning ask for a change without a pose jump.

## Decision

- An action accepts `play`, with `entity`, `clip`, and optionally `mode`, `rate` and `blend`. It only applies to an entity with `playback` and a clip existing in the rig; the rest is `invalid_program`.
- `blend` goes from 1 to 600 ticks. Without it the pose cuts.
- The new clip starts at phase zero on the action's tick. The previous one keeps playing during the blend. Rotation uses slerp and translation linear interpolation, per joint. The weight is linear.
- A change in the middle of another stacks a layer over the current blend, so the pose does not jump. At most 4 layers; beyond that the action is refused with `action_blocked`, and a timeline mark is skipped. A layer at full weight discards those below.
- Asking for the clip, mode and speed already on top restarts nothing. `once` restarts.
- To stop, use a still clip or `mode: rest`, which blends to the bind pose.
- Reset returns to the authored `playback`. The report gains `clips` in projects that declare `play`.

## Alternatives

Freezing the blended pose on change asks to keep poses in the game state. Refusing any change during another leaves control stuck. A smooth weight curve waits for a case that asks.

## Consequences

The blend runs on the CPU, like the pose. Each layer is one more sample, limited to four per entity. Projects without `play` do not change.
