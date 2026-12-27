# 0028 — Project creation

> **Implementation status:** Integrated. See the [short guide](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/guias/agentes.md) for the creation format of that engine.

Original status: Proposal, 2026-12-22. Command approved by the maintainer.

## Context

Starting a project required copying an example and removing what did not serve.

## Decision

`cryless project new DIR` writes `cryless.json` and `scene-main.json` from a template embedded in the executable: floor, a block, an actor with physics and two cameras on E and Q. The directory must not exist or be empty; nothing is overwritten. The ID comes from the directory name when already valid, or `my-game`.

## Alternatives considered

A template in `examples/` would require the repository beside the executable. An empty scene does not open in `game play`.

## Limits

There is a single template. A write failure on the second file leaves the first, and the command refuses to repeat in the same directory.
