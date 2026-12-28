# 0035 — Step sound declared by the project

> **Implementation status:** Integrated. The reference for per resource audio remains [0021](0021-audio-resources.md).

Status: Accepted, 2026-12-22.

## Context

`walk.walk_audio` played a synthesized ambience and step for the street.

## Decision

`walk.step_cue` names a cue of `audio_cues`. It plays every 30 ticks of movement. An undeclared name returns `invalid_audio`. The continuous ambience goes: the cue player does not loop, and a loop only for this waits for a project need.

## Compatibility

`walk_audio` is no longer accepted. The Street project declares a synthesized `step.wav`.

## Coverage

Session tests check the cue sequence in batches of 1, 2 and 60 ticks, the absence of a cue and the refusal of an undeclared name.
