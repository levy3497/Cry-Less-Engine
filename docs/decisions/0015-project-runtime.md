# 0015 — Project content, commands and resources

> **Implementation status:** The grid game and its replay command were removed by [0031](0031-remove-grid-game.md). Current content extensions of that engine include [0022](0022-autonomous-playback.md), [0027](0027-startup-snapshot.md), [0041](0041-reusable-models.md) and [0046](0046-scene-change.md).

Initial contract integrated in #22. See the following ADRs for extensions.

## Context

A visually identical scene may have different rules. A project without initialization needs to open empty in all profiles. Comparing a whole document with a demonstration scene made a camera edit invalidate the match.

## Decision

The manifest chooses the scene by `startup.snapshot`. The session loads the document and validates resources through the project catalog. A run keeps transient state separate from the saved document. The window still receives a copy of the state for presentation. The current chain is session → simulation → world of actions, grid or walking. The actions module depends on scene types, without importing winit, wgpu or CPAL. The presenter consumes transforms, materials, camera and events.

The initial contract offers declarative actions without running project code. Loading scripts would require an additional isolation model. The old replay command reads the files in `examples/games/it-was-right-there` from the current directory. Production compilation can happen without examples. Repository tests use external fixtures.

## Consequences and verification

Commanded mode only advances by commands. Hybrid mode allows physical keys in the window. The client must query round and step after a concurrent change. The session remains responsible for authorizations, limits and diagnostics.

A scene may reference primitives by local ID. Version and SHA-256 bind the primitive index to the chosen byte sequence. An export with a different order requires updating the references. Clip zero remains accepted. ADR 0020 extends the selection to multiple clips. The instance index in the shader uses the object list capacity, including a reserved position. Changing the layout requires repeating the capture, depth and byte count tests.

Verify with `cargo test --workspace --locked`, `tools/verify-projects.py`, `tools/mcp/roles.test.mjs` and `tools/mcp/scale.test.mjs`. Reassess the separation when another controller requires simultaneous composition, when there are multiple clips or when document copies dominate memory use.
