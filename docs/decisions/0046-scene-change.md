# ADR 0046 — Changing scene

> **Implementation status:** Integrated; the Keys project proves the two stages and the package includes reachable destinations.

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0015](0015-project-runtime.md) and [ADR 0044](0044-counters-and-conditions.md).

## Context

A project opened only the `startup` scene. There was no second level nor menu.

## Decision

- Action `scene: "level2"` ends the round and starts `scene-level2.json` of the same project.
- On loading a scene, each destination needs to have the file. The rest is checked on change; an error shows then and the game continues in the current scene, without the pending change.
- The new scene starts from zero: counters, objects and positions. Saved progress carries over. `round_id` goes up and history restarts with `scene_change`.
- Restarting restarts the current scene.
- The session's authored scene does not change: `scene.save` and `scene.edit` stay on it.
- The package includes the scenes reachable from the initial one.
- In the window, the change recreates the renderer in the same window. `game auto` stops if the new scene has no `duration`.

## Alternatives considered

- Several levels in one file: blows the limits of 32 colliders and of the budget.
- A list of scenes in `cryless.json`: one more place to keep; the destination in the action already says what is reachable.

## Consequences

- Recreating the renderer may give a short pause on change.
- `startup` `walk` does not apply to the other scenes: they use `program` or `physics`.
- Old projects do not change.

## Criterion

Finishing level 1 opens 2; the same sequence repeats the same history.
