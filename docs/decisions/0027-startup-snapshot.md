# 0027 — Saved snapshot as initial scene

> **Implementation status:** Integrated. The startup contract was extended by scene change in [0046](0046-scene-change.md).

Original status: Proposal, 2026-12-22. Behaviour approved by the maintainer. Complements 0015.

## Context

`scene.save` publishes `scene-<revision>.json` and keeps the scene ID. Opening required `startup.snapshot` to equal that ID, so the saved file did not serve as initial scene without copying over another.

## Decision

`startup.snapshot` names the file. The scene ID comes from the content and may be another. `project.open` returns the ID in `scenes`, and `startup.walk` applies to that scene.

## Compatibility

Existing projects use equal names and do not change. Projects with different names, refused before with `invalid_project`, now open. Earlier versions keep refusing.

## Alternatives considered

A command publishing the save as initial scene would have to overwrite the manifest or the scene, against the save's guarantee of not overwriting. Changing the saved file name would break consumers of `scene.save`.

## Limits

Changing the initial scene is still a manifest edit.
