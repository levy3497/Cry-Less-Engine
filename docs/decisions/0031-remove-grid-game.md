# 0031 — Remove the built in grid game

> **Implementation status:** Integrated; replaces only the described parts of earlier ADRs.

Status: Accepted, 2026-12-22. Replaces the grid part of 0018 and 0023.

## Context

The engine was born for one game. Its rules, name, victory sound, player diamond and arena border were still in the runtime and the scene format.

## Decision

Everything that was only for that game goes. A game is a project with `physics`, `program` and data.

## Compatibility

Breaks the contract:

- `state.rules` is no longer accepted in the scene.
- `cryless game replay` does not exist. `cryless game play` requires `--project`.
- MCP no longer describes `rules`.
- The `grid_contact` event goes.

To migrate a scene with `rules`: declare `physics` for movement and blocking, a sensor for the goal and `program` for victory, as in the [Reach](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/examples/projects/reach/README.md) example.

## Coverage

The external replay and the game's resize trial went. The windowed round now uses Reach, in the session test and in `tools/mcp/test.mjs --live`. Windowless determinism is still covered by `game auto`.
