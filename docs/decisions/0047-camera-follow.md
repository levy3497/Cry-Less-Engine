# ADR 0047 — Camera that follows the actor

> **Implementation status:** Integrated; the follow camera is opt in.

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0026](0026-timeline-camera.md).

## Context

The camera only changed by action. In a level larger than the frame, the actor disappeared.

## Decision

`physics.camera_follow: true` adds to the camera the actor's displacement since the start of the round, in position and target. The framing is what the scene declared. With camera actions, the action pose gets the same displacement. If the result passes the camera limits, it stays at the last pose.

## Alternatives considered

- Own distance and height: would repeat what `camera` already says.
- Dead zone and smoothing: may come later, with another field. Today the actor stays at the same place on screen.

## Consequences

- Camera action poses are relative to the actor's start while it is followed.
- Old projects do not change.

## Criterion

The actor does not leave its place on screen when walking; restarting returns to the declared camera.
