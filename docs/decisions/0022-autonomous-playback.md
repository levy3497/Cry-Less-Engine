# 0022 — Autonomous playback

> **Implementation status:** Integrated. [0026](0026-timeline-camera.md) added timeline and interpolated camera and [0046](0046-scene-change.md) added scene change; the limits below are those of the first slice.

Original status: Proposal, 2026-12-22. Complements 0018 and 0020.

## Decision

`cryless game auto --project DIR [--headless | --backend vulkan|dx12]` opens the project, starts the startup scene through the same path as commanded `run.start` and lets the fixed 60 Hz clock be the only client. The run ends when the program reaches an outcome, then through `program.duration`, and the process returns a JSON result. There is no new schema nor new session command.

A startup scene without `program.duration` is refused, so the run does not go on forever. Without physics, the program advances ticks without applying an action and without publishing InputAction. With physics, the direction is neutral. At most the same number of late ticks as in keyboard mode is recovered. Time goes on with the window hidden, so the run always ends.

## Alternatives considered

An external client sending `game.action` on stdin does not change the runtime, but depends on one more process and externally controlled pacing. A new `control` in `run.start` would keep the session waiting for commands and would still require one to begin.

## Limits

There is no timeline, action script or data driven actor displacement. The movement of the proof comes from clips. `--headless` does not wait for the clock and does not validate the image.
