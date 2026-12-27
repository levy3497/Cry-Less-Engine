# Scenes, sessions and reference game

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../project/roadmap.md) for the state of the engine.

The main branch includes JSON scenes, local sessions and the reference game It Was Right There (removed in 12/2026). These features validate parts of the runtime. They are not a general game production pipeline.

## Scenes and meshes

The [scene schema](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md) accepts a camera, objects and triangle lists embedded in the JSON. Objects may share a mesh. The session keeps the scene in memory and allows editing a stopped scene with revision checking. There is no general file importer, project persistence or global mesh cache.

## P0 control

The compact triangle format preserves resending the scene within the documented limits. The CLI, the session and the adapter do not replace the engine's validation. See [ADR 0007](../decisions/0007-scene-replay.md) and the [guidance for resending](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#continuar-uma-edição-perto-do-limite).

## Query and diagnostic control

The session offers a summary query to follow the frame without carrying all the geometry. Failed operations publish structured diagnostics. See the [MCP contract](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md#consultas-frequentes-e-diagnósticos) and [ADR 0008](../decisions/0008-run-summary.md).

## T5-08 · Failures in drawing, capture and transport

Transient surface failures have limited handling. Capture does not replace existing files and is only published after it is fully written. After a timeout, query the state before repeating an operation. See [ADR 0010](../decisions/0010-run-recovery.md).

## Functional verification

Use the [development guide](../guides/development.md), the game tests (removed in 12/2026) and the [CI workflow](../../.github/workflows/ci.yml). Publish only minimal cases, CI results and sanitized diagnostics. Graphics CI coverage is not a certification of physical hardware.

## Outside the scope then

General physics, animation, audio, game scripting and asset import are not available in this flow. The [roadmap](../project/roadmap.md) separates priorities and future capabilities.
