# Architecture decision records

ADRs record relevant decisions, context, alternatives, consequences and status. They are records of decisions at the time they were made; later extensions and the current contract are stated at the start of each record when applicable. They keep recommendations or hypotheses from being treated as approved decisions.

Records 0004 to 0062 deal with the first engine, with JSON scenes, which [ADR 0063](0063-rewrite-for-agents.md) replaced; the code and guides they cite are in the [last commit that had it](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab). [0017](0017-entity-colliders.md) still holds for the Rapier version.

## Statuses

- **Proposal:** awaiting assessment.
- **Accepted:** decision in force.
- **Integrated:** the implementation of the cut is in the development line. It does not imply the feature is complete or that the whole original proposal was approved.
- **Replaced:** decision replaced by a later ADR.
- **Rejected:** alternative assessed and not chosen.

## Index

- [0001 — Project principles](0001-project-principles.md)
- [0002 — Platform, rendering and MVP boundaries](0002-mvp-platform.md)
- [0003 — Rust foundation and local diagnostics](0003-rust-foundation.md)
- [0004 — Scene state and local edits](0004-scene-state.md)
- [0005 — Local session of projects and runs](0005-local-session.md)
- [0006 — Scene local meshes](0006-scene-meshes.md)
- [0007 — Resending state and request integrity](0007-scene-replay.md)
- [0008 — Summary query and error history](0008-run-summary.md)
- [0009 — In memory scene revision](0009-scene-revision.md)
- [0010 — Run recovery and capture publication](0010-run-recovery.md)
- [0011 — Instance capacity independent of transport](0011-instance-buffer.md)
- [0012 — Reading the local project catalog](0012-project-catalog.md)
- [0013 — Import and session boundaries](0013-import-isolation.md)
- [0014 — Scene budget and batched loading](0014-scene-budget.md)
- [0015 — Project content, commands and resources](0015-project-runtime.md)
- [0016 — Logical history with cursor](0016-simulation-events.md)
- [0017 — Per entity colliders and kinematic control](0017-entity-colliders.md)
- [0018 — Composition of actions, kinematic control and time](0018-composed-simulation.md)
- [0019 — Local materials resolved before the passes](0019-local-materials.md)
- [0020 — Animation clips per rig](0020-animation-clips.md)
- [0021 — Cues with catalog audio](0021-audio-resources.md)
- [0022 — Autonomous playback](0022-autonomous-playback.md)
- [0023 — Interactive project game](0023-interactive-play.md)
- [0024 — Generic project package](0024-project-package.md)
- [0025 — Base color texture in GLB](0025-base-color-texture.md)
- [0026 — Timeline marks and interpolated camera](0026-timeline-camera.md)
- [0027 — Saved snapshot as initial scene](0027-startup-snapshot.md)
- [0028 — Project creation](0028-new-project.md)
- [0029 — Text on screen](0029-screen-text.md)
- [0030 — Observing a run through text](0030-describe-run.md)
- [0031 — Remove the built in grid game](0031-remove-grid-game.md)
- [0032 — Remove material names of a game](0032-remove-named-materials.md)
- [0033 — Neutral default look](0033-neutral-defaults.md)
- [0034 — Neutral names in the game state](0034-game-report-names.md)
- [0035 — Step sound declared by the project](0035-walk-step-cue.md)
- [0036 — Saved progress](0036-saved-progress.md)
- [0037 — Ambient light and point lights](0037-ambient-and-point-lights.md)
- [0038 — Clip change with transition](0038-clip-transitions.md)
- [0039 — Dynamic bodies](0039-dynamic-bodies.md)
- [0040 — Short format: ready shapes](0040-ready-shapes.md)
- [0041 — Reusable models](0041-reusable-models.md)
- [0042 — Omitted default values](0042-default-values.md)
- [0043 — Read and edit a part](0043-read-and-edit-parts.md)
- [0044 — Counters and conditions](0044-counters-and-conditions.md)
- [0045 — Creating and removing objects in the game](0045-presence.md)
- [0046 — Changing scene](0046-scene-change.md)
- [0047 — Camera that follows the actor](0047-camera-follow.md)
- [0048 — Patrol](0048-patrol.md)
- [0049 — Per object triggers, conditions and timer](0049-game-logic.md)
- [0050 — Actor falling, jumping and diagonal](0050-actor-movement.md)
- [0051 — Sensor exit and timer cancel](0051-exit-and-cancel.md)
- [0052 — Friction and restitution](0052-surface-values.md)
- [0053 — Per model instance override](0053-instance-overrides.md)
- [0054 — Several base color textures per GLB](0054-several-textures.md)
- [0055 — Mipmaps on base color textures](0055-mipmaps.md)
- [0056 — Texture edge modes](0056-texture-wrap.md)
- [0057 — Linear space lighting, optional per scene](0057-color-space.md)
- [0058 — Ray query](0058-ray-query.md)
- [0059 — Impulse action](0059-impulse-action.md)
- [0060 — Alpha cutout in GLB materials](0060-alpha-cutout.md)
- [0061 — Solid patrol](0061-kinematic-patrols.md)
- [0062 — Control switched between actors](0062-switched-control.md)
- [0063 — Game in Rust, programmed by agents](0063-rewrite-for-agents.md)
- [0064 — Game surface shader](0064-surface-shaders.md)
- [0065 — Chained screen passes](0065-screen-passes.md)

## Template

Create a numbered file using the pattern NNNN-short-title.md with:

- Status and date.
- Context and problem.
- Decision.
- Alternatives considered.
- Positive and negative consequences and risks.
- Evidence or criterion for reassessment.
