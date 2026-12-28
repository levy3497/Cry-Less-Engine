# 0034 — Neutral names in the game state

> **Implementation status:** Integrated. Scene ID and state were the contracts of that engine; scene change changes the round per [0046](0046-scene-change.md).

Status: Accepted, 2026-12-22.

## Decision

- `status: "em_jogo"` becomes `"playing"`.
- `game_id` becomes the scene ID, instead of `walk` or `kinematic`, and shows in every game reply.
- The end of round stays in `outcome`, already in English.

## Compatibility

Whoever compared `em_jogo`, `walk` or `kinematic` switches to the new values.

## Coverage

Session tests check both fields in simple movement and in movement with physics.
